//! Befehle, die eine Brain-Oberflaeche bedienen oder vermessen:
//! Bilderwand, Bereiche, Segmentleisten, Menues, Schalter, Modelle,
//! Screenshots, Surveys, Oberflaechen-Proben und das Quest-Log.
//!
//! Ursprungsdatei war `src/commands/ui.rs` (1203 LOC, T-1080). Das Verhalten
//! blieb unveraendert; nur die Modulgrenzen und Dateizuordnungen aendern sich:
//!
//! - `handlers` — Kommando-Einstiegspunkte: `wall`, `section`, `mode`, `menu`,
//!   `toggle`, `model`
//! - `capture` — Screenshots und Oberflaechen-Survey: `shot`, `survey`,
//!   `write_ui_options`
//! - `probe` — Oberflaechen-Probe, Selektor-Erhebung und URL->Brain-ID:
//!   `probe`, `brain_id_from_url`, `selectors_from_proposals`
//! - `quests` — Capability-Level-Anzeige: `quests`, `level_bar`
//!
//! Die CLI-Dispatcher in `src/main.rs` rufen unverändert
//! `commands::ui::{cmd_*, ...}` auf.

pub mod capture;
pub mod handlers;
pub mod probe;
pub mod quests;

pub use capture::{cmd_shot, cmd_survey};
pub use handlers::{cmd_menu, cmd_mode, cmd_model, cmd_section, cmd_toggle, cmd_wall};
pub use probe::cmd_probe;
pub use quests::cmd_quests;
