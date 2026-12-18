//! D-2 — Liveness-Gate vor jeder harten Navigation.
//!
//! # Gemessener Anlass
//!
//! Spielewiese-SSE-Probe vom 2026-12-17 (5 Laeufe gegen die Bridge von
//! `v0.12.30`): 1 Lauf endete mit
//!
//! ```text
//! auto_attach_timeout: routed=chatgpt after 33s
//! (Navigation timeout after 32.01s to https://chatgpt.com/ (limit 30s):
//!  page-timeout: Page-Befehl timeout (WebView moeglicherweise eingefroren))
//! ```
//!
//! Die harte Navigation lief in das **volle** Navigationsbudget (30 s) und
//! beendete den Turn. Der Fehlertext nennt die Ursache nur als Vermutung
//! („moeglicherweise eingefroren“) — gemessen wurde nichts.
//!
//! # Entscheidung
//!
//! Ein Renderer, der auf einen kurzen Liveness-Ping nicht antwortet, wird
//! **nicht navigiert**. Die Navigation wuerde das volle Budget verbrauchen
//! und der Turn waere verloren. Stattdessen:
//!
//! 1. Nudge (Pointer-Pfad) — das ist das bekannte Gegenmittel gegen den
//!    Freeze geparkter/NOACTIVATE-Kacheln.
//! 2. Erneut Nudge (Chromium coalesct gleiche Koordinaten) + kurzer Ping.
//! 3. Weiterhin kein Antwort -> [`RENDERER_STALL_MARKER`] im Fehlertext.
//!    Der Aufrufer entscheidet dann ueber Wiederholung oder Abbruch
//!    (siehe `relay::start_backend_with_stall_retry`).
//!
//! # Was diese Welle ausdruecklich NICHT behauptet
//!
//! - Dass der Freeze in *jedem* Fehlerfall vor der Navigation bereits aktiv
//!   war. Ohne A/B-Messung bleibt das eine Hypothese; der Trace
//!   (`WEBAGENT_GENERATION_TRACE=1`) liefert kuenftig den Beleg.
//! - Dass ein eingefrorener WebView2-Prozess in-process geheilt werden kann.
//!   Das ist Betrieb (Watchdog/`clean-webview.ps1`), nicht Transport-Code.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::page_driver::PageDriver;

/// Marker im Fehlertext — geteilt mit dem Relay-Pfad (Core).
pub use webagent_core::brain::RENDERER_STALL_MARKER;

// Repeating the exact same CDP mouseMoved coordinates can be coalesced by the
// browser. Alternate between two harmless points so headed NOACTIVATE tiles
// (onscreen and offscreen) receive a real movement — Chromium otherwise freezes
// painting/input until the user mouseovers the window.
static RENDERER_POINTER_PHASE: AtomicBool = AtomicBool::new(false);

/// Nudges den Renderer an (Pointer-Pfad, drei Punkte).
///
/// Mehrere Nudges an unterschiedlichen Punkten: ein einzelner 1px/2px-Move
/// reicht bei mistral/offscreen oft nicht, Chromium bleibt eingefroren bis ein
/// groberer Pointer-Pfad ankommt.
pub(crate) fn nudge_renderer(driver: &mut dyn PageDriver) {
    let phase = RENDERER_POINTER_PHASE.fetch_xor(true, Ordering::Relaxed);
    let a = if phase { 2.0 } else { 1.0 };
    let b = if phase { 12.0 } else { 8.0 };
    let _ = driver.move_pointer(a, a);
    let _ = driver.move_pointer(b, a);
    let _ = driver.move_pointer(b, b);
}

/// Kurzer Liveness-Ping: lebt der Renderer noch?
pub(crate) fn probe_renderer(driver: &mut dyn PageDriver, budget: Duration) -> bool {
    driver.probe_liveness(budget)
}

/// Das Gate vor einer harten Navigation.
///
/// `Ok(())` — der Renderer lebt, die Navigation darf laufen.
/// `Err(..)` — der Renderer haengt; die Navigation **wurde nicht ausgefuehrt**.
///
/// `phase` ist nur die Diagnose-Bezeichnung (z. B. `start`, `new_chat`).
///
/// `stages` ist die Zahl der Wake-/Probe-Stufen:
/// - `2` = vollstaendiges Gate (Nudge→Probe, Nudge→Probe). Normalfall vor
///   einer Navigation.
/// - `1` = Schnellcheck (Nudge→Probe) **nach** dem Onscreen-Holen: dort reicht
///   eine Stufe, weil das Fenster bereits sichtbar ist. Das haelt die
///   Gesamtdauer des Stall-Pfades unter der 30-S-Grenze des
///   Navigationsbudgets (2 Stufen × 3 s + 1 Stufe × 3 s ≈ 10.5 s).
pub(crate) fn guard_navigation(
    driver: &mut dyn PageDriver,
    budget: Duration,
    phase: &str,
    stages: u32,
) -> Result<(), String> {
    let started = Instant::now();
    let stages = stages.max(1);
    for stage in 1..=stages {
        // Jede Stufe: Nudge (bekanntes Gegenmittel gegen den Freeze
        // geparkter/NOACTIVATE-Kacheln) + kurzer Liveness-Ping. Der zweite
        // Nudge nutzt andere Koordinaten, weil Chromium gleiche
        // mouseMoved-Punkte coalesct.
        nudge_renderer(driver);
        if probe_renderer(driver, budget) {
            let state = if stage == 1 {
                "alive_after_nudge"
            } else {
                "alive_after_second_nudge"
            };
            trace_line(phase, state, budget, started.elapsed(), stage);
            return Ok(());
        }
    }
    let elapsed = started.elapsed();
    trace_line(phase, "frozen", budget, elapsed, stages);
    Err(format!(
        "{RENDERER_STALL_MARKER}: {phase}: WebView antwortete nicht auf den Liveness-Ping \
         (Budget {}ms, {:.1}s) — keine Navigation ausgefuehrt",
        budget.as_millis(),
        elapsed.as_secs_f64()
    ))
}

/// Vollstaendiges Gate (zwei Stufen) vor einer harten Navigation.
pub(crate) fn guard_navigation_full(
    driver: &mut dyn PageDriver,
    budget: Duration,
    phase: &str,
) -> Result<(), String> {
    guard_navigation(driver, budget, phase, 2)
}

/// Schnellcheck (eine Stufe) **nach** dem Onscreen-Holen.
pub(crate) fn guard_navigation_after_wake(
    driver: &mut dyn PageDriver,
    budget: Duration,
    phase: &str,
) -> Result<(), String> {
    guard_navigation(driver, budget, phase, 1)
}

/// Trace-Zeile fuer den Betrieb (nur mit `WEBAGENT_GENERATION_TRACE=1`).
fn trace_line(phase: &str, state: &str, budget: Duration, elapsed: Duration, nudges: u32) {
    if !webagent_core::config::generation_trace_enabled() {
        return;
    }
    webagent_core::bench_events::eprint_line(&format!(
        "[stall_guard] phase={phase} renderer={state} probe_budget_ms={} elapsed_ms={} nudges={nudges}",
        budget.as_millis(),
        elapsed.as_millis()
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;

    fn healthy_state() -> MockPageState {
        MockPageState::new()
            .with_url("about:blank")
            .on_eval("1+1", json!(2))
    }

    /// Positiv: ein lebender Renderer passiert das Gate, die Navigation laeuft.
    #[test]
    fn lebender_renderer_passiert_das_gate_und_navigiert() {
        let state = healthy_state();
        let mut driver = MockPageDriver::new(state.clone());
        let budget = Duration::from_millis(50);
        guard_navigation_full(&mut driver, budget, "test")
            .expect("lebender Renderer muss passieren");
        // Der Nudge ist Pflicht (bekanntes Gegenmittel gegen den Freeze).
        assert_eq!(state.move_pointer_calls(), 3);
        driver
            .navigate("https://example.com/", budget)
            .expect("Navigation");
        assert_eq!(
            driver.current_url().unwrap(),
            "https://example.com/",
            "nach bestandenem Gate muss die Navigation wirklich laufen"
        );
    }

    /// Negativ (Entscheidung): ein eingefrorener Renderer wird **nicht**
    /// navigiert — der Fehler nennt die Ursache statt eines Timeouts.
    #[test]
    fn eingefrorener_renderer_blockiert_die_navigation_mit_ursache() {
        let state = MockPageState::new().with_url("about:blank"); // kein "1+1"-Skript
        let mut driver = MockPageDriver::new(state.clone());
        let budget = Duration::from_millis(50);
        let err = guard_navigation_full(&mut driver, budget, "test")
            .expect_err("eingefrorener Renderer muss das Gate stoppen");
        assert!(
            err.contains(RENDERER_STALL_MARKER),
            "Fehler muss den Stall-Marker nennen, war: {err}"
        );
        assert!(
            err.contains("keine Navigation ausgefuehrt"),
            "Fehler muss sagen, dass nicht navigiert wurde, war: {err}"
        );
        // Zwei Nudge-Stufen (je drei Pointer-Bewegungen).
        assert_eq!(state.move_pointer_calls(), 6);
        assert_eq!(
            driver.current_url().unwrap(),
            "about:blank",
            "der Aufrufer darf bei einem Stall nicht navigieren"
        );
    }

    /// Der Schnellcheck nach dem Onscreen-Holen nutzt **eine** Stufe: das
    /// haelt den Stall-Pfad unter der 30-S-Grenze des Navigationsbudgets.
    #[test]
    fn schnellcheck_nutzt_nur_eine_stufe() {
        let state = MockPageState::new().with_url("about:blank");
        let mut driver = MockPageDriver::new(state.clone());
        let err =
            guard_navigation_after_wake(&mut driver, Duration::from_millis(50), "test-after-wake")
                .expect_err("ohne Antwort bleibt es ein Stall");
        assert!(err.contains(RENDERER_STALL_MARKER), "war: {err}");
        assert_eq!(
            state.move_pointer_calls(),
            3,
            "eine Stufe = drei Pointer-Bewegungen"
        );
    }

    /// Negativ: der Stall-Marker wird **nicht** in eine Navigation umgedeutet —
    /// ein Treiber ohne Ping-Antwort ist genau der Fall, den das Gate faengt.
    #[test]
    fn gate_prueft_die_antwort_und_nicht_die_absicht() {
        let mut driver = MockPageDriver::new(MockPageState::new());
        assert!(
            !probe_renderer(&mut driver, Duration::from_millis(50)),
            "ein Treiber ohne Skript-Antwort ist kein lebender Renderer"
        );
        let mut driver = MockPageDriver::new(healthy_state());
        assert!(probe_renderer(&mut driver, Duration::from_millis(50)));
    }
}
