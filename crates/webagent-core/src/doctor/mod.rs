//! Doctor-Check pro Brain — Phase 1: Login-Zustand, Selektor, Profil-Lock, letzte Antwort, Recovery.
//!
//! Früher als einzelne Datei `doctor.rs` geführt, nun als Modulbaum unter `doctor/`:
//! - [`check`] `BrainCheck`, `DoctorReport`
//! - [`locks`] `stat_mtime`, `find_lock_files`
//! - [`runs`] Lauf-Verzeichnisse lesen, `meta.json` parsen, Lauf-Alter bestimmen
//! - [`infer`] `infer_login_state` aus Runs, Meta und Transkript-Zeilen
//! - [`recovery`] `build_recovery_hint`
//! - [`run_all`] `check_brain`, `run_doctor`
//!
//! Öffentliche Pfade (`crate::doctor::*`, `webagent::doctor::*`,
//! `webagent_core::doctor::*`) bleiben unverändert.

mod check;
mod infer;
mod locks;
mod recovery;
mod runs;
mod run_all;
#[cfg(test)]
mod tests;

pub use check::{BrainCheck, DoctorReport};
pub use infer::infer_login_state;
pub use locks::find_lock_files;
pub use recovery::build_recovery_hint;
pub use runs::{find_last_done_run, find_recent_run_meta};
pub use run_all::{check_brain, run_doctor};
