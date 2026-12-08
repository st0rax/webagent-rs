//! Terminal-Chat (Issue #116 / T-1024..T-1026): Viewport + mehrzeiliges Eingabefeld.
//! Getrennt von Pool-`tui` und zeilenweisem `repl`.
//!
//! Multi-Turn: dieselbe Provider-Konversation über `PersistentQueryPool`
//! (`query_fresh` nur beim ersten Turn bzw. nach explizitem Neu-Chat;
//! danach `query_continue` ohne `new_chat`). Nicht `isolated_query` —
//! die startet bewusst jedes Mal frisch (Swarm/Self-Research).
//!
//! Slice 2: Streaming-Partials im Viewport; ESC bricht einen laufenden Turn
//! soft ab (Browser/Pool bleiben stehen). Idle-ESC beendet die App.
//!
//! Slice 3: Tool-Status-Leiste (pending/running/ok/fail/cancel). Dry-Run
//! simuliert Tool-Zyklen.
//!
//! Coding-Agent: Live-Turns laufen standardmaessig durch `chat_agent` (lokale
//! Tools read/bash/edit/write + WEBAGENT_INFERENCE/1). `--no-tools` bleibt
//! reiner Q&A-Chat ohne Loop.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: &'static str,
    pub text: String,
}

/// Ob der nächste Live-Turn einen Provider-`new_chat` auslösen darf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionTurnKind {
    /// Erster Turn oder explizit neue Konversation → `query_fresh` / `new_chat`.
    Fresh,
    /// Fortsetzung derselben Browser-Konversation → `query_continue`.
    Continue,
}

/// ESC-Semantik Slice 2: laufender Turn → Cancel; idle → Quit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscAction {
    Quit,
    CancelInFlight,
}

/// Phasen der Tool-Status-Leiste (Slice 3). Keine erfundenen Metriken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolPhase {
    Pending,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl ToolPhase {
    pub fn label(self) -> &'static str {
        match self {
            ToolPhase::Pending => "pending",
            ToolPhase::Running => "running",
            ToolPhase::Succeeded => "ok",
            ToolPhase::Failed => "fail",
            ToolPhase::Cancelled => "cancel",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolActivity {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub phase: ToolPhase,
}

#[derive(Debug, Clone, Default)]
pub struct ChatApp {
    pub brain: String,
    pub messages: Vec<ChatMessage>,
    pub input: String,
    pub input_history: Vec<String>,
    pub history_idx: Option<usize>,
    pub scroll: u16,
    pub status: String,
    pub running: bool,
    /// Assistenten-Nachricht wächst noch (Streaming-Partial).
    pub streaming: bool,
    /// Mindestens ein erfolgreicher Turn in der aktuellen Provider-Konversation.
    pub conversation_active: bool,
    /// Nächster Turn soll trotz aktiver Konversation frisch starten (Ctrl+N).
    pub force_new_chat: bool,
    /// Slice 3: aktuelle Tool-Aktivitäten der laufenden/letzten Runde.
    pub tools: Vec<ToolActivity>,
    /// Slice 3: Detailzeile der letzten Tool-Aktivität anzeigen (Tab).
    pub tools_detail_open: bool,
}

/// Continuity-Invariante: Fresh nur ohne aktive Konversation oder nach
/// explizitem Neu-Chat; sonst Continue (kein `new_chat`).
pub fn session_turn_kind(conversation_active: bool, force_new_chat: bool) -> SessionTurnKind {
    if force_new_chat || !conversation_active {
        SessionTurnKind::Fresh
    } else {
        SessionTurnKind::Continue
    }
}

/// Markiert den Start eines Turns und gibt die gewählte Art zurück.
pub fn begin_session_turn(app: &mut ChatApp) -> SessionTurnKind {
    let kind = session_turn_kind(app.conversation_active, app.force_new_chat);
    app.force_new_chat = false;
    kind
}

/// Nach erfolgreicher Brain-Antwort: Konversation gilt als fortsetzbar.
pub fn mark_turn_succeeded(app: &mut ChatApp) {
    app.conversation_active = true;
}

/// Explizit neue Provider-Konversation (wie REPL `/new`).
pub fn request_new_chat(app: &mut ChatApp) {
    app.force_new_chat = true;
    app.conversation_active = false;
    let text = "Neue Konversation — nächster Turn startet frisch.".to_string();
    app.messages.push(ChatMessage {
        role: "system",
        text: text.clone(),
    });
    webagent_core::session_log::append_chat("system", &text, None);
}

pub fn esc_action(running: bool) -> EscAction {
    if running {
        EscAction::CancelInFlight
    } else {
        EscAction::Quit
    }
}

/// Vor einem neuen Turn: Tool-Leiste leeren (letzte Runde verwerfen).
pub fn clear_tools(app: &mut ChatApp) {
    app.tools.clear();
    app.tools_detail_open = false;
}

/// Tool-Eintrag anlegen oder Phase/Detail aktualisieren (gleiche `id`).
pub fn upsert_tool(
    app: &mut ChatApp,
    id: impl Into<String>,
    name: impl Into<String>,
    phase: ToolPhase,
    detail: impl Into<String>,
) {
    let id = id.into();
    let name = name.into();
    let detail = detail.into();
    if let Some(existing) = app.tools.iter_mut().find(|t| t.id == id) {
        existing.name = name;
        existing.phase = phase;
        existing.detail = detail;
        return;
    }
    app.tools.push(ToolActivity {
        id,
        name,
        detail,
        phase,
    });
}

/// Laufende/pending Tools als abgebrochen markieren (Soft-Cancel).
pub fn cancel_inflight_tools(app: &mut ChatApp) {
    for tool in &mut app.tools {
        if matches!(tool.phase, ToolPhase::Pending | ToolPhase::Running) {
            tool.phase = ToolPhase::Cancelled;
            if tool.detail.is_empty() {
                tool.detail = "abgebrochen".to_string();
            }
        }
    }
}

pub fn toggle_tools_detail(app: &mut ChatApp) {
    if app.tools.is_empty() {
        app.tools_detail_open = false;
        return;
    }
    app.tools_detail_open = !app.tools_detail_open;
}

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
fn role_label(role: &str) -> &'static str {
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
                    webagent_core::session_log::append_chat(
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
    webagent_core::session_log::append_chat(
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
    mark_turn_succeeded(app);
    webagent_core::session_log::append_chat(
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
    cancel_inflight_tools(app);
    let text = "Turn abgebrochen (ESC). Konversation bleibt fortsetzbar, sofern zuvor erfolgreich."
        .to_string();
    app.messages.push(ChatMessage {
        role: "system",
        text: text.clone(),
    });
    webagent_core::session_log::append_chat(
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
    webagent_core::session_log::append_chat(
        "system",
        &text,
        Some(serde_json::json!({ "status": "error", "error": error })),
    );
}

/// Eingabe in den Verlauf übernehmen; `None` bei leerer Zeile.
pub fn submit_input(app: &mut ChatApp) -> Option<String> {
    let line = app.input.trim();
    if line.is_empty() {
        return None;
    }
    let owned = line.to_string();
    push_history(&mut app.input_history, &owned);
    app.input.clear();
    app.history_idx = None;
    app.messages.push(ChatMessage {
        role: "user",
        text: owned.clone(),
    });
    webagent_core::session_log::append_chat("user", &owned, None);
    Some(owned)
}

pub fn push_history(history: &mut Vec<String>, line: &str) {
    if history.last().map(|s| s.as_str()) == Some(line) {
        return;
    }
    history.push(line.to_string());
}

pub fn input_backspace(app: &mut ChatApp) {
    app.input.pop();
    app.history_idx = None;
}

pub fn input_insert(app: &mut ChatApp, ch: char) {
    app.input.push(ch);
    app.history_idx = None;
}

pub fn history_prev(app: &mut ChatApp) {
    if app.input_history.is_empty() {
        return;
    }
    let idx = match app.history_idx {
        None => app.input_history.len().saturating_sub(1),
        Some(0) => 0,
        Some(i) => i.saturating_sub(1),
    };
    app.history_idx = Some(idx);
    app.input = app.input_history[idx].clone();
}

pub fn history_next(app: &mut ChatApp) {
    let Some(i) = app.history_idx else {
        return;
    };
    if i + 1 >= app.input_history.len() {
        app.history_idx = None;
        app.input.clear();
        return;
    }
    let next = i + 1;
    app.history_idx = Some(next);
    app.input = app.input_history[next].clone();
}

pub fn scroll_up(app: &mut ChatApp, lines: u16) {
    app.scroll = app.scroll.saturating_add(lines);
}

pub fn scroll_down(app: &mut ChatApp, lines: u16) {
    app.scroll = app.scroll.saturating_sub(lines);
}

#[cfg(any(feature = "tui", test))]
fn dry_run_reply(prompt: &str) -> String {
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

#[cfg(feature = "tui")]
#[derive(Debug)]
pub(crate) enum TurnEvent {
    Partial(String),
    Tool {
        id: String,
        name: String,
        phase: ToolPhase,
        detail: String,
    },
    Done(Result<String, String>),
}

/// Chat braucht einen eigenen WebView-Pfad: Shared-Bridge (`api serve` +
/// `WEBAGENT_USE_SHARED_BROWSER=1`) hält oft den Thread — dann scheitert
/// `navigate` mit Page-Befehl-Timeout (z.B. claude.ai/new in ~8s).
/// Defaults nur setzen, wenn der Caller nichts explizit gesetzt hat; Launcher
/// kann dieselben Vars schon vorher setzen und die Bridge stoppen.
#[cfg(feature = "tui")]
fn prepare_chat_browser_env() {
    // Shared-Browser fuer interaktiven Chat aus — kanonisches profiles/<brain>.
    std::env::set_var("WEBAGENT_USE_SHARED_BROWSER", "0");
    if std::env::var_os("WEBAGENT_KEEP_WINDOWS_VISIBLE").is_none() {
        std::env::set_var("WEBAGENT_KEEP_WINDOWS_VISIBLE", "1");
    }
    // Default recv=8s / nav=15s ist zu knapp gegen CF/kaltes Claude.ai.
    if std::env::var_os("WEBAGENT_WEBVIEW_RECV_TIMEOUT_MS").is_none() {
        std::env::set_var("WEBAGENT_WEBVIEW_RECV_TIMEOUT_MS", "45000");
    }
    if std::env::var_os("WEBAGENT_BROWSER_NAV_TIMEOUT_MS").is_none() {
        std::env::set_var("WEBAGENT_BROWSER_NAV_TIMEOUT_MS", "60000");
    }
}

/// Beendet lokale `api serve`-Prozesse, damit Chat nicht mit der Shared-Bridge
/// um denselben WebView-Thread konkurriert (entspricht Launcher `spawn_chat`).
#[cfg(feature = "tui")]
fn stop_api_serve_bridge_for_chat() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let status = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                "Get-CimInstance Win32_Process -Filter \"Name='webagent.exe'\" | Where-Object { $_.CommandLine -like '*api serve*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue; $_ } | Measure-Object | Select-Object -ExpandProperty Count",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        match status {
            Ok(out) => {
                let n = String::from_utf8_lossy(&out.stdout)
                    .trim()
                    .parse::<u32>()
                    .unwrap_or(0);
                n > 0
            }
            Err(_) => false,
        }
    }
    #[cfg(not(windows))]
    {
        let ok = std::process::Command::new("pkill")
            .args(["-f", "webagent.*api serve"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        ok
    }
}

#[cfg(feature = "tui")]
pub fn run_chat(brain: &str, headless: bool, dry_run: bool, enable_tools: bool) -> i32 {
    use std::io::{self, Write};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
    use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
    use crossterm::ExecutableCommand;
    use ratatui::{backend::CrosstermBackend, Terminal};
    use webagent_core::tool_runner::ManagedToolRunner;

    prepare_chat_browser_env();
    let stopped_bridge = if dry_run {
        false
    } else {
        stop_api_serve_bridge_for_chat()
    };

    let mut app = ChatApp {
        brain: brain.to_string(),
        status: if dry_run {
            "dry-run".to_string()
        } else {
            "bereit".to_string()
        },
        ..ChatApp::default()
    };
    let welcome = if enable_tools {
        "Coding-Agent-Chat. Tools: read/bash/edit/write. Enter senden, Shift+Enter neue Zeile, Ctrl+N neuer Chat, Tab Tool-Detail, Esc bricht Turn ab / beendet."
    } else {
        "Terminal-Chat (--no-tools). Enter senden, Shift+Enter neue Zeile, Ctrl+N neuer Chat, Esc bricht Turn ab / beendet."
    };
    app.messages.push(ChatMessage {
        role: "system",
        text: welcome.to_string(),
    });
    webagent_core::session_log::append_chat("system", welcome, None);
    if let Some(p) = webagent_core::session_log::current_log_path() {
        app.messages.push(ChatMessage {
            role: "system",
            text: format!("Session-Log: {}", p.display()),
        });
    }
    if enable_tools {
        if let Ok(cwd) = std::env::current_dir() {
            app.messages.push(ChatMessage {
                role: "system",
                text: format!("Workspace: {}", cwd.display()),
            });
        }
    }
    if stopped_bridge {
        let note = "Hinweis: lokale api-serve-Bridge gestoppt (Shared-WebView blockierte sonst die Chat-Navigation). Watchdog/ensure-bridge starten sie spaeter neu.";
        app.messages.push(ChatMessage {
            role: "system",
            text: note.to_string(),
        });
        webagent_core::session_log::append_chat("system", note, None);
    }

    // Ein Pool für die ganze Chat-Session: Browser/Profil bleiben stehen;
    // nur Fresh löst `new_chat` aus. `isolated_query` würde jedes Mal neu starten.
    let pool = if dry_run {
        None
    } else {
        Some(Arc::new(crate::repl::PersistentQueryPool::new(
            &[app.brain.clone()],
            headless,
        )))
    };
    let tool_runner = if enable_tools && !dry_run {
        match ManagedToolRunner::new() {
            Ok(runner) => Some(Arc::new(Mutex::new(runner))),
            Err(err) => {
                app.messages.push(ChatMessage {
                    role: "system",
                    text: format!("Tool-Runner nicht startbar ({err}); weiter ohne Tools."),
                });
                None
            }
        }
    } else {
        None
    };
    let agent_tools = if tool_runner.is_some() {
        Some(crate::chat_agent::managed_browser_tools())
    } else {
        None
    };

    if let Err(e) = terminal::enable_raw_mode() {
        eprintln!("raw mode: {e}");
        return 1;
    }
    let mut term_out = io::stdout();
    if let Err(e) = term_out.execute(EnterAlternateScreen) {
        let _ = terminal::disable_raw_mode();
        eprintln!("alternate screen: {e}");
        return 1;
    }
    let backend = CrosstermBackend::new(term_out);
    let mut terminal = match Terminal::new(backend) {
        Ok(t) => t,
        Err(e) => {
            let _ = terminal::disable_raw_mode();
            eprintln!("Terminal: {e}");
            return 1;
        }
    };
    let mut should_quit = false;
    let (tx, rx) = mpsc::channel::<TurnEvent>();
    let mut cancel_flag: Option<Arc<AtomicBool>> = None;

    while !should_quit {
        while let Ok(event) = rx.try_recv() {
            match event {
                TurnEvent::Partial(text) => {
                    if app.running {
                        apply_partial(&mut app, &text);
                    }
                }
                TurnEvent::Tool {
                    id,
                    name,
                    phase,
                    detail,
                } => {
                    webagent_core::session_log::append_meta(
                        "tool",
                        serde_json::json!({
                            "id": id,
                            "name": name,
                            "phase": phase.label(),
                            "detail": detail,
                        }),
                    );
                    upsert_tool(&mut app, id, name, phase, detail);
                }
                TurnEvent::Done(Ok(text)) => {
                    cancel_flag = None;
                    // Account-Failover: Stoerungsnotiz als Systemzeile, Rest als Antwort.
                    let (note, body) = split_stoerung_note(&text);
                    if let Some(n) = note {
                        app.messages.push(ChatMessage {
                            role: "system",
                            text: n,
                        });
                    }
                    finish_turn_ok(&mut app, body);
                }
                TurnEvent::Done(Err(e))
                    if e == crate::repl::TURN_CANCELLED || e == "abgebrochen" =>
                {
                    cancel_flag = None;
                    finish_turn_cancelled(&mut app);
                }
                TurnEvent::Done(Err(e)) => {
                    cancel_flag = None;
                    finish_turn_err(&mut app, &e);
                }
            }
        }

        if let Err(e) = terminal.draw(|f| draw_chat(f, &app)) {
            eprintln!("draw: {e}");
            break;
        }

        if event::poll(Duration::from_millis(80)).unwrap_or(false) {
            if let Ok(Event::Key(key)) = event::read() {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                match key.code {
                    KeyCode::Esc => match esc_action(app.running) {
                        EscAction::Quit => should_quit = true,
                        EscAction::CancelInFlight => {
                            if let Some(flag) = cancel_flag.as_ref() {
                                flag.store(true, Ordering::SeqCst);
                            }
                            app.status = "abbrechen …".to_string();
                        }
                    },
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        if app.running {
                            if let Some(flag) = cancel_flag.as_ref() {
                                flag.store(true, Ordering::SeqCst);
                            }
                            app.status = "abbrechen …".to_string();
                        } else {
                            should_quit = true;
                        }
                    }
                    KeyCode::Char('n')
                        if key.modifiers.contains(KeyModifiers::CONTROL) && !app.running =>
                    {
                        request_new_chat(&mut app);
                        clear_tools(&mut app);
                        if let Some(runner) = tool_runner.as_ref() {
                            if let Ok(mut guard) = runner.lock() {
                                guard.reset_registry();
                            }
                        }
                        app.status = "neuer chat".to_string();
                    }
                    KeyCode::Tab => {
                        toggle_tools_detail(&mut app);
                    }
                    KeyCode::Enter if key.modifiers.contains(KeyModifiers::SHIFT) => {
                        input_insert(&mut app, '\n');
                    }
                    KeyCode::Enter if !app.running => {
                        let Some(prompt) = submit_input(&mut app) else {
                            continue;
                        };
                        let kind = begin_session_turn(&mut app);
                        clear_tools(&mut app);
                        app.running = true;
                        app.streaming = false;
                        app.status = match kind {
                            SessionTurnKind::Fresh => "läuft (neu) …".to_string(),
                            SessionTurnKind::Continue => "läuft …".to_string(),
                        };
                        let flag = Arc::new(AtomicBool::new(false));
                        cancel_flag = Some(Arc::clone(&flag));
                        let tx = tx.clone();
                        if dry_run {
                            thread::spawn(move || {
                                dry_run_stream_turn(&prompt, &flag, &tx);
                            });
                        } else {
                            let Some(pool) = pool.as_ref() else {
                                cancel_flag = None;
                                finish_turn_err(&mut app, "kein Pool");
                                continue;
                            };
                            let brain = app.brain.clone();
                            let pool = Arc::clone(pool);
                            if let (Some(runner), Some(tools)) =
                                (tool_runner.as_ref(), agent_tools.as_ref())
                            {
                                let runner = Arc::clone(runner);
                                let tools = tools.clone();
                                let tx_agent = tx.clone();
                                thread::spawn(move || {
                                    let mut guard = match runner.lock() {
                                        Ok(g) => g,
                                        Err(poisoned) => poisoned.into_inner(),
                                    };
                                    let out = crate::chat_agent::run_agent_turn(
                                        &pool,
                                        &brain,
                                        &prompt,
                                        kind,
                                        &mut guard,
                                        &tools,
                                        crate::chat_agent::DEFAULT_MAX_ROUNDS,
                                        flag,
                                        &tx_agent,
                                    );
                                    let _ = tx_agent.send(TurnEvent::Done(out));
                                });
                            } else {
                                let (partial_tx, partial_rx) = mpsc::channel::<String>();
                                let tx_partials = tx.clone();
                                thread::spawn(move || {
                                    while let Ok(partial) = partial_rx.recv() {
                                        if tx_partials.send(TurnEvent::Partial(partial)).is_err() {
                                            break;
                                        }
                                    }
                                });
                                thread::spawn(move || {
                                    let out = match kind {
                                        SessionTurnKind::Fresh => pool.query_fresh_streaming(
                                            &brain, &prompt, partial_tx, flag,
                                        ),
                                        SessionTurnKind::Continue => pool.query_continue_streaming(
                                            &brain, &prompt, partial_tx, flag,
                                        ),
                                    };
                                    let _ = tx.send(TurnEvent::Done(out));
                                });
                            }
                        }
                    }
                    KeyCode::Backspace if !app.running => input_backspace(&mut app),
                    KeyCode::Up if !app.running && app.input.is_empty() => history_prev(&mut app),
                    KeyCode::Down if !app.running && app.input.is_empty() => history_next(&mut app),
                    KeyCode::PageUp => scroll_up(&mut app, 5),
                    KeyCode::PageDown => scroll_down(&mut app, 5),
                    KeyCode::Char(c) if !app.running => input_insert(&mut app, c),
                    _ => {}
                }
            }
        }
    }

    let _ = terminal::disable_raw_mode();
    let _ = io::stdout().execute(LeaveAlternateScreen);
    let _ = io::stdout().flush();
    // `pool` Drop → Shutdown der Worker / Browser-Sitzung.
    0
}

#[cfg(feature = "tui")]
fn dry_run_emit_tool(
    tx: &std::sync::mpsc::Sender<TurnEvent>,
    id: &str,
    name: &str,
    phase: ToolPhase,
    detail: &str,
) {
    let _ = tx.send(TurnEvent::Tool {
        id: id.to_string(),
        name: name.to_string(),
        phase,
        detail: detail.to_string(),
    });
}

#[cfg(feature = "tui")]
fn dry_run_stream_turn(
    prompt: &str,
    cancel: &std::sync::atomic::AtomicBool,
    tx: &std::sync::mpsc::Sender<TurnEvent>,
) {
    use std::sync::atomic::Ordering;
    use std::thread;
    use std::time::Duration;

    // Slice 3: simulierte Tool-Zyklen (kein Agent-Controller, nur UI-Pfad).
    dry_run_emit_tool(tx, "t1", "bash", ToolPhase::Pending, "echo dry-run");
    thread::sleep(Duration::from_millis(20));
    if cancel.load(Ordering::SeqCst) {
        let _ = tx.send(TurnEvent::Done(
            Err(crate::repl::TURN_CANCELLED.to_string()),
        ));
        return;
    }
    dry_run_emit_tool(tx, "t1", "bash", ToolPhase::Running, "echo dry-run");
    thread::sleep(Duration::from_millis(20));
    if cancel.load(Ordering::SeqCst) {
        let _ = tx.send(TurnEvent::Done(
            Err(crate::repl::TURN_CANCELLED.to_string()),
        ));
        return;
    }
    dry_run_emit_tool(tx, "t1", "bash", ToolPhase::Succeeded, "exit 0");
    dry_run_emit_tool(tx, "t2", "read", ToolPhase::Running, "DRY_RUN.md");
    thread::sleep(Duration::from_millis(15));
    if cancel.load(Ordering::SeqCst) {
        let _ = tx.send(TurnEvent::Done(
            Err(crate::repl::TURN_CANCELLED.to_string()),
        ));
        return;
    }
    dry_run_emit_tool(tx, "t2", "read", ToolPhase::Succeeded, "ok");

    let chunks = dry_run_chunks(prompt);
    for partial in &chunks {
        if cancel.load(Ordering::SeqCst) {
            let _ = tx.send(TurnEvent::Done(
                Err(crate::repl::TURN_CANCELLED.to_string()),
            ));
            return;
        }
        let _ = tx.send(TurnEvent::Partial(partial.clone()));
        thread::sleep(Duration::from_millis(25));
    }
    let final_text = chunks
        .last()
        .cloned()
        .unwrap_or_else(|| dry_run_reply(prompt));
    if cancel.load(Ordering::SeqCst) {
        let _ = tx.send(TurnEvent::Done(
            Err(crate::repl::TURN_CANCELLED.to_string()),
        ));
        return;
    }
    let _ = tx.send(TurnEvent::Done(Ok(final_text)));
}

#[cfg(feature = "tui")]
fn draw_chat(frame: &mut ratatui::Frame<'_>, app: &ChatApp) {
    use ratatui::layout::{Constraint, Direction, Layout};
    use ratatui::style::{Color, Modifier, Style};
    use ratatui::text::{Line, Span};
    use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

    let tool_lines = 1u16 + u16::from(format_tool_detail_line(app).is_some());
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(tool_lines),
            Constraint::Length(4),
            Constraint::Length(1),
        ])
        .split(frame.area());

    let header = format!("brain={} · {}", app.brain, app.status);
    frame.render_widget(
        Paragraph::new(header).style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        chunks[0],
    );

    let mut lines: Vec<Line<'_>> = Vec::new();
    for m in &app.messages {
        let color = match m.role {
            "user" => Color::Yellow,
            "assistant" => Color::Green,
            _ => Color::DarkGray,
        };
        let label = role_label(m.role);
        let is_live = app.streaming
            && m.role == "assistant"
            && app
                .messages
                .last()
                .is_some_and(|last| std::ptr::eq(m, last));
        let body = if is_live {
            stream_display_text(&m.text)
        } else if m.text.chars().count() > 2_400 {
            // Fertige Riesenantworten einklappen — Detail steht im Session-Log.
            let head: String = m.text.chars().take(2_000).collect();
            format!(
                "{head}\n…(+{} Zeichen, siehe Session-Log)",
                m.text.chars().count().saturating_sub(2_000)
            )
        } else {
            m.text.clone()
        };
        let mut first = true;
        for line in body.lines() {
            let last_line = body.lines().last().unwrap_or("");
            let suffix = if is_live
                && ((first && body.lines().count() <= 1) || (!first && line == last_line))
            {
                " ▌"
            } else {
                ""
            };
            if first {
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("{label:>3} │ "),
                        Style::default().fg(color).add_modifier(Modifier::BOLD),
                    ),
                    Span::raw(format!("{line}{suffix}")),
                ]));
                first = false;
            } else {
                lines.push(Line::from(vec![
                    Span::styled("    │ ", Style::default().fg(color)),
                    Span::raw(format!("{line}{suffix}")),
                ]));
            }
        }
        if body.is_empty() {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{label:>3} │ "),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ),
                Span::raw(if is_live { "▌" } else { "" }),
            ]));
        }
    }
    let transcript = Paragraph::new(lines)
        .block(Block::default().borders(Borders::ALL).title("Chat"))
        .wrap(Wrap { trim: false })
        .scroll((app.scroll, 0));
    frame.render_widget(transcript, chunks[1]);

    let mut tool_text = format_tool_status_line(app);
    if let Some(detail) = format_tool_detail_line(app) {
        tool_text.push('\n');
        tool_text.push_str(&detail);
    }
    let tool_color = if app.tools.iter().any(|t| t.phase == ToolPhase::Failed) {
        Color::Red
    } else if app
        .tools
        .iter()
        .any(|t| matches!(t.phase, ToolPhase::Pending | ToolPhase::Running))
    {
        Color::Yellow
    } else if app.tools.is_empty() {
        Color::DarkGray
    } else {
        Color::Magenta
    };
    frame.render_widget(
        Paragraph::new(tool_text).style(Style::default().fg(tool_color)),
        chunks[2],
    );

    let input = Paragraph::new(app.input.as_str())
        .block(Block::default().borders(Borders::ALL).title("Input"))
        .wrap(Wrap { trim: false });
    frame.render_widget(input, chunks[3]);

    let footer = if app.running {
        "Esc cancel turn | Ctrl+C cancel | Tab tool detail | … Antwort streamt"
    } else {
        "Esc quit | Enter send | Shift+Enter newline | Ctrl+N new chat | Tab tool detail | ↑↓ history | PgUp/PgDn scroll"
    };
    frame.render_widget(Paragraph::new(footer), chunks[4]);
}

#[cfg(not(feature = "tui"))]
pub fn run_chat(_brain: &str, _headless: bool, _dry_run: bool, _enable_tools: bool) -> i32 {
    eprintln!("webagent chat requires building with `--features tui`");
    2
}

#[cfg(test)]
mod tests {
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
    fn tool_status_line_zeigt_nur_letzte_eintraege() {
        let mut app = ChatApp::default();
        for i in 0..8 {
            app.tools.push(ToolActivity {
                id: format!("c{i}"),
                name: format!("t{i}"),
                phase: ToolPhase::Succeeded,
                detail: String::new(),
            });
        }
        let line = format_tool_status_line(&app);
        assert!(line.contains("…2 · "));
        assert!(line.contains("t7[ok]") || line.contains("t7["));
        assert!(!line.contains("t0["));
    }

    #[test]
    fn submit_leert_input_und_haengt_user_an() {
        let mut app = ChatApp {
            input: "Hallo\nWelt".to_string(),
            ..ChatApp::default()
        };
        let sent = submit_input(&mut app).expect("nicht leer");
        assert_eq!(sent, "Hallo\nWelt");
        assert!(app.input.is_empty());
        assert_eq!(app.messages.len(), 1);
        assert_eq!(app.messages[0].role, "user");
    }

    #[test]
    fn history_keine_doppelten() {
        let mut h = Vec::new();
        push_history(&mut h, "a");
        push_history(&mut h, "a");
        assert_eq!(h.len(), 1);
        push_history(&mut h, "b");
        assert_eq!(h.len(), 2);
    }

    #[test]
    fn history_navigation() {
        let mut app = ChatApp::default();
        push_history(&mut app.input_history, "eins");
        push_history(&mut app.input_history, "zwei");
        history_prev(&mut app);
        assert_eq!(app.input, "zwei");
        history_prev(&mut app);
        assert_eq!(app.input, "eins");
        history_next(&mut app);
        assert_eq!(app.input, "zwei");
    }

    #[test]
    fn continuity_erster_turn_ist_fresh() {
        assert_eq!(
            session_turn_kind(false, false),
            SessionTurnKind::Fresh,
            "ohne aktive Konversation muss Fresh/new_chat greifen"
        );
    }

    #[test]
    fn continuity_folge_turn_ist_continue() {
        assert_eq!(
            session_turn_kind(true, false),
            SessionTurnKind::Continue,
            "aktive Konversation darf keinen new_chat auslösen"
        );
    }

    #[test]
    fn continuity_explizites_new_resettet_auf_fresh() {
        let mut app = ChatApp::default();
        mark_turn_succeeded(&mut app);
        assert_eq!(begin_session_turn(&mut app), SessionTurnKind::Continue);
        request_new_chat(&mut app);
        assert!(!app.conversation_active);
        assert!(app.force_new_chat);
        assert_eq!(begin_session_turn(&mut app), SessionTurnKind::Fresh);
        assert!(!app.force_new_chat);
        // Fehlschlag vor Erfolg → weiter Fresh, kein Continue ohne Beleg.
        assert_eq!(begin_session_turn(&mut app), SessionTurnKind::Fresh);
        mark_turn_succeeded(&mut app);
        assert_eq!(begin_session_turn(&mut app), SessionTurnKind::Continue);
    }

    #[test]
    fn continuity_pool_routing_matches_session_turn_kind() {
        // Spiegel der Pool-Invariante in repl::pool::should_trigger_new_chat:
        // Fresh → new_chat, Continue → kein new_chat.
        assert!(matches!(
            session_turn_kind(false, false),
            SessionTurnKind::Fresh
        ));
        assert!(matches!(
            session_turn_kind(true, false),
            SessionTurnKind::Continue
        ));
        assert!(matches!(
            session_turn_kind(true, true),
            SessionTurnKind::Fresh
        ));
    }

    #[test]
    fn dry_run_echo_prefix() {
        assert_eq!(dry_run_reply("ping"), "DRY_RUN: ping");
    }

    #[test]
    fn esc_idle_quittiert_app() {
        assert_eq!(esc_action(false), EscAction::Quit);
    }

    #[test]
    fn esc_running_cancels_turn() {
        assert_eq!(esc_action(true), EscAction::CancelInFlight);
    }

    #[test]
    fn stream_partials_wachsen_in_einer_assistant_zeile() {
        let mut app = ChatApp {
            running: true,
            ..ChatApp::default()
        };
        apply_partial(&mut app, "Hel");
        apply_partial(&mut app, "Hello");
        apply_partial(&mut app, "Hello!");
        assert_eq!(app.messages.len(), 1);
        assert_eq!(app.messages[0].role, "assistant");
        assert_eq!(app.messages[0].text, "Hello!");
        assert!(app.streaming);
        finish_turn_ok(&mut app, "Hello!");
        assert!(!app.streaming);
        assert!(!app.running);
        assert!(app.conversation_active);
        assert_eq!(app.messages.len(), 1);
    }

    #[test]
    fn cancel_nach_partial_kein_continuity_erfolg() {
        let mut app = ChatApp {
            running: true,
            ..ChatApp::default()
        };
        apply_partial(&mut app, "halb");
        finish_turn_cancelled(&mut app);
        assert!(!app.running);
        assert!(!app.streaming);
        assert!(!app.conversation_active);
        assert_eq!(app.status, "abgebrochen");
        assert!(app.messages.iter().any(|m| m.role == "system"));
        // Nächster Turn bleibt Fresh.
        assert_eq!(begin_session_turn(&mut app), SessionTurnKind::Fresh);
    }

    #[test]
    fn cancel_nach_erfolg_bleibt_continue() {
        let mut app = ChatApp::default();
        finish_turn_ok(&mut app, "eins");
        assert!(app.conversation_active);
        app.running = true;
        apply_partial(&mut app, "zwei…");
        finish_turn_cancelled(&mut app);
        assert!(app.conversation_active);
        assert_eq!(begin_session_turn(&mut app), SessionTurnKind::Continue);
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
    fn tool_status_idle_zeigt_em_dash() {
        let app = ChatApp::default();
        assert_eq!(format_tool_status_line(&app), "tools: —");
        assert!(format_tool_detail_line(&app).is_none());
    }

    #[test]
    fn tool_status_upsert_und_phasen() {
        let mut app = ChatApp::default();
        upsert_tool(&mut app, "1", "bash", ToolPhase::Pending, "ls");
        assert_eq!(format_tool_status_line(&app), "tools: bash[pending]");
        upsert_tool(&mut app, "1", "bash", ToolPhase::Running, "ls");
        upsert_tool(&mut app, "2", "read", ToolPhase::Succeeded, "ok");
        assert_eq!(
            format_tool_status_line(&app),
            "tools: bash[running] · read[ok]"
        );
        assert_eq!(app.tools.len(), 2);
        assert_eq!(app.tools[0].phase, ToolPhase::Running);
    }

    #[test]
    fn tool_status_cancel_markiert_inflight() {
        let mut app = ChatApp {
            running: true,
            ..ChatApp::default()
        };
        upsert_tool(&mut app, "a", "bash", ToolPhase::Running, "sleep");
        upsert_tool(&mut app, "b", "read", ToolPhase::Succeeded, "done");
        finish_turn_cancelled(&mut app);
        assert_eq!(app.tools[0].phase, ToolPhase::Cancelled);
        assert_eq!(app.tools[1].phase, ToolPhase::Succeeded);
        assert!(format_tool_status_line(&app).contains("bash[cancel]"));
        assert!(format_tool_status_line(&app).contains("read[ok]"));
    }

    #[test]
    fn tool_status_detail_toggle_und_clear() {
        let mut app = ChatApp::default();
        upsert_tool(&mut app, "1", "bash", ToolPhase::Succeeded, "exit 0");
        toggle_tools_detail(&mut app);
        assert!(app.tools_detail_open);
        let detail = format_tool_detail_line(&app).expect("detail");
        assert!(detail.contains("bash"));
        assert!(detail.contains("exit 0"));
        clear_tools(&mut app);
        assert!(app.tools.is_empty());
        assert!(!app.tools_detail_open);
        assert_eq!(format_tool_status_line(&app), "tools: —");
    }

    #[test]
    fn tool_status_clear_vor_neuem_turn_erhaelt_continuity() {
        let mut app = ChatApp::default();
        finish_turn_ok(&mut app, "eins");
        upsert_tool(&mut app, "old", "bash", ToolPhase::Succeeded, "alt");
        assert!(app.conversation_active);
        let kind = begin_session_turn(&mut app);
        clear_tools(&mut app);
        assert_eq!(kind, SessionTurnKind::Continue);
        assert!(app.tools.is_empty());
        assert_eq!(format_tool_status_line(&app), "tools: —");
    }
}
