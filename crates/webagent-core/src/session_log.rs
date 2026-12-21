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

/// Pfad der aktuellen `.log`, falls gestartet.
pub fn current_log_path() -> Option<PathBuf> {
    SESSION.get().map(|s| s.path_log.clone())
}

/// Pfad der aktuellen `.jsonl`, falls gestartet.
pub fn current_jsonl_path() -> Option<PathBuf> {
    SESSION.get().map(|s| s.path_jsonl.clone())
}

/// Bench-/Konsolen-Event unverändert (volle Details) in beide Dateien.
pub fn append_bench_event(ev: &BenchEvent) {
    let Some(session) = SESSION.get() else {
        return;
    };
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
    if let Ok(mut f) = session.log.lock() {
        let _ = f.write_all(text_block.as_bytes());
        let _ = f.flush();
    }
    let rec = json!({
        "ts": ev.ts,
        "kind": "bench",
        "id": ev.id,
        "level": level,
        "brain": ev.brain,
        "text": ev.text,
        "detail": ev.detail,
    });
    write_jsonl(session, &rec);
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
    write_jsonl(session, &fields);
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

fn write_jsonl(session: &SessionFiles, value: &serde_json::Value) {
    if let Ok(mut f) = session.jsonl.lock() {
        if let Ok(line) = serde_json::to_string(value) {
            let _ = f.write_all(line.as_bytes());
            let _ = f.write_all(b"\n");
            let _ = f.flush();
        }
    }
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
