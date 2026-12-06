//! Live verification of a proposal against the page.

use crate::page_driver::{PageDriver, Result};

use super::types::Proposal;

/// Ergebnis der Nachpruefung eines [Proposal]s an der lebenden Oberflaeche.
///
/// Ein Vorschlag ist ein Fund, keine Faehigkeit. Erst wenn ein Klick
/// nachweislich einen lesbaren Zustand geaendert hat, gilt sie als fahrbar —
/// „kein Beleg, kein Level".
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    pub capability_key: &'static str,
    pub selector_key: &'static str,
    pub selector: String,
    /// Zustand vor dem Klick (Ausgabe der gemeinsamen Zustandsauslese).
    pub before: String,
    /// Zustand nach dem Klick.
    pub after: String,
    /// Nur `true`, wenn sich der Zustand messbar geaendert hat.
    pub proven: bool,
    /// Wurde der Ausgangszustand wiederhergestellt? `None`, wenn gar nichts zu
    /// widerrufen war (kein Wechsel).
    pub restored: Option<bool>,
    /// Klartext fuer Menschen — auch und gerade im Nicht-belegt-Fall.
    pub note: String,
}

/// **Ein** Weg in den Store: die Messung der Oberflaeche, quellenunabhaengig.
///
/// `Verdict` ist die Messung, `capability_proof::ProofOutcome` das Urteil —
/// der Uebergang passiert in `capability_proof::record_measurement`, nicht hier.
/// Diese Konvertierung sitzt bewusst in `brain_probe` und nicht in
/// `capability_proof`: das rechnende Modul bleibt frei von Browser-Typen (§6 des
/// Capability-Proof-Plans).
///
/// `winning_selector` ist der tatsaechlich geklickte Selektor — der im Betrieb
/// aufgeloeste Gewinner der Fallback-Kette, nicht der erste Eintrag.
impl From<&Verdict> for webagent_core::capability_proof::Measurement {
    fn from(v: &Verdict) -> Self {
        Self {
            capability_key: v.capability_key.to_string(),
            before: v.before.clone(),
            after: v.after.clone(),
            proven: v.proven,
            restored: v.restored,
            note: v.note.clone(),
            winning_selector: Some(v.selector.clone()),
        }
    }
}

/// Baut aus einer belegten Faehigkeit und dem aufgeloesten Gewinner der
/// Fallback-Kette einen [`Proposal`] fuer die Nachpruefung an der lebenden
/// Oberflaeche (`operations::verify_surface`). Der Gewinner ist der Selektor,
/// den `resolve_fallback` wirklich getroffen hat — nicht der erste
/// Katalogeintrag.
pub fn proposal_from(cap: &webagent_core::capability::Capability, winner: &str) -> Proposal {
    Proposal {
        capability_key: cap.key,
        selector_key: cap.needs[0],
        selector: winner.to_string(),
        confidence: 100,
        disabled: false,
        evidence: format!("aufgeloester Fallback: {winner}"),
    }
}

/// Die einzige Uebersetzung einer Oberflaechen-[`Verdict`]es in ein
/// Store-Urteil — fuer `verify_roundtrip` wie fuer `probe --verify`, damit es
/// nicht zwei Handkopien `proven`->`ProofOutcome` gibt.
///
/// Eine nicht belegte Messung verurteilt die Faehigkeit NICHT: wer einen
/// Menue- oder Toggle-Klick nicht in einen lesbaren Zustandswechsel uebersetzen
/// kann, hat eine Messluecke, keinen Gegenbeweis. Der reiche Verify-Pfad
/// (`verify_capabilities`: Sende-Fehler, Stop nie sichtbar, Sendefehler) ist
/// der einzige Ort, an dem echte `Failed`-Befunde entstehen; die Probe darunter
/// widerlegt nie. Deshalb wird `proven:false` zu `Unreachable` — „kein Beleg,
/// kein Level" — und entzieht damit nie einen Beleg (§5: unbekannte Mechanik
/// als unverified ausweisen; Plan-Luecke 19: `failed`/`unreachable`/`blocked`
/// bleiben getrennt).
pub fn verdict_outcome(v: &Verdict) -> webagent_core::capability_proof::ProofOutcome {
    if v.proven {
        webagent_core::capability_proof::ProofOutcome::Passed
    } else {
        webagent_core::capability_proof::ProofOutcome::Unreachable
    }
}

/// Klickt einen Vorschlag an und prueft, ob sich ein lesbarer Zustand aendert.
///
/// Wichtig: **kein** Zustandswechsel ist ein gueltiges Ergebnis, kein Fehler.
/// Genau dieser Fall ist bei deepseeks `mode_switch` real aufgetreten — die
/// Segmente tragen keinerlei Auswahlmarkierung —, und er ist der Grund, warum
/// die Faehigkeit dort `driveable:false` steht. Ein `Err` gibt es nur, wenn die
/// Seite selbst nicht antwortet.
///
/// Nebenwirkungsarm: hat der Klick gewirkt, wird zurueckgeklickt und vermerkt,
/// ob der Rueckweg gelang. Ein Test, der die Oberflaeche anders hinterlaesst,
/// als er sie vorfand, ist eine Nebenwirkung — keine Messung.
pub fn verify(driver: &mut dyn PageDriver, proposal: &Proposal) -> Result<Verdict> {
    if proposal.capability_key == "model_switch" {
        return Ok(Verdict {
            capability_key: proposal.capability_key,
            selector_key: proposal.selector_key,
            selector: proposal.selector.clone(),
            before: String::new(),
            after: String::new(),
            proven: false,
            restored: None,
            note: "Menuebedienung belegt keinen Modellwechsel; verify --cap model_switch prueft Laufzeit-Auswahl und Rueckweg".into(),
        });
    }
    // Dieselben JS-Bausteine wie der Umschaltpfad des Backends
    // (`browser::ui::toggle_state_expr` / `click_toggle_expr`); nur die Quelle
    // der Selektorliste ist eine andere. Eine zweite handgepflegte Kopie waere
    // der doppelte Auslesepfad, an dem hier schon Fixes vorbeigelaufen sind.
    let selectors = vec![proposal.selector.clone()];
    let state_expr = crate::browser::js::toggle_state_expr_for(&selectors);
    let click_expr = crate::browser::js::click_toggle_expr_for(&selectors);

    let before = driver.eval_string(&state_expr)?;
    let clicked = driver.evaluate(&click_expr)?.as_bool().unwrap_or(false);
    if !clicked {
        return Ok(Verdict {
            capability_key: proposal.capability_key,
            selector_key: proposal.selector_key,
            selector: proposal.selector.clone(),
            before: before.clone(),
            after: before,
            proven: false,
            restored: None,
            note: format!("Selektor '{}' war nicht anklickbar", proposal.selector),
        });
    }
    let mut after = driver.eval_string(&state_expr)?;

    // Zweiter Anlauf: `element.click()` feuert nur ein synthetisches
    // `click`-Ereignis. Oberflaechen, die auf pointerdown/mousedown lauschen,
    // ignorieren es — qwens Denkstufen-Menue und Perplexitys Modellmenue
    // (ui.rs `open_menu` kennt genau diesen Fall und klickt dann real). Der
    // echte Mausklick an den Koordinaten geht den vollstaendigen Ereignisweg.
    let mut real_path = false;
    if before == after {
        if let Some((x, y)) = click_point_of(driver, &selectors) {
            if driver.click_at(x, y).is_ok() {
                std::thread::sleep(std::time::Duration::from_millis(700));
                after = driver.eval_string(&state_expr)?;
                real_path = true;
            }
        }
    }

    if before == after {
        return Ok(Verdict {
            capability_key: proposal.capability_key,
            selector_key: proposal.selector_key,
            selector: proposal.selector.clone(),
            before,
            after,
            proven: false,
            restored: None,
            note: "Klick kam an, Zustand unveraendert — kein Beleg, kein Level".into(),
        });
    }

    // Zustand hat sich geaendert: zurueckschalten und den Rueckweg belegen.
    // Der Rueckweg nimmt dieselbe Strasse, die geoeffnet hat.
    let restored = if real_path {
        match click_point_of(driver, &selectors) {
            Some((x, y)) => {
                driver.click_at(x, y).is_ok()
                    && driver
                        .eval_string(&state_expr)
                        .map(|s| s == before)
                        .unwrap_or(false)
            }
            None => false,
        }
    } else {
        driver.evaluate(&click_expr)?.as_bool().unwrap_or(false)
            && driver.eval_string(&state_expr)? == before
    };
    let note = if restored {
        "Zustandswechsel belegt, Ausgangszustand wiederhergestellt".to_string()
    } else {
        format!(
            "Zustandswechsel belegt, aber Rueckweg misslungen — Oberflaeche steht jetzt auf '{after}' statt '{before}'"
        )
    };
    let note = if real_path {
        format!("{note} (via echtem Mausklick)")
    } else {
        note
    };
    Ok(Verdict {
        capability_key: proposal.capability_key,
        selector_key: proposal.selector_key,
        selector: proposal.selector.clone(),
        before,
        after,
        proven: true,
        restored: Some(restored),
        note,
    })
}

/// Mittelpunkt des klickbaren Vorfahren im Viewport — die Koordinaten fuer
/// den echten Mausklick, den [`verify`] als zweiten Anlauf faehrt, wenn der
/// synthetische Klick keinen Zustandswechsel bringt.
pub(crate) fn click_point_of(
    driver: &mut dyn PageDriver,
    selectors: &[String],
) -> Option<(f64, f64)> {
    let expr = crate::browser::js::js_scan(
        &crate::browser::js::js_selectors(selectors),
        "var el=Q(S[i]);if(el){var t=el.closest('button,[role=button],[role=switch],[role=checkbox],[class*=button],[class*=btn]')||el;var r=t.getBoundingClientRect();if(r.width>0&&r.height>0)return {x:r.left+r.width/2,y:r.top+r.height/2};}",
        "null",
    );
    let v = driver.evaluate(&expr).ok()?;
    Some((v.get("x")?.as_f64()?, v.get("y")?.as_f64()?))
}
