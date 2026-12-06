//! Stream-Fortschritt eines Brain-Turns (append/replace, keine Duplikate).

use webagent_core::observer::{classify_stream_delta, StreamDelta};

/// Erfasst wachsende Antwort-Snapshots eines Turns, damit der Controller
/// denselben Ereignisstrom konsumiert wie Relay/Swarm/UI: append-Deltas bei
/// echtem Präfixwachstum, Replace-Ereignis bei Revision, nie Duplikate.
#[derive(Default)]
pub(super) struct StreamTracker {
    /// Bisher gesehener Snapshot (letzter stabiler Stand).
    last_snapshot: String,
    /// Hat je Text gesehen (nicht nur "Thinking…"/leere Bursts).
    pub(super) saw_text: bool,
    /// Anzahl nicht-identischer Snapshots (inkl. Replace).
    pub(super) snapshots: usize,
    /// Anzahl Replace-Revisionen.
    pub(super) revisions: usize,
}

impl StreamTracker {
    /// Klassifiziert einen neuen Snapshot und aktualisiert den Fortschritt.
    pub(super) fn record(&mut self, snapshot: &str) {
        if snapshot == self.last_snapshot {
            return;
        }
        let delta = classify_stream_delta(&self.last_snapshot, snapshot);
        match delta {
            StreamDelta::Identical => {}
            StreamDelta::AppendDelta { addition } => {
                if !snapshot.trim().is_empty() {
                    self.saw_text = true;
                }
                if !addition.is_empty() || !snapshot.trim().is_empty() {
                    self.snapshots += 1;
                }
                self.last_snapshot = snapshot.to_string();
            }
            StreamDelta::Replace { .. } => {
                if !snapshot.trim().is_empty() {
                    self.saw_text = true;
                }
                self.revisions += 1;
                self.snapshots += 1;
                self.last_snapshot = snapshot.to_string();
            }
        }
    }
}
