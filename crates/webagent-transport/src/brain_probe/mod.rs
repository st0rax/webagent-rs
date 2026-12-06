//! brain_probe — Oberflaechen-Analyse wie die Link-Analyse in JDownloader.
//!
//! Statt fuer jedes Brain die Selektoren von Hand zu pflegen, bekommt webagent
//! eine Chat-URL und klopft die Seite selbst ab: welche Bedienelemente gibt es,
//! welcher Faehigkeit aus [webagent_core::capability::CATALOG] gehoert jedes davon,
//! und welcher Selektor trifft es stabil?
//!
//! # Warum das die drei offenen Faehigkeiten loest
//!
//! deep_research (kimi) fehlt der Selektor, mode_switch (deepseek) fehlt ein
//! nachweisbarer Zustandsmarker. Beides sind Suchaufgaben an der lebenden
//! Oberflaeche — genau das, was hier automatisiert wird, statt es pro Brain
//! einmal von Hand zu machen und beim naechsten UI-Umbau wieder zu verlieren.
//!
//! # Aufbau
//!
//! Das Sammeln braucht einen Browser, das Bewerten nicht. Deshalb dieselbe
//! Trennung wie in [crate::design_vote]: [PROBE_SCRIPT] holt rohe
//! Kandidaten aus dem DOM, [classify] ist reine Rechnung darauf und damit
//! ohne Browser testbar.
//!
//! T-1040: Monolith rain_probe.rs in types/rules/scripts/text/classify/
//! collect/verdict zerlegt.

mod classify;
mod collect;
mod rules;
mod scripts;
mod text;
mod types;
mod verdict;

#[cfg(test)]
mod tests;

pub use classify::classify;
#[cfg(test)]
pub(crate) use classify::selector_for;
pub use collect::{collect, looks_like_login, probe, stop_diff_candidates};
pub use scripts::{PROBE_SCRIPT, TEXT_PROBE_SCRIPT};
pub use text::{collect_text, text_selector_for, TextCandidate};
pub use types::{Candidate, Proposal};
pub(crate) use verdict::click_point_of;
pub use verdict::{proposal_from, verdict_outcome, verify, Verdict};
