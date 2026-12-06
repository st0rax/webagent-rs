//! Text-container discovery (assistant message regions).

use crate::page_driver::{PageDriver, Result};

use super::scripts::TEXT_PROBE_SCRIPT;

/// Ein Textcontainer-Kandidat aus [`TEXT_PROBE_SCRIPT`].
#[derive(Debug, Clone, serde::Deserialize)]
pub struct TextCandidate {
    pub tag: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub test_id: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub class: String,
    /// Bis zu drei Ebenen Elternkette, aeusserste zuletzt.
    #[serde(default)]
    pub parents: String,
    #[serde(default)]
    pub len: usize,
    #[serde(default)]
    pub own_text: usize,
    #[serde(default)]
    pub kids: usize,
    #[serde(default)]
    pub text: String,
}

/// Fuehrt [`TEXT_PROBE_SCRIPT`] aus und liefert die Kandidaten.
pub fn collect_text(driver: &mut dyn PageDriver) -> Result<Vec<TextCandidate>> {
    let raw = driver.evaluate(TEXT_PROBE_SCRIPT)?;
    Ok(serde_json::from_value(raw).unwrap_or_default())
}

/// Schlaegt fuer einen Textcontainer den stabilsten Selektor vor — dieselbe
/// Rangfolge wie [`selector_for`]: `data-testid`, `id`, dann eine einzelne
/// Klasse. Klassenketten aus Utility-Frameworks (Tailwind) taugen nicht, also
/// wird die erste Klasse genommen, die nicht wie eine Utility aussieht.
pub fn text_selector_for(candidate: &TextCandidate) -> Option<String> {
    if !candidate.test_id.is_empty() {
        return Some(format!("[data-testid='{}']", candidate.test_id));
    }
    if !candidate.id.is_empty() {
        // Perplexity nummeriert Antworten durch (`markdown-content-0`), eine
        // exakte id taugt dann nur fuer die erste. Der Praefix bleibt stabil.
        if let Some(stamm) = candidate.id.rsplit_once('-').map(|(kopf, _)| kopf) {
            if stamm.len() >= 4
                && candidate
                    .id
                    .rsplit_once('-')
                    .is_some_and(|(_, z)| z.chars().all(|c| c.is_ascii_digit()))
            {
                return Some(format!("[id^='{stamm}-']"));
            }
        }
        return Some(format!("#{}", candidate.id));
    }
    candidate
        .class
        .split_whitespace()
        .find(|c| c.len() >= 4 && !c.contains('[') && !c.contains(':') && !c.contains('/'))
        .map(|c| format!("{}.{}", candidate.tag, c))
}
