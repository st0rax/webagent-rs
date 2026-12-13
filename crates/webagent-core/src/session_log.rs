//! Prozessweites Session-File-Log (minutiös).
//!
//! Schreibt parallel zur Konsole nach `data/logs/sessions/`:
//! - `*.log` — menschenlesbar, volle Details (kein Excerpt)
//! - `*.jsonl` — strukturierte Events (bench + chat + launcher)
//!
//! Default: **an**. Abschalten mit `WEBAGENT_SESSION_LOG=0`.
//! Unter `cargo test` bleibt es aus (kein Produktiv-Datenmüll).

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

/// Maskiert sensible Werte (Cookies, Bearer-Token, Session-IDs) in Log-Texten durch `[REDACTED]`.
pub fn redact_secrets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut idx = 0;

    while idx < input.len() {
        let rest = &input[idx..];
        let rest_lower = rest.to_ascii_lowercase();

        if let Some(prefix_len) = header_value_prefix_len(&rest_lower, "set-cookie:") {
            let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
            out.push_str(&rest[..prefix_len]);
            out.push_str("[REDACTED]");
            idx += end;
            continue;
        }

        if let Some(prefix_len) = header_value_prefix_len(&rest_lower, "cookie:") {
            let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
            out.push_str(&rest[..prefix_len]);
            out.push_str("[REDACTED]");
            idx += end;
            continue;
        }

        if let Some(prefix_len) = bearer_prefix_len(&rest_lower) {
            out.push_str(&rest[..prefix_len]);
            out.push_str("[REDACTED]");
            let after_prefix = &rest[prefix_len..];
            let token_len = after_prefix
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '\'' | ';' | ',' | '&' | ')' | ']')
                })
                .unwrap_or(after_prefix.len());
            idx += prefix_len + token_len;
            continue;
        }

        if let Some(key_len) =
            session_param_prefix_len(&rest_lower, idx == 0 || !is_word_char_before(input, idx))
        {
            out.push_str(&rest[..key_len]);
            out.push_str("[REDACTED]");
            let after_eq = &rest[key_len..];
            let val_len = session_value_len(after_eq);
            idx += key_len + val_len;
            continue;
        }

        let mut chars = rest.chars();
        if let Some(ch) = chars.next() {
            out.push(ch);
            idx += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

fn is_word_char_before(input: &str, idx: usize) -> bool {
    input[..idx]
        .chars()
        .next_back()
        .map(|c| c.is_ascii_alphanumeric() || c == '_') // keep key boundary check for session_id/sessionid/sid
        .unwrap_or(false)
}

fn header_value_prefix_len(lower_rest: &str, header_lower: &str) -> Option<usize> {
    if !lower_rest.starts_with(header_lower) {
        return None;
    }
    let after_colon = &lower_rest[header_lower.len()..];
    let ws_len = after_colon.len() - after_colon.trim_start_matches([' ', '\t']).len();
    Some(header_lower.len() + ws_len)
}

fn bearer_prefix_len(lower_rest: &str) -> Option<usize> {
    if !lower_rest.starts_with("authorization:") {
        return None;
    }
    let after_colon = &lower_rest["authorization:".len()..];
    let ws1 = after_colon.len() - after_colon.trim_start_matches([' ', '\t']).len();
    let after_ws1 = &after_colon[ws1..];
    let scheme = "bearer";
    if !after_ws1.starts_with(scheme) {
        return None;
    }
    let after_scheme = &after_ws1[scheme.len()..];
    let ws2 = after_scheme.len() - after_scheme.trim_start_matches([' ', '\t']).len();
    if ws2 == 0 {
        return None;
    }
    Some("authorization:".len() + ws1 + scheme.len() + ws2)
}

fn session_param_prefix_len(lower_rest: &str, at_boundary: bool) -> Option<usize> {
    if !at_boundary {
        return None;
    }
    for key in ["session_id=", "sessionid=", "sid="] {
        if lower_rest.starts_with(key) {
            return Some(key.len());
        }
    }
    None
}

fn session_value_len(after_eq: &str) -> usize {
    if let Some(after_quote) = after_eq.strip_prefix('"') {
        if let Some(close_idx) = after_quote.find('"') {
            return 1 + close_idx + 1;
        }
    }
    if let Some(after_quote) = after_eq.strip_prefix('\'') {
        if let Some(close_idx) = after_quote.find('\'') {
            return 1 + close_idx + 1;
        }
    }
    after_eq
        .find(|c: char| c.is_whitespace() || matches!(c, '&' | ';' | ',' | ')' | ']' | '"' | '\''))
        .unwrap_or(after_eq.len())
}

fn redact_json_strings(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::String(s) => {
            *s = redact_secrets(s);
        }
        serde_json::Value::Array(items) => {
            for item in items {
                redact_json_strings(item);
            }
        }
        serde_json::Value::Object(map) => {
            for v in map.values_mut() {
                redact_json_strings(v);
            }
        }
        _ => {}
    }
}

/// Bench-/Konsolen-Event mit maskierten Secrets in beide Dateien.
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
    let redacted_text = redact_secrets(&ev.text);
    let redacted_detail = ev.detail.as_deref().map(redact_secrets);
    let mut text_block = format!("[{}] [{level}]", ev.ts);
    if let Some(b) = &ev.brain {
        text_block.push_str(&format!(" [{b}]"));
    }
    text_block.push(' ');
    text_block.push_str(&redacted_text);
    if let Some(d) = &redacted_detail {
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
        "text": redacted_text,
        "detail": redacted_detail,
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
    redact_json_strings(&mut fields);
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
    let redacted_text = redact_secrets(text);
    let mut body = json!({
        "role": role,
        "text": redacted_text,
        "chars": redacted_text.chars().count(),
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

/// True, wenn die URL schon eine fortsetzbare Thread-ID trägt (nicht `/new` / Landing).
pub fn is_durable_conversation_url(url: &str) -> bool {
    let url = url.trim();
    if url.is_empty() || url.eq_ignore_ascii_case("about:blank") {
        return false;
    }
    let without_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let path = without_scheme.split_once('/').map(|(_, p)| p).unwrap_or("");
    let path = path.split(['?', '#']).next().unwrap_or(path);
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

    #[test]
    fn redact_secrets_masks_cookie_and_set_cookie_values() {
        assert_eq!(
            redact_secrets("Cookie: session_token=abc123; theme=dark"),
            "Cookie: [REDACTED]"
        );
        assert_eq!(
            redact_secrets("Set-Cookie: sid=xyz789; HttpOnly; Path=/"),
            "Set-Cookie: [REDACTED]"
        );
    }

    #[test]
    fn redact_secrets_masks_bearer_token() {
        assert_eq!(
            redact_secrets("Header Authorization: Bearer tok_live_998877 next"),
            "Header Authorization: Bearer [REDACTED] next"
        );
    }

    #[test]
    fn redact_secrets_masks_session_ids() {
        assert_eq!(
            redact_secrets("/login?session_id=sess_111&foo=bar"),
            "/login?session_id=[REDACTED]&foo=bar"
        );
        assert_eq!(
            redact_secrets("sessionid=sess_222; sid=sess_333"),
            "sessionid=[REDACTED]; sid=[REDACTED]"
        );
    }

    #[test]
    fn redact_secrets_mixed_text_and_clean_text_unchanged() {
        let mixed = "Header1: ok\nCookie: a=1; b=2\nAuthorization: Bearer secret123\n/cb?session_id=s_9&ok=1";
        assert_eq!(
            redact_secrets(mixed),
            "Header1: ok\nCookie: [REDACTED]\nAuthorization: Bearer [REDACTED]\n/cb?session_id=[REDACTED]&ok=1"
        );

        let clean = "Navigated to https://example.com/dashboard with status 200 OK";
        assert_eq!(redact_secrets(clean), clean);
    }
}
