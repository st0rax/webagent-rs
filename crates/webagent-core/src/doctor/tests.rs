use crate::run_store::RunMeta;
use std::collections::HashMap;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use super::*;
use std::env;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn unique_tmp() -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let id = N.fetch_add(1, Ordering::Relaxed);
    env::temp_dir().join(format!(
        "test_doctor_{}_{}_{}",
        std::process::id(),
        crate::now_run_stamp(),
        id
    ))
}

// --- find_lock_files ---

#[test]
fn test_empty_dir() {
    let tmp = unique_tmp();
    fs::create_dir_all(&tmp).unwrap();
    assert_eq!(find_lock_files(tmp.to_str().unwrap()), Vec::<String>::new());
}

#[test]
fn test_singleton_lock() {
    let tmp = unique_tmp();
    fs::create_dir_all(&tmp).unwrap();
    fs::write(tmp.join("SingletonLock"), "").unwrap();
    let result = find_lock_files(tmp.to_str().unwrap());
    assert!(result.contains(&"SingletonLock".to_string()));
}

#[test]
fn test_singleton_cookie_and_socket() {
    let tmp = unique_tmp();
    fs::create_dir_all(&tmp).unwrap();
    fs::write(tmp.join("SingletonCookie"), "").unwrap();
    fs::write(tmp.join("SingletonSocket"), "").unwrap();
    let result = find_lock_files(tmp.to_str().unwrap());
    assert!(result.contains(&"SingletonCookie".to_string()));
    assert!(result.contains(&"SingletonSocket".to_string()));
}

#[test]
fn test_chromium_random_socket() {
    let tmp = unique_tmp();
    fs::create_dir_all(&tmp).unwrap();
    fs::write(tmp.join(".org.chromium.Chromium.abc123"), "").unwrap();
    let result = find_lock_files(tmp.to_str().unwrap());
    assert_eq!(result.len(), 1);
    assert!(result[0].contains("Chromium"));
}

#[test]
fn test_ignores_regular_files() {
    let tmp = unique_tmp();
    fs::create_dir_all(&tmp).unwrap();
    fs::create_dir_all(tmp.join("Default")).unwrap();
    fs::write(tmp.join("Preferences"), "").unwrap();
    fs::write(tmp.join("test.json"), "").unwrap();
    assert_eq!(find_lock_files(tmp.to_str().unwrap()), Vec::<String>::new());
}

#[test]
fn test_locks_in_default_subdir() {
    let tmp = unique_tmp();
    fs::create_dir_all(&tmp).unwrap();
    let default = tmp.join("Default");
    fs::create_dir_all(&default).unwrap();
    fs::write(default.join("SingletonLock"), "").unwrap();
    let result = find_lock_files(tmp.to_str().unwrap());
    assert!(result.iter().any(|l| l.contains("Default")));
}

#[test]
fn test_nonexistent_dir() {
    assert_eq!(find_lock_files("/nonexistent/path"), Vec::<String>::new());
}

// --- find_last_done_run ---

#[test]
fn test_no_runs_dir() {
    let (run_id, age) = find_last_done_run("", "chatgpt", None, None);
    assert_eq!(run_id, "");
    assert_eq!(age, -1.0);
}

#[test]
fn test_finds_done_run() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();
    let run_dir = runs_dir.join("20260712_120000_aabbccdd");
    fs::create_dir_all(&run_dir).unwrap();

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let past_secs = now - 3600; // 1 Stunde her
    let (y, mo, d, h, mi, s) = crate::civil_utc(past_secs);
    let past = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+00:00",
        y, mo, d, h, mi, s
    );

    let meta = RunMeta {
        run_id: "20260712_120000_aabbccdd".to_string(),
        brain_id: "chatgpt".to_string(),
        status: "done".to_string(),
        created_at: past,
        task: "test".to_string(),
        extra: HashMap::new(),
        completed_actions: HashMap::new(),
        conversation_ref: None,
        cycles: 0,
    };
    fs::write(
        run_dir.join("meta.json"),
        serde_json::to_string(&meta).unwrap(),
    )
    .unwrap();

    let (run_id, age) = find_last_done_run(runs_dir.to_str().unwrap(), "chatgpt", None, None);
    assert_eq!(run_id, "20260712_120000_aabbccdd");
    assert!(age >= 0.0);
}

#[test]
fn test_skips_failed_run() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();
    let run_dir = runs_dir.join("20260712_120000_aabbccdd");
    fs::create_dir_all(&run_dir).unwrap();

    let meta = RunMeta {
        run_id: "20260712_120000_aabbccdd".to_string(),
        brain_id: "chatgpt".to_string(),
        status: "failed".to_string(),
        created_at: "2026-07-12T12:00:00+00:00".to_string(),
        task: "test".to_string(),
        extra: HashMap::new(),
        completed_actions: HashMap::new(),
        conversation_ref: None,
        cycles: 0,
    };
    fs::write(
        run_dir.join("meta.json"),
        serde_json::to_string(&meta).unwrap(),
    )
    .unwrap();

    let (run_id, _) = find_last_done_run(runs_dir.to_str().unwrap(), "chatgpt", None, None);
    assert_eq!(run_id, "");
}

#[test]
fn test_skips_wrong_brain() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();
    let run_dir = runs_dir.join("20260712_120000_aabbccdd");
    fs::create_dir_all(&run_dir).unwrap();

    let meta = RunMeta {
        run_id: "20260712_120000_aabbccdd".to_string(),
        brain_id: "claude".to_string(),
        status: "done".to_string(),
        created_at: "2026-07-12T12:00:00+00:00".to_string(),
        task: "test".to_string(),
        extra: HashMap::new(),
        completed_actions: HashMap::new(),
        conversation_ref: None,
        cycles: 0,
    };
    fs::write(
        run_dir.join("meta.json"),
        serde_json::to_string(&meta).unwrap(),
    )
    .unwrap();

    let (run_id, _) = find_last_done_run(runs_dir.to_str().unwrap(), "chatgpt", None, None);
    assert_eq!(run_id, "");
}

#[test]
fn test_broken_meta_json() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();
    let run_dir = runs_dir.join("20260712_120000_aabbccdd");
    fs::create_dir_all(&run_dir).unwrap();
    fs::write(run_dir.join("meta.json"), "not json").unwrap();

    let (run_id, _) = find_last_done_run(runs_dir.to_str().unwrap(), "chatgpt", None, None);
    assert_eq!(run_id, "");
}

#[test]
fn phantom_done_ohne_aktion_zaehlt_nicht_als_last_done() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();
    let run_dir = runs_dir.join("20260712_120000_aabbccdd");
    fs::create_dir_all(&run_dir).unwrap();

    let mut extra = HashMap::new();
    extra.insert(
        "suspect_no_actions".to_string(),
        serde_json::Value::Bool(true),
    );
    extra.insert("act_steps".to_string(), serde_json::Value::Number(0.into()));
    let meta = RunMeta {
        run_id: "20260712_120000_aabbccdd".to_string(),
        brain_id: "chatgpt".to_string(),
        status: "done".to_string(),
        created_at: "2026-07-12T12:00:00+00:00".to_string(),
        task: "test".to_string(),
        extra,
        completed_actions: HashMap::new(),
        conversation_ref: None,
        cycles: 0,
    };
    fs::write(
        run_dir.join("meta.json"),
        serde_json::to_string(&meta).unwrap(),
    )
    .unwrap();

    let (run_id, _) = find_last_done_run(runs_dir.to_str().unwrap(), "chatgpt", None, None);
    assert_eq!(
        run_id, "",
        "suspect_no_actions darf nicht als last_done gelten"
    );
}

// --- find_recent_run_meta and infer_login_state ---

#[test]
fn test_recent_meta_finds_any_status_not_just_done() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();
    let run_dir = runs_dir.join("20260712_120000_aabbccdd");
    fs::create_dir_all(&run_dir).unwrap();

    let meta = RunMeta {
        run_id: "20260712_120000_aabbccdd".to_string(),
        brain_id: "chatgpt".to_string(),
        status: "login_required".to_string(),
        created_at: "2026-07-12T11:00:00+00:00".to_string(),
        task: "test".to_string(),
        extra: HashMap::new(),
        completed_actions: HashMap::new(),
        conversation_ref: None,
        cycles: 0,
    };
    fs::write(
        run_dir.join("meta.json"),
        serde_json::to_string(&meta).unwrap(),
    )
    .unwrap();

    let (rid, m, _age) = find_recent_run_meta(runs_dir.to_str().unwrap(), "chatgpt", None, None);
    assert_eq!(rid, "20260712_120000_aabbccdd");
    assert!(m.is_some());
    assert_eq!(
        m.unwrap().get("status").and_then(|v| v.as_str()),
        Some("login_required")
    );
}

#[test]
fn test_infer_ready_from_recent_done() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();
    let run_dir = runs_dir.join("20260712_090000_xxx");
    fs::create_dir_all(&run_dir).unwrap();

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let past_secs = now - 7200; // 2 Stunden her
    let (y, mo, d, h, mi, s) = crate::civil_utc(past_secs);
    let past = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+00:00",
        y, mo, d, h, mi, s
    );

    let meta = RunMeta {
        run_id: "20260712_090000_xxx".to_string(),
        brain_id: "chatgpt".to_string(),
        status: "done".to_string(),
        created_at: past,
        task: "test".to_string(),
        extra: HashMap::new(),
        completed_actions: HashMap::new(),
        conversation_ref: None,
        cycles: 0,
    };
    fs::write(
        run_dir.join("meta.json"),
        serde_json::to_string(&meta).unwrap(),
    )
    .unwrap();

    let state = infer_login_state(
        "20260712_090000_xxx",
        2.0,
        runs_dir.to_str().unwrap(),
        "chatgpt",
        None,
        None,
    );
    assert_eq!(state, "ready");
}

#[test]
fn test_infer_login_required_from_meta() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();
    let run_dir = runs_dir.join("20260712_100000_yyy");
    fs::create_dir_all(&run_dir).unwrap();

    let meta = RunMeta {
        run_id: "20260712_100000_yyy".to_string(),
        brain_id: "chatgpt".to_string(),
        status: "login_required".to_string(),
        created_at: "2026-07-12T10:00:00+00:00".to_string(),
        task: "test".to_string(),
        extra: HashMap::new(),
        completed_actions: HashMap::new(),
        conversation_ref: None,
        cycles: 0,
    };
    fs::write(
        run_dir.join("meta.json"),
        serde_json::to_string(&meta).unwrap(),
    )
    .unwrap();

    let state = infer_login_state("", -1.0, runs_dir.to_str().unwrap(), "chatgpt", None, None);
    assert_eq!(state, "login_required");
}

#[test]
fn test_infer_from_transcript_session_state() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();
    let run_dir = runs_dir.join("20260714_080000_zzz");
    fs::create_dir_all(&run_dir).unwrap();

    // Dynamischer, frischer Zeitstempel (1 h her) statt eines hartkodierten Datums:
    // infer_login_state markiert alte Runs als "stale", also lieferte ein festes
    // 2026-07-14 ab dem 16. "stale" statt des erwarteten "ready" (Datums-Rot).
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let (y, mo, d, h, mi, s) = crate::civil_utc(now - 3600);
    let recent = format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}+00:00");

    let meta = RunMeta {
        run_id: "20260714_080000_zzz".to_string(),
        brain_id: "chatgpt".to_string(),
        status: "brain_incomplete".to_string(),
        created_at: recent,
        task: "test".to_string(),
        extra: HashMap::new(),
        completed_actions: HashMap::new(),
        conversation_ref: None,
        cycles: 0,
    };
    fs::write(
        run_dir.join("meta.json"),
        serde_json::to_string(&meta).unwrap(),
    )
    .unwrap();
    fs::write(
        run_dir.join("transcript.jsonl"),
        r#"{"ts":"...","role":"system","content":"session_state=ready"}"#,
    )
    .unwrap();

    let state = infer_login_state("", -1.0, runs_dir.to_str().unwrap(), "chatgpt", None, None);
    assert_eq!(state, "ready");
}

#[test]
fn test_infer_stale_for_old_done() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();
    let run_dir = runs_dir.join("20260709_120000_old");
    fs::create_dir_all(&run_dir).unwrap();

    let meta = RunMeta {
        run_id: "20260709_120000_old".to_string(),
        brain_id: "chatgpt".to_string(),
        status: "done".to_string(),
        created_at: "2026-07-09T12:00:00+00:00".to_string(),
        task: "test".to_string(),
        extra: HashMap::new(),
        completed_actions: HashMap::new(),
        conversation_ref: None,
        cycles: 0,
    };
    fs::write(
        run_dir.join("meta.json"),
        serde_json::to_string(&meta).unwrap(),
    )
    .unwrap();

    let state = infer_login_state(
        "20260709_120000_old",
        72.0,
        runs_dir.to_str().unwrap(),
        "chatgpt",
        None,
        None,
    );
    assert!(state == "stale" || state == "unknown (old)");
}

#[test]
fn test_newer_login_required_overrides_fresh_last_done() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();

    let older_done = "20260712_100000_done";
    let newer_login_required = "20260712_110000_login";
    for (run_id, status) in [
        (older_done, "done"),
        (newer_login_required, "login_required"),
    ] {
        let run_dir = runs_dir.join(run_id);
        fs::create_dir_all(&run_dir).unwrap();
        let meta = RunMeta {
            run_id: run_id.to_string(),
            brain_id: "chatgpt".to_string(),
            status: status.to_string(),
            created_at: "2026-07-12T12:00:00+00:00".to_string(),
            task: "test".to_string(),
            extra: HashMap::new(),
            completed_actions: HashMap::new(),
            conversation_ref: None,
            cycles: 0,
        };
        fs::write(
            run_dir.join("meta.json"),
            serde_json::to_string(&meta).unwrap(),
        )
        .unwrap();
    }

    let state = infer_login_state(
        older_done,
        1.0,
        runs_dir.to_str().unwrap(),
        "chatgpt",
        None,
        None,
    );
    assert_eq!(state, "login_required");
}

#[test]
fn test_infer_login_required_from_transcript() {
    let tmp = unique_tmp();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();
    let run_dir = runs_dir.join("20260711_010000_lr");
    fs::create_dir_all(&run_dir).unwrap();

    let meta = RunMeta {
        run_id: "20260711_010000_lr".to_string(),
        brain_id: "chatgpt".to_string(),
        status: "login_required".to_string(),
        created_at: "2026-07-11T01:00:00+00:00".to_string(),
        task: "test".to_string(),
        extra: HashMap::new(),
        completed_actions: HashMap::new(),
        conversation_ref: None,
        cycles: 0,
    };
    fs::write(
        run_dir.join("meta.json"),
        serde_json::to_string(&meta).unwrap(),
    )
    .unwrap();
    fs::write(
        run_dir.join("transcript.jsonl"),
        r#"{"role":"system","content":"session_state=login_required"}"#,
    )
    .unwrap();

    let state = infer_login_state("", -1.0, runs_dir.to_str().unwrap(), "chatgpt", None, None);
    assert_eq!(state, "login_required");
}

// --- build_recovery_hint ---

#[test]
fn test_missing_selectors() {
    let check = BrainCheck {
        brain_id: "chatgpt".to_string(),
        selectors_ok: false,
        selectors_path: "/selectors/chatgpt.json".to_string(),
        ..Default::default()
    };
    let hint = build_recovery_hint(&check);
    assert!(hint.contains("Selektor-Datei fehlt"));
    assert!(hint.contains("diagnose"));
}

#[test]
fn test_missing_profile() {
    let check = BrainCheck {
        brain_id: "chatgpt".to_string(),
        selectors_ok: true,
        profile_exists: false,
        profile_dir: "/data/profiles/shared".to_string(),
        ..Default::default()
    };
    let hint = build_recovery_hint(&check);
    assert!(hint.contains("Profil-Verzeichnis fehlt"));
    assert!(hint.contains("login"));
}

#[test]
fn test_lock_files_present() {
    let check = BrainCheck {
        brain_id: "chatgpt".to_string(),
        selectors_ok: true,
        profile_exists: true,
        profile_lock_files: vec!["SingletonLock".to_string(), "SingletonCookie".to_string()],
        ..Default::default()
    };
    let hint = build_recovery_hint(&check);
    assert!(hint.contains("Lock-Dateien vorhanden"));
    assert!(hint.contains("SingletonLock"));
}

#[test]
fn test_old_run_warning() {
    let check = BrainCheck {
        brain_id: "chatgpt".to_string(),
        selectors_ok: true,
        profile_exists: true,
        last_done_run: "20260710_120000_aabbccdd".to_string(),
        last_done_run_age_hours: 72.0,
        ..Default::default()
    };
    let hint = build_recovery_hint(&check);
    assert!(hint.contains("72h") || hint.contains("72.0h"));
    assert!(hint.contains("abgelaufen") || hint.contains("alt"));
}

#[test]
fn test_no_hints_when_healthy() {
    let check = BrainCheck {
        brain_id: "chatgpt".to_string(),
        selectors_ok: true,
        profile_exists: true,
        last_done_run: "20260712_120000_aabbccdd".to_string(),
        last_done_run_age_hours: 1.0,
        login_state: "ready".to_string(),
        ..Default::default()
    };
    let hint = build_recovery_hint(&check);
    assert_eq!(hint, "");
}

#[test]
fn test_unknown_login_state() {
    let check = BrainCheck {
        brain_id: "chatgpt".to_string(),
        selectors_ok: true,
        profile_exists: true,
        login_state: "unknown".to_string(),
        ..Default::default()
    };
    let hint = build_recovery_hint(&check);
    assert!(hint.contains("unbekannt"));
}

#[test]
fn test_login_required_hint() {
    let check = BrainCheck {
        brain_id: "chatgpt".to_string(),
        selectors_ok: true,
        profile_exists: true,
        login_state: "login_required".to_string(),
        ..Default::default()
    };
    let hint = build_recovery_hint(&check);
    assert!(hint.contains("login_required"));
    assert!(hint.to_lowercase().contains("login"));
}

#[test]
fn test_stale_login_hint() {
    let check = BrainCheck {
        brain_id: "chatgpt".to_string(),
        selectors_ok: true,
        profile_exists: true,
        login_state: "stale".to_string(),
        last_done_run_age_hours: 60.0,
        ..Default::default()
    };
    let hint = build_recovery_hint(&check);
    assert!(hint.contains("stale") || hint.contains("alt"));
}

// --- check_brain ---

#[test]
fn test_all_ok() {
    let tmp = unique_tmp();
    let sel_file = tmp.join("selectors").join("chatgpt.json");
    fs::create_dir_all(sel_file.parent().unwrap()).unwrap();
    fs::write(&sel_file, "{}").unwrap();
    let profile = tmp.join("profiles").join("shared");
    fs::create_dir_all(&profile).unwrap();

    let mut brains_config = HashMap::new();
    let mut chatgpt_spec = HashMap::new();
    chatgpt_spec.insert("url".to_string(), "https://chatgpt.com/".to_string());
    chatgpt_spec.insert(
        "selectors".to_string(),
        sel_file.to_str().unwrap().to_string(),
    );
    chatgpt_spec.insert("profile".to_string(), profile.to_str().unwrap().to_string());
    brains_config.insert("chatgpt".to_string(), chatgpt_spec);

    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();

    let result = check_brain(
        "chatgpt",
        Some(&brains_config),
        runs_dir.to_str().unwrap(),
        "",
        None,
        None,
    );
    assert!(result.healthy());
    assert!(result.selectors_ok);
    assert!(result.profile_exists);
    assert!(result.profile_lock_files.is_empty());
    assert_eq!(result.login_state, "unknown");
}

#[test]
fn test_missing_selector() {
    // Genuine-Missing: ein Brain OHNE eingebetteten Selektor (kein
    // BRAIN_TABLE-Eintrag) und ohne Datei on-disk -> selectors_ok=false.
    let tmp = unique_tmp();
    let mut brains_config = HashMap::new();
    let mut spec = HashMap::new();
    spec.insert("url".to_string(), "https://example.test/".to_string());
    spec.insert(
        "selectors".to_string(),
        tmp.join("nonexistent.json").to_str().unwrap().to_string(),
    );
    spec.insert("profile".to_string(), "".to_string());
    brains_config.insert("fantasybrain".to_string(), spec);

    let result = check_brain("fantasybrain", Some(&brains_config), "", "", None, None);
    assert!(!result.healthy());
    assert!(!result.selectors_ok);
    assert!(result.recovery_hint.contains("Selektor"));
}

#[test]
fn test_embedded_selector_ok_without_disk_file() {
    // Ein BRAIN_TABLE-Brain (chatgpt) hat eingebettete Selektoren -> auch
    // ohne Datei on-disk ist selectors_ok=true (self-contained exe).
    let tmp = unique_tmp();
    let mut brains_config = HashMap::new();
    let mut spec = HashMap::new();
    spec.insert("url".to_string(), "https://chatgpt.com/".to_string());
    spec.insert(
        "selectors".to_string(),
        tmp.join("nonexistent.json").to_str().unwrap().to_string(),
    );
    spec.insert("profile".to_string(), "".to_string());
    brains_config.insert("chatgpt".to_string(), spec);

    let result = check_brain("chatgpt", Some(&brains_config), "", "", None, None);
    assert!(result.selectors_ok);
}

#[test]
fn test_unknown_brain() {
    let brains_config = HashMap::new();
    let result = check_brain("nonexistent", Some(&brains_config), "", "", None, None);
    assert!(!result.healthy());
    assert!(result.recovery_hint.contains("Unbekanntes Brain"));
}

#[test]
fn test_with_list_runs_fn() {
    let tmp = unique_tmp();
    let sel_file = tmp.join("selectors").join("chatgpt.json");
    fs::create_dir_all(sel_file.parent().unwrap()).unwrap();
    fs::write(&sel_file, "{}").unwrap();
    let profile = tmp.join("profiles").join("shared");
    fs::create_dir_all(&profile).unwrap();

    let mut brains_config = HashMap::new();
    let mut chatgpt_spec = HashMap::new();
    chatgpt_spec.insert(
        "selectors".to_string(),
        sel_file.to_str().unwrap().to_string(),
    );
    chatgpt_spec.insert("profile".to_string(), profile.to_str().unwrap().to_string());
    brains_config.insert("chatgpt".to_string(), chatgpt_spec);

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let past_secs = now - 3600;
    let (y, mo, d, h, mi, s) = crate::civil_utc(past_secs);
    let past = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+00:00",
        y, mo, d, h, mi, s
    );

    let fake_meta = RunMeta {
        run_id: "run_001".to_string(),
        brain_id: "chatgpt".to_string(),
        status: "done".to_string(),
        created_at: past,
        task: "test".to_string(),
        extra: HashMap::new(),
        completed_actions: HashMap::new(),
        conversation_ref: None,
        cycles: 0,
    };

    let list_fn = || vec!["run_001".to_string()];
    let load_fn = |_rid: &str| Some(fake_meta.clone());

    let result = check_brain(
        "chatgpt",
        Some(&brains_config),
        "",
        "",
        Some(&list_fn),
        Some(&load_fn),
    );
    assert_eq!(result.last_done_run, "run_001");
    assert!(result.last_done_run_age_hours >= 0.0);
    assert!(result.login_state == "ready" || result.login_state == "likely_ready");
}

#[test]
fn test_login_required_makes_unhealthy() {
    let tmp = unique_tmp();
    let sel_file = tmp.join("selectors").join("chatgpt.json");
    fs::create_dir_all(sel_file.parent().unwrap()).unwrap();
    fs::write(&sel_file, "{}").unwrap();
    let profile = tmp.join("profiles").join("shared");
    fs::create_dir_all(&profile).unwrap();

    let mut brains_config = HashMap::new();
    let mut chatgpt_spec = HashMap::new();
    chatgpt_spec.insert(
        "selectors".to_string(),
        sel_file.to_str().unwrap().to_string(),
    );
    chatgpt_spec.insert("profile".to_string(), profile.to_str().unwrap().to_string());
    brains_config.insert("chatgpt".to_string(), chatgpt_spec);

    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();
    let run_dir = runs_dir.join("r1");
    fs::create_dir_all(&run_dir).unwrap();

    let meta = RunMeta {
        run_id: "r1".to_string(),
        brain_id: "chatgpt".to_string(),
        status: "login_required".to_string(),
        created_at: "2026-07-12T10:00:00+00:00".to_string(),
        task: "test".to_string(),
        extra: HashMap::new(),
        completed_actions: HashMap::new(),
        conversation_ref: None,
        cycles: 0,
    };
    fs::write(
        run_dir.join("meta.json"),
        serde_json::to_string(&meta).unwrap(),
    )
    .unwrap();
    fs::write(
        run_dir.join("transcript.jsonl"),
        r#"{"role":"system","content":"session_state=login_required"}"#,
    )
    .unwrap();

    let result = check_brain(
        "chatgpt",
        Some(&brains_config),
        runs_dir.to_str().unwrap(),
        "",
        None,
        None,
    );
    assert_eq!(result.login_state, "login_required");
    assert!(!result.healthy());
}

// --- run_doctor ---

#[test]
fn test_all_brains() {
    let tmp = unique_tmp();
    let sel_dir = tmp.join("selectors");
    fs::create_dir_all(&sel_dir).unwrap();
    for name in &["chatgpt", "claude"] {
        fs::write(sel_dir.join(format!("{}.json", name)), "{}").unwrap();
    }
    let profile = tmp.join("profiles").join("shared");
    fs::create_dir_all(&profile).unwrap();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();

    let mut brains_config = HashMap::new();
    for bid in &["chatgpt", "claude"] {
        let mut spec = HashMap::new();
        spec.insert(
            "selectors".to_string(),
            sel_dir
                .join(format!("{}.json", bid))
                .to_str()
                .unwrap()
                .to_string(),
        );
        spec.insert("profile".to_string(), profile.to_str().unwrap().to_string());
        brains_config.insert(bid.to_string(), spec);
    }

    let report = run_doctor(
        None,
        Some(&brains_config),
        runs_dir.to_str().unwrap(),
        None,
        None,
    );
    assert!(report.ok());
    assert_eq!(report.brains.len(), 2);
    assert_eq!(report.healthy_brain_ids(), vec!["chatgpt", "claude"]);
}

#[test]
fn test_filter_brains() {
    let tmp = unique_tmp();
    let sel_dir = tmp.join("selectors");
    fs::create_dir_all(&sel_dir).unwrap();
    fs::write(sel_dir.join("chatgpt.json"), "{}").unwrap();
    let profile = tmp.join("profiles").join("shared");
    fs::create_dir_all(&profile).unwrap();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();

    let mut brains_config = HashMap::new();
    for bid in &["chatgpt", "claude"] {
        let mut spec = HashMap::new();
        spec.insert(
            "selectors".to_string(),
            sel_dir
                .join(format!("{}.json", bid))
                .to_str()
                .unwrap()
                .to_string(),
        );
        spec.insert("profile".to_string(), profile.to_str().unwrap().to_string());
        brains_config.insert(bid.to_string(), spec);
    }

    let report = run_doctor(
        Some(vec!["chatgpt".to_string()]),
        Some(&brains_config),
        runs_dir.to_str().unwrap(),
        None,
        None,
    );
    assert_eq!(report.brains.len(), 1);
    assert!(report.brains.contains_key("chatgpt"));
    assert!(!report.brains.contains_key("claude"));
}

#[test]
fn test_unhealthy_detected() {
    let tmp = unique_tmp();
    let profile = tmp.join("profiles").join("shared");
    fs::create_dir_all(&profile).unwrap();
    fs::write(profile.join("SingletonLock"), "").unwrap();
    let runs_dir = tmp.join("runs");
    fs::create_dir_all(&runs_dir).unwrap();

    let mut brains_config = HashMap::new();
    let mut spec = HashMap::new();
    spec.insert(
        "selectors".to_string(),
        tmp.join("missing.json").to_str().unwrap().to_string(),
    );
    spec.insert("profile".to_string(), profile.to_str().unwrap().to_string());
    brains_config.insert("chatgpt".to_string(), spec);

    let report = run_doctor(
        None,
        Some(&brains_config),
        runs_dir.to_str().unwrap(),
        None,
        None,
    );
    assert!(!report.ok());
    assert!(report
        .unhealthy_brain_ids()
        .contains(&"chatgpt".to_string()));
}
