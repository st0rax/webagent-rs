//! Terminal-Chat (Issue #116 / T-1024): Viewport + mehrzeiliges Eingabefeld.
//! Getrennt von Pool-`tui` und zeilenweisem `repl`.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: &'static str,
    pub text: String,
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

fn dry_run_reply(prompt: &str) -> String {
    format!("DRY_RUN: {prompt}")
}

#[cfg(feature = "tui")]
pub fn run_chat(brain: &str, headless: bool, dry_run: bool) -> i32 {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use std::io::{self, stdout, Write};

    use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
    use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
    use crossterm::ExecutableCommand;
    use ratatui::{
        backend::CrosstermBackend,
        layout::{Constraint, Direction, Layout},
        style::{Color, Modifier, Style},
        text::{Line, Span},
        widgets::{Block, Borders, Paragraph, Wrap},
        Frame, Terminal,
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
    app.messages.push(ChatMessage {
        role: "system",
        text: "Terminal-Chat (T-1024). Enter senden, Shift+Enter neue Zeile, Esc beenden."
            .to_string(),
    });

    if let Err(e) = terminal::enable_raw_mode() {
        eprintln!("raw mode: {e}");
        return 1;
    }
    let mut stdout = stdout();
    if let Err(e) = stdout.execute(EnterAlternateScreen) {
        let _ = terminal::disable_raw_mode();
        eprintln!("alternate screen: {e}");
        return 1;
    }
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = match Terminal::new(backend) {
        Ok(t) => t,
        Err(e) => {
            let _ = terminal::disable_raw_mode();
            eprintln!("Terminal: {e}");
            return 1;
        }
    };
    let mut should_quit = false;
    let (tx, rx) = mpsc::channel();

    while !should_quit {
        if let Ok(result) = rx.try_recv() {
            app.running = false;
            app.status = "bereit".to_string();
            match result {
                Ok(text) => app.messages.push(ChatMessage {
                    role: "assistant",
                    text,
                }),
                Err(e) => {
                    app.status = "fehler".to_string();
                    app.messages.push(ChatMessage {
                        role: "system",
                        text: format!("Fehler: {e}"),
                    });
                }
            }
        }

        if let Err(e) = terminal.draw(|f| draw_chat(f, &app)) {
            eprintln!("draw: {e}");
            break;
        }

        if event::poll(Duration::from_millis(120)).unwrap_or(false) {
            if let Ok(Event::Key(key)) = event::read() {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                match key.code {
                    KeyCode::Esc => should_quit = true,
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        should_quit = true
                    }
                    KeyCode::Enter if key.modifiers.contains(KeyModifiers::SHIFT) => {
                        input_insert(&mut app, '\n');
                    }
                    KeyCode::Enter if !app.running => {
                        let Some(prompt) = submit_input(&mut app) else {
                            continue;
                        };
                        if dry_run {
                            app.messages.push(ChatMessage {
                                role: "assistant",
                                text: dry_run_reply(&prompt),
                            });
                        } else {
                            app.running = true;
                            app.status = "läuft …".to_string();
                            let brain = app.brain.clone();
                            let tx = tx.clone();
                            thread::spawn(move || {
                                let out =
                                    crate::repl::isolated_query(&brain, &prompt, headless, None);
                                let _ = tx.send(out);
                            });
                        }
                    }
                    KeyCode::Backspace => input_backspace(&mut app),
                    KeyCode::Up if app.input.is_empty() => history_prev(&mut app),
                    KeyCode::Down if app.input.is_empty() => history_next(&mut app),
                    KeyCode::PageUp => scroll_up(&mut app, 5),
                    KeyCode::PageDown => scroll_down(&mut app, 5),
                    KeyCode::Char(c) if !app.running => input_insert(&mut app, c),
                    _ => {}
                }
            }
        }
    }

    let _ = terminal::disable_raw_mode();
    let _ = stdout().execute(LeaveAlternateScreen);
    let _ = stdout().flush();
    0
}

#[cfg(feature = "tui")]
fn draw_chat(frame: &mut Frame<'_>, app: &ChatApp) {
    use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(3),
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
            _ => Color::Gray,
        };
        lines.push(Line::from(vec![
            Span::styled(format!("[{}] ", m.role), Style::default().fg(color)),
            Span::raw(m.text.replace('\n', " ¶ ")),
        ]));
    }
    let transcript = Paragraph::new(lines)
        .block(Block::default().borders(Borders::ALL).title("Chat"))
        .wrap(Wrap { trim: false })
        .scroll((app.scroll, 0));
    frame.render_widget(transcript, chunks[1]);

    let input = Paragraph::new(app.input.as_str())
        .block(Block::default().borders(Borders::ALL).title("Input"))
        .wrap(Wrap { trim: false });
    frame.render_widget(input, chunks[2]);

    let footer = if app.running {
        "Esc quit | Enter send | Shift+Enter newline | … Antwort läuft"
    } else {
        "Esc quit | Enter send | Shift+Enter newline | ↑↓ history | PgUp/PgDn scroll"
    };
    frame.render_widget(Paragraph::new(footer), chunks[3]);
}

#[cfg(not(feature = "tui"))]
pub fn run_chat(_brain: &str, _headless: bool, _dry_run: bool) -> i32 {
    eprintln!("webagent chat requires building with `--features tui`");
    2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submit_leert_input_und_haengt_user_an() {
        let mut app = ChatApp::default();
        app.input = "Hallo\nWelt".to_string();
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
}
