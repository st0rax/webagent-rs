//! Interaktive REPL mit persistenter Browser-Session und Slash-Befehlen.
//!
//! Portiert die Kern-UX aus `cli.py::cmd_repl` (ohne Genius-Council).
//!
//! Aufteilung (T-1081):
//! - `session` — `ReplSession`, `SessionStats`, Sitzungs- und Brain-Zustand
//! - `banner` — Willkommens-, Hilfe- und Status-Ausgaben
//! - `slash` — Slash-Befehl-Dispatch (`handle_line`, `handle_slash`) mit Seiteneffekten
//! - `run` — REPL-Hauptschleife (`run_repl`, `show_welcome`)
//! - `history` — `/memory` / `/remember` / `/forget` über MemoryStore
//! - `completion` — reserviert: Kandidaten für Tab-Vervollständigung
//! - `commands` — reiner Slash-Parser (`SlashCommand`, `ReplAction`, `parse_slash_command`)
//! - `autonomous` / `pool` / `play` / `text` — zuvor ausgelagerte Teile (unverändert)
//!
//! `loop` liess sich nicht als Dateiname verwenden (Rust-Keyword); die
//! Hauptschleife lebt daher in `run.rs`.

mod autonomous;
mod banner;
pub mod commands;
mod completion;
mod history;
mod play;
mod pool;
mod run;
mod session;
mod slash;
mod text;

pub use commands::parse_slash_command;
pub use commands::{ReplAction, SlashCommand};
pub use play::run_play;
pub use pool::{isolated_query, PersistentQueryPool, TURN_CANCELLED};
pub use run::run_repl;
