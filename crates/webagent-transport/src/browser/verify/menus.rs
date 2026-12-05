//! Model-/Effort-Menue-Roundtrips fuer Capability-Verify.

use std::time::Instant;

use super::super::WebBrainBackend;
use super::{has_sel, hash_for, measure, resolve_fallback, VerifyResult};
use webagent_core::capability::Capability;
use webagent_core::capability_proof::{Measurement, ProofOutcome};

/// Small test boundary around the existing runtime model controls. The probe
/// must read the selected model independently of the click's return value.
///
/// Zusaetzlich zum Ganzlabel-Pfad (selected/options/select) gibt es einen
/// ID-gestuetzten exakten Pfad (selected_id/options_exact/select_exact), den
/// Brains mit sprechenden `model_id_attr`-Attributen aktivieren. Die
/// Default-Implementierungen fallen auf den Label-Pfad zurueck — qwen/kimi
/// bleiben dadurch unveraendert gruen, ohne dass sie ID-selektoren brauchen.
pub(crate) trait ModelMenuProbe {
    fn selected(&self) -> String;
    fn options(&mut self) -> Result<Vec<String>, String>;
    fn select(&mut self, model: &str) -> Result<String, String>;

    /// Aktives Modell als `(Ganzlabel, exakte-ID)`; `Ok(None)` wenn der Brain
    /// keine `model_id_attr`-API hat (Fallback: Label-Pfad).
    fn selected_id(&mut self) -> Result<Option<(String, String)>, String> {
        Ok(None)
    }

    /// Alle Modell-Optionen als `(Ganzlabel, exakte-ID)`-Paare; `Ok(None)`
    /// wenn der Brain keine exakten IDs bereitstellt.
    fn options_exact(&mut self) -> Result<Option<Vec<(String, String)>>, String> {
        Ok(None)
    }

    /// Waehlt ein Modell per exakter ID; liefert das Ganzlabel der neuen
    /// aktiven Zeile. Default: Rueckfall auf `select(label)` — fuer Brains
    /// ohne ID-API ungenutzt.
    fn select_exact(&mut self, id: &str) -> Result<String, String> {
        self.select(id)
    }
}

impl ModelMenuProbe for WebBrainBackend {
    fn selected(&self) -> String {
        self.current_model()
    }

    fn options(&mut self) -> Result<Vec<String>, String> {
        self.list_models()
    }

    fn select(&mut self, model: &str) -> Result<String, String> {
        self.switch_model(model)
    }

    fn selected_id(&mut self) -> Result<Option<(String, String)>, String> {
        if !self.supports_exact_models() {
            return Ok(None);
        }
        match self.active_model_exact() {
            Ok((label, id)) => Ok(Some((label, id))),
            Err(e) => Err(e),
        }
    }

    fn options_exact(&mut self) -> Result<Option<Vec<(String, String)>>, String> {
        if !self.supports_exact_models() {
            return Ok(None);
        }
        let list = self.list_models_exact()?;
        if list.is_empty() {
            return Ok(None);
        }
        Ok(Some(list))
    }

    fn select_exact(&mut self, id: &str) -> Result<String, String> {
        self.select_model_exact(id)
    }
}

pub(crate) fn model_roundtrip(probe: &mut impl ModelMenuProbe) -> Measurement {
    let normalize = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    // ID-gestützter exakter Pfad zuerst: eindeutige Modellhilfe ohne
    // Teilstring-Mehrdeutigkeit (GLM-5.3 vs GLM-5.3-Flash, Flash vs
    // 3.5/3.6 Flash-Lite). Nur wenn der Brain eine `model_id_attr`-API
    // mitbringt und ≥2 verschiedene Optionen liefert.
    match probe.options_exact() {
        Ok(Some(opts))
            if opts.len() >= 2 && {
                let mut ids = opts.iter().map(|(_, id)| id.as_str()).collect::<Vec<_>>();
                ids.sort_unstable();
                ids.dedup();
                ids.len() >= 2
            } =>
        {
            if let Ok(Some((before_label, before_id))) = probe.selected_id() {
                return model_roundtrip_exact(probe, &normalize, opts, before_label, before_id);
            }
        }
        _ => {}
    }
    let before = probe.selected();
    let mut m = measure(
        "model_switch",
        before.clone(),
        before.clone(),
        false,
        String::new(),
        None,
    );
    let options = match probe.options() {
        Ok(options) => options,
        Err(e) => {
            m.note = format!("Modellliste nicht lesbar: {e}");
            return m;
        }
    };
    if normalize(&probe.selected()) != normalize(&before) {
        m.note = "Modellauswahl waehrend des Listenlesens geaendert; kein Wechsel versucht".into();
        return m;
    }
    // A generic trigger such as "Model" is not a restorable selection.
    // Match whole normalized labels, never substrings (e.g. Pro vs Pro Max).
    let unambiguous = |label: &str| {
        let needle = normalize(label);
        !needle.is_empty()
            && options
                .iter()
                .filter(|s| normalize(s).contains(&needle))
                .count()
                == 1
    };
    let Some(original) = options
        .iter()
        .find(|s| unambiguous(s) && normalize(s) == normalize(&before))
    else {
        m.note = "Aktuelles Modell nicht eindeutig in der Laufzeitliste erkennbar; kein Wechsel versucht".into();
        return m;
    };
    let Some(target) = options.iter().find(|s| {
        // The existing UI selector accepts partial labels and reports
        // 'already active' for substrings. Avoid pairs such as Pro/Pro Max
        // in either direction until an exact-selection API is available.
        let target = normalize(s);
        let initial = normalize(original);
        unambiguous(s) && !target.contains(&initial) && !initial.contains(&target)
    }) else {
        m.note =
            "Kein eindeutig waehlbares anderes Modell in der Laufzeitliste; Menue-Oeffnung ist kein Wechselbeleg".into();
        return m;
    };
    let forward = probe.select(target);
    let after = probe.selected();
    m.after = after.clone();
    let changed = normalize(&after) != normalize(&before);
    let selected = forward
        .as_ref()
        .is_ok_and(|label| !label.contains("bereits aktiv"))
        && changed
        && normalize(&after) == normalize(target);
    // Even an error can occur after changing the UI. Restore whenever the
    // independently observed state differs from the original selection.
    let restoration = if changed {
        probe.select(original)
    } else {
        Ok(before.clone())
    };
    let restored = restoration.is_ok() && normalize(&probe.selected()) == normalize(&before);
    m.restored = Some(restored);
    m.proven = selected && restored;
    m.note = format!(
        "Laufzeit-Modellwahl {before:?} -> {target:?}, beobachtet {after:?}; Wechsel={selected}, Rueckweg={restored}"
    );
    if let Err(e) = forward {
        m.note.push_str(&format!("; Auswahlfehler: {e}"));
    }
    if let Err(e) = restoration {
        m.note.push_str(&format!("; Wiederherstellungsfehler: {e}"));
    }
    m
}

/// ID-gestützter Modell-Roundtrip: das aktive Modell ist über `model_id_attr`
/// exakt identifizierbar, die Auswahl per ID statt Ganzlabel-Text meidet jede
/// Teilstring-Mehrdeutigkeit (GLM-5.3 vs GLM-5.3-Flash, Flash vs 3.5/3.6
/// Flash-Lite).
pub(crate) fn model_roundtrip_exact(
    probe: &mut impl ModelMenuProbe,
    normalize: &impl Fn(&str) -> String,
    opts: Vec<(String, String)>,
    before_label: String,
    before_id: String,
) -> Measurement {
    let mut m = measure(
        "model_switch",
        before_label.clone(),
        before_label.clone(),
        false,
        String::new(),
        None,
    );
    // Aktive Zeile (original) muss in der Optionenliste stehen, sonst ist die
    // ID-Auswahl nicht vertrauenswuerdig (UI-Rest von anderswo).
    let Some((_, original_id)) = opts.iter().find(|(_, id)| *id == before_id) else {
        m.note =
            "Aktive Modell-ID fehlt in der Laufzeit-Optionenliste; kein Wechsel versucht".into();
        return m;
    };
    // Anderes Modell: eindeutig per anderer ID (die Auswahl klickt exakt per
    // Attribut, nicht per Text — Teilstring-Nachbarschaft wie GLM-5.3 /
    // GLM-5.3-Flash ist hier unschaedlich). Nur das eigene Modell und
    // Duplikat-Labels bleiben ausgeschlossen.
    let Some((target_label, target_id)) = opts
        .iter()
        .find(|(l, id)| *id != before_id && normalize(l) != normalize(&before_label))
    else {
        m.note =
            "Kein anderes Modell mit eigener ID in der Laufzeitliste; kein Wechsel versucht".into();
        return m;
    };
    let forward = probe.select_exact(target_id);
    let after = match probe.selected_id() {
        Ok(Some((l, a_id))) if a_id == *target_id => l,
        Ok(Some((l, _))) => {
            format!("{l} (ID wechselte nicht auf '{target_id}')")
        }
        _ => "aktive Modell-ID nach Klick nicht lesbar".into(),
    };
    m.after = after.clone();
    let changed = normalize(&after) == normalize(target_label);
    let selected = forward
        .as_ref()
        .is_ok_and(|label| !label.contains("bereits aktiv"))
        && changed;
    // Auch hier zuruecksetzen, sobald sich der Zustand geaendert hat.
    let restoration = if changed {
        probe.select_exact(original_id)
    } else {
        Ok(before_label.clone())
    };
    let restored = match probe.selected_id() {
        Ok(Some((_, a_id))) => a_id == *original_id,
        _ => false,
    };
    m.restored = Some(restored);
    m.proven = selected && restored;
    m.note = format!(
        "Laufzeit-Modellwahl (ID) {before_label:?} -> {target_label:?} [{target_id}], beobachtet {after:?}; Wechsel={selected}, Rueckweg={restored}"
    );
    if let Err(e) = forward {
        m.note.push_str(&format!("; Auswahlfehler: {e}"));
    }
    if let Err(e) = restoration {
        m.note.push_str(&format!("; Wiederherstellungsfehler: {e}"));
    }
    m
}

pub(crate) fn verify_model_switch(
    backend: &mut WebBrainBackend,
    cap: &Capability,
) -> Vec<VerifyResult> {
    if !has_sel(&backend.selectors, cap.needs) {
        return Vec::new();
    }
    let start = Instant::now();
    let hash = hash_for(backend, cap);
    let winner = resolve_fallback(backend, &["model_menu"]).map(|(s, _)| s);
    let mut m = if winner.is_some() {
        model_roundtrip(backend)
    } else {
        measure(
            cap.key,
            String::new(),
            String::new(),
            false,
            "kein sichtbarer Modellselektor".into(),
            None,
        )
    };
    let outcome = if m.proven {
        ProofOutcome::Passed
    } else if winner.is_none() {
        ProofOutcome::Unreachable
    } else {
        ProofOutcome::Failed
    };
    m.winning_selector = winner;
    vec![VerifyResult::new(m, outcome, hash, start)]
}

/// Testboundary fuer den Denkaufwand. Der Triggertext wird unabhaengig vom
/// Klickergebnis gelesen; die Optionen stammen aus dem Live-DOM, nicht aus
/// einem geratenen Label in der Konfiguration.
pub(crate) trait EffortMenuProbe {
    fn selected(&self) -> String;
    fn options(&mut self) -> Result<Vec<String>, String>;
    fn select(&mut self, value: &str) -> Result<String, String>;
}

pub(crate) fn normalize_effort(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Liest den aktuellen Aufwand aus dem Ganzlabel ("Schnell Hoch"). Der
/// laengste Treffer gewinnt, damit "Hoch" nicht aus "Sehr Hoch" geraten wird.
/// Ein Label ohne bekannten Aufwand ist absichtlich `None`: ein veralteter
/// Konfigurationspfad darf nicht als aktueller Zustand ausgegeben werden.
pub(crate) fn effort_from_label(label: &str, options: &[String]) -> Option<String> {
    let l = normalize_effort(label);
    let mut sorted: Vec<&String> = options.iter().collect();
    sorted.sort_by_key(|o| std::cmp::Reverse(normalize_effort(o).len()));
    sorted
        .into_iter()
        .find(|o| {
            let n = normalize_effort(o);
            !n.is_empty() && (l == n || l.ends_with(&format!(" {n}")))
        })
        .cloned()
}

/// Wechselt zu einem anderen Aufwand, liest den Wechsel unabhaengig nach und
/// stellt den Ausgangswert in derselben Sitzung wieder her. Ohne Alternative
/// oder mit unlesbarem Trigger bleibt der Lauf ausdruecklich failed.
pub(crate) fn effort_roundtrip(probe: &mut impl EffortMenuProbe) -> Measurement {
    let before = probe.selected();
    let initial = || {
        measure(
            "reasoning_effort",
            before.clone(),
            before.clone(),
            false,
            String::new(),
            None,
        )
    };
    let options = match probe.options() {
        Ok(o) => o,
        Err(e) => {
            let mut m = initial();
            m.note = format!("Effort-Optionen nicht lesbar: {e}");
            return m;
        }
    };
    let Some(current) = effort_from_label(&before, &options) else {
        let mut m = initial();
        m.note = format!(
            "Aktueller Denkaufwand nicht aus '{before}' lesbar (Optionen: {options:?}); kein Wechsel versucht"
        );
        return m;
    };
    let Some(target) = options
        .iter()
        .find(|o| normalize_effort(o) != normalize_effort(&current))
        .cloned()
    else {
        let mut m = initial();
        m.note = format!(
            "Kein alternativer Denkaufwand in {options:?}; ein Klick auf den aktuellen Wert waere kein Beleg"
        );
        return m;
    };
    let forward = probe.select(&target);
    // Unabhaengige Lesung: nicht das Rueckgabeergebnis des Klicks.
    let after = probe.selected();
    let changed = normalize_effort(&after) != normalize_effort(&before);
    let selected = forward.is_ok()
        && !forward.as_ref().is_ok_and(|s| s.contains("bereits aktiv"))
        && changed
        && effort_from_label(&after, &options).as_deref() == Some(target.as_str());
    // Auch nach einem gemeldeten Fehler zuruecksetzen, wenn die Oberflaeche
    // den Wechsel doch vorgenommen hat.
    let restoration = if changed {
        probe.select(&current)
    } else {
        Ok(before.clone())
    };
    let restored =
        restoration.is_ok() && normalize_effort(&probe.selected()) == normalize_effort(&before);
    let mut m = measure(
        "reasoning_effort",
        before.clone(),
        after.clone(),
        selected && restored,
        String::new(),
        None,
    );
    m.restored = Some(restored);
    m.note = format!(
        "Denkaufwand {before:?} -> {target:?}, unabhaengig gelesen {after:?}; Wechsel={selected}, Rueckweg={restored}"
    );
    if let Err(e) = forward {
        m.note.push_str(&format!("; Auswahlfehler: {e}"));
    }
    if let Err(e) = restoration {
        m.note.push_str(&format!("; Wiederherstellungsfehler: {e}"));
    }
    m
}

pub(crate) struct WebEffortProbe<'a> {
    backend: &'a mut WebBrainBackend,
}

impl EffortMenuProbe for WebEffortProbe<'_> {
    fn selected(&self) -> String {
        self.backend.menu_label("reasoning_effort_menu")
    }
    fn options(&mut self) -> Result<Vec<String>, String> {
        self.backend.effort_options(
            "reasoning_effort_menu",
            "effort_submenu",
            "reasoning_effort_option",
        )
    }
    fn select(&mut self, value: &str) -> Result<String, String> {
        self.backend.select_effort(
            "reasoning_effort_menu",
            "effort_submenu",
            "reasoning_effort_option",
            value,
        )
    }
}

/// `reasoning_effort` braucht einen konfigurierten Untermenue-Pfad; ohne ihn
/// bleibt die Faehigkeit ehrlich eine Quest (§13).
pub(crate) fn verify_reasoning_effort(
    backend: &mut WebBrainBackend,
    cap: &Capability,
) -> Vec<VerifyResult> {
    if !has_sel(&backend.selectors, cap.needs) {
        return Vec::new(); // bleibt Quest
    }
    if backend
        .sel("reasoning_effort_path")
        .iter()
        .all(|s| s.trim().is_empty())
    {
        return Vec::new(); // kein Pfad konfiguriert -> Quest
    }
    let start = Instant::now();
    let hash = hash_for(backend, cap);
    let mut probe = WebEffortProbe { backend };
    let m = effort_roundtrip(&mut probe);
    let outcome = if m.proven {
        ProofOutcome::Passed
    } else {
        ProofOutcome::Failed
    };
    vec![VerifyResult::new(m, outcome, hash, start)]
}
