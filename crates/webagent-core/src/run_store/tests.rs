//! Unit tests for run_store.

use super::store::last_event_chain_state;
use super::*;
use std::env;
use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

// --- Inkrementeller Abgleich ----------------------------------------
// Der Marker darf Tempo bringen, ohne Laeufe zu verlieren. Der kritische
// Fall (gefunden von codex, 2026-07-27): ein alter Lauf lebt beim ersten
// Scan noch, sein Prozess stirbt danach OHNE meta.json anzufassen. Ohne
// Vormerkung wuerde er wegen zu alter Schreibzeit nie wieder angesehen
// und bliebe fuer immer auf "running".

fn vorgemerkt(ids: &[&str]) -> std::collections::HashSet<String> {
    ids.iter().map(|s| s.to_string()).collect()
}

#[test]
fn alter_lauf_wird_uebersprungen_wenn_nicht_vorgemerkt() {
    let jetzt = SystemTime::now();
    let alt = jetzt - Duration::from_secs(86_400);
    assert!(
        !RunStore::should_inspect("alt-1", Some(alt), Some(jetzt), &vorgemerkt(&[])),
        "alter, unbeteiligter Lauf haette uebersprungen werden muessen"
    );
}

#[test]
fn vorgemerkter_lauf_wird_trotz_alter_schreibzeit_geprueft() {
    let jetzt = SystemTime::now();
    let alt = jetzt - Duration::from_secs(86_400);
    assert!(
        RunStore::should_inspect("laeuft-1", Some(alt), Some(jetzt), &vorgemerkt(&["laeuft-1"])),
        "vorgemerkter Lauf ging verloren — genau der Fall, der ihn fuer              immer auf running stehen liesse"
    );
}

#[test]
fn frisch_geschriebener_lauf_wird_geprueft() {
    let jetzt = SystemTime::now();
    let seit = jetzt - Duration::from_secs(600);
    assert!(RunStore::should_inspect(
        "neu-1",
        Some(jetzt),
        Some(seit),
        &vorgemerkt(&[])
    ));
}

#[test]
fn ohne_marker_wird_alles_geprueft() {
    assert!(RunStore::should_inspect("x", None, None, &vorgemerkt(&[])));
    let jetzt = SystemTime::now();
    assert!(
        RunStore::should_inspect("x", None, Some(jetzt), &vorgemerkt(&[])),
        "ohne lesbare Schreibzeit muss im Zweifel geprueft werden"
    );
}

/// Ende-zu-Ende: ein laufender Lauf mit lebender PID bleibt stehen UND
/// landet im Marker; danach wird er trotz unveraenderter meta.json erneut
/// angesehen und repariert, sobald die PID tot ist.
#[test]
fn laufender_lauf_wird_vorgemerkt_und_spaeter_repariert() {
    let tmp = unique_tmp();
    let dir = tmp.join("runs");
    let store = RunStore::new(dir.clone(), tmp.join("logs"));
    let mut meta = store.create("mock", "laeuft-noch").unwrap();
    let run_id = meta.run_id.clone();
    meta.status = "running".to_string();
    meta.extra.insert(
        "owner_pid".to_string(),
        serde_json::Value::Number(std::process::id().into()),
    );
    store.save_internal(&meta).unwrap();

    let repariert = store.reconcile_stale_runs(600.0);
    assert!(
        repariert.is_empty(),
        "lebender Lauf wurde faelschlich repariert"
    );
    let marker = std::fs::read_to_string(dir.join(".last_reconcile")).unwrap_or_default();
    assert!(
        marker.contains(&run_id),
        "lebender Lauf wurde nicht vorgemerkt, Marker={marker:?}"
    );

    // PID auf einen mit Sicherheit toten Wert setzen, meta.json bleibt
    // ansonsten unveraendert.
    let mut tot = store.load(&run_id).unwrap();
    tot.extra.insert(
        "owner_pid".to_string(),
        serde_json::Value::Number(0x7FFF_FFFEu32.into()),
    );
    store.save_internal(&tot).unwrap();

    let repariert = store.reconcile_stale_runs(600.0);
    assert_eq!(
        repariert,
        vec![run_id.clone()],
        "toter Lauf blieb auf running"
    );
    assert_eq!(store.load(&run_id).unwrap().status, "never_started");
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Eindeutiges Temp-Verzeichnis pro Testaufruf. `now_run_stamp()` ist nur
/// sekundengenau; da Rust Tests parallel ausführt, würden mehrere Tests
/// sonst dasselbe Verzeichnis teilen und sich gegenseitig sehen.
fn unique_tmp() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let id = N.fetch_add(1, Ordering::Relaxed);
    env::temp_dir().join(format!(
        "test_run_store_{}_{}_{}",
        std::process::id(),
        crate::now_run_stamp(),
        id
    ))
}

#[test]
fn cross_brain_envelope_rejects_same_brain_malformed_and_oversized_input() {
    assert!(
        CrossBrainHandoffEnvelope::new("run-1", "alpha", "alpha", 1, "context")
            .unwrap_err()
            .contains("verschiedene Brains")
    );
    assert!(
        CrossBrainHandoffEnvelope::new("run-1", "alpha", "beta", 0, "context")
            .unwrap_err()
            .contains("attempt")
    );
    let oversized = "x".repeat(CROSS_BRAIN_HANDOFF_MAX_CONTEXT_CHARS + 1);
    assert!(
        CrossBrainHandoffEnvelope::new("run-1", "alpha", "beta", 1, &oversized)
            .unwrap_err()
            .contains("context")
    );

    let with_foreign_ref = serde_json::json!({
        "kind": CROSS_BRAIN_HANDOFF_KIND,
        "version": CROSS_BRAIN_HANDOFF_VERSION,
        "source_run_id": "run-1",
        "source_brain_id": "alpha",
        "target_brain_id": "beta",
        "attempt": 1,
        "context": "text only",
        "conversation_ref": "https://foreign.example/session/1"
    });
    assert!(
        serde_json::from_value::<CrossBrainHandoffEnvelope>(with_foreign_ref).is_err(),
        "a foreign conversation_ref must not fit the envelope contract"
    );

    let valid = CrossBrainHandoffEnvelope::new("run-1", "alpha", "beta", 1, "context").unwrap();
    let mut malformed_kind = valid.clone();
    malformed_kind.kind = "same_brain_continuation".to_string();
    assert!(malformed_kind.validate().is_err());
    let mut malformed_version = valid;
    malformed_version.version = CROSS_BRAIN_HANDOFF_VERSION + 1;
    assert!(malformed_version.validate().is_err());
}

#[test]
fn cross_brain_target_validates_source_and_persists_provenance_without_session_ref() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    let store = RunStore::new(runs_dir.clone(), tmp.join("logs"));
    let mut source = store.create("alpha", "source task").unwrap();
    source.conversation_ref = Some("https://chatgpt.com/c/foreign-source".to_string());
    store.save(&source).unwrap();

    let wrong_source =
        CrossBrainHandoffEnvelope::new(&source.run_id, "gamma", "beta", 1, "compiler output")
            .unwrap();
    assert!(store
        .create_cross_brain_handoff("beta", "target task", &wrong_source)
        .unwrap_err()
        .contains("Run gehoert"));

    let handoff =
        CrossBrainHandoffEnvelope::new(&source.run_id, "alpha", "beta", 1, "compiler output")
            .unwrap();
    assert!(store
        .create_cross_brain_handoff("gamma", "target task", &handoff)
        .unwrap_err()
        .contains("Handoff-Ziel"));

    let target = store
        .create_cross_brain_handoff("beta", "target task", &handoff)
        .unwrap();
    assert_ne!(target.run_id, source.run_id);
    assert_eq!(target.brain_id, "beta");
    assert_eq!(target.conversation_ref, None);
    assert_eq!(target.cross_brain_handoff().unwrap(), Some(handoff));

    let events = fs::read_to_string(runs_dir.join(&target.run_id).join("events.jsonl")).unwrap();
    assert!(events.contains("cross_brain_handoff_received"));
    assert!(events.contains(&source.run_id));
    assert!(events.contains(CROSS_BRAIN_HANDOFF_KIND));

    fs::remove_dir_all(&tmp).ok();
}

#[test]
fn test_reconcile_legacy_stale_running_run() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    let logs_dir = tmp.join("logs");

    let store = RunStore::new(runs_dir.clone(), logs_dir.clone());
    let mut meta = store.create("mock", "stale").unwrap();

    // Setze created_at auf 1 Stunde in der Vergangenheit (3600 Sekunden)
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let past_secs = now_secs - 3600;

    // Konvertiere zu RFC3339 (nutzt civil_utc aus lib.rs)
    let (y, mo, d, h, mi, s) = crate::civil_utc(past_secs);
    meta.created_at = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000000+00:00",
        y, mo, d, h, mi, s
    );
    store.save_internal(&meta).unwrap();

    let repaired = store.reconcile_stale_runs(10.0);
    assert_eq!(repaired, vec![meta.run_id.clone()]);

    let loaded = store.load(&meta.run_id).unwrap();
    assert_eq!(loaded.status, "never_started");
    assert!(loaded.extra.contains_key("reconciled_at"));

    // Cleanup
    fs::remove_dir_all(&tmp).ok();
}

/// Nur ein Run, der tatsaechlich gearbeitet hat (cycles >= 1), wird bei der
/// Reconcile-Reparatur `interrupted`; ein Lauf ohne Schleife ist ein
/// Nichtereignis (`never_started`).
#[test]
fn test_reconcile_unterscheidet_never_started_von_interrupted() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    let logs_dir = tmp.join("logs");

    let store = RunStore::new(runs_dir.clone(), logs_dir.clone());
    let mut meta = store.create("mock", "stale").unwrap();
    meta.cycles = 3;
    store.save_internal(&meta).unwrap();

    let repaired = store.reconcile_stale_runs(0.0);
    assert_eq!(repaired, vec![meta.run_id.clone()]);
    assert_eq!(store.load(&meta.run_id).unwrap().status, "interrupted");

    let meta2 = store.create("mock", "nie-gestartet").unwrap();
    store.save_internal(&meta2).unwrap();
    let repaired = store.reconcile_stale_runs(0.0);
    assert!(repaired.contains(&meta2.run_id));
    assert_eq!(store.load(&meta2.run_id).unwrap().status, "never_started");

    fs::remove_dir_all(&tmp).ok();
}

#[test]
fn reconcile_erkennt_arbeit_auch_wenn_cycles_nach_hartem_abbruch_null_ist() {
    let tmp = unique_tmp();
    let store = RunStore::new(tmp.join("runs"), tmp.join("logs"));
    let mut meta = store.create("mock", "wurde bereits bearbeitet").unwrap();
    meta.extra.insert(
        "owner_pid".to_string(),
        serde_json::Value::Number(0x7FFF_FFFEu32.into()),
    );
    meta.extra.insert(
        "observation_bytes".to_string(),
        serde_json::Value::String("84341".to_string()),
    );
    meta.completed_actions
        .insert("find-registry".to_string(), "[exit_code: 0]".to_string());
    assert_eq!(meta.cycles, 0, "simuliert den ungeordneten Abbruch");
    store.save_internal(&meta).unwrap();

    assert_eq!(store.reconcile_stale_runs(600.0), vec![meta.run_id.clone()]);
    let loaded = store.load(&meta.run_id).unwrap();
    assert_eq!(loaded.status, "interrupted");
    assert!(loaded.extra.contains_key("reconciled_at"));
    assert_eq!(
        loaded.extra.get("error").and_then(|value| value.as_str()),
        Some("Prozess endete ohne finalen Run-Status.")
    );

    fs::remove_dir_all(&tmp).ok();
}

#[test]
fn stale_status_for_akzeptiert_numerische_und_legacy_string_metriken() {
    let tmp = unique_tmp();
    let store = RunStore::new(tmp.join("runs"), tmp.join("logs"));
    let mut meta = store.create("mock", "metriken").unwrap();
    assert_eq!(stale_status_for(&meta), "never_started");

    meta.extra.insert(
        "observation_bytes".to_string(),
        serde_json::Value::Number(1u64.into()),
    );
    assert_eq!(stale_status_for(&meta), "interrupted");

    meta.extra.clear();
    meta.extra.insert(
        "observation_bytes".to_string(),
        serde_json::Value::String("1".to_string()),
    );
    assert_eq!(stale_status_for(&meta), "interrupted");

    fs::remove_dir_all(&tmp).ok();
}

#[test]
fn test_reconcile_keeps_live_owned_run() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    let logs_dir = tmp.join("logs");

    let store = RunStore::new(runs_dir.clone(), logs_dir.clone());
    let mut meta = store.create("mock", "live").unwrap();

    // Setze owner_pid auf aktuellen Prozess
    meta.extra.insert(
        "owner_pid".to_string(),
        serde_json::Value::Number(std::process::id().into()),
    );
    store.save(&meta).unwrap();

    let repaired = store.reconcile_stale_runs(0.0);
    assert!(repaired.is_empty());

    let loaded = store.load(&meta.run_id).unwrap();
    assert_eq!(loaded.status, "running");

    // Cleanup
    fs::remove_dir_all(&tmp).ok();
}

#[test]
fn login_required_persists_over_existing_running_meta() {
    let tmp = unique_tmp();
    let store = RunStore::new(tmp.join("runs"), tmp.join("logs"));
    let mut meta = store.create("gemini", "login status").unwrap();

    meta.status = "login_required".to_string();
    store.save(&meta).unwrap();

    let loaded = store.load(&meta.run_id).unwrap();
    assert_eq!(loaded.status, "login_required");
    fs::remove_dir_all(&tmp).ok();
}

#[test]
fn test_status_transition_validation() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    let logs_dir = tmp.join("logs");

    let store = RunStore::new(runs_dir.clone(), logs_dir.clone());
    let mut meta = store.create("mock", "test").unwrap();

    // Erlaubter Übergang: running -> done
    meta.status = "done".to_string();
    assert!(store.save(&meta).is_ok());

    // Unerlaubter Übergang: done -> running
    meta.status = "running".to_string();
    assert!(store.save(&meta).is_err());

    // Cleanup
    fs::remove_dir_all(&tmp).ok();
}

#[test]
fn continuation_activation_is_explicit_and_clears_transient_protocol_state() {
    let tmp = unique_tmp();
    let store = RunStore::new(tmp.join("runs"), tmp.join("logs"));
    let mut meta = store.create("mock", "repair").unwrap();
    meta.status = "protocol_error".to_string();
    meta.cycles = 3;
    meta.completed_actions
        .insert("read-before-error".to_string(), "ok".to_string());
    meta.extra.insert(
        "protocol_error_streak".to_string(),
        serde_json::Value::String("3".to_string()),
    );
    meta.extra.insert(
        "protocol_error".to_string(),
        serde_json::Value::String("legacy parser failure".to_string()),
    );
    store.save(&meta).unwrap();

    let mut generic = meta.clone();
    generic.status = "running".to_string();
    assert!(store.save(&generic).is_err());

    store.activate_continuation(&mut meta).unwrap();
    assert_eq!(meta.status, "running");
    assert_eq!(meta.cycles, 3);
    assert!(meta.completed_actions.contains_key("read-before-error"));
    assert!(!meta.extra.contains_key("protocol_error_streak"));
    assert!(!meta.extra.contains_key("protocol_error"));
    assert_eq!(store.load(&meta.run_id).unwrap().status, "running");

    fs::remove_dir_all(&tmp).ok();
}

#[test]
fn continuation_activation_reopens_brain_done_for_external_review_repair() {
    let tmp = unique_tmp();
    let store = RunStore::new(tmp.join("runs"), tmp.join("logs"));
    let mut meta = store.create("mock", "already complete").unwrap();
    meta.status = "done".to_string();
    store.save(&meta).unwrap();

    let mut generic = meta.clone();
    generic.status = "running".to_string();
    assert!(store.save(&generic).is_err());

    store.activate_continuation(&mut meta).unwrap();
    assert_eq!(meta.status, "running");
    assert_eq!(store.load(&meta.run_id).unwrap().status, "running");

    fs::remove_dir_all(&tmp).ok();
}

#[test]
fn test_create_and_load() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    let logs_dir = tmp.join("logs");

    let store = RunStore::new(runs_dir.clone(), logs_dir.clone());
    let meta = store.create("test_brain", "test task").unwrap();

    assert_eq!(meta.brain_id, "test_brain");
    assert_eq!(meta.task, "test task");
    assert_eq!(meta.status, "running");
    assert_eq!(meta.cycles, 0);

    let loaded = store.load(&meta.run_id).unwrap();
    assert_eq!(loaded.run_id, meta.run_id);
    assert_eq!(loaded.brain_id, "test_brain");

    // Cleanup
    fs::remove_dir_all(&tmp).ok();
}

#[test]
fn test_list_runs() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    let logs_dir = tmp.join("logs");

    let store = RunStore::new(runs_dir.clone(), logs_dir.clone());

    let meta1 = store.create("brain1", "task1").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(10));
    let meta2 = store.create("brain2", "task2").unwrap();

    let runs = store.list_runs();
    assert_eq!(runs.len(), 2);
    // Beide Runs entstehen i.d.R. in derselben Sekunde; der Run-Stempel ist
    // sekundengenau, daher ist die exakte Reihenfolge nicht deterministisch.
    // Robust: beide IDs müssen vorhanden sein.
    assert!(runs.contains(&meta1.run_id));
    assert!(runs.contains(&meta2.run_id));

    // Cleanup
    fs::remove_dir_all(&tmp).ok();
}

// --- T-808: Dauerhaftes Run-Ledger und Crash-Recovery -----------------
// Abnahme aus docs/BRAIN_UNIFICATION_PLAN.md: kaputter Tail lässt den
// gültigen Prefix lesbar; Fehler bei Rename/Write erzeugen nie halbes
// Meta; jede Persistenzunterbrechung ergibt fail-closed `interrupted`
// oder `recovery_required`, nie unbelegtes `done`; zwei Prozesse (hier
// zwei Store-Instanzen) schreiben eine lückenlose lineare Kette.

/// Legt einen Torn Tail eigenständig an und prüft, dass die Quarantäne den
/// unveränderten Tail wegschiebt, dem gültigen Prefix wiederherstellt und
/// den Run fail-closed auf `recovery_required` stellt — nie auf `done`.
#[test]
fn torn_tail_wird_quarantaniert_prefix_bleibt_lesbar() {
    let tmp = unique_tmp();
    let store = RunStore::new(tmp.join("runs"), tmp.join("logs"));
    let meta = store.create("mock", "torn").unwrap();
    let run_id = meta.run_id.clone();
    store.save(&meta).unwrap(); // schreibt "created"/"meta_saved" Events

    let run_dir = tmp.join("runs").join(&run_id);
    let journal = run_dir.join("events.jsonl");
    let original = std::fs::read_to_string(&journal).unwrap();
    assert!(!original.is_empty());

    // Torn Tail simulieren: eine kaputte Zeile ans Journal hängen, die die
    // Kette bricht (kein JSON, kein Hash).
    std::fs::write(&journal, format!("{original}TORN-TAIL-OHNE-JSON-NEWLINE")).unwrap();
    assert!(
        last_event_chain_state(&journal).is_err(),
        "Torn Tail muss die Kette brechen"
    );

    // Ein Anhänge-Versuch ist ein Persistenzbruch → append_event muss ihn
    // zuerst quarantänieren und als recovery_required laufen lassen.
    let mut meta2 = store.load(&run_id).unwrap();
    meta2.status = "done".to_string();
    let res = store.save(&meta2);
    assert!(
        res.is_err(),
        "Torn Tail darf nie unbelegt done werden: {res:?}"
    );

    // Quarantäne-Datei existiert und enthält den unveränderten Tail.
    let quarantined: Vec<_> = std::fs::read_dir(&run_dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("torn-"))
        .collect();
    assert_eq!(quarantined.len(), 1, "genau eine Quarantäne-Datei");
    let quarantined_text = std::fs::read_to_string(quarantined[0].path()).unwrap();
    assert_eq!(quarantined_text.trim(), "TORN-TAIL-OHNE-JSON-NEWLINE");

    // Recovery-Receipt geschrieben.
    assert!(run_dir.join("recovery-receipt.json").exists());

    // Der gültige Prefix ist wieder lesbar (ganze Kette validiert).
    assert!(
        last_event_chain_state(&journal).is_ok(),
        "Prefix muss lesbar bleiben"
    );

    // Der Run ist `recovery_required`, nie `done`.
    let persisted = store.load(&run_id).unwrap();
    assert_eq!(
        persisted.status, "recovery_required",
        "fail-closed statt unbelegtes done"
    );
    assert_ne!(original, std::fs::read_to_string(&journal).unwrap());

    // Idempotent: zweiter Lauf findet keinen Torn Tail mehr.
    assert!(store.quarantine_torn_tail(&run_id).unwrap().is_none());

    fs::remove_dir_all(&tmp).ok();
}

/// Zwei parallele Schreiber (zwei Store-Instanzen auf dasselbe Verzeichnis,
/// Proxy für zwei Prozesse) erzeugen eine lückenlose lineare Kette: keine
/// doppelten seq, keine gebrochenen prev_hash beim Lesen.
#[test]
fn zwei_schreiber_erzeugen_lueckenlose_kette() {
    let tmp = unique_tmp();
    let store_a = RunStore::new(tmp.join("runs"), tmp.join("logs"));
    let meta = store_a.create("mock", "parallel").unwrap();
    let run_id = meta.run_id.clone();
    store_a.save(&meta).unwrap();

    let a_thread = std::thread::spawn({
        let base = meta.clone();
        let dir = tmp.join("runs");
        let logs = tmp.join("logs");
        move || {
            for i in 0..8 {
                let store = RunStore::new(dir.clone(), logs.clone());
                let mut m = base.clone();
                m.extra
                    .insert("writer".into(), serde_json::Value::String(format!("a{i}")));
                let _ = store.save(&m);
            }
        }
    });

    let b_thread = std::thread::spawn({
        let base = meta.clone();
        let dir = tmp.join("runs");
        let logs = tmp.join("logs");
        move || {
            for i in 0..8 {
                let store = RunStore::new(dir.clone(), logs.clone());
                let mut m = base.clone();
                m.extra
                    .insert("writer".into(), serde_json::Value::String(format!("b{i}")));
                let _ = store.save(&m);
            }
        }
    });

    a_thread.join().unwrap();
    b_thread.join().unwrap();

    // Neue, frische Instanz liest die gesamte Kette — sie muss lückenlos
    // validierbar sein (last_event_chain_state wirft sonst).
    let journal = tmp.join("runs").join(&run_id).join("events.jsonl");
    assert!(
        last_event_chain_state(&journal).is_ok(),
        "Kette nach Parallellschreiben kaputt"
    );
    let content = std::fs::read_to_string(&journal).unwrap();
    assert!(
        content.lines().count() > 4,
        "es müssen parallele Events angehängt worden sein"
    );

    fs::remove_dir_all(&tmp).ok();
}

/// Ein `recovery_required`-Status kann nicht zurück zu `running` schreiben
/// (fail-closed Persistenzgrenze, kein Fortsetzen frei Haus).
#[test]
fn recovery_required_kann_nicht_still_fortgesetzt_werden() {
    let tmp = unique_tmp();
    let store = RunStore::new(tmp.join("runs"), tmp.join("logs"));
    let mut meta = store.create("mock", "recovery").unwrap();
    let run_id = meta.run_id.clone();
    meta.status = "recovery_required".to_string();
    store.save(&meta).unwrap();

    // Direkter Übergang recovery_required -> running ist NICHT erlaubt
    // (nur activate_continuation darf, und nur für die ACTIVATABLE-Liste).
    let mut back = store.load(&run_id).unwrap();
    back.status = "running".to_string();
    assert!(
        store.save(&back).is_err(),
        "recovery_required -> running ohne Continuation verboten"
    );
    assert!(
        store.activate_continuation(&mut back).is_err(),
        "recovery_required ist nicht activatable"
    );

    fs::remove_dir_all(&tmp).ok();
}

/// Journal-Lock ist prozessübergreifend exklusiv: eine gehaltene Sperre
/// blockiert einen zweiten Schreiber bis zum Timeout (fail-closed, kein
/// unbelegtes Weiterlaufen).
#[test]
fn journal_lock_ist_exklusiv_und_blockiert_zweiten_schreiber() {
    let tmp = unique_tmp();
    let store = RunStore::new(tmp.join("runs"), tmp.join("logs"));
    let run_dir = tmp.join("runs").join("lock_test");
    std::fs::create_dir_all(&run_dir).unwrap();
    let lock_path = run_dir.join("events.lock");

    // Erster Schreiber hält das Lock (Datei existiert).
    std::fs::write(&lock_path, format!("pid={}", std::process::id())).unwrap();
    let now = std::time::Instant::now();

    // Zweiter Schreiber mit kurzem Timeout scheitert fail-closed.
    let blocked =
        store.with_journal_lock(&run_dir, Duration::from_millis(120), || Ok::<_, String>(()));
    assert!(
        blocked.is_err(),
        "belegtes Lock muss den zweiten Schreiber blockieren"
    );
    assert!(now.elapsed() >= Duration::from_millis(100));

    // Wird das Lock entfernt, kommt der zweite Schreiber durch.
    std::fs::remove_file(&lock_path).ok();
    let released =
        store.with_journal_lock(&run_dir, Duration::from_secs(1), || Ok::<_, String>(()));
    assert!(
        released.is_ok(),
        "nach Freigabe muss der Schreiber durchkommen"
    );
    assert!(
        !run_dir.join("events.lock").exists(),
        "Lock wird nach Nutzung gelöscht"
    );

    fs::remove_dir_all(&tmp).ok();
}

#[test]
fn record_rejection_persistiert_ursache_in_der_kette() {
    let tmp = unique_tmp();
    let store = RunStore::new(tmp.join("runs"), tmp.join("logs"));
    let meta = store.create("claude", "T-806-Demo").unwrap();

    store
        .record_rejection(&meta.run_id, "T-806", "Fremder Beleg: run_id stimmt nicht")
        .unwrap();

    let journal = tmp.join("runs").join(&meta.run_id).join("events.jsonl");
    let content = fs::read_to_string(&journal).unwrap();
    assert!(
        content.contains("task_completion_rejected"),
        "Ablehnung muss in der Run-Ereigniskette stehen"
    );
    assert!(content.contains("Fremder Beleg"));
    assert!(content.contains("T-806"));
    assert!(
        last_event_chain_state(&journal).is_ok(),
        "Kette bleibt intakt"
    );

    fs::remove_dir_all(&tmp).ok();
}
