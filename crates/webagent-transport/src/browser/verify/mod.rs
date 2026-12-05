//! Capability-Verifikation in EINER Browsersitzung (§8 des Capability-Proof-Plans).
//!
//! T-1036: Monolith `verify.rs` in `menus` / `navigation` / `generation` /
//! `tests` zerlegt; gemeinsames Absende-Urteil liegt in `submission_proof`.

mod generation;
mod menus;
mod navigation;

#[cfg(test)]
mod tests;

use std::time::Instant;

use serde_json::Value;

use super::js;
use super::operations;
use super::selectors::Selectors;
use super::{SessionState, WebBrainBackend};
use webagent_core::brain::BrainBackend;
use webagent_core::capability::{Capability, ProofKind};
use webagent_core::capability_proof::{Measurement, ProofOutcome};

use generation::generation_sequence;
use menus::{verify_model_switch, verify_reasoning_effort};
use navigation::verify_navigation;

#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use menus::{
    effort_from_label, effort_roundtrip, model_roundtrip, model_roundtrip_exact, EffortMenuProbe,
    ModelMenuProbe,
};
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use navigation::new_chat_outcome;

/// Poll-Intervall der Generierungs-Probe (ein CDP-Roundtrip pro Poll).
pub(crate) const POLL_INTERVAL_MS: u64 = 300;
/// Generierung gilt als beendet, wenn der Text so lange unverändert blieb und
/// kein Stop-Button kam — ohne dieses Fenster würde ein toter Stop-Selektor
/// den vollen `wait_response`-Timeout verbrennen.
pub(crate) const STABLE_DONE_SECS: u64 = 5;
/// Nach einem erfolgreichen Stop-Klick reicht dieses Fenster, um zu sehen, ob
/// der Text einfriert. Waechst er weiter, ist der Stop wirkungslos — das Urteil
/// steht, der Lauf muss NICHT bis zur Deadline warten (sonst ~120 s tote Zeit,
/// z. B. chatgpt am 2026-08-11: Stop verschwunden +1,4 s, Urteil erst +121 s).
pub(crate) const STOP_CONFIRM_SECS: u64 = 6;
/// Alle so viele Polls wird der Block-Banner geprüft (nicht jeder Poll — der
/// Banner-Scan ist teurer als die Zähl-Probe).
pub(crate) const BLOCK_POLL_EVERY: u32 = 7;

/// Schritt-Trace: zeigt, wo in der Sequenz die Zeit verbraucht wird. Nur aktiv,
/// wenn `WEBAGENT_VERIFY_TRACE` gesetzt ist — sonst bleibt die Ausgabe der
/// Endmessungen unveraendert. Jede Zeile traegt die Sekunden seit Sequenzstart.
pub(crate) struct Trace {
    start: Instant,
    active: bool,
}

impl Trace {
    pub(crate) fn new() -> Self {
        Self {
            start: Instant::now(),
            active: std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some(),
        }
    }

    pub(crate) fn step(&self, msg: &str) {
        if self.active {
            let t = self.start.elapsed().as_secs_f64();
            println!("[verify] trace +{t:>7.2}s  {msg}");
        }
    }
}

/// Ergebnis EINER gemessenen Fähigkeit — so, wie der Store es braucht.
#[derive(Debug, Clone)]
pub struct VerifyResult {
    pub measurement: Measurement,
    pub outcome: ProofOutcome,
    pub hash: u32,
    pub latency_ms: u64,
}

impl VerifyResult {
    pub(crate) fn new(m: Measurement, outcome: ProofOutcome, hash: u32, start: Instant) -> Self {
        Self {
            measurement: m,
            outcome,
            hash,
            latency_ms: start.elapsed().as_millis() as u64,
        }
    }
}

/// Probe-Prompt (§5): klebt einen eindeutigen Stempel in die Frage.
pub fn probe_message(stamp: &str) -> String {
    format!("webagent capability probe {stamp} — zaehle langsam von 1 bis 100, je Zahl eine Zeile.")
}

/// Baut die Verify-Zielliste aus CLI-Argumenten: leer = ganzer Katalog,
/// sonst die angefragten Fähigkeiten in Katalogreihenfolge. `stop_generation`
/// zieht die Generation-Sequenz mit (`chat`, `new_chat` — §5). Nicht fahrbare
/// (`driveable: false`) oder nicht erreichbare (`attainable: false`) Einträge
/// werden mit Warnung übersprungen; unbekannte Schlüssel sind ein Fehler, der
/// die gültigen Schlüssel auflistet. Reine Funktion — kein Browser, kein Store.
pub fn resolve_verify_targets(
    caps: &[String],
) -> Result<(Vec<&'static Capability>, Vec<String>), String> {
    let all = webagent_core::capability::CATALOG;
    if caps.is_empty() {
        return Ok((all.iter().collect(), Vec::new()));
    }
    let valid: Vec<&str> = all.iter().map(|c| c.key).collect();
    let mut keys: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for c in caps {
        let cap = webagent_core::capability::capability(c).ok_or_else(|| {
            format!(
                "unbekannte Faehigkeit '{c}' — gueltig: {}",
                valid.join(", ")
            )
        })?;
        if !cap.driveable || !cap.attainable {
            warnings.push(format!(
                "{c}: uebersprungen (driveable: {}, attainable: {})",
                cap.driveable, cap.attainable
            ));
            continue;
        }
        if !keys.iter().any(|k| k == c) {
            keys.push(c.clone());
        }
    }
    // `stop_generation` hat keinen eigenen Lauf — die Generation-Sequenz
    // belegt `chat` und `new_chat` mit, die dabei real gemessen werden (§5).
    if keys.iter().any(|k| k == "stop_generation") {
        for dep in ["chat", "new_chat"] {
            if !keys.iter().any(|k| k == dep) {
                keys.push(dep.to_string());
            }
        }
    }
    let targets: Vec<&'static Capability> = all
        .iter()
        .filter(|c| keys.iter().any(|k| k == c.key))
        .collect();
    Ok((targets, warnings))
}

/// Reine Umwandlung: `VerifyResult`-Befunde → Store-Records, 1:1 — inklusive
/// `Unreachable`, die `proof_state` zwar ignoriert, die aber geschrieben
/// werden, damit die Drift-Historie vollständig bleibt.
pub fn verify_records(
    brain_id: &str,
    results: &[VerifyResult],
) -> Vec<webagent_core::capability_proof::ProofRecord> {
    results
        .iter()
        .map(|r| {
            webagent_core::capability_proof::record_from_measurement(
                brain_id,
                &r.measurement,
                r.outcome,
                r.hash,
                r.latency_ms,
            )
        })
        .collect()
}

/// Verifiziert `targets` in EINER Sitzung (§8 Ablauf):
///
/// 1. `circuit_breaker::check` (read-only) — offen → alle Unreachable
///    `circuit_open`, ohne Sitzung.
/// 2. Sitzung starten + `ensure_ready` als Vorlauf — blockiert → alle
///    Unreachable mit festem Vokabular (`cloudflare`, `logged_out`,
///    `start_failed`), dann fertig (kein zweiter Lauf).
/// 3. `verify_session` (Toggles/Menüs → Generation → Navigation).
///
/// Ist bereits ein Driver angehängt (Mock-Tests), werden `start`/`stop`
/// übersprungen — `start` würde den angehängten Mock sonst ersetzen.
///
/// `preflight_secs` ist die Wartezeit des `ensure_ready`-Vorlaufs; Tests
/// kürzen sie, der echte Aufruf nutzt 15 s.
pub fn verify_capabilities(
    backend: &mut WebBrainBackend,
    headless: bool,
    targets: &[&Capability],
    probe: &str,
    preflight_secs: f64,
) -> Vec<VerifyResult> {
    let tr = Trace::new();
    if let Some(_secs) = webagent_core::circuit_breaker::check(&backend.brain_id) {
        return all_unreachable(backend, targets, "circuit_open");
    }
    let driver_attached = backend.driver.borrow().is_some();
    if !driver_attached {
        tr.step("Browserstart");
        if let Err(_e) = backend.start(headless) {
            return all_unreachable(backend, targets, "start_failed");
        }
    }
    backend.dismiss_consent();
    tr.step("ensure_ready (Login/Cloudflare-Check)");
    let state = backend
        .ensure_ready(preflight_secs)
        .unwrap_or(SessionState::Error);
    tr.step("ensure_ready fertig");
    let results = match state {
        SessionState::Ready => verify_session(backend, targets, probe),
        SessionState::Cloudflare => all_unreachable(backend, targets, "cloudflare"),
        SessionState::LoginRequired | SessionState::Unbestimmt => {
            all_unreachable(backend, targets, "logged_out")
        }
        SessionState::Error => all_unreachable(backend, targets, "start_failed"),
    };
    if !driver_attached {
        let _ = backend.stop();
    }
    results
}

/// Reihenfolge im Brain: Toggles/Menüs → Generation → Navigation. Nicht
/// fahrbare oder nicht erreichbare Fähigkeiten bleiben Quest (kein Record).
pub(crate) fn verify_session(
    backend: &mut WebBrainBackend,
    targets: &[&Capability],
    probe: &str,
) -> Vec<VerifyResult> {
    let mut results = Vec::new();
    let mut gen_targets: Vec<&Capability> = Vec::new();
    let mut nav_targets: Vec<&Capability> = Vec::new();
    for cap in targets {
        match cap.proof {
            ProofKind::RoundTripToggle => results.extend(verify_roundtrip(backend, cap)),
            ProofKind::RoundTripMenu => {
                if cap.key == "reasoning_effort" {
                    results.extend(verify_reasoning_effort(backend, cap));
                } else if cap.key == "model_switch" {
                    results.extend(verify_model_switch(backend, cap));
                } else {
                    results.extend(verify_roundtrip(backend, cap));
                }
            }
            ProofKind::Generation | ProofKind::Induced | ProofKind::Navigation => {
                if cap.key == "projects" {
                    nav_targets.push(*cap);
                } else {
                    gen_targets.push(*cap);
                }
            }
            ProofKind::RoundTripSegment | ProofKind::None => {
                // Nicht fahrbar — bleibt Quest (§6 des Plans).
            }
        }
    }
    if !gen_targets.is_empty() {
        results.extend(generation_sequence(backend, &gen_targets, probe));
    }
    for cap in nav_targets {
        results.extend(verify_navigation(backend, cap));
    }
    results
}

/// Alle `needs`-Schlüssel müssen nicht-leere Selektorlisten haben, sonst bleibt
/// die Fähigkeit eine Quest (ehrlich NeedsSelectors statt erfundener Beleg —
/// §13 des Plans).
pub(crate) fn has_sel(sel: &Selectors, needs: &[&str]) -> bool {
    needs.iter().all(|k| !sel.list(k).is_empty())
}

pub(crate) fn hash_for(backend: &WebBrainBackend, cap: &Capability) -> u32 {
    webagent_core::capability_proof::selector_hash_for(cap, backend.selectors.as_value())
}

pub(crate) fn measure(
    cap: &str,
    before: String,
    after: String,
    proven: bool,
    note: String,
    winner: Option<String>,
) -> Measurement {
    Measurement {
        capability_key: cap.to_string(),
        before,
        after,
        proven,
        restored: None,
        note,
        winning_selector: winner,
    }
}

/// Unreachable-Verzeichnis für den Vorlauf: festes Vokabular als `note`, damit
/// `evidence` auszählbar bleibt (`blocked`, `rate_limit`, `cloudflare`,
/// `logged_out`, `start_failed`, `circuit_open`).
pub(crate) fn all_unreachable(
    backend: &WebBrainBackend,
    targets: &[&Capability],
    reason: &str,
) -> Vec<VerifyResult> {
    let started = Instant::now();
    targets
        .iter()
        .map(|cap| {
            let hash = hash_for(backend, cap);
            VerifyResult::new(
                measure(
                    cap.key,
                    String::new(),
                    String::new(),
                    false,
                    reason.to_string(),
                    None,
                ),
                ProofOutcome::Unreachable,
                hash,
                started,
            )
        })
        .collect()
}

pub(crate) fn cap_by_key<'a>(targets: &'a [&Capability], key: &str) -> Option<&'a Capability> {
    targets.iter().find(|c| c.key == key).copied()
}

/// Nur die `needs`-Schlüssel als Objekt — in Katalog-Reihenfolge. Ohne fremde
/// Schlüssel, sonst wäre der Flat-Index der Fallback-Kette verzerrt.
pub(crate) fn needs_subset(all: &Value, needs: &[&str]) -> Value {
    let mut map = serde_json::Map::new();
    for key in needs {
        if let Some(v) = all.get(*key) {
            map.insert((*key).to_string(), v.clone());
        }
    }
    Value::Object(map)
}

/// Baut den `js_scan_indexed`-Ausdruck über die `needs`-Teilmenge — für
/// `resolve_fallback` und für Tests, die den Mock auf exakte Zeichenketten
/// registrieren.
pub(crate) fn fallback_expr_for(sel: &Selectors, needs: &[&str]) -> String {
    let subset = needs_subset(sel.as_value(), needs);
    js::js_scan_indexed(&subset, js::FALLBACK_VISIBLE_BODY, "{i:-1,v:null}")
}

/// Erster SICHTBARER Selektor der `needs`-Kette — der aufgelöste Gewinner des
/// Fallbacks (§5, `js_scan_indexed`). `(selektor, flat_index)` oder `None`.
pub(crate) fn resolve_fallback(backend: &WebBrainBackend, needs: &[&str]) -> Option<(String, i32)> {
    let expr = fallback_expr_for(&backend.selectors, needs);
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(4200);
    loop {
        let hit = {
            let mut guard = backend.driver.borrow_mut();
            let driver = guard.as_mut()?;
            match driver.evaluate(&expr) {
                Ok(v) => {
                    let i = v.get("i").and_then(|x| x.as_i64()).unwrap_or(-1);
                    if i < 0 {
                        None
                    } else {
                        v.get("v")
                            .and_then(|x| x.as_str())
                            .map(str::to_string)
                            .map(|s| (s, i as i32))
                    }
                }
                Err(e) => {
                    if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                        println!("[verify] trace  resolve_fallback evaluate-Fehler: {e}");
                    }
                    None
                }
            }
        };
        if hit.is_some() {
            return hit;
        }
        if std::time::Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
}

/// Generische Oberflaechen-Roundtrips. Modellwahl und Aufwand haben eigene
/// semantische Pruefungen; aria-expanded allein belegt keinen Modellwechsel.
pub(crate) fn verify_roundtrip(
    backend: &mut WebBrainBackend,
    cap: &Capability,
) -> Vec<VerifyResult> {
    let start = Instant::now();
    if !has_sel(&backend.selectors, cap.needs) {
        return Vec::new(); // bleibt Quest
    }
    let hash = hash_for(backend, cap);
    let winner = match resolve_fallback(backend, cap.needs) {
        Some((w, _)) => w,
        None => {
            return vec![VerifyResult::new(
                measure(
                    cap.key,
                    String::new(),
                    String::new(),
                    false,
                    "kein sichtbarer Selektor".to_string(),
                    None,
                ),
                ProofOutcome::Unreachable,
                hash,
                start,
            )];
        }
    };
    let proposal = crate::brain_probe::proposal_from(cap, &winner);
    let verdict = {
        let mut guard = backend.driver.borrow_mut();
        match guard.as_mut() {
            Some(driver) => operations::verify_surface(driver.as_mut(), &proposal),
            None => Err("Backend nicht gestartet".to_string()),
        }
    };
    match verdict {
        Ok(v) => {
            let m: Measurement = (&v).into();
            // `verdict_outcome`: eine unbestimmte Oberflaechen-Probe ist eine
            // Messluecke (Unreachable), nie ein Gegenbeweis (Failed). Echte
            // Failed-Befunde entstehen nur in den reichen Pfaden unten
            // (generation_sequence u.a.), die die Faehigkeit wirklich fahren.
            let outcome = crate::brain_probe::verdict_outcome(&v);
            vec![VerifyResult::new(m, outcome, hash, start)]
        }
        Err(e) => vec![VerifyResult::new(
            measure(
                cap.key,
                String::new(),
                String::new(),
                false,
                e,
                Some(winner),
            ),
            ProofOutcome::Unreachable,
            hash,
            start,
        )],
    }
}
