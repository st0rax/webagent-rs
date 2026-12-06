//! Pure classification of DOM candidates into capability proposals.

use super::rules::RULES;
use super::types::{Candidate, Proposal};

pub(crate) fn selector_for(candidate: &Candidate) -> Option<(String, u8, String)> {
    if !candidate.test_id.is_empty() {
        return Some((
            format!("[data-testid='{}']", candidate.test_id),
            95,
            format!("data-testid={}", candidate.test_id),
        ));
    }
    if !candidate.id.is_empty() {
        return Some((
            format!("#{}", candidate.id),
            85,
            format!("id={}", candidate.id),
        ));
    }
    if !candidate.aria_label.is_empty() {
        // `i` = ohne Ruecksicht auf Gross-/Kleinschreibung; die Oberflaechen
        // sind darin nicht konsistent.
        return Some((
            format!(
                "{}[aria-label*='{}' i]",
                candidate.tag, candidate.aria_label
            ),
            70,
            format!("aria-label={}", candidate.aria_label),
        ));
    }
    if !candidate.placeholder.is_empty() {
        // Ein Platzhalter ist eine bewusste Design-Beschriftung: stabiler als
        // sichtbarer Text, aber nicht so stabil wie aria-label. deepseeks
        // Composer traegt placeholder='Message DeepSeek', waehrend seine
        // Klassen Hash-Fragmente sind, die beim naechsten Deploy verfallen.
        return Some((
            format!(
                "{}[placeholder*='{}' i]",
                candidate.tag, candidate.placeholder
            ),
            60,
            format!("placeholder={}", candidate.placeholder),
        ));
    }
    if !candidate.role.is_empty() && !candidate.text.is_empty() {
        // role-qualifizierter Text: `[role='radio']:has-text('Instant')` trifft
        // genau ein Element, wo `div:has-text('Instant')` auch den Container
        // treffen koennte. Genau der Fall bei deepseeks Segmenten
        // (Instant/Expert/Vision), die role=radio und Klartext tragen und nur
        // ueber verfallende Hash-Klassen erreichbar wuerden — der Selektor ist
        // sichtbar, er wird nur nicht gebildet.
        return Some((
            format!("[role='{}']:has-text('{}')", candidate.role, candidate.text),
            55,
            format!("role={} text={}", candidate.role, candidate.text),
        ));
    }
    if !candidate.text.is_empty() {
        return Some((
            format!("{}:has-text('{}')", candidate.tag, candidate.text),
            50,
            format!("text={}", candidate.text),
        ));
    }
    if !candidate.title.is_empty() {
        return Some((
            format!("[title*='{}' i]", candidate.title),
            45,
            format!("title={}", candidate.title),
        ));
    }
    if !candidate.class.is_empty() {
        // `i` wie oben; der Teilstring-Match greift auch, wenn die Klasse
        // mehrere Namen traegt (`className` ist eine Leerzeichen-Liste).
        return Some((
            format!("[class*='{}' i]", candidate.class),
            35,
            format!("class={}", candidate.class),
        ));
    }
    None
}

/// Findet den Composer: das Eingabefeld fuer die Nachricht.
pub(crate) fn classify_composer(candidates: &[Candidate]) -> Option<Proposal> {
    let field = candidates.iter().find(|c| {
        c.visible && (c.contenteditable || c.tag == "textarea") && !c.haystack().contains("such")
    })?;
    let (selector, confidence, evidence) = selector_for(field).or_else(|| {
        // Ein Composer ohne jede Beschriftung ist trotzdem einer.
        Some((
            if field.contenteditable {
                "[contenteditable='true']".to_string()
            } else {
                "textarea".to_string()
            },
            40,
            "Formfeld ohne Kennzeichnung".to_string(),
        ))
    })?;
    Some(Proposal {
        capability_key: "chat",
        selector_key: "composer",
        selector,
        confidence,
        disabled: false,
        evidence,
    })
}

/// Deutet die eingesammelten Kandidaten.
///
/// Reine Rechnung — kein Browser, kein Netz. Genau deshalb pruefbar.
pub fn classify(candidates: &[Candidate]) -> Vec<Proposal> {
    let mut proposals: Vec<Proposal> = Vec::new();
    if let Some(composer) = classify_composer(candidates) {
        proposals.push(composer);
    }

    for rule in RULES {
        // Bester Treffer je Regel: hoechste Selektor-Guete gewinnt, damit ein
        // beschriftungsloser Zufallstreffer keinen data-testid verdraengt.
        let mut best: Option<Proposal> = None;
        for candidate in candidates.iter().filter(|c| c.visible) {
            if let Some(roles) = rule.roles {
                if !roles.contains(&candidate.role.as_str()) {
                    continue;
                }
            }
            let haystack = candidate.haystack();
            if haystack.trim().is_empty() {
                continue;
            }
            if rule.excludes.iter().any(|bad| haystack.contains(bad)) {
                continue;
            }
            if !rule.needles.iter().any(|n| haystack.contains(n)) {
                continue;
            }
            let Some((selector, confidence, evidence)) = selector_for(candidate) else {
                continue;
            };
            let proposal = Proposal {
                capability_key: rule.capability_key,
                selector_key: rule.selector_key,
                selector,
                confidence,
                disabled: candidate.disabled,
                evidence,
            };
            if best
                .as_ref()
                .is_none_or(|b| b.confidence < proposal.confidence)
            {
                best = Some(proposal);
            }
        }
        if let Some(found) = best {
            proposals.push(found);
        }
    }
    proposals
}
