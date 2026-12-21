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

/// Feste Anleitung fuer den Folge-Prompt nach lokal ausgefuehrten Tools.
fn tool_results_follow_up_intro() -> &'static str {
    tool_results_follow_up_intro_for(webagent_core::config::local_only_mode())
}

/// Reine Variantenwahl fuer Tests ohne Prozess-globalen Env-Zustand.
///
/// Im Local-only-Fall ist dies die Worker-Variante: Sie verspricht weder
/// `message_agent` noch einen Orchestrator-Cap.
fn tool_results_follow_up_intro_for(local_only: bool) -> &'static str {
    if local_only {
        return "Die lokalen Werkzeuge read/bash/edit/write wurden ausgefuehrt. Setze die \
URSPRUENGLICHE Nutzeraufgabe anhand dieser Ergebnisse fort — keine Rueckfragen, was die \
Aufgabe war. LOCAL-ONLY-MODUS: kein Autoresearch und keine Discovery neu starten; kein \
Remote-Zugriff, kein Merge, Tag, Release, Deployment, Publish oder PR; lokale Git-/Build-/\
Test-Aktionen nur im erlaubten Worktree. Netzwerkfaehige Cargo-Kommandos nur mit --offline; \
cargo fmt ist rein lokal und wird ohne --offline ausgefuehrt. Nutze nur die tatsaechlich \
angebotenen Werkzeuge; ein fehlgeschlagener Worker ist terminal und wird nicht erneut \
versucht. Weitere Tools: \
derselbe Umschlag wie zuvor, aber jede id muss neu und eindeutig sein (nie eine schon \
genutzte id wie call_1 wiederverwenden; weiterzaehlen: call_2, call_3, …).";
    }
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
wiederverwenden; weiterzaehlen: call_2, call_3, …)."
}

/// Rollen- und Toolset-bewusste Local-only-Anleitung.
fn tool_results_follow_up_intro_for_tools(local_only: bool, has_message_agent: bool) -> String {
    if !local_only {
        return tool_results_follow_up_intro_for(false).to_string();
    }
    if has_message_agent {
        return "Die lokalen Werkzeuge wurden ausgefuehrt. Setze die URSPRUENGLICHE \
Nutzeraufgabe anhand dieser Ergebnisse fort — keine Rueckfragen, was die Aufgabe war. \
LOCAL-ONLY-MODUS: kein Autoresearch und keine Discovery neu starten. Delegiere nur mit \
expliziten message_agent-Aufrufen; der Raw-Call-Cap betraegt hoechstens 8 Aufrufe. Kein \
Remote-Zugriff, kein Merge, Tag, Release, Deployment, Publish oder PR; lokale Git-/Build-/\
Test-Aktionen nur im erlaubten Worktree. Netzwerkfaehige Cargo-Kommandos nur mit --offline; \
cargo fmt ist rein lokal und wird ohne --offline ausgefuehrt. Ein fehlgeschlagener oder \
abgelehnter Worker ist terminal: nicht erneut delegieren; spaetere Aufrufe werden abgelehnt \
und getractet. Weitere Tools: derselbe Umschlag wie zuvor, aber jede id muss neu und eindeutig \
sein (nie eine schon genutzte id wie call_1 wiederverwenden; weiterzaehlen: call_2, call_3, …)."
            .to_string();
    }
    tool_results_follow_up_intro_for(true).to_string()
}

/// Folge-Prompt nach lokal ausgefuehrten Tools.
pub fn tool_results_follow_up(result_blocks: &[String]) -> String {
    format!(
        "{}\n\n{}",
        tool_results_follow_up_intro(),
        result_blocks.join("\n\n")
    )
}

/// Rahmt einen Inhalt so, dass der *gesendete* Prompt (Inhalt plus
/// Tool-Schema-Framing) die gemessene Composer-Grenze des Brains nicht
/// ueberschreitet.
///
/// Der Relay-Guard zaehlt den kompletten Prompt. Ein nur auf den Inhalt
/// angewandtes Cap reicht deshalb nicht: Tool-Schemas, Umschlag-Erklaerung
/// und akkumulierte Worker-Ausgaben gehoeren ebenfalls in das Budget.
/// Ueberlanger Inhalt wird kopf-/endeschonend gekuerzt, damit Aufgabe und
/// juengste Ergebnisse erhalten bleiben.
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

    // Das Framing ist ein fester Suffix; der Inhalt muss die Differenz zum
    // Composer-Limit abgeben.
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

    // Sicherheitsnetz: Die Abschaetzung darf nie einen Prompt oberhalb der
    // gemessenen Grenze an den Relay-Guard durchreichen. Wenn selbst der
    // exakte Inhalts-Cap nicht passt, wird fail-closed abgebrochen.
    Err(format!(
        "Prompt-Budget konnte nicht eingehalten werden: {}/{} Zeichen fuer {brain}",
        framed.chars().count(),
        limit
    ))
}

/// Kuerzt `content` auf hoechstens `allowed` Zeichen. Anfang und Ende bleiben
/// erhalten; die Mitte wird durch einen sichtbaren Marker ersetzt.
fn truncate_head_tail(content: &str, allowed: usize) -> String {
    const MARKER: &str = "\n[... gekuerzt ...]\n";
    let total = content.chars().count();
    if total <= allowed {
        return content.to_string();
    }
    if allowed == 0 {
        return String::new();
    }
    if allowed <= MARKER.chars().count() {
        return content.chars().take(allowed).collect();
    }
    let available = allowed - MARKER.chars().count();
    let head_len = available * 2 / 3;
    let tail_len = available - head_len;
    let head: String = content.chars().take(head_len).collect();
    let tail: String = content.chars().skip(total - tail_len).collect();
    format!("{head}{MARKER}{tail}")
}

/// Verteilt den dynamischen Prompt-Budget auf Originalaufgabe und
/// Werkzeugbeobachtungen. Beide erhalten mindestens Platz, sofern beide nicht
/// leer sind; ungenutzter Platz fliesst zuerst zur juengsten Beobachtung.
fn allocate_section_budgets(
    task_len: usize,
    observations_len: usize,
    available: usize,
) -> (usize, usize) {
    if task_len == 0 {
        return (0, observations_len.min(available));
    }
    if observations_len == 0 {
        return (task_len.min(available), 0);
    }
    if available == 0 {
        return (0, 0);
    }
    if available == 1 {
        return (1, 0);
    }

    let half = available / 2;
    let mut observations_budget = observations_len.min(half);
    let mut task_budget = task_len.min(available - observations_budget);
    let mut remaining = available - observations_budget - task_budget;

    let observation_extra = observations_len
        .saturating_sub(observations_budget)
        .min(remaining);
    observations_budget += observation_extra;
    remaining -= observation_extra;

    let task_extra = task_len.saturating_sub(task_budget).min(remaining);
    task_budget += task_extra;

    (task_budget, observations_budget)
}

/// Baut den Folge-Prompt nach Tool-Ergebnissen und rahmt die verfuegbaren
/// Client-Werkzeuge erneut. Ohne dieses Framing gehen die Tool-Schemata nach
/// der ersten Runde verloren und der Agent kann keine weiteren Tools nutzen.
///
/// Originalaufgabe und Beobachtungen werden getrennt budgetiert: Die Aufgabe
/// wird nie vorab blind gekuerzt und behält bei Kappung Kopf und Ende. Die
/// Beobachtungen behalten ebenfalls Kopf und Ende, sodass gerade der
/// juengste Worker-Output erhalten bleibt.
fn continued_prompt(
    brain: &str,
    result_blocks: &[String],
    user_prompt: &str,
    tools: &[BrowserTool],
    choice: &BrowserToolChoice,
) -> Result<String, String> {
    const OBSERVATIONS_HEADER: &str = "\n\n[AKTUELLE WERKZEUGERGEBNISSE]\n";
    const TASK_HEADER: &str = "\n\n---\nURSPRUENDLICHE NUTZERAUFGABE:\n";

    let limit = webagent_core::config::max_prompt_chars_for(brain);
    let overhead = frame_prompt_with_tools("", tools, choice)?.chars().count();
    let allowed = limit.saturating_sub(overhead);
    let has_message_agent = tools.iter().any(|tool| tool.name == "message_agent");
    let follow_up_intro = tool_results_follow_up_intro_for_tools(
        webagent_core::config::local_only_mode(),
        has_message_agent,
    );
    let prefix = format!("{follow_up_intro}{OBSERVATIONS_HEADER}");
    let fixed_len = prefix.chars().count() + TASK_HEADER.chars().count();
    if fixed_len >= allowed {
        return Err(format!(
            "Prompt-Budget fuer Folge-Prompt reicht nicht: {fixed_len} feste Zeichen, \
             {allowed} erlaubt (Composer-Grenze {brain}: {limit})"
        ));
    }

    let observations = result_blocks.join("\n\n");
    let dynamic_available = allowed - fixed_len;
    let (task_budget, observations_budget) = allocate_section_budgets(
        user_prompt.chars().count(),
        observations.chars().count(),
        dynamic_available,
    );
    let continued = format!(
        "{prefix}{}{TASK_HEADER}{}",
        truncate_head_tail(&observations, observations_budget),
        truncate_head_tail(user_prompt, task_budget),
    );
    let framed = frame_prompt_with_tools(&continued, tools, choice)?;
    if framed.chars().count() > limit {
        return Err(format!(
            "Prompt-Budget konnte nicht eingehalten werden: {}/{} Zeichen fuer {brain}",
            framed.chars().count(),
            limit
        ));
    }
    Ok(framed)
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

/// Parameter eines Managed-Turns.
///
/// Die strukturierte Form vermeidet eine wachsende Argumentliste und ermoeglicht
/// einen testbaren Relay-Seam, ohne den produktiven Providerpfad zu duplizieren.
pub struct ManagedTurnRequest<'a, F> {
    pub brain: &'a str,
    pub user_prompt: &'a str,
    pub headless: bool,
    pub tools: &'a [BrowserTool],
    pub max_rounds: usize,
    pub resume_url: Option<&'a str>,
    pub custom: Option<&'a mut F>,
    /// Nach dem ersten Custom-Tool-Fehler keine weitere Provider-Runde starten.
    pub stop_on_custom_error: bool,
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

/// Tool-Loop mit Provider-Session-Fortsetzung (Grok-Bot-Kontext).
pub fn run_managed_tool_turn_with_session<F>(
    brain: &str,
    user_prompt: &str,
    headless: bool,
    tools: &[BrowserTool],
    max_rounds: usize,
    resume_url: Option<&str>,
    custom: Option<&mut F>,
) -> Result<ManagedTurnResult, String>
where
    F: FnMut(&BrowserToolCall) -> Result<String, String>,
{
    run_managed_tool_turn_with_session_policy(ManagedTurnRequest {
        brain,
        user_prompt,
        headless,
        tools,
        max_rounds,
        resume_url,
        custom,
        stop_on_custom_error: false,
    })
}

/// Wie [`run_managed_tool_turn_with_session`], beendet den Turn aber nach dem
/// ersten Custom-Tool-Fehler. Alle Calls des aktuellen geparsten Batches
/// werden zuvor noch ausgefuehrt und dadurch vollstaendig getractet.
pub fn run_managed_tool_turn_with_session_terminal_on_custom_error<F>(
    brain: &str,
    user_prompt: &str,
    headless: bool,
    tools: &[BrowserTool],
    max_rounds: usize,
    resume_url: Option<&str>,
    custom: Option<&mut F>,
) -> Result<ManagedTurnResult, String>
where
    F: FnMut(&BrowserToolCall) -> Result<String, String>,
{
    run_managed_tool_turn_with_session_policy(ManagedTurnRequest {
        brain,
        user_prompt,
        headless,
        tools,
        max_rounds,
        resume_url,
        custom,
        stop_on_custom_error: true,
    })
}

fn run_managed_tool_turn_with_session_policy<F>(
    request: ManagedTurnRequest<'_, F>,
) -> Result<ManagedTurnResult, String>
where
    F: FnMut(&BrowserToolCall) -> Result<String, String>,
{
    run_managed_tool_turn_with_request_and_relay(request, |brain, prompt, headless, resume_url| {
        relay::relay_agent_turn(brain, prompt, headless, resume_url)
            .map_err(|error| error.to_string())
    })
}

/// Managed-Loop mit injizierbarem Relay.
///
/// Der Seam ist oeffentlich, damit ein integrativer Test den echten Loop mit
/// einem deterministischen Provider-Stub pruefen kann. Produktiv wird weiterhin
/// ausschliesslich [`relay::relay_agent_turn`] verwendet.
#[doc(hidden)]
pub fn run_managed_tool_turn_with_request_and_relay<F, R>(
    request: ManagedTurnRequest<'_, F>,
    mut relay_turn: R,
) -> Result<ManagedTurnResult, String>
where
    F: FnMut(&BrowserToolCall) -> Result<String, String>,
    R: FnMut(&str, &str, bool, Option<&str>) -> Result<relay::AgentRelayOutcome, String>,
{
    let ManagedTurnRequest {
        brain,
        user_prompt,
        headless,
        tools,
        max_rounds,
        resume_url,
        mut custom,
        stop_on_custom_error,
    } = request;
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
    let mut choice = BrowserToolChoice::Auto;
    let mut prompt = frame_within_budget(
        brain,
        &user_prompt,
        tools,
        if force_tools {
            &BrowserToolChoice::Required
        } else {
            &choice
        },
    )?;
    let mut runner = ManagedToolRunner::new().map_err(|e| format!("Tool-Runner: {e}"))?;
    let mut tools_used: Vec<String> = Vec::new();
    let mut custom_observations = Vec::new();
    // Erste Runde: gespeicherte Agent-URL; Folge-Runden: dieselbe Thread-URL.
    let mut session_url = resume_url.map(str::to_string);

    for _round in 0..max_rounds {
        let used_managed = tools_used.iter().any(|n| is_managed_tool(n.as_str()));
        choice = if require_tools || (worker_needs_managed && !used_managed) {
            BrowserToolChoice::Required
        } else {
            BrowserToolChoice::Auto
        };
        let outcome = relay_turn(brain, &prompt, headless, session_url.as_deref())?;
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

        let batch = execute_tool_call_batch(
            &parsed.tool_calls,
            &mut runner,
            &mut custom,
            stop_on_custom_error,
            &mut tools_used,
            &mut custom_observations,
        );
        if let Some(error) = batch.terminal_error {
            return Err(error);
        }
        // Nutzerauftrag mitschleifen — sonst „weiss ich nicht, was die Aufgabe war“.
        // Tools erneut framen: sonst glaubt das Modell, nur das letzte Ergebnis
        // zu haben und keine weiteren Tools (message_agent / history) mehr.
        let used_managed_now = tools_used.iter().any(|n| is_managed_tool(n.as_str()));
        let next_choice = if require_tools || (worker_needs_managed && !used_managed_now) {
            BrowserToolChoice::Required
        } else {
            BrowserToolChoice::Auto
        };
        prompt = continued_prompt(brain, &batch.blocks, &user_prompt, tools, &next_choice)?;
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

/// Ergebnis eines komplett ausgefuehrten Tool-Batches.
struct ToolBatchResult {
    blocks: Vec<String>,
    terminal_error: Option<String>,
}

/// Fuehrt alle Calls eines geparsten Batches sequenziell aus.
///
/// Im terminalen Local-only-Modus wird nach dem ersten Custom-Fehler keine
/// weitere Provider-Runde begonnen. Die uebrigen Calls desselben Batches
/// werden trotzdem ausgefuehrt, damit etwaige spaetere `message_agent`-Calls
/// vollstaendig und terminal protokolliert werden.
fn execute_tool_call_batch<F>(
    calls: &[BrowserToolCall],
    runner: &mut ManagedToolRunner,
    custom: &mut Option<&mut F>,
    stop_on_custom_error: bool,
    tools_used: &mut Vec<String>,
    custom_observations: &mut Vec<String>,
) -> ToolBatchResult
where
    F: FnMut(&BrowserToolCall) -> Result<String, String>,
{
    let mut blocks = Vec::with_capacity(calls.len());
    let mut terminal_error = None;
    for call in calls {
        if !tools_used.iter().any(|name| name == &call.name) {
            tools_used.push(call.name.clone());
        }
        if is_managed_tool(&call.name) {
            let inv = match invocation_from_tool_call(call) {
                Ok(inv) => inv,
                Err(err) => {
                    blocks.push(format_tool_result_for_prompt(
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
            blocks.push(format_tool_result_for_prompt(&result_id, &observation));
        } else if let Some(handler) = custom.as_mut() {
            match handler(call) {
                Ok(obs) => {
                    custom_observations.push(obs.clone());
                    blocks.push(format_tool_result_for_prompt(&call.id, &obs));
                }
                Err(err) => {
                    blocks.push(format_tool_result_for_prompt(
                        &call.id,
                        &format!("tool_error: {err}"),
                    ));
                    if stop_on_custom_error && terminal_error.is_none() {
                        terminal_error = Some(err);
                    }
                }
            }
        } else {
            blocks.push(format_tool_result_for_prompt(
                &call.id,
                &format!("tool_error: unbekanntes Tool '{}'", call.name),
            ));
        }
    }
    ToolBatchResult {
        blocks,
        terminal_error,
    }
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
    fn continued_prompt_reframes_tool_schemas() {
        let tools = vec![message_agent_tool()];
        let prompt = continued_prompt(
            "gemini",
            &["[Client-Werkzeug-Ergebnis] observation".to_string()],
            "ORIGINAL_AUFTRAG",
            &tools,
            &BrowserToolChoice::Auto,
        )
        .unwrap();

        assert!(prompt.contains("ORIGINAL_AUFTRAG"));
        assert!(prompt.contains("observation"));
        assert!(prompt.contains("[Client-Werkzeuge]"));
        assert!(prompt.contains("\"name\":\"message_agent\""));
    }

    fn orchestrator_tools() -> Vec<BrowserTool> {
        let mut tools = managed_browser_tools();
        tools.push(message_agent_tool());
        tools.push(start_autoresearch_self_tool());
        tools.push(autoresearch_history_tool());
        tools
    }

    #[test]
    fn terminal_custom_error_executes_whole_batch_but_stops_following_rounds() {
        let workspace = tmp_workspace();
        let mut runner = ManagedToolRunner::new_in(&workspace);
        let calls = vec![
            BrowserToolCall {
                id: "call-first".into(),
                name: "message_agent".into(),
                arguments: serde_json::json!({}),
            },
            BrowserToolCall {
                id: "call-second".into(),
                name: "message_agent".into(),
                arguments: serde_json::json!({}),
            },
        ];
        let mut executed = Vec::new();
        let mut handler = |call: &BrowserToolCall| {
            executed.push(call.id.clone());
            if call.id == "call-first" {
                Err("terminal worker failure".into())
            } else {
                Ok("second call traced".into())
            }
        };
        let mut custom = Some(&mut handler);
        let mut tools_used = Vec::new();
        let mut custom_observations = Vec::new();
        let batch = execute_tool_call_batch(
            &calls,
            &mut runner,
            &mut custom,
            true,
            &mut tools_used,
            &mut custom_observations,
        );
        assert_eq!(executed, vec!["call-first", "call-second"]);
        assert_eq!(batch.blocks.len(), 2);
        assert_eq!(
            batch.terminal_error.as_deref(),
            Some("terminal worker failure")
        );
        assert_eq!(custom_observations, vec!["second call traced"]);
        let _ = fs::remove_dir_all(&workspace);
    }

    #[test]
    fn local_only_follow_up_removes_discovery_and_ship_instructions() {
        let local = tool_results_follow_up_intro_for(true);
        assert!(local.contains("LOCAL-ONLY-MODUS"));
        assert!(local.contains("kein Autoresearch"));
        assert!(local.contains("kein Remote-Zugriff"));
        assert!(local.contains("terminal"));
        assert!(!local.contains("start_autoresearch_self"));
        assert!(!local.contains("github_pfleger und dokumentator parallel"));
        assert!(!local.contains("GitHub-Tag/Asset"));

        let normal = tool_results_follow_up_intro_for(false);
        assert!(normal.contains("start_autoresearch_self"));
        assert!(normal.contains("github_pfleger und dokumentator parallel"));
    }

    #[test]
    fn local_only_follow_up_is_role_and_toolset_aware() {
        let worker = tool_results_follow_up_intro_for_tools(true, false);
        assert!(worker.contains("read/bash/edit/write"));
        assert!(!worker.contains("message_agent"));
        assert!(worker.contains("cargo fmt"));

        let orchestrator = tool_results_follow_up_intro_for_tools(true, true);
        assert!(orchestrator.contains("message_agent"));
        assert!(orchestrator.contains("hoechstens 8"));
        assert!(orchestrator.contains("terminal"));
    }

    #[test]
    fn continued_prompt_preserves_full_task_and_latest_observation() {
        let tools = orchestrator_tools();
        let task = format!("TASK_HEAD_SENTINEL{}TASK_TAIL_SENTINEL", "T".repeat(12_000));
        let first_observation = format!("OBS_HEAD_SENTINEL{}", "O".repeat(12_000));
        let latest_observation = format!("{}LATEST_OBSERVATION_SENTINEL", "N".repeat(12_000));
        let prompt = continued_prompt(
            "gemini",
            &[first_observation, latest_observation],
            &task,
            &tools,
            &BrowserToolChoice::Auto,
        )
        .unwrap();

        let chars = prompt.chars().count();
        assert!(
            chars <= webagent_core::config::max_prompt_chars_for("gemini"),
            "geframmt {chars} Zeichen > Gemini-Grenze"
        );
        assert!(prompt.contains("[... gekuerzt ...]"));
        assert!(prompt.contains("TASK_HEAD_SENTINEL"));
        assert!(prompt.contains("TASK_TAIL_SENTINEL"));
        assert!(prompt.contains("OBS_HEAD_SENTINEL"));
        assert!(prompt.contains("LATEST_OBSERVATION_SENTINEL"));
        assert!(prompt.contains("[Client-Werkzeuge]"));
        for schema in [
            "\"name\":\"read\"",
            "\"name\":\"bash\"",
            "\"name\":\"edit\"",
            "\"name\":\"write\"",
            "\"name\":\"message_agent\"",
            "\"name\":\"start_autoresearch_self\"",
            "\"name\":\"autoresearch_history\"",
        ] {
            assert!(prompt.contains(schema), "Tool-Schema fehlt: {schema}");
        }
    }

    #[test]
    fn orchestrator_tool_framing_fits_gemini_budget() {
        let tools = orchestrator_tools();
        let prompt = frame_within_budget(
            "gemini",
            "Worker-Ergebnisse und Originalauftrag",
            &tools,
            &BrowserToolChoice::Auto,
        )
        .unwrap();

        let limit = webagent_core::config::max_prompt_chars_for("gemini");
        assert!(
            prompt.chars().count() <= limit,
            "Produktions-Framing passt nicht in das Gemini-Budget"
        );
        let overhead = frame_prompt_with_tools("", &tools, &BrowserToolChoice::Auto)
            .unwrap()
            .chars()
            .count();
        assert!(
            overhead + 200 <= limit,
            "Produktions-Framing laesst weniger als 200 Inhaltszeichen frei: {overhead}"
        );
        assert!(prompt.contains("\"name\":\"message_agent\""));
        assert!(prompt.contains("\"name\":\"start_autoresearch_self\""));
        assert!(prompt.contains("\"name\":\"autoresearch_history\""));
    }

    #[test]
    fn frame_within_budget_respects_exact_boundary() {
        let limit = webagent_core::config::max_prompt_chars_for("gemini");
        let at_limit = "x".repeat(limit);
        let exact =
            frame_within_budget("gemini", &at_limit, &[], &BrowserToolChoice::Auto).unwrap();
        assert_eq!(exact.chars().count(), limit);

        let over_limit = "x".repeat(limit + 1);
        let clipped =
            frame_within_budget("gemini", &over_limit, &[], &BrowserToolChoice::Auto).unwrap();
        assert_eq!(clipped.chars().count(), limit);
        assert!(clipped.contains("[... gekuerzt ...]"));
    }

    #[test]
    fn non_gemini_prompt_is_clipped_at_budget() {
        let tools = orchestrator_tools();
        let content = "N".repeat(100_000);
        let expected = frame_prompt_with_tools(&content, &tools, &BrowserToolChoice::Auto).unwrap();
        let limit = webagent_core::config::max_prompt_chars_for("chatgpt");
        assert!(
            expected.chars().count() > limit,
            "Testannahme veraltet: 100k Inhalt passt nicht ins ChatGPT-Budget {limit}"
        );
        let actual =
            frame_within_budget("chatgpt", &content, &tools, &BrowserToolChoice::Auto).unwrap();
        assert_eq!(actual.chars().count(), limit);
        assert_ne!(actual, expected);
        assert!(actual.contains("[... gekuerzt ...]"));
    }

    #[test]
    fn truncate_head_tail_never_exceeds_tiny_budget() {
        let clipped = truncate_head_tail("abcdefghij", 5);
        assert_eq!(clipped.chars().count(), 5);
    }

    #[test]
    fn frame_within_budget_keeps_short_prompt_intact() {
        let tools = managed_browser_tools();
        let prompt =
            frame_within_budget("gemini", "Kurze Aufgabe", &tools, &BrowserToolChoice::Auto)
                .unwrap();
        assert!(prompt.starts_with("Kurze Aufgabe"));
        assert!(!prompt.contains("[... gekuerzt ...]"));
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
