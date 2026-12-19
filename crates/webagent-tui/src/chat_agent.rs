//! Pi-artiger Coding-Agent-Loop fuer `webagent chat`.
//!
//! Brain liefert `WEBAGENT_INFERENCE/1`-Tool-Calls; lokal laufen die vier
//! Managed Tools (read/bash/edit/write). Kein AgentController / webagent/1.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;

use serde_json::{json, Value};
use webagent_api::browser_inference::{
    frame_prompt_with_tools, looks_like_tool_payload, parse_tool_response,
};
use webagent_core::inference_types::{
    BrowserTool, BrowserToolCall, BrowserToolChoice, TOOL_ENVELOPE,
};
use webagent_core::tool_runner::{format_tool_result_for_prompt, ManagedToolRunner, ToolRunResult};
use webagent_core::tools::{ManagedTool, ToolInvocation};

use crate::chat_tui::{SessionTurnKind, ToolPhase, TurnEvent};
use crate::repl::{PersistentQueryPool, TURN_CANCELLED};

/// Maximale Brain↔Tool-Runden pro Nutzerprompt.
///
/// Anhebung 12 -> 50, konsistent zum Launcher-Loop in
/// `webagent_api::agent_tools::DEFAULT_MAX_ROUNDS` (T-1062 Live-Smoke).
pub const DEFAULT_MAX_ROUNDS: usize = 50;

/// Die vier Pi-ähnlichen Werkzeuge als Browser-Tool-Schemas.
pub fn managed_browser_tools() -> Vec<BrowserTool> {
    vec![
        BrowserTool {
            name: "read".to_string(),
            description: Some("Read a UTF-8 text file relative to the workspace.".into()),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Relative file path" }
                },
                "required": ["path"]
            }),
        },
        BrowserTool {
            name: "bash".to_string(),
            description: Some("Run a shell command in the workspace.".into()),
            parameters: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" },
                    "timeout": { "type": "number", "description": "Timeout in seconds" }
                },
                "required": ["command"]
            }),
        },
        BrowserTool {
            name: "edit".to_string(),
            description: Some(
                "Replace exactly one unique occurrence of old_string/oldText with new_string/newText."
                    .into(),
            ),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "old_string": { "type": "string" },
                    "new_string": { "type": "string" },
                    "oldText": { "type": "string" },
                    "newText": { "type": "string" }
                },
                "required": ["path"]
            }),
        },
        BrowserTool {
            name: "write".to_string(),
            description: Some("Create a new file (fails if it already exists).".into()),
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["path", "content"]
            }),
        },
    ]
}

/// Mappt einen Inference-Tool-Call auf eine [`ToolInvocation`].
pub fn invocation_from_tool_call(call: &BrowserToolCall) -> Result<ToolInvocation, String> {
    let tool = match call.name.as_str() {
        "read" => ManagedTool::Read,
        "bash" => ManagedTool::Bash,
        "edit" => ManagedTool::Edit,
        "write" => ManagedTool::Write,
        other => return Err(format!("unbekanntes Tool '{other}'")),
    };
    let args = &call.arguments;
    let path = string_arg(args, &["path"]);
    let command = string_arg(args, &["command"]);
    let content = string_arg(args, &["content"]);
    let old_string = string_arg(args, &["old_string", "oldText", "old_text"]);
    let new_string = string_arg(args, &["new_string", "newText", "new_text"]);
    let timeout_seconds = number_arg(args, &["timeout", "timeout_seconds"]).unwrap_or(30.0);
    Ok(ToolInvocation {
        tool,
        id: call.id.clone(),
        command,
        path,
        old_string,
        new_string,
        content,
        timeout_seconds,
    })
}

fn string_arg(args: &Value, keys: &[&str]) -> Option<String> {
    let obj = args.as_object()?;
    for key in keys {
        if let Some(Value::String(s)) = obj.get(*key) {
            return Some(s.clone());
        }
    }
    None
}

fn number_arg(args: &Value, keys: &[&str]) -> Option<f64> {
    let obj = args.as_object()?;
    for key in keys {
        match obj.get(*key) {
            Some(Value::Number(n)) => return n.as_f64(),
            Some(Value::String(s)) => {
                if let Ok(v) = s.trim().parse::<f64>() {
                    return Some(v);
                }
            }
            _ => {}
        }
    }
    None
}

fn emit_tool(tx: &mpsc::Sender<TurnEvent>, id: &str, name: &str, phase: ToolPhase, detail: &str) {
    let _ = tx.send(TurnEvent::Tool {
        id: id.to_string(),
        name: name.to_string(),
        phase,
        detail: detail.to_string(),
    });
}

/// Folge-Prompt nach lokal ausgeführten Tools — ohne erneuten Tool-/System-
/// Rahmen. Der WEBAGENT_INFERENCE-Vertrag steht schon im ersten Fresh-Prompt
/// der Provider-Konversation; Wiederholen bläht den Composer auf und kostet Tokens.
pub fn tool_results_follow_up(result_blocks: &[String]) -> String {
    format!(
        "Die lokalen Werkzeuge wurden ausgefuehrt. Setze die Aufgabe anhand dieser Ergebnisse fort. Wenn du fertig bist, antworte normal ohne Maschinenumschlag. Weitere Tools: derselbe Umschlag wie zuvor — aber jede id muss neu und eindeutig sein (nie eine schon genutzte id wie call_1 wiederverwenden; weiterzaehlen: call_2, call_3, …).\n\n{}",
        result_blocks.join("\n\n")
    )
}

/// Ein Nutzerprompt: ggf. mehrere Brain-Turns mit lokalem Tool-Loop.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_agent_turn(
    pool: &PersistentQueryPool,
    brain: &str,
    user_prompt: &str,
    kind: SessionTurnKind,
    runner: &mut ManagedToolRunner,
    tools: &[BrowserTool],
    max_rounds: usize,
    cancel: Arc<AtomicBool>,
    events: &mpsc::Sender<TurnEvent>,
) -> Result<String, String> {
    let choice = BrowserToolChoice::Auto;
    // Tool-Schemas + Umschlag-Anweisung nur einmal: erster Prompt der
    // Provider-Konversation (Fresh / nach Ctrl+N). Continue und Tool-Results
    // verlassen sich auf den Chat-Verlauf.
    let mut prompt = if matches!(kind, SessionTurnKind::Fresh) {
        frame_prompt_with_tools(user_prompt, tools, &choice)?
    } else {
        user_prompt.to_string()
    };
    let mut turn_kind = kind;

    for _round in 0..max_rounds {
        if cancel.load(Ordering::SeqCst) {
            return Err(TURN_CANCELLED.to_string());
        }

        let (partial_tx, partial_rx) = mpsc::channel::<String>();
        let events_partial = events.clone();
        let cancel_watch = Arc::clone(&cancel);
        std::thread::spawn(move || {
            let mut last_emit = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(1))
                .unwrap_or_else(std::time::Instant::now);
            let mut last_chars = 0usize;
            while let Ok(partial) = partial_rx.recv() {
                if cancel_watch.load(Ordering::SeqCst) {
                    break;
                }
                // Kein Envelope / nacktes tool_calls-JSON in die UI — sonst CoT+JSON-Spam.
                if looks_like_tool_payload(&partial) || partial.contains(TOOL_ENVELOPE) {
                    continue;
                }
                let chars = partial.chars().count();
                let grown = chars.saturating_sub(last_chars) >= 48;
                let due = last_emit.elapsed() >= std::time::Duration::from_millis(120);
                if !grown && !due && last_chars > 0 {
                    continue;
                }
                let display = crate::chat_tui::stream_display_text(&partial);
                if events_partial.send(TurnEvent::Partial(display)).is_err() {
                    break;
                }
                last_emit = std::time::Instant::now();
                last_chars = chars;
            }
        });

        let raw = match turn_kind {
            SessionTurnKind::Fresh => {
                pool.query_fresh_streaming(brain, &prompt, partial_tx, Arc::clone(&cancel))
            }
            SessionTurnKind::Continue => {
                pool.query_continue_streaming(brain, &prompt, partial_tx, Arc::clone(&cancel))
            }
        }?;

        if cancel.load(Ordering::SeqCst) {
            return Err(TURN_CANCELLED.to_string());
        }

        let parsed = parse_tool_response(&raw, tools, &choice)?;
        if parsed.tool_calls.is_empty() {
            let text = parsed.text.unwrap_or(raw).trim().to_string();
            return Ok(text);
        }

        // CoT-Bubble durch kurze Tool-Hinweiszeile ersetzen (kein Reasoning-Spam).
        let _ = events.send(TurnEvent::Partial(format!(
            "→ {} Tool-Aufruf(e)…",
            parsed.tool_calls.len()
        )));

        // Folge-Turns derselben Nutzeranfrage: Provider-Chat fortsetzen.
        turn_kind = SessionTurnKind::Continue;

        let mut result_blocks = Vec::with_capacity(parsed.tool_calls.len());
        for call in &parsed.tool_calls {
            if cancel.load(Ordering::SeqCst) {
                return Err(TURN_CANCELLED.to_string());
            }
            emit_tool(events, &call.id, &call.name, ToolPhase::Pending, "");
            let inv = match invocation_from_tool_call(call) {
                Ok(inv) => inv,
                Err(err) => {
                    emit_tool(events, &call.id, &call.name, ToolPhase::Failed, &err);
                    result_blocks.push(format_tool_result_for_prompt(
                        &call.id,
                        &format!("tool_error: {err}"),
                    ));
                    continue;
                }
            };
            let detail_pending = match inv.tool {
                ManagedTool::Bash => inv.command.clone().unwrap_or_default(),
                _ => inv.path.clone().unwrap_or_default(),
            };
            emit_tool(
                events,
                &call.id,
                &call.name,
                ToolPhase::Running,
                &detail_pending,
            );
            let ToolRunResult {
                id: result_id,
                ok,
                observation,
                detail,
                ..
            } = runner.run(&inv);
            emit_tool(
                events,
                &result_id,
                &call.name,
                if ok {
                    ToolPhase::Succeeded
                } else {
                    ToolPhase::Failed
                },
                &detail,
            );
            // Effektive id (nach Remap) zurückmelden — nicht die ggf. kollidierende Roh-id.
            result_blocks.push(format_tool_result_for_prompt(&result_id, &observation));
        }

        prompt = tool_results_follow_up(&result_blocks);
    }

    Err(format!(
        "Agent-Loop: max_rounds={max_rounds} erreicht ohne Textabschluss"
    ))
}

/// Unit-testbarer Kern: Parse → Invocation → Runner (ohne Browser).
pub fn execute_parsed_calls_for_test(
    runner: &mut ManagedToolRunner,
    raw: &str,
    tools: &[BrowserTool],
) -> Result<(Option<String>, Vec<ToolRunResult>), String> {
    let parsed = parse_tool_response(raw, tools, &BrowserToolChoice::Auto)?;
    if parsed.tool_calls.is_empty() {
        return Ok((parsed.text, Vec::new()));
    }
    let mut results = Vec::new();
    for call in &parsed.tool_calls {
        let inv = invocation_from_tool_call(call)?;
        results.push(runner.run(&inv));
    }
    Ok((None, results))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn tmp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "webagent-chat-agent-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn managed_tools_are_four() {
        let tools = managed_browser_tools();
        assert_eq!(tools.len(), 4);
        let names: Vec<_> = tools.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["read", "bash", "edit", "write"]);
    }

    #[test]
    fn frame_and_parse_text_answer() {
        let tools = managed_browser_tools();
        let framed = frame_prompt_with_tools("hi", &tools, &BrowserToolChoice::Auto).unwrap();
        assert!(framed.contains("[Client-Werkzeuge]"));
        let parsed = parse_tool_response("hello only", &tools, &BrowserToolChoice::Auto).unwrap();
        assert!(parsed.tool_calls.is_empty());
        assert_eq!(parsed.text.as_deref(), Some("hello only"));
    }

    #[test]
    fn parse_and_run_write_read_envelope() {
        let root = tmp();
        let mut runner = ManagedToolRunner::new_in(&root);
        let tools = managed_browser_tools();
        let envelope = format!(
            "{}\n{}",
            webagent_core::inference_types::TOOL_ENVELOPE,
            r#"{"tool_calls":[{"id":"call_1","name":"write","arguments":{"path":"x.txt","content":"pi-agent\n"}}]}"#
        );
        let (text, results) =
            execute_parsed_calls_for_test(&mut runner, &envelope, &tools).unwrap();
        assert!(text.is_none());
        assert_eq!(results.len(), 1);
        assert!(results[0].ok, "{}", results[0].observation);
        let read_env = format!(
            "{}\n{}",
            webagent_core::inference_types::TOOL_ENVELOPE,
            r#"{"tool_calls":[{"id":"call_2","name":"read","arguments":{"path":"x.txt"}}]}"#
        );
        let (_, reads) = execute_parsed_calls_for_test(&mut runner, &read_env, &tools).unwrap();
        assert_eq!(reads[0].observation, "pi-agent\n");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn invocation_accepts_pi_old_text_aliases() {
        let call = BrowserToolCall {
            id: "c1".into(),
            name: "edit".into(),
            arguments: json!({
                "path": "a.txt",
                "oldText": "a",
                "newText": "b"
            }),
        };
        let inv = invocation_from_tool_call(&call).unwrap();
        assert_eq!(inv.old_string.as_deref(), Some("a"));
        assert_eq!(inv.new_string.as_deref(), Some("b"));
    }

    #[test]
    fn tool_envelope_marker_stable() {
        assert_eq!(TOOL_ENVELOPE, "WEBAGENT_INFERENCE/1");
    }

    #[test]
    fn tool_follow_up_omits_system_tool_frame() {
        let follow = tool_results_follow_up(&[
            "[Client-Werkzeug-Ergebnis] [tool_call_id: call_1]\nok".into(),
        ]);
        assert!(follow.contains("call_1"));
        assert!(
            !follow.contains("[Client-Werkzeuge]"),
            "Folge-Prompt darf Tool-Schemas nicht erneut einbetten"
        );
        assert!(!follow.contains(TOOL_ENVELOPE));
        assert!(!follow.contains("Markdown-Codeblock"));
        assert!(
            follow.contains("jede id muss neu"),
            "Folge-Prompt muss vor id-Wiederverwendung warnen"
        );
    }
}
