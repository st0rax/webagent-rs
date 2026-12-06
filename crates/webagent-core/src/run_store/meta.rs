//! RunMeta, Recovery-Receipt und Status-Helfer.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::handoff::CrossBrainHandoffEnvelope;

/// Quittung fuer eine Torn-Tail-Quarantaene (T-808-Abnahme).
///
/// Wird ZUSAMMEN mit dem unveraendert abgelegten Tail geschrieben, damit eine
/// spätere Auswertung den Vorfall nachvollziehen kann, ohne still reparieren
/// zu müssen.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecoveryReceipt {
    pub run_id: String,
    pub created_at_rfc3339: String,
    pub valid_entries: usize,
    pub torn_entries: usize,
    pub quarantine_file: String,
    pub reason: String,
}

/// Terminal-Status, die nicht mehr geändert werden können.
///
/// `recovery_required` ist PERSISTENZ-Terminal (T-808): die Eventkette hatte
/// einen Torn Tail / eine Unterbrechung, die erst quarantaniert werden muss,
/// bevor der Lauf beobachtend weiterlaufen darf. Es ist fail-closed — ein
/// stilles Weiterschreiben waere Datenverlust.
pub(super) const TERMINAL_STATUSES: &[&str] = &[
    "done",
    "failed",
    "interrupted",
    "never_started",
    "protocol_error",
    "recovery_required",
];

/// Ausgangsstatus fuer einen verwaisten, nicht mehr laufenden Run.
///
/// Ein Run mit `cycles == 0` wurde angelegt, hat aber nie eine Schleife
/// ausgefuehrt — er ist nie wirklich gestartet und daher kein Abbruch, sondern
/// ein Nichtereignis (`never_started`). Erst ein Run mit tatsaechlicher Arbeit
/// (`cycles >= 1`), der mitten in der Ausfuehrung abbrach, ist `interrupted`.
pub fn stale_status(cycles: u32) -> &'static str {
    if cycles == 0 {
        "never_started"
    } else {
        "interrupted"
    }
}

/// Bestimmt den Status eines verwaisten Runs anhand seiner tatsaechlich
/// persistierten Arbeit.
///
/// `cycles` ist kein verlaesslicher Aktivitaetszaehler: der Controller schreibt
/// ihn erst beim geordneten Abschluss zurueck. Nach einem harten Prozessabbruch
/// kann ein Run deshalb `cycles == 0` haben, obwohl bereits Actions ausgefuehrt
/// und Observations gespeichert wurden. Solche Laeufe sind `interrupted`, nicht
/// `never_started`.
pub fn stale_status_for(meta: &RunMeta) -> &'static str {
    let observation_bytes = meta
        .extra
        .get("observation_bytes")
        .and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        })
        .unwrap_or(0);
    let act_steps = meta
        .extra
        .get("act_steps")
        .and_then(|value| value.as_u64())
        .unwrap_or(0);

    if meta.cycles > 0
        || !meta.completed_actions.is_empty()
        || observation_bytes > 0
        || act_steps > 0
    {
        "interrupted"
    } else {
        "never_started"
    }
}

/// Nicht-laufende Status (außer Terminal).
pub(super) const NON_RUNNING_STATUSES: &[&str] = &[
    "brain_incomplete",
    "max_cycles",
    "login_required",
    "cloudflare",
    "error",
    "protocol_error",
];

/// Erlaubte Status-Übergänge.
pub(super) fn allowed_status_transitions() -> HashMap<&'static str, HashSet<&'static str>> {
    let mut map = HashMap::new();

    let mut running_next = HashSet::new();
    for s in TERMINAL_STATUSES {
        running_next.insert(*s);
    }
    for s in NON_RUNNING_STATUSES {
        running_next.insert(*s);
    }
    map.insert("running", running_next);

    let mut brain_incomplete_next = HashSet::new();
    for s in TERMINAL_STATUSES {
        brain_incomplete_next.insert(*s);
    }
    brain_incomplete_next.insert("max_cycles");
    map.insert("brain_incomplete", brain_incomplete_next);

    let mut max_cycles_next = HashSet::new();
    for s in TERMINAL_STATUSES {
        max_cycles_next.insert(*s);
    }
    max_cycles_next.insert("brain_incomplete");
    map.insert("max_cycles", max_cycles_next);

    let mut login_required_next = HashSet::new();
    for s in TERMINAL_STATUSES {
        login_required_next.insert(*s);
    }
    map.insert("login_required", login_required_next);

    let mut cloudflare_next = HashSet::new();
    for s in TERMINAL_STATUSES {
        cloudflare_next.insert(*s);
    }
    map.insert("cloudflare", cloudflare_next);

    let mut error_next = HashSet::new();
    for s in TERMINAL_STATUSES {
        error_next.insert(*s);
    }
    map.insert("error", error_next);

    map
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunMeta {
    pub run_id: String,
    pub brain_id: String,
    pub task: String,
    pub created_at: String,
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default)]
    pub cycles: u32,
    #[serde(default)]
    pub conversation_ref: Option<String>,
    #[serde(default)]
    pub completed_actions: HashMap<String, String>,
    #[serde(default)]
    pub extra: HashMap<String, serde_json::Value>,
}

fn default_status() -> String {
    "running".to_string()
}

impl RunMeta {
    /// Verzeichnis für diesen Run.
    pub fn dir(&self, runs_dir: &Path) -> PathBuf {
        runs_dir.join(&self.run_id)
    }

    pub fn cross_brain_handoff(&self) -> Result<Option<CrossBrainHandoffEnvelope>, String> {
        let Some(value) = self.extra.get("cross_brain_handoff") else {
            return Ok(None);
        };
        let envelope: CrossBrainHandoffEnvelope = serde_json::from_value(value.clone())
            .map_err(|e| format!("Ungueltige Cross-Brain-Provenienz in RunMeta: {e}"))?;
        envelope.validate()?;
        Ok(Some(envelope))
    }
}

impl CrossBrainHandoffEnvelope {
    pub fn validate_for(&self, source: &RunMeta, target_brain_id: &str) -> Result<(), String> {
        self.validate()?;
        if source.run_id != self.source_run_id {
            return Err(format!(
                "Handoff-Quelle erwartet Run {:?}, erhalten {:?}",
                self.source_run_id, source.run_id
            ));
        }
        if source.brain_id != self.source_brain_id {
            return Err(format!(
                "Handoff-Quelle erwartet Brain {:?}, Run gehoert {:?}",
                self.source_brain_id, source.brain_id
            ));
        }
        if target_brain_id != self.target_brain_id {
            return Err(format!(
                "Handoff-Ziel erwartet Brain {:?}, erhalten {:?}",
                self.target_brain_id, target_brain_id
            ));
        }
        Ok(())
    }
}
