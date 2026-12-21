//! Prozessweites Session-File-Log (minutiös).
//!
//! Schreibt parallel zur Konsole nach `data/logs/sessions/`:
//! - `*.log` — menschenlesbar, volle Details (kein Excerpt)
//! - `*.jsonl` — strukturierte Events (bench + chat + launcher)
//!
//! Default: **an**. Abschalten mit `WEBAGENT_SESSION_LOG=0`.
//! Unter `cargo test` bleibt es aus (kein Produktiv-Datenmüll).

use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde_json::json;

use crate::bench_events::{BenchEvent, Level};
use crate::config::{is_test_run_public, sessions_dir};

struct SessionFiles {
    log: Mutex<File>,
    jsonl: Mutex<File>,
    path_log: PathBuf,
    path_jsonl: PathBuf,
}

static SESSION: OnceLock<SessionFiles> = OnceLock::new();

/// Session-Logging aktiv? Default an; `0`/`false`/`off` aus; Tests immer aus.
pub fn enabled() -> bool {
    if is_test_run_public() {
        return false;
    }
    match std::env::var("WEBAGENT_SESSION_LOG") {
        Ok(v) => {
            let t = v.trim().to_ascii_lowercase();
            !matches!(t.as_str(), "0" | "false" | "no" | "off")
        }
        Err(_) => true,
    }
}

/// Startet das Session-Log einmal pro Prozess. Gibt den `.log`-Pfad zurück.
pub fn ensure_started(kind: &str, brain: Option<&str>) -> Option<PathBuf> {
    if !enabled() {
        return None;
    }
    if let Some(s) = SESSION.get() {
        return Some(s.path_log.clone());
    }
    let dir = sessions_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("[session-log] Verzeichnis {dir:?} nicht anlegbar: {e}");
        return None;
    }
    let stamp = crate::timestamp_file();
    let pid = std::process::id();
    let brain_part = brain.map(|b| format!("-{b}")).unwrap_or_default();
    let kind = sanitize_segment(kind);
    let base = format!("{stamp}-{kind}{brain_part}-{pid}");
    let path_log = dir.join(format!("{base}.log"));
    let path_jsonl = dir.join(format!("{base}.jsonl"));
    let log = match OpenOptions::new().create(true).append(true).open(&path_log) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("[session-log] {path_log:?} nicht oeffenbar: {e}");
            return None;
        }
    };
    let jsonl = match OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path_jsonl)
    {
        Ok(f) => f,
        Err(e) => {
            eprintln!("[session-log] {path_jsonl:?} nicht oeffenbar: {e}");
            return None;
        }
    };
    let files = SessionFiles {
        log: Mutex::new(log),
        jsonl: Mutex::new(jsonl),
        path_log: path_log.clone(),
        path_jsonl: path_jsonl.clone(),
    };
    let _ = SESSION.set(files);
    append_meta(
        "session_start",
        json!({
            "kind": kind,
            "brain": brain,
            "pid": pid,
            "exe": std::env::current_exe().ok().map(|p| p.display().to_string()),
            "cwd": std::env::current_dir().ok().map(|p| p.display().to_string()),
            "args": std::env::args().collect::<Vec<_>>(),
            "log": path_log.display().to_string(),
            "jsonl": path_jsonl.display().to_string(),
        }),
    );
    eprintln!("[session-log] {}", path_log.display());
    Some(path_log)
}

/// Test-only: Session-Dateien an explizite Pfade binden.
///
/// Wird ausschliesslich im isolierten Panic-Hook-Subprozess verwendet. So
/// kann der Regressionstest die echte Session-Persistenz pruefen, ohne
/// Produktivdaten oder den prozessglobalen Testpfad zu benutzen.
#[cfg(test)]
pub(crate) fn set_test_session_files(log_path: &Path, jsonl_path: &Path) -> std::io::Result<()> {
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)?;
    let jsonl = OpenOptions::new()
        .create(true)
        .append(true)
        .open(jsonl_path)?;
    let files = SessionFiles {
        log: Mutex::new(log),
        jsonl: Mutex::new(jsonl),
        path_log: log_path.to_path_buf(),
        path_jsonl: jsonl_path.to_path_buf(),
    };
    SESSION.set(files).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "Test-Session ist bereits initialisiert",
        )
    })
}

/// Pfad der aktuellen `.log`, falls gestartet.
pub fn current_log_path() -> Option<PathBuf> {
    SESSION.get().map(|s| s.path_log.clone())
}

/// Pfad der aktuellen `.jsonl`, falls gestartet.
pub fn current_jsonl_path() -> Option<PathBuf> {
    SESSION.get().map(|s| s.path_jsonl.clone())
}

/// Welche Session-Senke einen Bench-Event nicht akzeptiert hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BenchEventPersistSink {
    Log,
    Jsonl,
}

/// Ergebnis der Bench-Event-Persistenz.
///
/// Die Unterscheidung ist fuer den Panic-Hook wichtig: `Unavailable` ist
/// kein Schreibfehler einer aktiven Session, `Partial` bedeutet, dass eine
/// der beiden Dateien den Event angenommen hat, und `Failed` bedeutet, dass
/// beide Senken fehlgeschlagen sind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BenchEventPersistStatus {
    Persisted,
    Unavailable,
    Partial {
        failed_sink: BenchEventPersistSink,
        error: String,
    },
    Failed {
        log_error: String,
        jsonl_error: String,
    },
}

/// Bench-/Konsolen-Event unverändert (volle Details) in beide Dateien.
///
/// Diese oeffentliche Funktion behaelt ihre bisherige Unit-Signatur fuer
/// semver-kompatible Aufrufer. Der Panic-Hook nutzt intern
/// [`append_bench_event_checked`], um Persistenzfehler sichtbar zu machen.
pub fn append_bench_event(ev: &BenchEvent) {
    let _ = append_bench_event_checked(ev);
}

/// Bench-Event persistieren und den tatsaechlichen Senkenstatus melden.
pub(crate) fn append_bench_event_checked(ev: &BenchEvent) -> BenchEventPersistStatus {
    let Some(session) = SESSION.get() else {
        return BenchEventPersistStatus::Unavailable;
    };
    append_bench_event_to_session(session, ev)
}

/// Persistenz gegen eine explizite Session ausfuehren.
///
/// Die Trennung vom globalen OnceLock ermoeglicht Tests mit echten Datei-
/// und Mutex-Fehlern, ohne den prozessglobalen Session-Zustand zu veraendern.
fn append_bench_event_to_session(
    session: &SessionFiles,
    ev: &BenchEvent,
) -> BenchEventPersistStatus {
    let level = match ev.level {
        Level::Info => "info",
        Level::Progress => "progress",
        Level::Pass => "pass",
        Level::Fail => "fail",
        Level::Warn => "warn",
    };
    let mut text_block = format!("[{}] [{level}]", ev.ts);
    if let Some(b) = &ev.brain {
        text_block.push_str(&format!(" [{b}]"));
    }
    text_block.push(' ');
    text_block.push_str(&ev.text);
    if let Some(d) = &ev.detail {
        for line in d.lines() {
            text_block.push_str("\n      ");
            text_block.push_str(line);
        }
    }
    text_block.push('\n');
    let log_result = match session.log.lock() {
        Ok(mut f) => f.write_all(text_block.as_bytes()).and_then(|_| f.flush()),
        Err(poisoned) => Err(std::io::Error::other(format!(
            "Session-Log-Mutex vergiftet: {poisoned}"
        ))),
    };
    let rec = json!({
        "ts": ev.ts,
        "kind": "bench",
        "id": ev.id,
        "level": level,
        "brain": ev.brain,
        "text": ev.text,
        "detail": ev.detail,
    });
    let jsonl_result = write_jsonl(session, &rec);
    match (log_result, jsonl_result) {
        (Ok(()), Ok(())) => BenchEventPersistStatus::Persisted,
        (Err(log_err), Ok(())) => BenchEventPersistStatus::Partial {
            failed_sink: BenchEventPersistSink::Log,
            error: log_err.to_string(),
        },
        (Ok(()), Err(jsonl_err)) => BenchEventPersistStatus::Partial {
            failed_sink: BenchEventPersistSink::Jsonl,
            error: jsonl_err.to_string(),
        },
        (Err(log_err), Err(jsonl_err)) => BenchEventPersistStatus::Failed {
            log_error: log_err.to_string(),
            jsonl_error: jsonl_err.to_string(),
        },
    }
}

/// Freies strukturiertes Event (Chat-Nachricht, Launcher-Status, …).
pub fn append_meta(kind: &str, mut fields: serde_json::Value) {
    let Some(session) = SESSION.get() else {
        return;
    };
    if !fields.is_object() {
        fields = json!({ "value": fields });
    }
    let obj = fields.as_object_mut().expect("object");
    obj.insert("ts".into(), json!(crate::timestamp()));
    obj.insert("kind".into(), json!(kind));
    if let Ok(mut f) = session.log.lock() {
        let line = format!(
            "[{}] [{kind}] {}\n",
            crate::timestamp(),
            serde_json::to_string(&fields).unwrap_or_else(|_| "{}".into())
        );
        let _ = f.write_all(line.as_bytes());
        let _ = f.flush();
    }
    let _ = write_jsonl(session, &fields);
}

/// Chat-Viewport-Zeile (user/assistant/system/tool/…).
pub fn append_chat(role: &str, text: &str, extra: Option<serde_json::Value>) {
    let mut body = json!({
        "role": role,
        "text": text,
        "chars": text.chars().count(),
    });
    if let Some(serde_json::Value::Object(map)) = extra {
        if let Some(obj) = body.as_object_mut() {
            for (k, v) in map {
                obj.insert(k, v);
            }
        }
    }
    append_meta("chat", body);
}

fn write_jsonl(session: &SessionFiles, value: &serde_json::Value) -> std::io::Result<()> {
    let mut f = session.jsonl.lock().map_err(|poisoned| {
        std::io::Error::other(format!("Session-JSONL-Mutex vergiftet: {poisoned}"))
    })?;
    let line = serde_json::to_string(value).map_err(|err| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("Session-JSONL nicht serialisierbar: {err}"),
        )
    })?;
    f.write_all(line.as_bytes())?;
    f.write_all(b"\n")?;
    f.flush()
}

fn sanitize_segment(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if s.is_empty() {
        "session".into()
    } else {
        s
    }
}

/// Ob eine Session-Datei unter `path` liegt (Tests/Doctor).
pub fn is_under_sessions(path: &Path) -> bool {
    path.starts_with(crate::config::sessions_dir())
}

thread_local! {
    /// Launcher-Agent: Pin der wiederhergestellten Thread-URL. ChatGPT (u.a.)
    /// erzeugt beim Composer-Fokus oft eine neue `/c/<uuid>` — ohne Re-Anker
    /// landet die Nachricht in einem frischen Chat und der Kontext ist weg.
    static PINNED_AGENT_CONVERSATION: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Query/Hash abstreifen — Kimi u.a. haengen `?chat_enter_method=…` an.
pub fn canonical_conversation_url(url: &str) -> String {
    let url = url.trim();
    match url.find(['?', '#']) {
        Some(i) => url[..i].trim_end_matches('/').to_string(),
        None => url.trim_end_matches('/').to_string(),
    }
}

/// True, wenn beide URLs denselben Thread meinen (Query/Hash egal).
pub fn same_conversation(a: &str, b: &str) -> bool {
    let ca = canonical_conversation_url(a);
    let cb = canonical_conversation_url(b);
    !ca.is_empty() && ca == cb
}

/// Pin setzen/loeschen (None = kein Pin). Nur durable URLs werden gepinnt.
pub fn pin_agent_conversation(url: Option<&str>) {
    PINNED_AGENT_CONVERSATION.with(|c| {
        *c.borrow_mut() = url
            .map(str::trim)
            .filter(|u| !u.is_empty() && is_durable_conversation_url(u))
            .map(canonical_conversation_url);
    });
}

/// Aktuell gepinnte Agent-Session-URL, falls gesetzt.
pub fn pinned_agent_conversation() -> Option<String> {
    PINNED_AGENT_CONVERSATION.with(|c| c.borrow().clone())
}

/// True, wenn die URL schon eine fortsetzbare Thread-ID trägt (nicht `/new` / Landing).
pub fn is_durable_conversation_url(url: &str) -> bool {
    let url = canonical_conversation_url(url);
    if url.is_empty() || url.eq_ignore_ascii_case("about:blank") {
        return false;
    }
    let without_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(&url);
    let path = without_scheme.split_once('/').map(|(_, p)| p).unwrap_or("");
    let path = path.trim_matches('/');
    if path.is_empty() {
        return false;
    }
    let last = path.rsplit('/').next().unwrap_or("");
    if last.is_empty() {
        return false;
    }
    let last_l = last.to_ascii_lowercase();
    if matches!(
        last_l.as_str(),
        "new" | "app" | "chat" | "c" | "u" | "auth" | "login" | "signin"
    ) {
        return false;
    }
    last.len() >= 8
}

#[cfg(test)]
mod pin_tests {
    use super::*;

    #[test]
    fn pin_rejects_landing_and_clears() {
        pin_agent_conversation(Some("https://chatgpt.com/"));
        assert!(pinned_agent_conversation().is_none());
        let durable = "https://chatgpt.com/c/abcdef12-3456-7890-abcd-ef1234567890";
        pin_agent_conversation(Some(durable));
        assert_eq!(pinned_agent_conversation().as_deref(), Some(durable));
        pin_agent_conversation(None);
        assert!(pinned_agent_conversation().is_none());
    }

    #[test]
    fn pin_strips_query_and_same_conversation() {
        let with_q = "https://www.kimi.ai/chat/1a26ab77-44e2-8cde-8000-09bd781b30dd?chat_enter_method=new_chat";
        let clean = "https://www.kimi.ai/chat/1a26ab77-44e2-8cde-8000-09bd781b30dd";
        pin_agent_conversation(Some(with_q));
        assert_eq!(pinned_agent_conversation().as_deref(), Some(clean));
        assert!(same_conversation(with_q, clean));
        assert!(!same_conversation(clean, "https://www.kimi.ai/"));
        pin_agent_conversation(None);
    }
}

/// Provider-Thread-URL ins Session-Log schreiben (Pool, Relay, Chat).
pub fn log_provider_session_url(brain_id: &str, url: Option<String>) {
    let Some(url) = url else {
        return;
    };
    if !is_durable_conversation_url(&url) {
        return;
    }
    append_meta(
        "session_url",
        json!({
            "brain": brain_id,
            "url": url,
        }),
    );
    crate::bench_events::emit(
        crate::bench_events::Level::Info,
        Some(brain_id),
        &format!("Provider-Session-URL: {url}"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_bench_event_meldet_fehlende_session_initialisierung() {
        // Im normalen Unit-Testprozess ist das Session-Log absichtlich nicht
        // initialisiert. Der Panic-Hook braucht genau diesen Status als
        // sichtbaren Fallback, statt ihn still zu verschlucken.
        let ev = BenchEvent {
            id: 1,
            ts: "00:00:00".into(),
            level: Level::Fail,
            brain: None,
            text: "PANIC-Test".into(),
            detail: Some("Testdetail".into()),
        };
        assert_eq!(
            append_bench_event_checked(&ev),
            BenchEventPersistStatus::Unavailable
        );
    }

    struct TempSessionDir {
        path: PathBuf,
    }

    impl TempSessionDir {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "webagent-session-persist-{tag}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .expect("Systemzeit")
                    .as_nanos()
            ));
            std::fs::create_dir_all(&path).expect("Temp-Sessionverzeichnis anlegen");
            Self { path }
        }
    }

    impl Drop for TempSessionDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn bench_event() -> BenchEvent {
        BenchEvent {
            id: 1,
            ts: "00:00:00".into(),
            level: Level::Fail,
            brain: None,
            text: "PANIC-Test".into(),
            detail: Some("Testdetail".into()),
        }
    }

    fn writable_file(path: &Path) -> File {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .expect("beschreibbare Testdatei oeffnen")
    }

    fn read_only_file(path: &Path) -> File {
        // Ein read-only geoeffneter File-Handle liefert beim Schreiben einen
        // echten OS-Fehler. Damit wird nicht nur ein synthetischer Status
        // getestet, sondern die Fehlerklassifikation aus realem I/O.
        drop(writable_file(path));
        OpenOptions::new()
            .read(true)
            .open(path)
            .expect("read-only Testdatei oeffnen")
    }

    fn poisoned_file_mutex(path: &Path) -> Mutex<File> {
        let mutex = Mutex::new(writable_file(path));
        let poisoned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = mutex.lock().expect("Mutex vor Poisoning sperren");
            panic!("Mutex absichtlich vergiften");
        }));
        assert!(poisoned.is_err(), "Mutex poisoning muss fehlschlagen");
        mutex
    }

    fn local_session(
        log: Mutex<File>,
        jsonl: Mutex<File>,
        path_log: &Path,
        path_jsonl: &Path,
    ) -> SessionFiles {
        SessionFiles {
            log,
            jsonl,
            path_log: path_log.to_path_buf(),
            path_jsonl: path_jsonl.to_path_buf(),
        }
    }

    #[test]
    fn persistenzstatus_klassifiziert_echte_io_fehler_aller_senken() {
        let temp = TempSessionDir::new("io");
        let ev = bench_event();

        let log_path = temp.path.join("ok.log");
        let jsonl_path = temp.path.join("ok.jsonl");
        let session = local_session(
            Mutex::new(writable_file(&log_path)),
            Mutex::new(writable_file(&jsonl_path)),
            &log_path,
            &jsonl_path,
        );
        assert_eq!(
            append_bench_event_to_session(&session, &ev),
            BenchEventPersistStatus::Persisted
        );

        let failed_log_path = temp.path.join("readonly.log");
        let ok_jsonl_path = temp.path.join("partial-log.jsonl");
        let session = local_session(
            Mutex::new(read_only_file(&failed_log_path)),
            Mutex::new(writable_file(&ok_jsonl_path)),
            &failed_log_path,
            &ok_jsonl_path,
        );
        match append_bench_event_to_session(&session, &ev) {
            BenchEventPersistStatus::Partial {
                failed_sink: BenchEventPersistSink::Log,
                error,
            } => assert!(!error.is_empty(), "Log-Fehler braucht Text"),
            other => panic!("falscher Persistenzstatus: {other:?}"),
        }

        let ok_log_path = temp.path.join("partial-jsonl.log");
        let failed_jsonl_path = temp.path.join("readonly.jsonl");
        let session = local_session(
            Mutex::new(writable_file(&ok_log_path)),
            Mutex::new(read_only_file(&failed_jsonl_path)),
            &ok_log_path,
            &failed_jsonl_path,
        );
        match append_bench_event_to_session(&session, &ev) {
            BenchEventPersistStatus::Partial {
                failed_sink: BenchEventPersistSink::Jsonl,
                error,
            } => assert!(!error.is_empty(), "JSONL-Fehler braucht Text"),
            other => panic!("falscher Persistenzstatus: {other:?}"),
        }

        let failed_log_path = temp.path.join("readonly-both.log");
        let failed_jsonl_path = temp.path.join("readonly-both.jsonl");
        let session = local_session(
            Mutex::new(read_only_file(&failed_log_path)),
            Mutex::new(read_only_file(&failed_jsonl_path)),
            &failed_log_path,
            &failed_jsonl_path,
        );
        match append_bench_event_to_session(&session, &ev) {
            BenchEventPersistStatus::Failed {
                log_error,
                jsonl_error,
            } => {
                assert!(!log_error.is_empty(), "Log-Fehler braucht Text");
                assert!(!jsonl_error.is_empty(), "JSONL-Fehler braucht Text");
            }
            other => panic!("falscher Persistenzstatus: {other:?}"),
        }
    }

    #[test]
    fn persistenzstatus_meldet_vergiftete_session_mutexe() {
        let temp = TempSessionDir::new("poison");
        let ev = bench_event();

        let poisoned_log_path = temp.path.join("poison.log");
        let ok_jsonl_path = temp.path.join("ok.jsonl");
        let session = local_session(
            poisoned_file_mutex(&poisoned_log_path),
            Mutex::new(writable_file(&ok_jsonl_path)),
            &poisoned_log_path,
            &ok_jsonl_path,
        );
        match append_bench_event_to_session(&session, &ev) {
            BenchEventPersistStatus::Partial {
                failed_sink: BenchEventPersistSink::Log,
                error,
            } => assert!(error.contains("vergiftet"), "Fehlertext fehlt: {error}"),
            other => panic!("falscher Persistenzstatus: {other:?}"),
        }

        let ok_log_path = temp.path.join("ok-poison.log");
        let poisoned_jsonl_path = temp.path.join("poison.jsonl");
        let session = local_session(
            Mutex::new(writable_file(&ok_log_path)),
            poisoned_file_mutex(&poisoned_jsonl_path),
            &ok_log_path,
            &poisoned_jsonl_path,
        );
        match append_bench_event_to_session(&session, &ev) {
            BenchEventPersistStatus::Partial {
                failed_sink: BenchEventPersistSink::Jsonl,
                error,
            } => assert!(error.contains("vergiftet"), "Fehlertext fehlt: {error}"),
            other => panic!("falscher Persistenzstatus: {other:?}"),
        }

        let poisoned_log_path = temp.path.join("poison-both.log");
        let poisoned_jsonl_path = temp.path.join("poison-both.jsonl");
        let session = local_session(
            poisoned_file_mutex(&poisoned_log_path),
            poisoned_file_mutex(&poisoned_jsonl_path),
            &poisoned_log_path,
            &poisoned_jsonl_path,
        );
        match append_bench_event_to_session(&session, &ev) {
            BenchEventPersistStatus::Failed {
                log_error,
                jsonl_error,
            } => {
                assert!(log_error.contains("vergiftet"), "Fehlertext fehlt");
                assert!(jsonl_error.contains("vergiftet"), "Fehlertext fehlt");
            }
            other => panic!("falscher Persistenzstatus: {other:?}"),
        }
    }

    #[test]
    fn sanitize_ersetzt_sonderzeichen() {
        assert_eq!(sanitize_segment("chat/tui"), "chat-tui");
        assert_eq!(sanitize_segment(""), "session");
    }

    #[test]
    fn durable_session_url_rejects_landing_accepts_thread() {
        assert!(!is_durable_conversation_url("about:blank"));
        assert!(!is_durable_conversation_url(
            "https://gemini.google.com/app"
        ));
        assert!(!is_durable_conversation_url(
            "https://gemini.google.com/app/"
        ));
        assert!(!is_durable_conversation_url("https://claude.ai/new"));
        assert!(!is_durable_conversation_url("https://chatgpt.com/"));
        assert!(is_durable_conversation_url(
            "https://gemini.google.com/app/29437c20d3353907"
        ));
        assert!(is_durable_conversation_url(
            "https://claude.ai/chat/12345678-abcd-ef00-1111-222233334444"
        ));
        assert!(is_durable_conversation_url(
            "https://chatgpt.com/c/12345678-abcd-ef00-1111-222233334444"
        ));
    }
}
