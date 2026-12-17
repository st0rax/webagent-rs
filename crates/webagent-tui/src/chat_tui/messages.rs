//! Text-Hilfen für den Chat: Stoerung-Notiz, Stream-Truncate, Tool-Zeilen,
//! Turn-Abschluss und Dry-Run-Echo.

use webagent_core::session_log;

use super::app::{ChatApp, ChatMessage};

/// Trennt optionale Failover-Stoerungszeile vom Antwortkörper.
pub fn split_stoerung_note(text: &str) -> (Option<String>, &str) {
    const MARK: &str = "Stoerung:";
    let trimmed = text.trim_start();
    if !trimmed.starts_with(MARK) {
        return (None, text);
    }
    if let Some((first, rest)) = trimmed.split_once("\n\n") {
        return (Some(first.trim().to_string()), rest);
    }
    (Some(trimmed.to_string()), "")
}

/// Max. Zeichen eines Streaming-Partials in Viewport + Session-Log.
pub const STREAM_DISPLAY_MAX_CHARS: usize = 720;

/// Kürzt wachsende CoT-/Stream-Snapshots für Anzeige (Ende behalten).
pub fn stream_display_text(text: &str) -> String {
    let count = text.chars().count();
    if count <= STREAM_DISPLAY_MAX_CHARS {
        return text.to_string();
    }
    let skip = count - STREAM_DISPLAY_MAX_CHARS;
    let tail: String = text.chars().skip(skip).collect();
    format!("…(+{skip} Zeichen)\n{tail}")
}

/// Rolle → kurzes Label für die Transcript-Spalte.
#[cfg(feature = "tui")]
pub(crate) fn role_label(role: &str) -> &'static str {
    match role {
        "user" => "you",
        "assistant" => "ai",
        "system" => "sys",
        _ => "?",
    }
}

/// Kompakte Statuszeile für die Tool-Leiste (ohne erfundene Metriken).
pub fn format_tool_status_line(app: &ChatApp) -> String {
    if app.tools.is_empty() {
        return "tools: —".to_string();
    }
    // Nur die letzten Einträge — sonst wächst die Leiste bei langen Loops zu.
    let shown = if app.tools.len() > 6 {
        &app.tools[app.tools.len() - 6..]
    } else {
        app.tools.as_slice()
    };
    let parts: Vec<String> = shown
        .iter()
        .map(|t| format!("{}[{}]", t.name, t.phase.label()))
        .collect();
    let prefix = if app.tools.len() > shown.len() {
        format!("…{} · ", app.tools.len() - shown.len())
    } else {
        String::new()
    };
    format!("tools: {prefix}{}", parts.join(" · "))
}

/// Optionale Detailzeile (letzte Aktivität), wenn Tab aufgeklappt.
pub fn format_tool_detail_line(app: &ChatApp) -> Option<String> {
    if !app.tools_detail_open {
        return None;
    }
    let last = app.tools.last()?;
    let detail = if last.detail.is_empty() {
        "—"
    } else {
        last.detail.as_str()
    };
    Some(format!(
        "  └ {} [{}] {}",
        last.name,
        last.phase.label(),
        detail
    ))
}

/// Vollständigen Partial-Snapshot in die laufende Assistenten-Zeile schreiben.
pub fn apply_partial(app: &mut ChatApp, text: &str) {
    let display = stream_display_text(text);
    let chars = text.chars().count();
    let prev_display = app
        .messages
        .last()
        .filter(|m| app.streaming && m.role == "assistant")
        .map(|m| m.text.clone());
    // Session-Log nicht bei jedem Micro-Update fluten (nur Sprünge / Erstes).
    let log_partial = match prev_display.as_deref() {
        None => true,
        Some(prev) if prev == display.as_str() => false,
        Some(prev) => display.chars().count().abs_diff(prev.chars().count()) >= 96 || chars < 48,
    };

    if app.streaming {
        if let Some(last) = app.messages.last_mut() {
            if last.role == "assistant" {
                last.text = display.clone();
                if log_partial {
                    session_log::append_chat(
                        "assistant_partial",
                        &display,
                        Some(serde_json::json!({
                            "streaming": true,
                            "chars": chars,
                        })),
                    );
                }
                return;
            }
        }
    }
    app.messages.push(ChatMessage {
        role: "assistant",
        text: display.clone(),
    });
    app.streaming = true;
    session_log::append_chat(
        "assistant_partial",
        &display,
        Some(serde_json::json!({
            "streaming": true,
            "first": true,
            "chars": chars,
        })),
    );
}

/// Erfolgreiches Turn-Ende: Finaltext setzen, Continuity markieren.
pub fn finish_turn_ok(app: &mut ChatApp, text: &str) {
    // Final: voller Text (kein Stream-Truncate); ggf. laufende Bubble ersetzen.
    if app.streaming {
        if let Some(last) = app.messages.last_mut() {
            if last.role == "assistant" {
                last.text = text.to_string();
            } else {
                app.messages.push(ChatMessage {
                    role: "assistant",
                    text: text.to_string(),
                });
            }
        } else {
            app.messages.push(ChatMessage {
                role: "assistant",
                text: text.to_string(),
            });
        }
    } else {
        app.messages.push(ChatMessage {
            role: "assistant",
            text: text.to_string(),
        });
    }
    app.streaming = false;
    app.running = false;
    app.status = "bereit".to_string();
    super::app::mark_turn_succeeded(app);
    session_log::append_chat(
        "assistant",
        text,
        Some(serde_json::json!({ "final": true, "status": "ok" })),
    );
}

/// Soft-Cancel: Partial bleibt sichtbar; kein Continuity-Erfolg.
pub fn finish_turn_cancelled(app: &mut ChatApp) {
    app.streaming = false;
    app.running = false;
    app.status = "abgebrochen".to_string();
    super::app::cancel_inflight_tools(app);
    let text = "Turn abgebrochen (ESC). Konversation bleibt fortsetzbar, sofern zuvor erfolgreich."
        .to_string();
    app.messages.push(ChatMessage {
        role: "system",
        text: text.clone(),
    });
    session_log::append_chat(
        "system",
        &text,
        Some(serde_json::json!({ "status": "cancelled" })),
    );
}

pub fn finish_turn_err(app: &mut ChatApp, error: &str) {
    app.streaming = false;
    app.running = false;
    app.status = "fehler".to_string();
    // Partial ggf. stehen lassen; Fehler als Systemzeile.
    let text = format!("Fehler: {error}");
    app.messages.push(ChatMessage {
        role: "system",
        text: text.clone(),
    });
    session_log::append_chat(
        "system",
        &text,
        Some(serde_json::json!({ "status": "error", "error": error })),
    );
}

#[cfg(any(feature = "tui", test))]
pub fn dry_run_reply(prompt: &str) -> String {
    format!("DRY_RUN: {prompt}")
}

/// Zerlegt Dry-Run-Antwort in Chunks für simuliertes Streaming (testbar).
#[cfg(any(feature = "tui", test))]
pub fn dry_run_chunks(prompt: &str) -> Vec<String> {
    let full = dry_run_reply(prompt);
    let mut out = Vec::new();
    let mut acc = String::new();
    for piece in full.split_inclusive(|c: char| c.is_whitespace()) {
        acc.push_str(piece);
        out.push(acc.clone());
    }
    if out.is_empty() {
        out.push(full);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::app::{session_turn_kind, SessionTurnKind};
    use super::*;

    #[test]
    fn split_stoerung_note_trennt_prefix() {
        let (n, body) = split_stoerung_note(
            "Stoerung: Kontingent auf acct-1 — umgeschaltet auf acct-2. Session-Log: /tmp/x.log\n\nHallo",
        );
        assert!(n.unwrap().contains("acct-2"));
        assert_eq!(body, "Hallo");
        assert!(split_stoerung_note("nur text").0.is_none());
    }

    #[test]
    fn stream_display_kuerzt_langes_cot() {
        let long = "ä".repeat(STREAM_DISPLAY_MAX_CHARS + 50);
        let shown = stream_display_text(&long);
        assert!(shown.starts_with("…(+50 Zeichen)\n"));
        assert!(shown.chars().count() < long.chars().count());
        assert_eq!(
            stream_display_text("kurz"),
            "kurz",
            "kurze Partials unverändert"
        );
    }

    #[test]
    fn stream_routing_fresh_vs_continue() {
        // Chat wählt dieselbe Pool-API-Familie wie Slice 1, nur *_streaming.
        assert_eq!(
            session_turn_kind(false, false),
            SessionTurnKind::Fresh,
            "Fresh → query_fresh_streaming"
        );
        assert_eq!(
            session_turn_kind(true, false),
            SessionTurnKind::Continue,
            "Continue → query_continue_streaming"
        );
    }

    #[test]
    fn dry_run_echo_prefix() {
        assert_eq!(dry_run_reply("ping"), "DRY_RUN: ping");
    }

    #[test]
    fn dry_run_chunks_sind_wachsende_prefixe() {
        let chunks = dry_run_chunks("hi");
        assert!(!chunks.is_empty());
        assert_eq!(chunks.last().unwrap(), "DRY_RUN: hi");
        for w in chunks.windows(2) {
            assert!(
                w[1].starts_with(&w[0]),
                "chunks must be growing prefixes: {} -> {}",
                w[0],
                w[1]
            );
        }
    }
}
