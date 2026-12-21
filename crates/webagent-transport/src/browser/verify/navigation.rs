//! Navigation- und new_chat-Belege.

use std::time::{Duration, Instant};

use super::super::WebBrainBackend;
use super::{has_sel, hash_for, measure, resolve_fallback, VerifyResult};
use webagent_core::capability::Capability;
use webagent_core::capability_proof::ProofOutcome;

/// Navigation via `open_section`: URL-Paar vorher/nachher als Beleg, dann
/// selbst zurücknavigieren — schlägt der Rückweg fehl, ist der Lauf verwirkt.
pub(crate) fn verify_navigation(
    backend: &mut WebBrainBackend,
    cap: &Capability,
) -> Vec<VerifyResult> {
    if !has_sel(&backend.selectors, cap.needs) {
        return Vec::new();
    }
    let start = Instant::now();
    let hash = hash_for(backend, cap);
    let key = &cap.needs[0];
    match backend.open_section(key) {
        Ok((before, after)) => {
            let winner = resolve_fallback(backend, cap.needs).map(|(w, _)| w);
            let m = measure(
                cap.key,
                before,
                after,
                true,
                "URL-Wechsel".to_string(),
                winner,
            );
            let mut results = vec![VerifyResult::new(m, ProofOutcome::Passed, hash, start)];
            if navigate_back(backend).is_err() {
                results.push(VerifyResult::new(
                    measure(
                        cap.key,
                        String::new(),
                        String::new(),
                        false,
                        "Rueckkehr zur Startseite fehlgeschlagen — Lauf abgebrochen".to_string(),
                        None,
                    ),
                    ProofOutcome::Unreachable,
                    hash,
                    start,
                ));
            }
            results
        }
        Err(e) => vec![VerifyResult::new(
            measure(cap.key, String::new(), String::new(), false, e, None),
            ProofOutcome::Failed,
            hash,
            start,
        )],
    }
}

pub(crate) fn navigate_back(backend: &WebBrainBackend) -> Result<(), String> {
    let url = backend.brain_url().to_string();
    // D-2 (Runde 2): auch die Ruecknavigation ist eine harte Navigation und
    // laeuft durch dasselbe Liveness-Gate. Der Gate-Aufruf aendert **nichts**
    // an der Stop-Control-Logik: er entscheidet nur, ob navigiert wird.
    let limits = crate::browser::stall_guard::GateLimits::from_config();
    let mut guard = backend.driver.borrow_mut();
    match guard.as_mut() {
        Some(driver) => crate::browser::stall_guard::gated_navigation(
            driver.as_mut(),
            &limits,
            "verify-navigate-back",
            None,
            |driver| {
                driver
                    .navigate(&url, Duration::from_secs(30))
                    .map_err(|e| e.to_string())
            },
        ),
        None => Err("Backend nicht gestartet".to_string()),
    }
}

/// Urteil für `new_chat` aus zwei unabhängigen Signalen — reine Rechnung,
/// damit sie ohne Browser und ohne Mock-Aufrufzählerei prüfbar ist.
///
/// Zwei Kriterien, weil eines nicht reicht: der URL-Wechsel trägt bei den
/// meisten Brains, aber gemini bleibt beim neuen Chat auf `/app`. Ein geleerter
/// Verlauf belegt denselben Vorgang, ohne die URL zu brauchen.
///
/// `count_before > 0` ist Bedingung: nach der Probe steht dort eine Antwort.
/// Ohne diese Schranke würde ein ohnehin leerer Verlauf (0 → 0) als „geleert"
/// durchgehen und jeden wirkungslosen Klick belegen — genau die
/// Trivialerfüllung, die der Round-Trip an anderer Stelle ausschließt.
///
/// Die beiden Zweige bleiben im Text getrennt, damit im `evidence` steht,
/// WELCHES Kriterium getragen hat. Ein blankes ODER würde verdecken, dass ein
/// Brain nur noch über den Ersatzweg belegt wird — und damit die beginnende
/// Selektor-Drift unsichtbar machen.
pub(crate) fn new_chat_outcome(
    url_changed: bool,
    count_before: i32,
    count_after: i32,
) -> (ProofOutcome, String) {
    let history_cleared = count_before > 0 && count_after == 0;
    match (url_changed, history_cleared) {
        (true, true) => (
            ProofOutcome::Passed,
            format!("URL-Wechsel + Verlauf geleert ({count_before} -> 0)"),
        ),
        (true, false) => (ProofOutcome::Passed, "URL-Wechsel".to_string()),
        (false, true) => (
            ProofOutcome::Passed,
            format!("Verlauf geleert ({count_before} -> 0), URL unveraendert"),
        ),
        (false, false) => (
            ProofOutcome::Failed,
            format!(
                "weder URL-Wechsel noch geleerter Verlauf \
                 ({count_before} -> {count_after}) — kein Beleg"
            ),
        ),
    }
}
