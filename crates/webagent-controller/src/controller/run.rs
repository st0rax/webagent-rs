//! Run-Orchestrierung: Einstiege und Hauptschleife.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use webagent_core::brain::BrainBackend;
use webagent_core::executor::ShellExecutor;
use webagent_core::prompts::autonomous_task_prompt;
use webagent_core::run_store::{CrossBrainHandoffEnvelope, RunMeta};
use webagent_core::transcript::Transcript;

use super::helpers::{
    is_send_failure_turn, session_state_run_status, CONTROLLER_HEARTBEAT_INTERVAL_SECONDS,
};
use super::resume;
use super::{AgentController, BrainTurn, RunOptions};

enum RunStart<'a> {
    Fresh,
    Resume {
        run_id: &'a str,
        continuation: Option<&'a str>,
    },
    CrossBrain(&'a CrossBrainHandoffEnvelope),
}

impl<B: BrainBackend, E: ShellExecutor> AgentController<B, E> {
    pub fn run(
        &mut self,
        task: &str,
        brain_id: &str,
        resume_id: Option<&str>,
        headless: bool,
    ) -> Result<RunMeta, String> {
        Self::run_with_options(
            self,
            task,
            brain_id,
            resume_id,
            headless,
            RunOptions::default(),
        )
    }

    /// Wie `run`, mit optional offener Browser-Session (REPL-Persistenz).
    pub fn run_with_options(
        &mut self,
        task: &str,
        brain_id: &str,
        resume_id: Option<&str>,
        headless: bool,
        opts: RunOptions,
    ) -> Result<RunMeta, String> {
        let start = resume_id.map_or(RunStart::Fresh, |run_id| RunStart::Resume {
            run_id,
            continuation: None,
        });
        self.run_with_continuation(task, brain_id, start, headless, opts)
    }

    /// Startet einen neuen Ziel-Run aus einem validierten Cross-Brain-Handoff.
    /// Anders als [`Self::continue_run`] wird weder der Quell-Run fortgesetzt
    /// noch dessen `conversation_ref` wiederhergestellt.
    pub fn run_cross_brain_handoff(
        &mut self,
        task: &str,
        brain_id: &str,
        handoff: &CrossBrainHandoffEnvelope,
        headless: bool,
        opts: RunOptions,
    ) -> Result<RunMeta, String> {
        self.run_with_continuation(
            task,
            brain_id,
            RunStart::CrossBrain(handoff),
            headless,
            opts,
        )
    }

    /// Setzt einen bestehenden Run mit einer konkreten neuen Beobachtung fort.
    /// Browser-Konversation, Transcript und bereits ausgeführte Action-IDs
    /// bleiben erhalten. Das ist insbesondere für Compiler-/Test-Reparaturen
    /// gedacht, die nicht als neue Aufgabe bei null beginnen sollen.
    pub fn continue_run(
        &mut self,
        run_id: &str,
        instruction: &str,
        brain_id: &str,
        headless: bool,
        opts: RunOptions,
    ) -> Result<RunMeta, String> {
        if instruction.trim().is_empty() {
            return Err("Continuation-Anweisung darf nicht leer sein".to_string());
        }
        self.run_with_continuation(
            "",
            brain_id,
            RunStart::Resume {
                run_id,
                continuation: Some(instruction),
            },
            headless,
            opts,
        )
    }

    fn run_with_continuation(
        &mut self,
        task: &str,
        brain_id: &str,
        start: RunStart<'_>,
        headless: bool,
        opts: RunOptions,
    ) -> Result<RunMeta, String> {
        let runs_dir = self.runs_dir.clone();
        // Zählt nur die Act-Steps DIESES Aufrufs (REPL-Sessions rufen mehrfach).
        self.act_steps = 0;
        self.file_actions_tried = 0;
        self.file_writes_ok = 0;
        self.shell_reads_since_write = 0;
        self.read_budget_warned = false;
        self.no_change_nudges = 0;
        self.observation_hook = opts.observation_hook.clone();

        let (resume_id, continuation, handoff) = match start {
            RunStart::Fresh => (None, None, None),
            RunStart::Resume {
                run_id,
                continuation,
            } => (Some(run_id), continuation, None),
            RunStart::CrossBrain(handoff) => (None, None, Some(handoff)),
        };

        let (mut meta, mut transcript, task) = if let Some(rid) = resume_id {
            let meta = self.run_store.load(rid)?;
            if meta.brain_id != brain_id {
                return Err(format!(
                    "Resume erfordert brain_id={:?}, erhalten {:?}",
                    meta.brain_id, brain_id
                ));
            }
            let transcript = Transcript::new(&meta, &runs_dir);
            let task = meta.task.clone();
            (meta, transcript, task)
        } else {
            let meta = match handoff {
                Some(handoff) => self
                    .run_store
                    .create_cross_brain_handoff(brain_id, task, handoff)?,
                None => self.run_store.create(brain_id, task)?,
            };
            let transcript = Transcript::new(&meta, &runs_dir);
            (meta, transcript, task.to_string())
        };

        if continuation.is_some() {
            self.run_store.activate_continuation(&mut meta)?;
            self.incomplete_retries = 0;
        }
        self.meta = Some(meta.clone());
        self.completed_actions = meta.completed_actions.clone();
        meta.extra.insert(
            "owner_pid".to_string(),
            serde_json::Value::Number(std::process::id().into()),
        );
        if continuation.is_some() {
            let count = meta
                .extra
                .get("continuation_count")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0)
                .saturating_add(1);
            meta.extra.insert(
                "continuation_count".to_string(),
                serde_json::Value::Number(count.into()),
            );
            // Auf dem Continuation-Pfad ist dieser Save Teil des Vertrags: geht
            // der strukturierte Zustand verloren, darf der Caller das nicht als
            // erfolgreichen Repair-Versuch missverstehen.
            self.run_store.save(&meta)?;
        } else {
            self.run_store.save(&meta).ok();
        }

        if let Ok(m) = self.comms.send(
            "webagent-rs",
            "self",
            "run_started",
            &format!("task for brain {}", brain_id),
            None,
        ) {
            webagent_core::bench_events::eprint_line(&format!(
                "[comms] run_started id={}",
                &m.id[..8.min(m.id.len())]
            ));
        }

        // Start Brain + Executor (persistent shell session for the whole run)
        if !opts.skip_brain_start {
            let _ = transcript.append("system", "startup_phase=brain.start begin", HashMap::new());
            webagent_core::bench_events::eprint_line(&format!(
                "[controller] brain={brain_id} startup_phase=brain.start begin"
            ));
            self.brain.start(headless).inspect_err(|e| {
                meta.status = "failed".to_string();
                meta.extra.insert(
                    "error_type".to_string(),
                    serde_json::Value::String("RuntimeError".to_string()),
                );
                meta.extra
                    .insert("error".to_string(), serde_json::Value::String(e.clone()));
                self.run_store.save(&meta).ok();
                let mut extra = HashMap::new();
                extra.insert(
                    "error_type".to_string(),
                    serde_json::Value::String("RuntimeError".to_string()),
                );
                extra.insert("error".to_string(), serde_json::Value::String(e.clone()));
                let _ = transcript.append(
                    "system",
                    &format!("run_finished status={}", meta.status),
                    extra,
                );
            })?;
            let _ = transcript.append("system", "startup_phase=brain.start end", HashMap::new());
            webagent_core::bench_events::eprint_line(&format!(
                "[controller] brain={brain_id} startup_phase=brain.start end"
            ));
        }
        let _ = transcript.append(
            "system",
            "startup_phase=executor.start begin",
            HashMap::new(),
        );
        self.executor.start();
        let _ = transcript.append("system", "startup_phase=executor.start end", HashMap::new());

        if self.fresh_chat {
            let _ = transcript.append("system", "startup_phase=new_chat begin", HashMap::new());
            webagent_core::bench_events::emit(
                webagent_core::bench_events::Level::Progress,
                Some(brain_id),
                "Browser: frischer Chat wird erstellt",
            );
            self.brain.new_chat().inspect_err(|e| {
                meta.status = "failed".to_string();
                meta.extra.insert(
                    "error_type".to_string(),
                    serde_json::Value::String("FreshChatError".to_string()),
                );
                meta.extra
                    .insert("error".to_string(), serde_json::Value::String(e.clone()));
                self.run_store.save(&meta).ok();
            })?;
            let _ = transcript.append("system", "startup_phase=new_chat end", HashMap::new());
        }

        let ready_timeout = webagent_core::timeouts::resolve_timeout(
            "ensure_ready",
            self.brain.brain_id(),
            "",
            None,
        );
        webagent_core::bench_events::emit(
            webagent_core::bench_events::Level::Progress,
            Some(brain_id),
            "Browser: Sitzung wird geprüft",
        );
        let _ = transcript.append("system", "startup_phase=ensure_ready begin", HashMap::new());
        webagent_core::bench_events::eprint_line(&format!(
            "[controller] brain={brain_id} startup_phase=ensure_ready begin"
        ));
        let state = self
            .brain
            .ensure_ready(ready_timeout)
            .unwrap_or(webagent_core::brain::SessionState::Error);
        let _ = transcript.append("system", "startup_phase=ensure_ready end", HashMap::new());
        webagent_core::bench_events::eprint_line(&format!(
            "[controller] brain={brain_id} startup_phase=ensure_ready end state={state:?}"
        ));
        let _ = transcript.append(
            "system",
            &format!("session_state={:?}", state),
            HashMap::new(),
        );
        webagent_core::bench_events::emit(
            if state == webagent_core::brain::SessionState::Ready {
                webagent_core::bench_events::Level::Pass
            } else {
                webagent_core::bench_events::Level::Warn
            },
            Some(brain_id),
            &format!("Browser: Sitzung {state:?}"),
        );

        if state != webagent_core::brain::SessionState::Ready {
            meta.status = session_state_run_status(state).to_string();
            self.run_store.save(&meta).ok();
            let _ = transcript.append(
                "system",
                &format!("run_finished status={}", meta.status),
                HashMap::new(),
            );
            self.finish_run_cleanup(opts);
            return Ok(meta);
        }

        // Gesamt-Wall-Clock-Deadline des Runs. Wird ab hier (nach Brain-Start /
        // ensure_ready) gemessen und an allen Schleifenköpfen sowie in den
        // Wait/Recover-Zweigen geprüft, damit ein in der Warte-/Sendephase
        // hängendes Brain (kein Fortschritt für max_cycles/loop_guard) nicht
        // endlos läuft. Abbruch ist sauber (Status wall_timeout), kein Panic.
        let wall_started = Instant::now();
        let wall_secs = self
            .wall_secs_override
            .unwrap_or_else(webagent_core::config::max_run_wall_secs);
        let wall_deadline = Duration::from_secs(wall_secs);
        self.wall_lease_secs = wall_secs;
        // Die erste Lease entspricht dem bisherigen Wall-Timeout. Belegter
        // Fortschritt darf sie erneuern; nach spätestens 3 Leases greift die
        // absolute Notbremse.
        self.wall_deadline_at = Some(wall_started + wall_deadline);
        self.wall_hard_deadline_at = Some(wall_started + wall_deadline.saturating_mul(3));

        // Pending response oder Resume oder Initial
        let mut turn = if let Some(resume_id) = resume_id {
            if let Some(pending_str) = resume::take_pending_response(&mut meta.extra) {
                let _ = transcript.append("system", "resume_pending_response", HashMap::new());
                self.run_store.save(&meta).ok();
                BrainTurn {
                    text: pending_str,
                    complete: true,
                }
            } else {
                let _ = transcript.append(
                    "system",
                    &format!("resume run {}", resume_id),
                    HashMap::new(),
                );
                self.resume_initial_turn(&mut transcript, continuation)
            }
        } else {
            // Frischer Run: neuen Chat erzwingen, damit die Antworterkennung von
            // einer leeren Konversation ausgeht (baseline=0). Ohne das verfehlt die
            // Erkennung bei Oberflächen, die bestehende Verläufe wiederherstellen,
            // den Antwortbeginn.
            let _ = self.brain.new_chat();

            // Kaltstart-Vertrag: automatische Memory-/Wiki-Injektion ist
            // abgeschaltet. Jeder Brain erhält ausschließlich den aktuellen
            // Task und den live aus dem Checkout gelesenen Kontext.
            let memory_context = String::new();
            let memory_ids: Vec<u64> = Vec::new();
            meta.extra.insert(
                "memory_ids".to_string(),
                serde_json::Value::String(serde_json::to_string(&memory_ids).unwrap_or_default()),
            );
            self.run_store.save(&meta).ok();

            // Repo-Kontext (Phase 2): begrenzter Dateibaum des Arbeitsverzeichnisses,
            // damit das Brain nicht jede Struktur-Frage per Shell-Roundtrip klärt.
            let mut prompt = autonomous_task_prompt(&task, &memory_context);
            let tree = match &self.workspace_root {
                Some(root) => webagent_core::file_actions::worktree_context_in(root, 120),
                None => webagent_core::file_actions::worktree_context(120),
            };
            if !tree.is_empty() {
                prompt.push_str("\n\n");
                prompt.push_str(&tree);
            }
            self.run_once(&prompt, Some(&mut transcript))
        };

        // Incomplete recovery initial
        while !turn.complete {
            if is_send_failure_turn(&turn.text) {
                let reason = serde_json::from_str::<serde_json::Value>(&turn.text)
                    .ok()
                    .and_then(|v| {
                        v.get("error")
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned)
                    })
                    .unwrap_or_else(|| "brain send failed".to_string());
                meta.status = "send_error".to_string();
                meta.extra
                    .insert("error".to_string(), reason.clone().into());
                self.run_store.save(&meta).ok();
                let _ =
                    transcript.append("system", "run_finished status=send_error", HashMap::new());
                self.finish_run_cleanup(opts);
                return Ok(meta);
            }
            if self.wall_expired() {
                let effective_deadline = self
                    .wall_deadline_at
                    .and_then(|deadline| deadline.checked_duration_since(wall_started))
                    .unwrap_or(wall_deadline);
                let final_meta = self.finish_wall_timeout(
                    &mut meta,
                    &mut transcript,
                    wall_started.elapsed(),
                    effective_deadline,
                );
                self.finish_run_cleanup(opts);
                return Ok(final_meta);
            }
            if webagent_core::brain::is_retryable_empty_response(&turn.text) {
                // Anbieter-Block / kein Inhalt: Wiederholen ist zwecklos (qwen
                // war 2h gesperrt) — sofort als brain_unavailable beenden.
                let final_meta =
                    self.finish_brain_unavailable(&mut meta, &mut transcript, &turn.text);
                self.finish_run_cleanup(opts);
                return Ok(final_meta);
            }
            let incomplete_text = turn.text.clone();
            if let Some(recovered) =
                self.recover_from_incomplete(&mut transcript, "initial", &incomplete_text)
            {
                turn = recovered;
            } else {
                let final_meta = self.finish_brain_incomplete(&mut meta, &mut transcript);
                self.finish_run_cleanup(opts);
                return Ok(final_meta);
            }
        }

        let mut response_text = turn.text;
        let mut finished = false;
        let mut cycle = meta.cycles;
        // Heartbeat und Wall-Deadline teilen sich denselben Startzeitpunkt.
        let loop_started = wall_started;
        let mut last_heartbeat = loop_started;
        let heartbeat_interval = Duration::from_secs_f64(CONTROLLER_HEARTBEAT_INTERVAL_SECONDS);

        while !finished
            && (cycle as usize)
                < self.max_cycles
                    + if self.file_writes_ok > 0 {
                        self.max_cycles
                    } else {
                        0
                    }
        {
            // Wall-Clock-Deadline am Schleifenkopf: greift auch, wenn interne
            // Wait/Recover-Zweige lange klemmen (kein Panic, sauberes finish).
            if self.wall_expired() {
                let effective_deadline = self
                    .wall_deadline_at
                    .and_then(|deadline| deadline.checked_duration_since(wall_started))
                    .unwrap_or(wall_deadline);
                let final_meta = self.finish_wall_timeout(
                    &mut meta,
                    &mut transcript,
                    wall_started.elapsed(),
                    effective_deadline,
                );
                self.finish_run_cleanup(opts);
                return Ok(final_meta);
            }
            cycle += 1;
            meta.cycles = cycle;
            self.run_store.save(&meta).ok();

            let now = Instant::now();
            if now.duration_since(last_heartbeat) >= heartbeat_interval {
                let elapsed = now.duration_since(loop_started).as_secs_f64();
                let _ = transcript.append(
                    "system",
                    &format!("heartbeat cycle={} elapsed_s={:.1}", cycle, elapsed),
                    HashMap::new(),
                );
                self.run_store.save(&meta).ok();
                last_heartbeat = now;
            }

            let incomplete_response_text = response_text.clone();
            let (new_response, new_finished) =
                self.handle_response(&response_text, &mut transcript);
            response_text = new_response;
            finished = new_finished;

            // brain_unavailable (leer oder fast leer): Run terminal, Benchmark
            // nimmt ihn aus der Wertung — nicht als `done` durchreichen.
            if response_text == "brain_unavailable" {
                let final_meta =
                    self.finish_brain_unavailable(&mut meta, &mut transcript, &response_text);
                self.finish_run_cleanup(opts);
                return Ok(final_meta);
            }

            // Protocol-Repair abgebrochen → Run terminal (kein incomplete-Recovery).
            if self
                .meta
                .as_ref()
                .is_some_and(|m| m.status == "protocol_error")
            {
                break;
            }

            while response_text.is_empty() && !finished {
                if is_send_failure_turn(&incomplete_response_text) {
                    let reason =
                        serde_json::from_str::<serde_json::Value>(&incomplete_response_text)
                            .ok()
                            .and_then(|v| {
                                v.get("error")
                                    .and_then(serde_json::Value::as_str)
                                    .map(str::to_owned)
                            })
                            .unwrap_or_else(|| "brain send failed".to_string());
                    meta.status = "send_error".to_string();
                    meta.extra.insert("error".to_string(), reason.into());
                    self.run_store.save(&meta).ok();
                    let _ = transcript.append(
                        "system",
                        "run_finished status=send_error",
                        HashMap::new(),
                    );
                    self.finish_run_cleanup(opts);
                    return Ok(meta);
                }
                if self.wall_expired() {
                    let effective_deadline = self
                        .wall_deadline_at
                        .and_then(|deadline| deadline.checked_duration_since(wall_started))
                        .unwrap_or(wall_deadline);
                    let final_meta = self.finish_wall_timeout(
                        &mut meta,
                        &mut transcript,
                        wall_started.elapsed(),
                        effective_deadline,
                    );
                    self.finish_run_cleanup(opts);
                    return Ok(final_meta);
                }
                if self
                    .meta
                    .as_ref()
                    .is_some_and(|m| m.status == "protocol_error")
                {
                    break;
                }
                if let Some(recovered) = self.recover_from_incomplete(
                    &mut transcript,
                    "cycle",
                    &incomplete_response_text,
                ) {
                    if !recovered.complete {
                        let final_meta = self.finish_brain_incomplete(&mut meta, &mut transcript);
                        self.finish_run_cleanup(opts);
                        return Ok(final_meta);
                    }
                    let (new_response, new_finished) =
                        self.handle_response(&recovered.text, &mut transcript);
                    response_text = new_response;
                    finished = new_finished;
                    if response_text == "brain_unavailable" {
                        let final_meta = self.finish_brain_unavailable(
                            &mut meta,
                            &mut transcript,
                            &response_text,
                        );
                        self.finish_run_cleanup(opts);
                        return Ok(final_meta);
                    }
                } else {
                    let final_meta = self.finish_brain_incomplete(&mut meta, &mut transcript);
                    self.finish_run_cleanup(opts);
                    return Ok(final_meta);
                }
            }

            if self
                .meta
                .as_ref()
                .is_some_and(|m| m.status == "protocol_error")
            {
                break;
            }
        }

        // Die Helfer (persist_conversation_ref, record_completed_action,
        // Observation-/Loop-Zähler) mutieren self.meta. Im Python-Original ist
        // self._meta dasselbe Objekt wie meta; hier ist es ein Clone, daher die
        // helfer-eigenen Felder vor dem finalen Speichern ins lokale meta spiegeln.
        if let Some(sm) = self.meta.take() {
            meta.conversation_ref = sm.conversation_ref;
            meta.completed_actions = sm.completed_actions;
            meta.cycles = meta.cycles.max(sm.cycles);
            // Alle terminalen Helferstatus uebernehmen, nicht nur protocol_error.
            if sm.status != "running" && !sm.status.is_empty() {
                meta.status = sm.status.clone();
            }
            for (k, v) in sm.extra {
                meta.extra.insert(k, v);
            }
        }

        if meta.status == "running" || meta.status.is_empty() {
            // Diagnostic matrix runs are deliberately read-only. Some
            // providers stop after the requested observations without sending
            // a protocol finish action; once every requested action succeeded,
            // the controller has a complete, durable result and must not turn
            // that into a provider timeout. Normal work still requires finish.
            let readonly_min_actions = std::env::var("WEBAGENT_READONLY_MIN_ACTIONS")
                .ok()
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(1);
            let readonly_complete = std::env::var_os("WEBAGENT_READONLY_RUN").is_some()
                && self.act_steps > 0
                && self.act_steps >= readonly_min_actions
                && self.file_actions_tried == 0;
            meta.status = if finished || readonly_complete {
                "done"
            } else {
                "max_cycles"
            }
            .to_string();
        }

        // „fertig", obwohl JEDER Edit-Versuch gescheitert ist, ist keine
        // Erledigung, sondern eine Falschmeldung — real 2026-07-24: alle
        // edit-Actions liefen auf `old_string nicht gefunden` (exit 1), das
        // Brain meldete trotzdem fertig samt erfundener Testzahl. Das darf
        // nicht als `done` durchgehen, sonst vertraut der Orchestrator einem
        // leeren Diff.
        if meta.status == "done" && self.file_actions_tried > 0 && self.file_writes_ok == 0 {
            meta.status = "false_done".to_string();
            meta.extra.insert(
                "suspect_no_file_change".to_string(),
                serde_json::Value::Bool(true),
            );
            webagent_core::bench_events::print_line(&format!(
                "[warn] status=false_done: {} Edit/Write-Versuch(e), aber KEINER \
                 erfolgreich — die Fertig-Meldung ist nicht gedeckt. Diff pruefen.",
                self.file_actions_tried
            ));
        }
        meta.extra.insert(
            "file_actions_tried".to_string(),
            serde_json::Value::Number(self.file_actions_tried.into()),
        );
        meta.extra.insert(
            "file_writes_ok".to_string(),
            serde_json::Value::Number(self.file_writes_ok.into()),
        );

        // Beobachtbarkeit für Pfad c (Phantom-/Stale-Done): wie viel wurde
        // wirklich gearbeitet? `done` ohne einen einzigen Act-Step ist bei
        // Arbeitsaufträgen verdächtig (Stale-Antwort aus alter Konversation).
        meta.extra.insert(
            "act_steps".to_string(),
            serde_json::Value::Number(self.act_steps.into()),
        );
        if meta.status == "done" && self.act_steps == 0 {
            meta.extra.insert(
                "suspect_no_actions".to_string(),
                serde_json::Value::Bool(true),
            );
            webagent_core::bench_events::print_line(
                "[warn] status=done ohne ausgeführte Aktionen (act_steps=0) — \
                 Antwort könnte aus einer alten Konversation stammen. Bei \
                 Arbeitsaufträgen Ergebnis-Artefakt prüfen.",
            );
        }

        if finished {
            meta.extra.remove("pending_response");
        } else {
            meta.extra.insert(
                "pending_response".to_string(),
                serde_json::Value::String(response_text),
            );
        }

        if continuation.is_some() {
            self.run_store.save(&meta)?;
        } else {
            self.run_store.save(&meta).ok();
        }

        if meta.status == "done" {
            // Konvertiere RunMeta zu memory::RunMeta
            let memory_meta = crate::memory::RunMeta {
                run_id: meta.run_id.clone(),
                status: meta.status.clone(),
                task: meta.task.clone(),
                completed_actions: meta.completed_actions.clone(),
            };
            if let Ok(Some(memory_id)) = self.memory.record_run(&memory_meta) {
                meta.extra.insert(
                    "episode_memory_id".to_string(),
                    serde_json::Value::Number(memory_id.into()),
                );
                self.run_store.save(&meta).ok();
            }
        }

        let _ = transcript.append(
            "system",
            &format!("run_finished status={}", meta.status),
            HashMap::new(),
        );

        self.finish_run_cleanup(opts);

        Ok(meta)
    }
}
