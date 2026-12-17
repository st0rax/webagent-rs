//! `run_chat`: interaktiver Terminal-Chat mit crossterm/ratatui (nur `tui`).
//! Enthält den Event-Loop, Dry-Run-Simulation und das Rendering.

use super::app::{
    begin_session_turn, clear_tools, esc_action, history_next, history_prev, input_backspace,
    input_insert, request_new_chat, scroll_down, scroll_up, submit_input, toggle_tools_detail,
    upsert_tool, EscAction, SessionTurnKind,
};
use super::messages::{
    apply_partial, dry_run_chunks, dry_run_reply, finish_turn_cancelled as finish_cancelled,
    finish_turn_err, finish_turn_ok, format_tool_detail_line, format_tool_status_line, role_label,
    split_stoerung_note, stream_display_text,
};
use crate::chat_agent::{managed_browser_tools, run_agent_turn, DEFAULT_MAX_ROUNDS};
use crate::repl::{PersistentQueryPool, TURN_CANCELLED};

/// Chat braucht einen eigenen WebView-Pfad: Shared-Bridge (`api serve` +
/// `WEBAGENT_USE_SHARED_BROWSER=1`) hält oft den Thread — dann scheitert
/// `navigate` mit Page-Befehl-Timeout (z.B. claude.ai/new in ~8s).
/// Defaults nur setzen, wenn der Caller nichts explizit gesetzt hat; Launcher
/// kann dieselben Vars schon vorher setzen und die Bridge stoppen.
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

#[derive(Debug)]
pub(crate) enum TurnEvent {
    Partial(String),
    Tool {
        id: String,
        name: String,
        phase: super::app::ToolPhase,
        detail: String,
    },
    Done(Result<String, String>),
}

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

    let mut app = super::app::ChatApp {
        brain: brain.to_string(),
        status: if dry_run {
            "dry-run".to_string()
        } else {
            "bereit".to_string()
        },
        ..Default::default()
    };
    let welcome = if enable_tools {
        "Coding-Agent-Chat. Tools: read/bash/edit/write. Enter senden, Shift+Enter neue Zeile, Ctrl+N neuer Chat, Tab Tool-Detail, Esc bricht Turn ab / beendet."
    } else {
        "Terminal-Chat (--no-tools). Enter senden, Shift+Enter neue Zeile, Ctrl+N neuer Chat, Esc bricht Turn ab / beendet."
    };
    app.messages.push(super::app::ChatMessage {
        role: "system",
        text: welcome.to_string(),
    });
    webagent_core::session_log::append_chat("system", welcome, None);
    if let Some(p) = webagent_core::session_log::current_log_path() {
        app.messages.push(super::app::ChatMessage {
            role: "system",
            text: format!("Session-Log: {}", p.display()),
        });
    }
    if enable_tools {
        if let Ok(cwd) = std::env::current_dir() {
            app.messages.push(super::app::ChatMessage {
                role: "system",
                text: format!("Workspace: {}", cwd.display()),
            });
        }
    }
    if stopped_bridge {
        let note = "Hinweis: lokale api-serve-Bridge gestoppt (Shared-WebView blockierte sonst die Chat-Navigation). Watchdog/ensure-bridge starten sie spaeter neu.";
        app.messages.push(super::app::ChatMessage {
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
        Some(Arc::new(PersistentQueryPool::new(
            &[app.brain.clone()],
            headless,
        )))
    };
    let tool_runner = if enable_tools && !dry_run {
        match ManagedToolRunner::new() {
            Ok(runner) => Some(Arc::new(Mutex::new(runner))),
            Err(err) => {
                app.messages.push(super::app::ChatMessage {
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
        Some(managed_browser_tools())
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
                        app.messages.push(super::app::ChatMessage {
                            role: "system",
                            text: n,
                        });
                    }
                    finish_turn_ok(&mut app, body);
                }
                TurnEvent::Done(Err(e)) if e == TURN_CANCELLED || e == "abgebrochen" => {
                    cancel_flag = None;
                    finish_cancelled(&mut app);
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
                                    let out = run_agent_turn(
                                        &pool,
                                        &brain,
                                        &prompt,
                                        kind,
                                        &mut guard,
                                        &tools,
                                        DEFAULT_MAX_ROUNDS,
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
                    KeyCode::PageUp => scroll_up(&mut app, 5),
                    KeyCode::PageDown => scroll_down(&mut app, 5),
                    KeyCode::Up if !app.running && app.input.is_empty() => history_prev(&mut app),
                    KeyCode::Down if !app.running && app.input.is_empty() => history_next(&mut app),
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

fn dry_run_emit_tool(
    tx: &std::sync::mpsc::Sender<TurnEvent>,
    id: &str,
    name: &str,
    phase: super::app::ToolPhase,
    detail: &str,
) {
    let _ = tx.send(TurnEvent::Tool {
        id: id.to_string(),
        name: name.to_string(),
        phase,
        detail: detail.to_string(),
    });
}

fn dry_run_stream_turn(
    prompt: &str,
    cancel: &std::sync::atomic::AtomicBool,
    tx: &std::sync::mpsc::Sender<TurnEvent>,
) {
    use std::sync::atomic::Ordering;
    use std::thread;
    use std::time::Duration;

    // Slice 3: simulierte Tool-Zyklen (kein Agent-Controller, nur UI-Pfad).
    dry_run_emit_tool(
        tx,
        "t1",
        "bash",
        super::app::ToolPhase::Pending,
        "echo dry-run",
    );
    thread::sleep(Duration::from_millis(20));
    if cancel.load(Ordering::SeqCst) {
        let _ = tx.send(TurnEvent::Done(Err(TURN_CANCELLED.to_string())));
        return;
    }
    dry_run_emit_tool(
        tx,
        "t1",
        "bash",
        super::app::ToolPhase::Running,
        "echo dry-run",
    );
    thread::sleep(Duration::from_millis(20));
    if cancel.load(Ordering::SeqCst) {
        let _ = tx.send(TurnEvent::Done(Err(TURN_CANCELLED.to_string())));
        return;
    }
    dry_run_emit_tool(tx, "t1", "bash", super::app::ToolPhase::Succeeded, "exit 0");
    dry_run_emit_tool(
        tx,
        "t2",
        "read",
        super::app::ToolPhase::Running,
        "DRY_RUN.md",
    );
    thread::sleep(Duration::from_millis(15));
    if cancel.load(Ordering::SeqCst) {
        let _ = tx.send(TurnEvent::Done(Err(TURN_CANCELLED.to_string())));
        return;
    }
    dry_run_emit_tool(tx, "t2", "read", super::app::ToolPhase::Succeeded, "ok");

    let chunks = dry_run_chunks(prompt);
    for partial in &chunks {
        if cancel.load(Ordering::SeqCst) {
            let _ = tx.send(TurnEvent::Done(Err(TURN_CANCELLED.to_string())));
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
        let _ = tx.send(TurnEvent::Done(Err(TURN_CANCELLED.to_string())));
        return;
    }
    let _ = tx.send(TurnEvent::Done(Ok(final_text)));
}

fn draw_chat(frame: &mut ratatui::Frame<'_>, app: &super::app::ChatApp) {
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
    let tool_color = if app
        .tools
        .iter()
        .any(|t| t.phase == super::app::ToolPhase::Failed)
    {
        Color::Red
    } else if app.tools.iter().any(|t| {
        matches!(
            t.phase,
            super::app::ToolPhase::Pending | super::app::ToolPhase::Running
        )
    }) {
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
