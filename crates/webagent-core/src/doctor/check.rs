//! Ein einzelner Doctor-Check (`BrainCheck`) und der aggregierte Bericht (`DoctorReport`).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Ergebnis des Doctor-Checks für ein einzelnes Gehirn.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainCheck {
    pub brain_id: String,
    pub selectors_ok: bool,
    #[serde(default)]
    pub selectors_path: String,
    #[serde(default)]
    pub selectors_mtime: String,
    #[serde(default)]
    pub profile_dir: String,
    pub profile_exists: bool,
    #[serde(default)]
    pub profile_lock_files: Vec<String>,
    #[serde(default)]
    pub last_done_run: String,
    #[serde(default)]
    pub last_done_run_age_hours: f64,
    #[serde(default)]
    pub login_state: String,
    #[serde(default)]
    pub recovery_hint: String,
}

impl BrainCheck {
    pub fn healthy(&self) -> bool {
        self.selectors_ok
            && self.profile_exists
            && self.profile_lock_files.is_empty()
            && self.login_state != "error"
            && self.login_state != "login_required"
    }
}

impl Default for BrainCheck {
    fn default() -> Self {
        Self {
            brain_id: String::new(),
            selectors_ok: false,
            selectors_path: String::new(),
            selectors_mtime: String::new(),
            profile_dir: String::new(),
            profile_exists: false,
            profile_lock_files: Vec::new(),
            last_done_run: String::new(),
            last_done_run_age_hours: -1.0,
            login_state: "unknown".to_string(),
            recovery_hint: String::new(),
        }
    }
}

/// Aggregierter Doctor-Bericht über alle geprüften Gehirne.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DoctorReport {
    pub timestamp: String,
    #[serde(default)]
    pub brains: HashMap<String, BrainCheck>,
}

impl DoctorReport {
    pub fn healthy_brain_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .brains
            .iter()
            .filter(|(_, bc)| bc.healthy())
            .map(|(bid, _)| bid.clone())
            .collect();
        ids.sort();
        ids
    }

    pub fn unhealthy_brain_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .brains
            .iter()
            .filter(|(_, bc)| !bc.healthy())
            .map(|(bid, _)| bid.clone())
            .collect();
        ids.sort();
        ids
    }

    pub fn ok(&self) -> bool {
        self.unhealthy_brain_ids().is_empty()
    }
}
