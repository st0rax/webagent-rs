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
//!
//! Seit T-1077 als Modul unter `chat_tui/` aufgeteilt (`app`, `messages`,
//! `run`); ehemals war alles in einer einzelnen Datei `src/chat_tui.rs`.
//! Alle ehemals `pub` Items bleiben unter `crate::chat_tui::...` erreichbar.

pub mod app;
pub mod messages;

#[cfg(feature = "tui")]
pub mod run;

pub use app::{
    begin_session_turn, cancel_inflight_tools, clear_tools, esc_action, history_next, history_prev,
    input_backspace, input_insert, mark_turn_succeeded, push_history, request_new_chat,
    scroll_down, scroll_up, session_turn_kind, submit_input, toggle_tools_detail, upsert_tool,
};
pub use app::{ChatApp, ChatMessage, EscAction, SessionTurnKind, ToolActivity, ToolPhase};
pub use messages::{
    apply_partial, finish_turn_cancelled, finish_turn_err, finish_turn_ok, format_tool_detail_line,
    format_tool_status_line, split_stoerung_note, stream_display_text,
};
#[cfg(any(feature = "tui", test))]
pub use messages::{dry_run_chunks, dry_run_reply};

#[cfg(feature = "tui")]
pub(crate) use run::TurnEvent;
