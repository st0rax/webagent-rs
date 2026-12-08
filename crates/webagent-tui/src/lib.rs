//! WebAgent TUI / REPL library (T-1052).
//!
//! Extracted from the root crate. Root re-exports these modules so existing
//! `crate::<module>` / `webagent::<module>` paths keep working.
//!
//! `repl`, `welcome`, `canary`, and `autoresearch` moved with the TUI surface
//! to keep the dependency graph acyclic (libraries must not depend on root).
//! Controller-backed Phase-B benchmark runs stay on root via
//! [`bin_hooks::set_phase_b_runner`].

pub mod autoresearch;
pub mod bin_hooks;
pub mod brain_grid;
pub mod brain_wall;
pub mod canary;
#[cfg(feature = "tui")]
pub mod chat_agent;
pub mod chat_tui;
pub mod repl;
pub mod tui;
pub mod tui_ansi;
#[cfg(feature = "tui")]
pub mod tui_bench;
pub mod tui_config;
#[cfg(feature = "tui")]
pub mod tui_footer;
#[cfg(feature = "tui")]
pub mod tui_keys;
pub mod tui_load;
#[cfg(feature = "tui")]
pub mod tui_mouse;
#[cfg(feature = "tui")]
pub mod tui_render;
pub mod tui_state;
#[cfg(feature = "tui")]
pub mod tui_widgets;
pub mod welcome;
