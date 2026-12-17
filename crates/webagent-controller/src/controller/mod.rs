//! AgentController – Plan/Act/Observe-Loop.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::memory::MemoryStore;
use webagent_api::comms::CommsStore;
use webagent_core::brain::BrainBackend;
use webagent_core::executor::ShellExecutor;
use webagent_core::run_store::{RunMeta, RunStore};

mod action_engine;
mod actions;
mod finish;
mod helpers;
mod plan;
mod resume;
mod run;
mod stream;
mod turn;
mod types;

pub use plan::validate_action_plan;
#[cfg(test)]
pub(crate) use resume::{incomplete_retry_backoff, is_valid_resume_conversation_ref};
pub use types::{BrainTurn, ObservationEvent, ObservationHook, ObservationKind, RunOptions};

pub struct AgentController<B: BrainBackend, E: ShellExecutor> {
    brain: B,
    executor: E,
    max_cycles: usize,
    run_store: RunStore,
    memory: MemoryStore,
    runs_dir: std::path::PathBuf,
    meta: Option<RunMeta>,
    comms: CommsStore,
    completed_actions: HashMap<String, String>,
    duplicate_action_counts: HashMap<String, usize>,
    incomplete_retries: usize,
    /// In DIESEM Run tatsächlich ausgeführte Arbeits-Actions (shell/edit/write).
    /// `done` mit 0 Act-Steps ist verdächtig: gemini lieferte am 2026-07-20 eine
    /// Stale-Antwort aus einer alten Konversation als sofortiges message-done,
    /// ohne je gearbeitet zu haben (Pfad c des Phantom-Done-Komplexes).
    act_steps: u32,
    /// Versuchte edit/write-Actions in DIESEM Run.
    file_actions_tried: u32,
    /// Davon mit exit 0 durchgelaufen.
    ///
    /// Deckt den Fall ab, den `act_steps` NICHT sieht: das Brain arbeitet
    /// sichtbar (Shell-Reads, Edit-Versuche), aber jeder Edit scheitert am
    /// Anker (`old_string nicht gefunden`) — und es meldet trotzdem „fertig"
    /// samt erfundenem Testergebnis. Real 2026-07-24, vier Laeufe in Folge.
    file_writes_ok: u32,
    shell_reads_since_write: u32,
    read_budget_warned: bool,
    /// Wie oft schon wegen „fertig ohne Edit" nachgehakt wurde (Deckel gegen
    /// Endlos-Nachhaken bei einem Brain, das partout nicht editiert).
    no_change_nudges: u32,
    /// Optionale Wall-Deadline (Sekunden) statt `config::max_run_wall_secs()`.
    /// Pro Controller injizierbar — Tests duerfen KEINE prozessglobale
    /// Env-Variable setzen (das brach parallel laufende Tests, Fund 2026-07-21).
    wall_secs_override: Option<u64>,
    /// Absolute Wall-Deadline des laufenden Runs, gesetzt beim Schleifenstart.
    ///
    /// `run_once` deckelt sein `wait_response`-Timeout auf die verbleibende
    /// Zeit bis hierher. Ohne das wartet ein einzelner Turn sein volles
    /// Per-Brain-Timeout (plus bis zu 3 Rereads) aus — real 2026-07-21 lief ein
    /// haengendes mistral/gemini bis 409s, obwohl die Deadline 300s war, weil
    /// die Wand nur ZWISCHEN Zyklen geprueft wurde, nicht waehrend des Wartens.
    wall_deadline_at: Option<Instant>,
    /// Absolute Notbremse. Produktive Writes dürfen die Arbeits-Lease bis zu
    /// dieser Grenze verlängern, aber niemals einen unbegrenzten Run erzeugen.
    wall_hard_deadline_at: Option<Instant>,
    /// Länge einer neuen Lease nach belegtem Fortschritt.
    wall_lease_secs: u64,
    /// Senke fuer „was tue ich gerade" — die mitlaufende Timer-Zeile.
    progress: Option<webagent_core::StageNote>,
    /// Unterdrueckt die Schritt-fuer-Schritt-Ausgabe. Am Terminal wuerden diese
    /// Zeilen die sich selbst aktualisierende Timer-Zeile zerschiessen; der
    /// Inhalt steckt dann stattdessen IN der Timer-Zeile.
    quiet: bool,
    /// Expliziter Workspace fuer native Edit/Write-Actions. Ohne Override
    /// bleibt das historische Verhalten (naechster Git-Root ab Prozess-CWD).
    workspace_root: Option<std::path::PathBuf>,
    fresh_chat: bool,
    /// Nur für Aufsicht/Spiel: sieht echte Observations, nie Behauptungen.
    observation_hook: Option<ObservationHook>,
}

impl<B: BrainBackend, E: ShellExecutor> AgentController<B, E> {
    pub const MAX_INCOMPLETE_RETRIES: usize = 5;

    /// Haengt die Fortschrittsanzeige an eine mitlaufende Timer-Zeile und
    /// schaltet die einzelnen Schritt-Zeilen ab (`quiet`), damit die Anzeige
    /// nicht von fremder Ausgabe zerschnitten wird.
    pub fn set_progress(&mut self, note: webagent_core::StageNote, quiet: bool) {
        self.progress = Some(note);
        self.quiet = quiet;
    }

    /// Meldet den aktuellen Schritt an die Fortschritts-Senke (falls gesetzt).
    fn report_step(&self, what: &str) {
        if let Some(p) = &self.progress {
            p.set(what);
        }
    }

    /// Meldet eine echte Observation an den optionalen Beobachter.
    fn notify_observation(
        &self,
        kind: types::ObservationKind,
        action_id: &str,
        ok: bool,
        text: &str,
        exit_code: Option<i32>,
    ) {
        if let Some(hook) = &self.observation_hook {
            hook(types::ObservationEvent {
                kind,
                action_id: action_id.to_string(),
                ok,
                text: text.to_string(),
                exit_code,
            });
        }
    }

    pub fn brain(&self) -> &B {
        &self.brain
    }

    pub fn brain_mut(&mut self) -> &mut B {
        &mut self.brain
    }

    pub fn new(brain: B, executor: E, max_cycles: usize) -> Self {
        // Stabiler OS-Ort statt CWD-abhängigem ./data: vorher landeten Runs/
        // Memory/Wiki je nach Aufrufweg (run/bot2bot-worker vs. REPL) in
        // verschiedenen Verzeichnissen — u.a. blieb dadurch der Wiki-Kontext
        // bei `webagent run` leer, obwohl die REPL ihn sah (Fund 2026-07-20).
        Self::with_data_dir(
            brain,
            executor,
            max_cycles,
            webagent_core::config::data_dir(),
        )
    }

    /// Wie `new`, aber mit explizitem Daten-Verzeichnis. Ermöglicht Test-Isolation
    /// (statt des Python-`monkeypatch`) und erlaubt `main`, den Datenpfad zu setzen.
    pub fn with_data_dir(
        brain: B,
        executor: E,
        max_cycles: usize,
        data_dir: std::path::PathBuf,
    ) -> Self {
        let runs_dir = data_dir.join("runs");
        let logs_dir = data_dir.join("logs");
        let memory_path = data_dir.join("memory.jsonl");

        Self {
            brain,
            executor,
            max_cycles,
            run_store: RunStore::new(runs_dir.clone(), logs_dir),
            memory: MemoryStore::new(memory_path),
            runs_dir,
            meta: None,
            comms: CommsStore::new(data_dir.join("comms")),
            completed_actions: HashMap::new(),
            duplicate_action_counts: HashMap::new(),
            incomplete_retries: 0,
            act_steps: 0,
            file_actions_tried: 0,
            file_writes_ok: 0,
            shell_reads_since_write: 0,
            read_budget_warned: false,
            no_change_nudges: 0,
            wall_secs_override: None,
            wall_deadline_at: None,
            wall_hard_deadline_at: None,
            wall_lease_secs: 0,
            progress: None,
            quiet: false,
            workspace_root: None,
            fresh_chat: false,
            observation_hook: None,
        }
    }

    /// Bindet native Datei-Aktionen an denselben Workspace, den der Aufrufer
    /// fuer Git-Messung, Build und Tests verwendet.
    pub fn set_fresh_chat(&mut self, fresh: bool) {
        self.fresh_chat = fresh;
    }

    pub fn set_workspace_root(&mut self, root: impl Into<std::path::PathBuf>) {
        self.workspace_root = Some(root.into());
    }

    /// Setzt die Wall-Deadline dieses Runs (Sekunden) und uebersteuert damit
    /// `config::max_run_wall_secs()` — fuer Tests und Aufrufer, die einen Run
    /// enger begrenzen wollen, ohne die Umgebung des Prozesses zu veraendern.
    pub fn set_wall_timeout_secs(&mut self, secs: u64) {
        self.wall_secs_override = Some(secs);
    }

    /// Persistiert conversation_ref in RunMeta.
    fn persist_conversation_ref(&mut self) {
        if let Some(meta) = &mut self.meta {
            if let Some(ref_val) = self.brain.get_conversation_ref() {
                meta.conversation_ref = Some(ref_val);
                let _ = self.run_store.save(meta);
            }
        }
    }

    /// Führt einen einzelnen Brain-Turn aus.
    /// Deckelt ein Timeout auf die verbleibende Wall-Zeit (Sekunden).
    ///
    /// Ohne aktive Deadline (kein Run-Loop, z.B. im Unit-Test) bleibt der Wert
    /// unveraendert. Mindestens 1s, damit ein knapp vor der Deadline gestarteter
    /// Turn nicht mit 0s sofort scheitert — der naechste Schleifenkopf beendet
    /// den Run dann regulaer mit wall_timeout.
    fn cap_to_wall(&self, timeout: f64) -> f64 {
        match self.wall_deadline_at {
            Some(deadline) => {
                let remaining = deadline
                    .checked_duration_since(Instant::now())
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0);
                timeout.min(remaining.max(1.0))
            }
            None => timeout,
        }
    }

    fn wall_expired(&self) -> bool {
        self.wall_deadline_at
            .is_some_and(|deadline| Instant::now() >= deadline)
    }

    /// Ein erfolgreicher Datei-Write ist ein objektiver Fortschrittsbeleg. Er
    /// erneuert die Arbeits-Lease ab jetzt; die absolute Notbremse bleibt hart.
    fn renew_progress_lease(&mut self) {
        let (Some(current), Some(hard)) = (self.wall_deadline_at, self.wall_hard_deadline_at)
        else {
            return;
        };
        let proposed = Instant::now() + Duration::from_secs(self.wall_lease_secs.max(1));
        let renewed = proposed.min(hard);
        if renewed > current {
            self.wall_deadline_at = Some(renewed);
            if let Some(meta) = &mut self.meta {
                let renewals = meta
                    .extra
                    .get("progress_lease_renewals")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0)
                    .saturating_add(1);
                meta.extra
                    .insert("progress_lease_renewals".to_string(), renewals.into());
                let _ = self.run_store.save(meta);
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/controller/controller.rs"]
mod tests;
