//! RunStore-Persistenz, Journal und Reconcile.

use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

use super::handoff::CrossBrainHandoffEnvelope;
use super::meta::{allowed_status_transitions, stale_status_for, RecoveryReceipt, RunMeta};

/// Name der Journal-Sperre pro Run-Verzeichnis (T-808).
const JOURNAL_LOCK_NAME: &str = "events.lock";
/// Nach dieser Dauer gilt eine bestehende Sperre als verwaist (Crash des Halters).
const JOURNAL_LOCK_STALE: Duration = Duration::from_secs(30);
/// Warteintervall, bis ein belegtes Lock geprüft und erneut versucht wird.
const JOURNAL_LOCK_RETRY: Duration = Duration::from_millis(25);
/// Name des Recovery-Receipts pro Run-Verzeichnis (T-808).
const RECOVERY_RECEIPT_NAME: &str = "recovery-receipt.json";

pub struct RunStore {
    runs_dir: PathBuf,
    logs_dir: PathBuf,
}

impl RunStore {
    pub fn new(runs_dir: PathBuf, logs_dir: PathBuf) -> Self {
        fs::create_dir_all(&runs_dir).ok();
        fs::create_dir_all(&logs_dir).ok();
        Self { runs_dir, logs_dir }
    }

    /// Erstellt einen neuen Run.
    pub fn create(&self, brain_id: &str, task: &str) -> Result<RunMeta, String> {
        self.create_internal(brain_id, task, None)
    }

    /// Erstellt den frischen Ziel-Run fuer einen validierten Cross-Brain-Handoff.
    /// Der Quell-Run wird nur zur Provenienzpruefung geladen; seine Browser-
    /// Konversation und sein sonstiger Zustand werden nicht uebernommen.
    pub fn create_cross_brain_handoff(
        &self,
        brain_id: &str,
        task: &str,
        handoff: &CrossBrainHandoffEnvelope,
    ) -> Result<RunMeta, String> {
        let source = self.load(handoff.source_run_id())?;
        handoff.validate_for(&source, brain_id)?;
        self.create_internal(brain_id, task, Some(handoff))
    }

    fn create_internal(
        &self,
        brain_id: &str,
        task: &str,
        handoff: Option<&CrossBrainHandoffEnvelope>,
    ) -> Result<RunMeta, String> {
        // Einfache Zufalls-ID ohne uuid-Crate: Timestamp + Prozess-ID + Zufallszahl
        let random_suffix = {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos();
            let pid = std::process::id();
            format!("{:08x}", (nanos ^ pid).wrapping_mul(0x9e3779b9))
        };
        let run_id = format!("{}_{}", crate::now_run_stamp(), random_suffix);
        let mut meta = RunMeta {
            run_id: run_id.clone(),
            brain_id: brain_id.to_string(),
            task: task.to_string(),
            created_at: crate::now_rfc3339(),
            status: "running".to_string(),
            cycles: 0,
            conversation_ref: None,
            completed_actions: HashMap::new(),
            extra: HashMap::new(),
        };
        if let Some(handoff) = handoff {
            meta.extra.insert(
                "cross_brain_handoff".to_string(),
                serde_json::to_value(handoff)
                    .map_err(|e| format!("Fehler beim Serialisieren des Handoffs: {e}"))?,
            );
        }

        let run_dir = meta.dir(&self.runs_dir);
        fs::create_dir_all(&run_dir)
            .map_err(|e| format!("Fehler beim Erstellen von {}: {}", run_dir.display(), e))?;

        let log_dir = self.logs_dir.join(&run_id);
        fs::create_dir_all(&log_dir)
            .map_err(|e| format!("Fehler beim Erstellen von {}: {}", log_dir.display(), e))?;

        self.save_internal(&meta)?;
        self.append_event(&meta, "created", serde_json::json!({"status": meta.status}))?;
        if let Some(handoff) = handoff {
            self.append_event(
                &meta,
                "cross_brain_handoff_received",
                serde_json::to_value(handoff)
                    .map_err(|e| format!("Fehler beim Serialisieren des Handoffs: {e}"))?,
            )?;
        }

        Ok(meta)
    }

    /// Lädt einen Run.
    pub fn load(&self, run_id: &str) -> Result<RunMeta, String> {
        let path = self.runs_dir.join(run_id).join("meta.json");
        let content = fs::read_to_string(&path)
            .map_err(|e| format!("Fehler beim Lesen von {}: {}", path.display(), e))?;

        let meta: RunMeta = serde_json::from_str(&content)
            .map_err(|e| format!("Fehler beim Parsen von {}: {}", path.display(), e))?;

        Ok(meta)
    }

    /// Speichert einen Run mit Validierung.
    pub fn save(&self, meta: &RunMeta) -> Result<(), String> {
        let previous = self.load_existing_meta(&meta.run_id);

        if let Some(prev) = &previous {
            self.validate_status_transition(&prev.status, &meta.status)?;
        }

        // T-808 (fail-closed): Man darf einen Run mit kaputtem Event-Journal
        // nicht als `done`/`failed` ablegen — erst quaraentaen (setzt den
        // Persistenzstatus auf `recovery_required`) und den Save-Versuch
        // ehrlich zurueckweisen. Ein unbelegtes `done` gaebe dem Aufrufer vor,
        // der Lauf sei sauber durchgelaufen, obwohl die Beweiskette torn ist.
        if meta.status == "done" || meta.status == "failed" {
            let run_dir = meta.dir(&self.runs_dir);
            let journal = run_dir.join("events.jsonl");
            let torn = self.with_journal_lock(&run_dir, Duration::from_secs(5), || {
                if journal.exists() && last_event_chain_state(&journal).is_err() {
                    self.quarantine_torn_tail_unlocked(&meta.run_id)?;
                    return Ok(true);
                }
                Ok(false)
            })?;
            if torn {
                return Err(format!(
                    "Persistenzunterbrechung: Run {} hatte einen Torn Tail; \
                     quaraentaniert und als recovery_required markiert — der \
                     Save-Versuch auf {} wurde fail-closed abgelehnt",
                    meta.run_id, meta.status
                ));
            }
        }

        self.save_internal(meta)?;
        self.append_save_events(previous.as_ref(), meta)?;

        Ok(())
    }

    /// Schreibt ein Audit-Event (z.B. eine verweigerte Task-Abnahme, T-806)
    /// in die lückenlose Kette des Runs. Der Save selber bleibt unverändert;
    /// die Ablehnung wird nur dokumentiert.
    pub fn record_rejection(
        &self,
        run_id: &str,
        task_id: &str,
        reason: &str,
    ) -> Result<(), String> {
        let meta = self.load(run_id)?;
        self.append_event(
            &meta,
            "task_completion_rejected",
            serde_json::json!({
                "task_id": task_id,
                "reason": reason,
                "when": crate::now_rfc3339(),
            }),
        )
    }

    /// Reaktiviert einen explizit fortgesetzten Run, ohne die allgemeinen
    /// Status-Übergänge für normale Saves aufzuweichen.
    ///
    /// Ein Provider-/Protokollfehler beendet einen einzelnen Controller-Aufruf,
    /// nicht zwingend die langlebige Agent-Session. Nur bekannte reparierbare
    /// Endzustände dürfen über diesen dedizierten Pfad wieder `running` werden.
    pub fn activate_continuation(&self, meta: &mut RunMeta) -> Result<(), String> {
        const ACTIVATABLE: &[&str] = &[
            "brain_incomplete",
            "done",
            "max_cycles",
            "protocol_error",
            "wall_timeout",
            "interrupted",
        ];

        let persisted = self
            .load_existing_meta(&meta.run_id)
            .ok_or_else(|| format!("Run {:?} existiert nicht", meta.run_id))?;
        if persisted.status != meta.status {
            return Err(format!(
                "Run-Status wurde parallel geändert: gespeichert={:?}, geladen={:?}",
                persisted.status, meta.status
            ));
        }
        if meta.status != "running" && !ACTIVATABLE.contains(&meta.status.as_str()) {
            return Err(format!(
                "Run mit Status {:?} kann nicht fortgesetzt werden",
                meta.status
            ));
        }

        let previous = meta.clone();
        meta.status = "running".to_string();
        meta.extra.remove("protocol_error_streak");
        meta.extra.remove("protocol_error");
        self.save_internal(meta)?;
        self.append_save_events(Some(&previous), meta)
    }

    /// Interne Speicherfunktion ohne Validierung.
    pub(super) fn save_internal(&self, meta: &RunMeta) -> Result<(), String> {
        let run_dir = meta.dir(&self.runs_dir);
        fs::create_dir_all(&run_dir)
            .map_err(|e| format!("Fehler beim Erstellen von {}: {}", run_dir.display(), e))?;

        let path = run_dir.join("meta.json");
        let tmp_path = run_dir.join("meta.json.tmp");

        let json = serde_json::to_string_pretty(meta)
            .map_err(|e| format!("Fehler beim Serialisieren: {}", e))?;

        fs::write(&tmp_path, &json)
            .map_err(|e| format!("Fehler beim Schreiben von {}: {}", tmp_path.display(), e))?;

        // Der Rename bleibt der bevorzugte atomare Weg. Unter Windows kann er
        // jedoch bei einem bereits vorhandenen Ziel (oder kurzem Scanner-/Handle-
        // Nachlauf) scheitern. Dann schreibt der Fallback denselben vollständig
        // serialisierten Zustand direkt und entfernt die Temp-Datei best effort.
        if let Err(rename_error) = fs::rename(&tmp_path, &path) {
            fs::write(&path, &json).map_err(|write_error| {
                format!(
                    "Fehler beim Umbenennen von {} nach {}: {}; direkter Windows-Fallback schlug fehl: {}",
                    tmp_path.display(),
                    path.display(),
                    rename_error,
                    write_error
                )
            })?;
            let _ = fs::remove_file(&tmp_path);
        }

        Ok(())
    }

    /// Lädt existierende Meta-Daten (ohne Fehler bei Nicht-Existenz).
    fn load_existing_meta(&self, run_id: &str) -> Option<RunMeta> {
        let path = self.runs_dir.join(run_id).join("meta.json");
        if !path.exists() {
            return None;
        }

        let content = fs::read_to_string(&path).ok()?;
        serde_json::from_str(&content).ok()
    }

    /// Validiert Status-Übergänge.
    fn validate_status_transition(&self, previous: &str, next: &str) -> Result<(), String> {
        if previous == next {
            return Ok(());
        }

        let transitions = allowed_status_transitions();
        let allowed = transitions.get(previous);

        match allowed {
            Some(set) if set.contains(next) => Ok(()),
            Some(_) => Err(format!(
                "Ungültiger Run-Status-Übergang: {:?} -> {:?}",
                previous, next
            )),
            None => Err(format!(
                "Ungültiger Run-Status-Übergang: {:?} -> {:?}",
                previous, next
            )),
        }
    }

    /// Schreibt Events beim Speichern.
    fn append_save_events(&self, previous: Option<&RunMeta>, meta: &RunMeta) -> Result<(), String> {
        if previous.is_none() {
            return self.append_event(meta, "created", serde_json::json!({"status": &meta.status}));
        }

        let prev = previous.unwrap();
        if prev.status != meta.status {
            self.append_event(
                meta,
                "status_changed",
                serde_json::json!({
                    "from": &prev.status,
                    "to": &meta.status,
                }),
            )
        } else {
            self.append_event(
                meta,
                "meta_saved",
                serde_json::json!({"status": &meta.status}),
            )
        }
    }

    /// Schreibt ein Event in events.jsonl.
    ///
    /// Die gesamte Sequenz (Kette lesen → ggf. Torn Tail quarantänieren →
    /// anhängen → fsync) läuft prozessübergreifend unter EINEM Journal-Lock,
    /// damit zwei Prozesse nie zweimal denselben `seq` vergeben und die Kette
    /// entzweien (T-808-Abnahme: lückenlose lineare Kette).
    fn append_event(
        &self,
        meta: &RunMeta,
        event_type: &str,
        payload: serde_json::Value,
    ) -> Result<(), String> {
        let run_dir = meta.dir(&self.runs_dir);
        fs::create_dir_all(&run_dir)
            .map_err(|e| format!("Fehler beim Erstellen von {}: {}", run_dir.display(), e))?;
        let path = run_dir.join("events.jsonl");
        self.with_journal_lock(&run_dir, Duration::from_secs(5), || {
            self.append_event_unlocked(meta, event_type, payload, &path)
        })
    }

    /// Lock-freier Kern von `append_event`: läuft im bereits gehaltenen
    /// Journal-Lock und ersetzt `self` nicht rekursiv.
    fn append_event_unlocked(
        &self,
        meta: &RunMeta,
        event_type: &str,
        payload: serde_json::Value,
        path: &Path,
    ) -> Result<(), String> {
        let core = serde_json::json!({
            "timestamp": crate::now_rfc3339(),
            "run_id": &meta.run_id,
            "type": event_type,
            "payload": payload,
        });

        // events.jsonl is a durable audit chain, not a best-effort transcript.
        // Each record commits its predecessor hash and its own canonical JSON
        // hash. A torn write therefore becomes detectable instead of looking
        // like a successful provider action.
        let (seq, previous_hash) = {
            // Erst die Kette pruefen — ein vorhandener Torn Tail (z.B. vom
            // Crash des vorigen Prozesses) wird VOR dem neuen Anhaengen
            // quarantaniert und fail-closed als recovery_required markiert.
            // Sonst wuerden wir auf einer gebrochenen Kette blind weiterschreiben.
            if last_event_chain_state(path).is_err() {
                self.quarantine_torn_tail_unlocked(&meta.run_id)?;
            }
            last_event_chain_state(path)?
        };
        let canonical = serde_json::to_vec(&core)
            .map_err(|e| format!("Fehler beim Serialisieren des Events: {}", e))?;
        let mut hasher = Sha256::new();
        hasher.update(previous_hash.as_bytes());
        hasher.update(&canonical);
        let hash = format!("{:x}", hasher.finalize());
        let event = serde_json::json!({
            "seq": seq,
            "prev_hash": previous_hash,
            "hash": hash,
            "pid": std::process::id(),
            "durability": "fsync",
            "timestamp": core["timestamp"],
            "run_id": core["run_id"],
            "type": core["type"],
            "payload": core["payload"],
        });

        let line = serde_json::to_string(&event)
            .map_err(|e| format!("Fehler beim Serialisieren des Events: {}", e))?;

        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| format!("Fehler beim Öffnen von {}: {}", path.display(), e))?;

        writeln!(file, "{}", line)
            .map_err(|e| format!("Fehler beim Schreiben in {}: {}", path.display(), e))?;
        file.sync_all().map_err(|e| {
            format!(
                "Journal konnte nicht dauerhaft synchronisiert werden ({}): {}",
                path.display(),
                e
            )
        })?;

        // Storax-Vorgabe (2026-08-01): die Run-Events (meta_saved,
        // status_changed) spiegeln in den TUI-Baum, damit der Lebenszyklus
        // eines Phase-B-Runs dort mitläuft.
        if crate::bench_events::echo_bus_enabled() {
            let level = if event_type == "status_changed" {
                crate::bench_events::Level::Progress
            } else {
                crate::bench_events::Level::Info
            };
            crate::bench_events::emit_detailed(
                level,
                None,
                &format!("[run:{}] {}", meta.run_id, event_type),
                Some(&core["payload"].to_string()),
            );
        }

        Ok(())
    }

    /// Prozessübergreifende Serialisierung der Journal-Anhänge (T-808).
    ///
    /// Zwei parallel laufende Prozesse, die in dieselbe `events.jsonl`
    /// schreiben, würden ohne Lock denselben `seq`/`prev_hash` vom Ende lesen
    /// und die Kette entzweien. `events.lock` wird atomar per `create_new`
    /// belegt (nur ein Prozess gewinnt), PID steht drin fuer Diagnose. Ein
    /// verwaistes Lock (Crash) wird anhand des Alters aufgeräumt.
    ///
    /// Die Lock-Datei wird nicht offen gehalten — das Haelt-Handle-Problem,
    /// das `fs::rename` auf Windows zu Fall bringt, entsteht so gar nicht
    /// erst; `create_new` allein ist der atomare Belegungsvorgang.
    pub(super) fn with_journal_lock<R>(
        &self,
        run_dir: &Path,
        timeout: Duration,
        f: impl FnOnce() -> Result<R, String>,
    ) -> Result<R, String> {
        let lock_path = run_dir.join(JOURNAL_LOCK_NAME);
        let deadline = Instant::now() + timeout;
        loop {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock_path)
            {
                Ok(mut lock) => {
                    let _ = writeln!(lock, "pid={}", std::process::id());
                    let result = f();
                    // Nur löschen, wenn wir die Datei noch halten (kein fremder
                    // Neubelegung waehrend der Ausfuehrung ueberschrieben hat).
                    if fs::metadata(&lock_path).map(|m| m.len()).ok() == Some(0)
                        || fs::read_to_string(&lock_path)
                            .ok()
                            .is_some_and(|s| s.trim() == format!("pid={}", std::process::id()))
                    {
                        let _ = fs::remove_file(&lock_path);
                    }
                    return result;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    // Verwaistes Lock: aelter als die Stale-Grenze → aufraeumen
                    // und sofort erneut versuchen. Sonst bis zum Deadline warten.
                    let stale = fs::metadata(&lock_path)
                        .and_then(|m| m.modified())
                        .map(|m| m.elapsed().map(|a| a > JOURNAL_LOCK_STALE).unwrap_or(false))
                        .unwrap_or(false);
                    if stale {
                        let _ = fs::remove_file(&lock_path);
                        continue;
                    }
                    if Instant::now() >= deadline {
                        return Err(format!(
                            "Journal-Lock {} nicht erreichbar innerhalb {:?} — \
                             ein anderer Prozess haelt das Journal, es ist weder \
                             torn noch recovery_required, also fail-closed: kein \
                             Schreiben ohne Sequenzierung",
                            lock_path.display(),
                            timeout
                        ));
                    }
                    std::thread::sleep(JOURNAL_LOCK_RETRY);
                }
                Err(e) => {
                    return Err(format!(
                        "Journal-Lock {} kann nicht angelegt werden: {}",
                        lock_path.display(),
                        e
                    ))
                }
            }
        }
    }

    /// Erkennt einen Torn Tail im Event-Journal.
    ///
    /// Führt dieselbe Kettentest-Rechenschritte wie `last_event_chain_state`
    /// aus, liefert aber statt des ersten Fehlers die Rohzeilen, damit die
    /// Quarantäne den kaputten Teil UNVERÄNDERT beiseite legen kann: der
    /// gültige Prefix bleibt vollständig lesbar, nichts wird still repariert
    /// oder verworfen (T-808-Abnahme: kaputter Tail lässt den gültigen Prefix
    /// lesbar).
    fn scan_journal(path: &Path) -> Result<(Vec<String>, Vec<String>, u64, String), String> {
        if !path.exists() {
            return Ok((Vec::new(), Vec::new(), 1, "GENESIS".to_string()));
        }
        let content = fs::read_to_string(path).map_err(|e| {
            format!(
                "Fehler beim Lesen des Event-Journals {}: {}",
                path.display(),
                e
            )
        })?;
        let lines: Vec<&str> = content.lines().collect();
        let mut valid_lines = Vec::new();
        let mut expected_seq = 1u64;
        let mut previous = "GENESIS".to_string();
        for (index, raw) in lines.iter().enumerate() {
            let value: serde_json::Value = serde_json::from_str(raw).map_err(|e| {
                format!(
                    "Ungültiger Journal-Eintrag {} in {}: {}",
                    index + 1,
                    path.display(),
                    e
                )
            })?;
            let seq = value
                .get("seq")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| format!("Journal-Eintrag {} ohne seq", index + 1))?;
            let prev_hash = value
                .get("prev_hash")
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("Journal-Eintrag {} ohne prev_hash", index + 1))?;
            let hash = value
                .get("hash")
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("Journal-Eintrag {} ohne hash", index + 1))?;
            if seq != expected_seq || prev_hash != previous {
                return Err(format!(
                    "Journal-Kette beschädigt bei Eintrag {} in {}",
                    index + 1,
                    path.display()
                ));
            }
            let core = serde_json::json!({
                "timestamp": value["timestamp"],
                "run_id": value["run_id"],
                "type": value["type"],
                "payload": value["payload"],
            });
            let canonical =
                serde_json::to_vec(&core).map_err(|e| format!("Journal-Core ungültig: {e}"))?;
            let mut hasher = Sha256::new();
            hasher.update(previous.as_bytes());
            hasher.update(&canonical);
            let computed = format!("{:x}", hasher.finalize());
            if hash != computed {
                return Err(format!(
                    "Hash-Prüfung fehlgeschlagen bei Eintrag {} in {}",
                    index + 1,
                    path.display()
                ));
            }
            valid_lines.push((*raw).to_string());
            expected_seq = expected_seq
                .checked_add(1)
                .ok_or_else(|| "Journal-Sequenz übergelaufen".to_string())?;
            previous = hash.to_string();
        }
        Ok((valid_lines, Vec::new(), expected_seq, previous))
    }

    /// Kern der Torn-Tail-Quarantäne OHNE eigenes Journal-Lock.
    ///
    /// Wird von `quarantine_torn_tail` (eigenes Lock) und von `append_event`
    /// (bereits gehaltenes Lock) aufgerufen — nie rekursiv.
    fn quarantine_torn_tail_unlocked(
        &self,
        run_id: &str,
    ) -> Result<Option<RecoveryReceipt>, String> {
        let run_dir = self.runs_dir.join(run_id);
        let path = run_dir.join("events.jsonl");
        // Der erste Fehler definiert die Trennlinie: alle Zeilen davor
        // sind der gültige Prefix, alle danach (unverändert) der Torn Tail.
        let (valid_lines, torn, _seq, _prev) = {
            // scan_journal validiert bis zum ersten Fehler; dann kopieren
            // wir sämtliche verbliebenen Rohzeilen unverändert weg.
            match Self::scan_journal(&path) {
                Ok(scan) => scan,
                Err(_) => {
                    let content = fs::read_to_string(&path).map_err(|e| {
                        format!(
                            "Journal {} nach Kettentest nicht lesbar: {}",
                            path.display(),
                            e
                        )
                    })?;
                    let mut valid = Vec::new();
                    let mut broken_at = None;
                    for (i, line) in content.lines().enumerate() {
                        if serde_json::from_str::<serde_json::Value>(line).is_ok() {
                            valid.push(line.to_string());
                        } else {
                            broken_at = Some(i);
                            break;
                        }
                    }
                    let torn_lines: Vec<String> = content
                        .lines()
                        .skip(broken_at.unwrap_or(content.lines().count()))
                        .map(str::to_string)
                        .collect();
                    (valid, torn_lines, 0, String::new())
                }
            }
        };
        if torn.is_empty() {
            return Ok(None);
        }
        // Eindeutiger Quarantäne-Name: nie ein gemeinsam genutzter Tempname.
        let stamp = crate::now_run_stamp();
        let quarantine_file = format!("events.jsonl.torn-{}-{}.jsonl", stamp, std::process::id());
        let quarantine_path = run_dir.join(&quarantine_file);
        fs::write(&quarantine_path, torn.join("\n") + "\n").map_err(|e| {
            format!(
                "Torn Tail konnte nicht quarantiniert werden ({}): {}",
                quarantine_path.display(),
                e
            )
        })?;
        // Gültigen Prefix atomar zurueckschreiben (tmp + rename, Windows-Fallback).
        let tmp_path = run_dir.join(format!("events.jsonl.prefix-{}.tmp", std::process::id()));
        fs::write(
            &tmp_path,
            valid_lines.join("\n") + (if valid_lines.is_empty() { "" } else { "\n" }),
        )
        .map_err(|e| {
            format!(
                "Gültiger Prefix nicht schreibbar ({}): {}",
                tmp_path.display(),
                e
            )
        })?;
        if let Err(rename_error) = fs::rename(&tmp_path, &path) {
            fs::write(&path, valid_lines.join("\n") + "\n").map_err(|write_error| {
                format!(
                    "Prefix-Rename fehlgeschlagen ({}): {}; direkter Fallback: {}",
                    tmp_path.display(),
                    rename_error,
                    write_error
                )
            })?;
            let _ = fs::remove_file(&tmp_path);
        }
        let torn_entries = torn.len();
        let valid_entries = valid_lines.len();
        let receipt = RecoveryReceipt {
            run_id: run_id.to_string(),
            created_at_rfc3339: crate::now_rfc3339(),
            valid_entries,
            torn_entries,
            quarantine_file: quarantine_file.clone(),
            reason: "Torn Tail (Eventkette gebrochen oder unvollständig)".to_string(),
        };
        let receipt_path = run_dir.join(RECOVERY_RECEIPT_NAME);
        let receipt_json = serde_json::to_string_pretty(&receipt)
            .map_err(|e| format!("Recovery-Receipt nicht serialisierbar: {e}"))?;
        fs::write(&receipt_path, receipt_json).map_err(|e| {
            format!(
                "Recovery-Receipt nicht schreibbar ({}): {}",
                receipt_path.display(),
                e
            )
        })?;
        fs::File::open(&receipt_path)
            .and_then(|f| f.sync_all())
            .ok();
        // Fail-closed: Run darf nie unbelegt `done` werden. Status im
        // Persistenzbestand auf recovery_required stellen.
        if let Some(mut meta) = self.load_existing_meta(run_id) {
            if meta.status != "recovery_required" {
                let previous = meta.clone();
                meta.status = "recovery_required".to_string();
                let _ = self.save_internal(&meta);
                let _ = self.append_event_unlocked(
                    &meta,
                    "recovery_required",
                    serde_json::json!({
                        "torn_entries": torn_entries,
                        "valid_entries": valid_entries,
                        "quarantine_file": quarantine_file,
                    }),
                    &run_dir.join("events.jsonl"),
                );
                let _ = previous;
            }
        }
        Ok(Some(receipt))
    }

    /// Öffentlicher Einstieg für die Torn-Tail-Quarantäne (eigenes Lock).
    pub fn quarantine_torn_tail(&self, run_id: &str) -> Result<Option<RecoveryReceipt>, String> {
        let run_dir = self.runs_dir.join(run_id);
        self.with_journal_lock(&run_dir, Duration::from_secs(5), || {
            self.quarantine_torn_tail_unlocked(run_id)
        })
    }

    /// Listet alle Runs auf (sortiert, neueste zuerst).
    pub fn list_runs(&self) -> Vec<String> {
        let mut runs = Vec::new();

        if let Ok(entries) = fs::read_dir(&self.runs_dir) {
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    if let Some(name) = entry.file_name().to_str() {
                        runs.push(name.to_string());
                    }
                }
            }
        }

        runs.sort_by(|a, b| b.cmp(a)); // Neueste zuerst
        runs
    }

    /// Markiert verwaiste `running`-Runs als `interrupted`.
    /// Zeitstempel des letzten vollstaendigen Abgleichs.
    fn reconcile_marker(&self) -> PathBuf {
        self.runs_dir.join(".last_reconcile")
    }

    /// Zeitpunkt des letzten Abgleichs, abzueglich einer Sicherheitsspanne.
    ///
    /// `None` = noch nie abgeglichen, dann wird alles angesehen.
    fn last_reconcile(&self) -> Option<SystemTime> {
        let modified = fs::metadata(self.reconcile_marker())
            .ok()
            .and_then(|m| m.modified().ok())?;
        // Eine Minute Spanne, damit ein Lauf, der waehrend des vorigen
        // Abgleichs geschrieben wurde, nicht durchrutscht.
        Some(modified - Duration::from_secs(60))
    }

    /// Laeufe, die beim letzten Abgleich noch liefen — unabhaengig von ihrer
    /// Schreibzeit erneut anzusehen.
    fn watched_running(&self) -> HashSet<String> {
        fs::read_to_string(self.reconcile_marker())
            .map(|t| {
                t.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Muss dieser Lauf angesehen werden?
    ///
    /// Die Schreibzeit allein genuegt NICHT: ein alter Lauf, dessen Prozess
    /// beim letzten Abgleich noch lebte, wird spaeter nie wieder angefasst,
    /// wenn sein Prozess ohne Schreibzugriff stirbt — er bliebe fuer immer
    /// auf `running` stehen (Fall von codex, 2026-07-27). Deshalb werden die
    /// zuletzt laufenden IDs zusaetzlich vorgemerkt und immer geprueft.
    pub(super) fn should_inspect(
        run_id: &str,
        meta_modified: Option<SystemTime>,
        since: Option<SystemTime>,
        watched: &HashSet<String>,
    ) -> bool {
        if watched.contains(run_id) {
            return true;
        }
        let (Some(since), Some(modified)) = (since, meta_modified) else {
            return true;
        };
        modified >= since
    }

    /// Prueft alle nicht abgeschlossenen Laeufe und repariert verwaiste.
    ///
    /// Angesehen werden nur Laeufe, die SEIT dem letzten Abgleich geschrieben
    /// wurden. Ohne diese Eingrenzung parst jeder Programmstart jede einzelne
    /// `meta.json`: bei 1642 Laeufen sind das 8,3 Sekunden vor der ersten
    /// Bildschirmausgabe — und zwar typischerweise umsonst, weil gar kein Lauf
    /// auf `running` steht (gemessen 2026-07-27: 0 von 1642). Ein reines
    /// Altersfenster waere unsauber, weil ein lange liegengebliebener Lauf nie
    /// wieder geprueft wuerde; der Marker schliesst diese Luecke, denn nach
    /// einer Reparatur wird `meta.json` neu geschrieben und faellt damit
    /// wieder ins Fenster.
    pub fn reconcile_stale_runs(&self, legacy_age_seconds: f64) -> Vec<String> {
        let mut repaired = Vec::new();
        let since = self.last_reconcile();
        let watched = self.watched_running();
        let mut still_running: Vec<String> = Vec::new();
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        // Lazy: diese Funktion laeuft im Startup vor jedem Kommando. Liegt kein
        // "running"-Run vor (Normalfall), darf sie keinen Prozess-Spawn kosten.
        let mut procs: Option<crate::ProcessSnapshot> = None;

        for run_id in self.list_runs() {
            // Billiger Dateisystem-Blick statt teurem JSON-Parse.
            let meta_modified = fs::metadata(self.runs_dir.join(&run_id).join("meta.json"))
                .and_then(|m| m.modified())
                .ok();
            if !Self::should_inspect(&run_id, meta_modified, since, &watched) {
                continue;
            }
            let meta = match self.load(&run_id) {
                Ok(m) => m,
                Err(_) => continue,
            };

            if meta.status != "running" {
                continue;
            }

            let owner_pid = meta.extra.get("owner_pid").and_then(|v| v.as_i64());

            let stale = if let Some(pid) = owner_pid {
                !procs
                    .get_or_insert_with(crate::ProcessSnapshot::capture)
                    .is_alive(pid)
            } else {
                // Legacy: kein owner_pid → Alter prüfen
                match parse_rfc3339_to_unix(&meta.created_at) {
                    Some(created_secs) => {
                        let age = (now_secs - created_secs) as f64;
                        age >= legacy_age_seconds
                    }
                    None => true, // Ungültiger Zeitstempel → als stale behandeln
                }
            };

            if !stale {
                // Laeuft noch: fuer den naechsten Abgleich vormerken, sonst
                // ginge er verloren, falls sein Prozess ohne Schreibzugriff
                // endet.
                still_running.push(run_id.clone());
                continue;
            }

            let mut updated = meta.clone();
            updated.status = stale_status_for(&meta).to_string();
            updated.extra.insert(
                "reconciled_at".to_string(),
                serde_json::Value::String(crate::now_rfc3339()),
            );
            updated.extra.insert(
                "error".to_string(),
                serde_json::Value::String("Prozess endete ohne finalen Run-Status.".to_string()),
            );

            if self.save(&updated).is_ok() {
                repaired.push(run_id);
            }
        }

        // Marker NACH dem Durchlauf setzen: faellt der Abgleich vorher aus,
        // wird beim naechsten Start derselbe Bereich erneut geprueft statt
        // uebersprungen. Inhalt sind die noch laufenden IDs; sie werden beim
        // naechsten Mal unabhaengig von ihrer Schreibzeit geprueft.
        let _ = fs::create_dir_all(&self.runs_dir);
        let _ = fs::write(
            self.reconcile_marker(),
            still_running.join(
                "
",
            ),
        );
        repaired
    }
}

/// Returns the next sequence number and the last committed hash. A malformed
/// existing journal is rejected fail-closed; silently continuing would make
/// the resulting audit trail unverifiable.
pub(super) fn last_event_chain_state(path: &Path) -> Result<(u64, String), String> {
    if !path.exists() {
        return Ok((1, "GENESIS".to_string()));
    }
    let content = fs::read_to_string(path).map_err(|e| {
        format!(
            "Fehler beim Lesen des Event-Journals {}: {}",
            path.display(),
            e
        )
    })?;
    let mut expected_seq = 1u64;
    let mut previous = "GENESIS".to_string();
    for (index, raw) in content.lines().enumerate() {
        let value: serde_json::Value = serde_json::from_str(raw).map_err(|e| {
            format!(
                "Ungültiger Journal-Eintrag {} in {}: {}",
                index + 1,
                path.display(),
                e
            )
        })?;
        let seq = value
            .get("seq")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| format!("Journal-Eintrag {} ohne seq", index + 1))?;
        let prev_hash = value
            .get("prev_hash")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("Journal-Eintrag {} ohne prev_hash", index + 1))?;
        let hash = value
            .get("hash")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("Journal-Eintrag {} ohne hash", index + 1))?;
        if seq != expected_seq || prev_hash != previous {
            return Err(format!(
                "Journal-Kette beschädigt bei Eintrag {} in {}",
                index + 1,
                path.display()
            ));
        }
        let core = serde_json::json!({
            "timestamp": value["timestamp"],
            "run_id": value["run_id"],
            "type": value["type"],
            "payload": value["payload"],
        });
        let canonical =
            serde_json::to_vec(&core).map_err(|e| format!("Journal-Core ungültig: {e}"))?;
        let mut hasher = Sha256::new();
        hasher.update(previous.as_bytes());
        hasher.update(&canonical);
        let computed = format!("{:x}", hasher.finalize());
        if hash != computed {
            return Err(format!(
                "Hash-Prüfung fehlgeschlagen bei Eintrag {} in {}",
                index + 1,
                path.display()
            ));
        }
        expected_seq = expected_seq
            .checked_add(1)
            .ok_or_else(|| "Journal-Sequenz übergelaufen".to_string())?;
        previous = hash.to_string();
    }
    Ok((expected_seq, previous))
}

/// Parst RFC3339-Zeitstempel zu Unix-Sekunden (UTC).
///
/// Hier stand eine handgerollte Regex plus eine Kopie von Howard Hinnants
/// `days_from_civil` (~40 Zeilen) — obwohl `time` mit aktiviertem `parsing`-Feature
/// schon direkte Dependency ist und `watchdog.rs` genau dieses Feld bereits so
/// liest. Nebeneffekt der Vereinheitlichung: die alte Regex akzeptierte nur `Z`
/// oder `+00:00` und lieferte fuer jeden anderen Offset `None` (= "stale"); `time`
/// rechnet ihn korrekt um.
fn parse_rfc3339_to_unix(s: &str) -> Option<i64> {
    OffsetDateTime::parse(s, &Rfc3339)
        .ok()
        .map(|dt| dt.unix_timestamp())
}
