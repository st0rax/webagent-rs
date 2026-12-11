//! WebAgent Web UI library (T-1051).
//!
//! Extracted from the root crate. Root re-exports these modules so existing
//! `crate::<module>` / `webagent::<module>` paths keep working.
//!
//! `group_run` and `fakebrain` moved with the UI because `web_ui_api` owns
//! those routes/tests and libraries must not depend on the root crate.

pub mod fakebrain;
pub mod group_run;
pub mod launcher;
pub mod launcher_github;
pub mod web_ui;
pub mod web_ui_api;
