//! Managed-Tool-Loop fuer Launcher-Agenten (T-1061).
//!
//! Gleiche vier Pi-Tools wie `webagent chat`, plus optional Custom-Tools
//! (z. B. Orchestrator-`message_agent`) ueber einen Callback — ohne Dependency
//! auf `webagent-tui`.

use serde_json::{json, Value};
use webagent_core::inference_types::{BrowserTool, BrowserToolCall, BrowserToolChoice};
use webagent_core::tool_runner::{format_tool_result_for_prompt, ManagedToolRunner, ToolRunResult};
use webagent_core::tools::{ManagedTool, ToolInvocation};

use crate::browser_inference::{frame_prompt_with_tools, parse_tool_response};
use crate::relay;

/// Maximale Brain↔Tool-Runden pro Nutzerprompt (Worker).
pub const DEFAULT_MAX_ROUNDS: usize = 20;

/// Teamleiter: autoresearch + viele message_agent-Hops inkl. Nachbesserung.
pub const ORCHESTRATOR_MAX_ROUNDS: usize = 48;

/// Wo Datei-Tools arbeiten duerfen: Haupt-Repo und dessen registrierte
/// Git-Worktrees (plus `WEBAGENT_EXTRA_ROOTS`). Bewusst als Text im Tool-Schema,
/// damit das Brain gar nicht erst auf die Idee kommt, per Shell zu kopieren.
const ROOTS_HINT: &str =
    "Allowed roots: the main repository and its registered git worktrees (absolute paths inside them are fine).";

/// Die vier Pi-ähnlichen Werkzeuge als Browser-Tool-Schemas.
pub fn managed_browser_tools() -> Vec<BrowserTool> {
    vec![
        BrowserTool {
            name: "read".to_string(),
            description: Some(format!("Read a UTF-8 text file. {ROOTS_HINT}")),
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
            description: Some(format!(
                "Replace exactly one unique occurrence of old_string/oldText with new_string/newText. {ROOTS_HINT}"
            )),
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
            description: Some(format!(
                "Create a new file (fails if it already exists). {ROOTS_HINT}"
            )),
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

/// Startet `webagent autoresearch-self` (Hintergrund, wie Launcher „start evolving“).
pub fn start_autoresearch_self_tool() -> BrowserTool {
    BrowserTool {
        name: "start_autoresearch_self".to_string(),
        description: Some(
            "Spawn autoresearch-self: multi-brain idea alignment (suggestions, ranking, consensus); \
no --implement. Pair with autoresearch_history before delegating Top-1 to coder."
                .into(),
        ),
        parameters: json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        }),
    }
}

/// Liest Wiki-Historie der self-research Läufe; optional warten auf neuen Abschluss.
pub fn autoresearch_history_tool() -> BrowserTool {
    BrowserTool {
        name: "autoresearch_history".to_string(),
        description: Some(
            "Read autoresearch-self results from local wiki history (newest first). \
Optional wait_seconds: poll until a run newer than the last start_autoresearch_self finishes."
                .into(),
        ),
        parameters: json!({
            "type": "object",
            "properties": {
                "wait_seconds": {
                    "type": "number",
                    "description": "Max seconds to poll for a new completed run (0 = immediate snapshot)"
                }
            },
            "additionalProperties": false
        }),
    }
}

/// Schema fuer Orchestrator→Worker-Dispatch.
pub fn message_agent_tool() -> BrowserTool {
    BrowserTool {
        name: "message_agent".to_string(),
        description: Some(
            "Send a task/message to another agent by name and wait for their reply. Use for delegation."
                .into(),
        ),
        parameters: json!({
            "type": "object",
            "properties": {
                "agent": { "type": "string", "description": "Target agent name" },
                "text": { "type": "string", "description": "Message / task for the agent" }
            },
            "required": ["agent", "text"]
        }),
    }
}

/// Mappt einen Inference-Tool-Call auf eine [`ToolInvocation`].
pub fn invocation_from_tool_call(call: &BrowserToolCall) -> Result<ToolInvocation, String> {
    let tool = match call.name.as_str() {
        "read" => ManagedTool::Read,
        "bash" => ManagedTool::Bash,
        "edit" => ManagedTool::Edit,
        "write" => ManagedTool::Write,
        other => return Err(format!("unbekanntes Managed-Tool '{other}'")),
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

/// Folge-Prompt nach lokal ausgeführten Tools.
pub fn tool_results_follow_up(result_blocks: &[String]) -> String {
    format!(
        "Die lokalen Werkzeuge wurden ausgefuehrt. Setze die URSPRUENGLICHE Nutzeraufgabe \
anhand dieser Ergebnisse fort — keine Rueckfragen, was die Aufgabe war. \
Die Client-Werkzeuge stehen weiter zur Verfuegung (u. a. autoresearch_history, message_agent, \
read/bash/edit/write) — behaupte nicht, sie fehlten. \
Wenn du Orchestrator/Teamleiter bist: zuerst letzten Worker-Output gegen DoD pruefen (Freigabe \
oder Nachbesserung per message_agent). Nach start_autoresearch_self als Naechstes \
autoresearch_history mit wait_seconds aufrufen. Danach Coder→Reviewer; nach REVIEW_OK \
github_pfleger und dokumentator parallel. Wenn die Pipeline sauber durch ist: normale Textantwort \
als Zusammenfassung fuer den Nutzer (Top-1, Coder, Review, GitHub-Tag/Asset, Docs) — ohne Tool-Umschlag. \
Weitere Tools: derselbe Umschlag \
wie zuvor — aber jede id muss neu und eindeutig sein (nie eine schon genutzte id wie call_1 \
wiederverwenden; weiterzaehlen: call_2, call_3, …).\n\n{}",
        result_blocks.join("\n\n")
    )
}

/// Ergebnis eines Managed-Turns (ggf. mit Custom-Tool-Delegationen).
#[derive(Debug, Clone, Default)]
pub struct ManagedTurnResult {
    pub reply: String,
    pub tools_used: Vec<String>,
    /// Beobachtungen aus Custom-Tools (z. B. Worker-Antworten).
    pub custom_observations: Vec<String>,
    /// Letzte Provider-Thread-URL (Kontext für den nächsten Nutzerturn).
    pub session_url: Option<String>,
}

/// Managed-Turn ohne Custom-Tools (Worker / Direktchat).
pub fn run_managed_tool_turn_plain(
    brain: &str,
    user_prompt: &str,
    headless: bool,
    tools: &[BrowserTool],
    max_rounds: usize,
) -> Result<ManagedTurnResult, String> {
    run_managed_tool_turn_with_session(
        brain,
        user_prompt,
        headless,
        tools,
        max_rounds,
        None,
        Option::<&mut fn(&BrowserToolCall) -> Result<String, String>>::None,
    )
}

/// Wie [`run_managed_tool_turn_plain`], mit gespeicherter Provider-Session-URL.
pub fn run_managed_tool_turn_plain_with_session(
    brain: &str,
    user_prompt: &str,
    headless: bool,
    tools: &[BrowserTool],
    max_rounds: usize,
    resume_url: Option<&str>,
) -> Result<ManagedTurnResult, String> {
    run_managed_tool_turn_with_session(
        brain,
        user_prompt,
        headless,
        tools,
        max_rounds,
        resume_url,
        Option::<&mut fn(&BrowserToolCall) -> Result<String, String>>::None,
    )
}

/// Ein Nutzerprompt: ggf. mehrere Brain-Turns mit lokalem Tool-Loop.
pub fn run_managed_tool_turn<F>(
    brain: &str,
    user_prompt: &str,
    headless: bool,
    tools: &[BrowserTool],
    max_rounds: usize,
    custom: Option<&mut F>,
) -> Result<ManagedTurnResult, String>
where
    F: FnMut(&BrowserToolCall) -> Result<String, String>,
{
    run_managed_tool_turn_with_session(
        brain,
        user_prompt,
        headless,
        tools,
        max_rounds,
        None,
        custom,
    )
}

/// Rahmt einen Inhalt so, dass der *gesendete* Prompt (Inhalt + Framing)
/// die gemessene Composer-Grenze des Brains nie ueberschreitet (T-1065).
///
/// Bisher wurde nur der Nutzertext vor dem Framing gekappt — das Framing
/// (Tool-Schemas + Umschlag-Erklaerung) kam obendrauf, und Folge-Prompts mit
/// Tool-Ergebnissen sprengten die Grenze erst recht: `acceptance_agent`
/// (chatgpt, Grenze 8.000) scheiterte mit `prompt_zu_lang` bei 11.989
/// Zeichen, obwohl der Nutzertext allein unter dem Cap lag. Jetzt wird das
/// Framing mitgemessen; ueberlanger Inhalt wird kopf-/endeschoenend gekuerzt
/// (Anfang und Ende bleiben, die Mitte faellt weg), statt den Turn hart
/// abzubrechen.
fn frame_within_budget(
    brain: &str,
    content: &str,
    tools: &[BrowserTool],
    choice: &BrowserToolChoice,
) -> Result<String, String> {
    let limit = webagent_core::config::max_prompt_chars_for(brain);
    let framed = frame_prompt_with_tools(content, tools, choice)?;
    if framed.chars().count() <= limit {
        return Ok(framed);
    }
    // Das Framing haengt nur einen festen Suffix an; sein Umfang ist exakt
    // der geframte leere Inhalt. Was darueber hinaus nicht ins Budget passt,
    // muss der Inhalt hergeben.
    let overhead = frame_prompt_with_tools("", tools, choice)?.chars().count();
    let allowed = limit.saturating_sub(overhead);
    if allowed < 200 {
        return Err(format!(
            "Werkzeug-Framing allein ist {overhead} Zeichen lang und laesst nur {allowed} \
             Zeichen fuer den Inhalt (Composer-Grenze {brain}: {limit}) — Tools reduzieren"
        ));
    }
    let fitted = truncate_head_tail(content, allowed);
    let framed = frame_prompt_with_tools(&fitted, tools, choice)?;
    if framed.chars().count() <= limit {
        return Ok(framed);
    }
    // Sicherheitsnetz: sollte die Schaetzung je danebenliegen, hart auf die
    // Grenze kappen statt einen zu langen Prompt an den Relay-Guard zu geben.
    let excess = framed.chars().count() - limit;
    let shorter = truncate_head_tail(&fitted, fitted.chars().count().saturating_sub(excess));
    frame_prompt_with_tools(&shorter, tools, choice)
}

/// Kuerzt `content` auf hoechstens `allowed` Zeichen, indem die Mitte faellt:
/// der Anfang (Aufgabe/Anweisungen) und das Ende (juengste Ergebnisse bzw.
/// die urspruengliche Aufgabe in Folge-Prompts) bleiben erhalten.
fn truncate_head_tail(content: &str, allowed: usize) -> String {
    const MARKER: &str = "\n[... gekuerzt ...]\n";
    let total = content.chars().count();
    if total <= allowed {
        return content.to_string();
    }
    let avail = allowed.saturating_sub(MARKER.chars().count());
    let head = avail * 2 / 3;
    let tail = avail - head;
    let head_s: String = content.chars().take(head).collect();
    let tail_s: String = content.chars().skip(total - tail).collect();
    format!("{head_s}{MARKER}{tail_s}")
}

/// Tool-Loop mit Provider-Session-Fortsetzung (Grok-Bot-Kontext).
pub fn run_managed_tool_turn_with_session<F>(
    brain: &str,
    user_prompt: &str,
    headless: bool,
    tools: &[BrowserTool],
    max_rounds: usize,
    resume_url: Option<&str>,
    mut custom: Option<&mut F>,
) -> Result<ManagedTurnResult, String>
where
    F: FnMut(&BrowserToolCall) -> Result<String, String>,
{
    // Orchestrator: Custom-Tools Pflicht. Worker: mindestens ein Managed-Tool
    // (read/bash/…), sonst halluzinieren Web-Chats /home/user statt Windows-Repo.
    let require_tools = custom.is_some();
    let worker_needs_managed = custom.is_none()
        && tools
            .iter()
            .any(|t| matches!(t.name.as_str(), "read" | "bash" | "edit" | "write"));
    let force_tools = require_tools || worker_needs_managed;
    // T-1062-Harness: Composer-Grenze je Brain. Der Prompt (inkl. Tool-Ergebnisse
    // in Folgerunden) darf die Composer-Grenze nie ueberschreiten, sonst kuerzt
    // der Browser stillschweigend und der Turn scheitert mit Truncation.
    let safe_limit = webagent_core::config::max_prompt_chars_for(brain).min(6000);
    let user_prompt: String = user_prompt.chars().take(safe_limit).collect();
    let mut prompt = frame_within_budget(
        brain,
        &user_prompt,
        tools,
        if force_tools {
            &BrowserToolChoice::Required
        } else {
            &BrowserToolChoice::Auto
        },
    )?;
    let mut runner = ManagedToolRunner::new().map_err(|e| format!("Tool-Runner: {e}"))?;
    let mut tools_used: Vec<String> = Vec::new();
    let mut custom_observations = Vec::new();
    // Erste Runde: gespeicherte Agent-URL; Folge-Runden: dieselbe Thread-URL.
    let mut session_url = resume_url.map(str::to_string);

    for _round in 0..max_rounds {
        let used_managed = tools_used.iter().any(|n| is_managed_tool(n.as_str()));
        let choice = if require_tools || (worker_needs_managed && !used_managed) {
            BrowserToolChoice::Required
        } else {
            BrowserToolChoice::Auto
        };
        let outcome = relay::relay_agent_turn(brain, &prompt, headless, session_url.as_deref())
            .map_err(|e| e.to_string())?;
        if let Some(url) = outcome.session_url {
            session_url = Some(url);
        }
        let raw = outcome.text;

        let parsed = match parse_tool_response(&raw, tools, &choice) {
            Ok(p) => p,
            Err(err) if require_tools && !custom_observations.is_empty() => {
                let obs = custom_observations.join("\n").to_ascii_lowercase();
                let has_gh = obs.contains("github_pfleger") || obs.contains("agent github");
                let has_doc = obs.contains("dokumentator");
                let text = raw.trim().to_string();
                if has_gh && has_doc && !text.is_empty() {
                    return Ok(ManagedTurnResult {
                        reply: text,
                        tools_used,
                        custom_observations,
                        session_url,
                    });
                }
                prompt = frame_within_budget(
                    brain,
                    &format!(
                        "Noch nicht fertig (github_pfleger und dokumentator fehlen oder Text ohne \
Client-Werkzeuge). Bitte weiter per message_agent im WEBAGENT_INFERENCE/1-Umschlag \
(WebAgent-Harness, lokal ausgefuehrt). Fehler: {err}\n\
Bisher:\n{}\n---\n{user_prompt}",
                        custom_observations.join("\n\n")
                    ),
                    tools,
                    &BrowserToolChoice::Required,
                )?;
                continue;
            }
            Err(err) if require_tools => {
                prompt = frame_within_budget(
                    brain,
                    &format!(
                        "WebAgent-Harness: antworte mit einem WEBAGENT_INFERENCE/1-Umschlag \
(message_agent oder autoresearch_history). Das ist Text fuer den lokalen Interpreter, \
kein natives Chat-Tool. Reiner Text ohne Umschlag ist ungueltig.\n\
Fehler: {err}\n\n---\nUrspruengliche Nutzeraufgabe:\n{}",
                        user_prompt.chars().take(safe_limit).collect::<String>()
                    ),
                    tools,
                    &BrowserToolChoice::Required,
                )?;
                continue;
            }
            Err(err) if worker_needs_managed && !used_managed => {
                prompt = frame_within_budget(
                    brain,
                    &format!(
                        "WebAgent-Harness: Workspace liegt auf dem Windows-Rechner des Nutzers. \
Schreib read/bash/edit/write als WEBAGENT_INFERENCE/1-Textumschlag — der Interpreter \
fuehrt ihn lokal aus. Native Web-Chat-Tools und /home/user greifen dort nicht.\n\
Fehler: {err}\n\n---\nUrspruengliche Nutzeraufgabe:\n{}",
                        user_prompt.chars().take(safe_limit).collect::<String>()
                    ),
                    tools,
                    &BrowserToolChoice::Required,
                )?;
                continue;
            }
            Err(err) => return Err(err),
        };
        if parsed.tool_calls.is_empty() {
            let text = parsed.text.unwrap_or(raw).trim().to_string();
            if require_tools {
                let obs = custom_observations.join("\n").to_ascii_lowercase();
                let has_gh = obs.contains("github_pfleger") || obs.contains("agent github");
                let has_doc = obs.contains("dokumentator");
                if custom_observations.is_empty() || !(has_gh && has_doc) {
                    prompt = frame_within_budget(
                        brain,
                        &format!(
                            "Pipeline fortsetzen: message_agent im WEBAGENT_INFERENCE/1-Umschlag \
(Coder→Reviewer→nach REVIEW_OK parallel github_pfleger und dokumentator). Harness fuehrt \
lokal aus — keine Text-only Antwort vor Abschluss.\n\
Bisherige Beobachtungen:\n{}\n---\n{user_prompt}",
                            custom_observations.join("\n\n")
                        ),
                        tools,
                        &BrowserToolChoice::Required,
                    )?;
                    continue;
                }
            } else if worker_needs_managed && !used_managed {
                prompt = frame_within_budget(
                    brain,
                    &format!(
                        "Bevor du Text schliesst: mindestens ein Managed-Tool \
(read/bash/edit/write) als WEBAGENT_INFERENCE/1-Umschlag. WebAgent-Harness fuehrt ihn im \
lokalen Windows-Git-Repo aus — nicht /home/user, nicht die nativen Chat-Tools.\n\n\
---\nUrspruengliche Nutzeraufgabe:\n{}",
                        user_prompt.chars().take(safe_limit).collect::<String>()
                    ),
                    tools,
                    &BrowserToolChoice::Required,
                )?;
                continue;
            }
            return Ok(ManagedTurnResult {
                reply: text,
                tools_used,
                custom_observations,
                session_url,
            });
        }

        let mut result_blocks = Vec::with_capacity(parsed.tool_calls.len());
        for call in &parsed.tool_calls {
            if !tools_used.iter().any(|n| n == &call.name) {
                tools_used.push(call.name.clone());
            }
            if is_managed_tool(&call.name) {
                let inv = match invocation_from_tool_call(call) {
                    Ok(inv) => inv,
                    Err(err) => {
                        result_blocks.push(format_tool_result_for_prompt(
                            &call.id,
                            &format!("tool_error: {err}"),
                        ));
                        continue;
                    }
                };
                let ToolRunResult {
                    id: result_id,
                    observation,
                    ..
                } = runner.run(&inv);
                result_blocks.push(format_tool_result_for_prompt(&result_id, &observation));
            } else if let Some(handler) = custom.as_mut() {
                match handler(call) {
                    Ok(obs) => {
                        custom_observations.push(obs.clone());
                        result_blocks.push(format_tool_result_for_prompt(&call.id, &obs));
                    }
                    Err(err) => {
                        result_blocks.push(format_tool_result_for_prompt(
                            &call.id,
                            &format!("tool_error: {err}"),
                        ));
                    }
                }
            } else {
                result_blocks.push(format_tool_result_for_prompt(
                    &call.id,
                    &format!("tool_error: unbekanntes Tool '{}'", call.name),
                ));
            }
        }
        // Nutzerauftrag mitschleifen — sonst „weiss ich nicht, was die Aufgabe war“.
        // Tools erneut framen: sonst glaubt das Modell, nur das letzte Ergebnis
        // zu haben und keine weiteren Tools (message_agent / history) mehr.
        let follow = tool_results_follow_up(&result_blocks);
        let clipped: String = user_prompt.chars().take(safe_limit).collect();
        let continued = format!("{follow}\n\n---\nUrspruengliche Nutzeraufgabe:\n{clipped}");
        let used_managed_now = tools_used.iter().any(|n| is_managed_tool(n.as_str()));
        let next_choice = if require_tools || (worker_needs_managed && !used_managed_now) {
            BrowserToolChoice::Required
        } else {
            BrowserToolChoice::Auto
        };
        prompt = frame_within_budget(brain, &continued, tools, &next_choice)?;
    }

    if require_tools && !custom_observations.is_empty() {
        let summary = format!(
            "Agent-Loop: max_rounds={max_rounds} erreicht. Stand aus Worker-Antworten:\n\n{}",
            custom_observations.join("\n\n---\n\n")
        );
        return Ok(ManagedTurnResult {
            reply: summary,
            tools_used,
            custom_observations,
            session_url,
        });
    }
    Err(format!(
        "Agent-Loop: max_rounds={max_rounds} erreicht ohne Textabschluss"
    ))
}

fn is_managed_tool(name: &str) -> bool {
    matches!(name, "read" | "bash" | "edit" | "write")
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

pub fn autoresearch_history_wait_seconds(call: &BrowserToolCall) -> u64 {
    if call.name != "autoresearch_history" {
        return 0;
    }
    number_arg(&call.arguments, &["wait_seconds", "wait", "timeout"])
        .map(|n| n.clamp(0.0, 3600.0) as u64)
        .unwrap_or(0)
}

/// Extrahiert agent/text aus einem `message_agent`-Call.
pub fn parse_message_agent_args(call: &BrowserToolCall) -> Result<(String, String), String> {
    if call.name != "message_agent" {
        return Err(format!("erwartet message_agent, got {}", call.name));
    }
    let agent = string_arg(&call.arguments, &["agent", "name", "to"])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "message_agent: agent fehlt".to_string())?;
    let text = string_arg(&call.arguments, &["text", "message", "task"])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "message_agent: text fehlt".to_string())?;
    Ok((agent, text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};
    use webagent_core::inference_types::TOOL_ENVELOPE;

    fn tmp_workspace() -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("wa-agent-tools-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn managed_tools_include_four_names() {
        let names: Vec<_> = managed_browser_tools()
            .into_iter()
            .map(|t| t.name)
            .collect();
        assert_eq!(names, vec!["read", "bash", "edit", "write"]);
    }

    #[test]
    fn message_agent_tool_schema() {
        let t = message_agent_tool();
        assert_eq!(t.name, "message_agent");
        assert!(t.parameters.to_string().contains("agent"));
    }

    #[test]
    fn execute_write_via_envelope() {
        let root = tmp_workspace();
        let mut runner = ManagedToolRunner::new_in(&root);
        let tools = managed_browser_tools();
        let path = root.join("hello.txt").to_string_lossy().replace('\\', "/");
        // Relative path inside workspace.
        let raw = format!(
            "```text\n{TOOL_ENVELOPE}\n{{\"tool_calls\":[{{\"id\":\"call_1\",\"name\":\"write\",\"arguments\":{{\"path\":\"hello.txt\",\"content\":\"hi\"}}}}]}}\n```"
        );
        let (text, results) = execute_parsed_calls_for_test(&mut runner, &raw, &tools).unwrap();
        assert!(text.is_none());
        assert_eq!(results.len(), 1);
        assert!(results[0].ok, "{}", results[0].observation);
        let written = fs::read_to_string(root.join("hello.txt")).unwrap();
        assert_eq!(written, "hi");
        let _ = path;
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_message_agent_args_ok() {
        let call = BrowserToolCall {
            id: "call_9".into(),
            name: "message_agent".into(),
            arguments: json!({"agent": "coder-1", "text": "fix foo"}),
        };
        let (a, t) = parse_message_agent_args(&call).unwrap();
        assert_eq!(a, "coder-1");
        assert_eq!(t, "fix foo");
    }

    #[test]
    fn framed_prompt_fits_chatgpt_budget() {
        // T-1065: acceptance_agent/chatgpt scheiterte mit prompt_zu_lang
        // (11.989 > 8.000), weil das Framing nicht mitgezaehlt wurde.
        let tools = managed_browser_tools();
        let content = "x".repeat(30_000);
        let framed =
            frame_within_budget("chatgpt", &content, &tools, &BrowserToolChoice::Required).unwrap();
        let chars = framed.chars().count();
        assert!(
            chars <= 8_000,
            "geframmt {chars} Zeichen > chatgpt-Grenze 8000"
        );
        assert!(framed.contains("gekuerzt"), "Kuerzungsmarker fehlt");
        assert!(framed.contains("[Client-Werkzeuge]"), "Framing fehlt");
    }

    #[test]
    fn framed_prompt_fits_deepseek_budget() {
        let tools = managed_browser_tools();
        let content = "y".repeat(30_000);
        let framed =
            frame_within_budget("deepseek", &content, &tools, &BrowserToolChoice::Required)
                .unwrap();
        let chars = framed.chars().count();
        assert!(
            chars <= 12_000,
            "geframmt {chars} Zeichen > deepseek-Grenze 12000"
        );
    }

    #[test]
    fn short_prompt_stays_intact() {
        let tools = managed_browser_tools();
        let framed =
            frame_within_budget("chatgpt", "Aufgabe XY", &tools, &BrowserToolChoice::Auto).unwrap();
        assert!(
            framed.starts_with("Aufgabe XY"),
            "Kurzprompt wurde veraendert: {framed}"
        );
        assert!(
            !framed.contains("gekuerzt"),
            "Kurzprompt darf nicht gekuerzt werden"
        );
    }

    #[test]
    fn invocation_rejects_unknown() {
        let call = BrowserToolCall {
            id: "c".into(),
            name: "message_agent".into(),
            arguments: json!({}),
        };
        assert!(invocation_from_tool_call(&call).is_err());
    }
}
