//! Chat-App-Zustand, Continuity-Invariante, Eingabe/History und Tool-Leiste.

use webagent_core::session_log;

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
    session_log::append_chat("system", &text, None);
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
    session_log::append_chat("user", &owned, None);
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

#[cfg(test)]
mod tests {
    use super::super::messages::{
        apply_partial, finish_turn_cancelled, finish_turn_ok, format_tool_detail_line,
        format_tool_status_line,
    };
    use super::*;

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
    fn esc_idle_quittiert_app() {
        assert_eq!(esc_action(false), EscAction::Quit);
    }

    #[test]
    fn esc_running_cancels_turn() {
        assert_eq!(esc_action(true), EscAction::CancelInFlight);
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
