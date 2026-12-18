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
//! # Zeitbudget: EINE Deadline fuer den ganzen Stall-Pfad
//!
//! Runde 1 des Reviews hat die Rechnung der ersten Fassung widerlegt: der
//! Nudge lief ueber den Standard-Kanal-Timeout (8 s je Pointer-Bewegung),
//! das Onscreen-Holen ueber den Standard-Wake-Timeout (15 s je Runtime-
//! Kommando). Drei Bewegungen je Stufe, zwei Stufen, ein Reveal und ein
//! Schnellcheck ergaben rechnerisch ueber 90 s — das Gate waere **langsamer**
//! als die Navigation (30 s), die es verhindern soll.
//!
//! Deshalb haelt der komplette Stall-Pfad (Gate + Reveal + Schnellcheck)
//! **eine** Deadline (`webview_gate_budget()`, Default 15 s). Jeder
//! Einzelzugriff bekommt hoechstens die Restzeit, der Nudge zusaetzlich ein
//! eigenes kurzes Kanal-Budget (`webview_gate_pointer_budget()`, 400 ms) und
//! das Reveal ein eigenes (`webview_gate_reveal_budget()`, 1.5 s). Damit ist
//! die Worst-Case-Dauer unabhaengig von den Kanal-Wartezeiten und liegt
//! unterhalb des Navigationsbudgets (30 s).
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

/// Budgets des Liveness-Gates.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GateLimits {
    /// Budget fuer einen einzelnen Liveness-Ping.
    pub probe: Duration,
    /// Budget fuer eine einzelne Pointer-Bewegung.
    pub pointer: Duration,
    /// Budget fuer den **gesamten** Stall-Pfad (Deadline).
    pub total: Duration,
}

impl GateLimits {
    /// Limits aus der zentralen Timeout-Politik (Core).
    pub(crate) fn from_config() -> Self {
        Self {
            probe: webagent_core::timeouts::webview_probe_timeout(),
            pointer: webagent_core::timeouts::webview_gate_pointer_budget(),
            total: webagent_core::timeouts::webview_gate_budget(),
        }
    }
}

/// Der Stall-Pfad mit **einer** Deadline fuer alle Phasen.
///
/// Phasen: Liveness-Gate (Nudge/Probe) → Fenster onscreen → Schnellcheck.
/// Alle teilen sich diese Deadline; kein Aufrufer kann den Pfad unbegrenzt
/// in die Laenge ziehen.
pub(crate) struct StallPath {
    limits: GateLimits,
    deadline: Instant,
    started: Instant,
}

impl StallPath {
    pub(crate) fn new(limits: GateLimits) -> Self {
        Self {
            limits,
            deadline: Instant::now() + limits.total,
            started: Instant::now(),
        }
    }

    /// Restzeit der Deadline (0, wenn sie abgelaufen ist).
    pub(crate) fn remaining(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }

    /// Das Gate: `stages` mal (Nudge → Probe).
    ///
    /// `Ok(())` — der Renderer lebt, die Navigation darf laufen.
    /// `Err(..)` — der Renderer haengt; die Navigation **wurde nicht ausgefuehrt**.
    pub(crate) fn guard(
        &self,
        driver: &mut dyn PageDriver,
        phase: &str,
        stages: u32,
    ) -> Result<(), String> {
        let stages = stages.max(1);
        for stage in 1..=stages {
            let remaining = self.remaining();
            if remaining.is_zero() {
                return Err(self.stall_error(phase, "Deadline erreicht"));
            }
            // Jede Stufe: Nudge (bekanntes Gegenmittel gegen den Freeze
            // geparkter/NOACTIVATE-Kacheln) + kurzer Liveness-Ping. Der zweite
            // Nudge nutzt andere Koordinaten, weil Chromium gleiche
            // mouseMoved-Punkte coalesct. Das Nudge-Budget ist auf die Restzeit
            // der Deadline begrenzt (drei Bewegungen teilen sie sich).
            let per_move = self.limits.pointer.min(remaining / 3);
            if !per_move.is_zero() {
                nudge_renderer_bounded(driver, per_move);
            }
            let remaining = self.remaining();
            if remaining.is_zero() {
                return Err(self.stall_error(phase, "Deadline erreicht"));
            }
            if driver.probe_liveness(self.limits.probe.min(remaining)) {
                let state = if stage == 1 {
                    "alive_after_nudge"
                } else {
                    "alive_after_second_nudge"
                };
                self.trace(phase, state, stage);
                return Ok(());
            }
        }
        Err(self.stall_error(phase, "kein Antwort"))
    }

    /// Fehlertext des Stall-Markers: nennt die Ursache und sagt ausdruecklich,
    /// dass **nicht** navigiert wurde.
    fn stall_error(&self, phase: &str, reason: &str) -> String {
        let elapsed = self.started.elapsed();
        self.trace(phase, "frozen", 0);
        format!(
            "{RENDERER_STALL_MARKER}: {phase}: WebView antwortete nicht auf den Liveness-Ping \
             (Grund: {reason}, Ping-Budget {}ms, Deadline {}ms, {:.1}s verbraucht) — \
             keine Navigation ausgefuehrt",
            self.limits.probe.as_millis(),
            self.limits.total.as_millis(),
            elapsed.as_secs_f64()
        )
    }

    fn trace(&self, phase: &str, state: &str, nudges: u32) {
        if !webagent_core::config::generation_trace_enabled() {
            return;
        }
        webagent_core::bench_events::eprint_line(&format!(
            "[stall_guard] phase={phase} renderer={state} probe_budget_ms={} pointer_budget_ms={} \
             deadline_ms={} elapsed_ms={} nudges={nudges}",
            self.limits.probe.as_millis(),
            self.limits.pointer.as_millis(),
            self.limits.total.as_millis(),
            self.started.elapsed().as_millis()
        ));
    }
}

/// Die drei Nudge-Punkte (Phasen-Alternierung, unverändert gegenüber dem
/// Wake-Pfad vor D-2).
fn pointer_points() -> [(f64, f64); 3] {
    let phase = RENDERER_POINTER_PHASE.fetch_xor(true, Ordering::Relaxed);
    let a = if phase { 2.0 } else { 1.0 };
    let b = if phase { 12.0 } else { 8.0 };
    [(a, a), (b, a), (b, b)]
}

/// Nudges den Renderer an (Pointer-Pfad, drei Punkte) — **unveraendertes**
/// Wake-Verhalten (Standard-Kanal-Timeout des Treibers).
///
/// Mehrere Nudges an unterschiedlichen Punkten: ein einzelner 1px/2px-Move
/// reicht bei mistral/offscreen oft nicht, Chromium bleibt eingefroren bis ein
/// groberer Pointer-Pfad ankommt.
pub(crate) fn nudge_renderer(driver: &mut dyn PageDriver) {
    for (x, y) in pointer_points() {
        let _ = driver.move_pointer(x, y);
    }
}

/// Nudges den Renderer an mit **kurzem** Kanal-Budget (Liveness-Gate).
///
/// Der Nudge ist ein Wake-Hinweis, keine Abfrage: der Befehl wird abgesetzt,
/// die Antwort aber hoechstens `per_move` abgewartet. Ohne diese Grenze
/// kostete eine eingefrorene Kachel bis zu 3 × 8 s je Stufe.
pub(crate) fn nudge_renderer_bounded(driver: &mut dyn PageDriver, per_move: Duration) {
    for (x, y) in pointer_points() {
        let _ = driver.move_pointer_bounded(x, y, per_move);
    }
}

/// Kurzer Liveness-Ping: lebt der Renderer noch?
#[cfg(test)]
pub(crate) fn probe_renderer(driver: &mut dyn PageDriver, budget: Duration) -> bool {
    driver.probe_liveness(budget)
}

/// Callback: holt das Fenster onscreen (das bekannte Gegenmittel gegen den
/// Freeze geparkter Kacheln). Die Closure bekommt den [`StallPath`] und muss
/// ihr Budget auf die Restzeit der Deadline begrenzen.
pub(crate) type RevealCallback<'a> = &'a mut dyn FnMut(&StallPath) -> Result<(), String>;

/// Gate **und** Navigation als **ein** Entscheidungsschritt.
///
/// Das ist die Funktion, die in der Produktion jede harte Navigation absichert
/// und die die Regressionstests pruefen:
///
/// * `Ok(())` — der Renderer lebte, die Navigation **ist gelaufen**.
/// * `Err(..)` — der Renderer haengte; die Navigation wurde **nicht**
///   ausgefuehrt und der Fehler nennt die Ursache.
///
/// `reveal` (optional) holt das Fenster onscreen, wenn die erste Stufe
/// scheitert — das bekannte Gegenmittel gegen den Freeze geparkter Kacheln.
/// Die Closure bekommt den [`StallPath`] und muss das Reveal auf die Restzeit
/// begrenzen.
///
/// `navigate` ist die konkrete Navigation (Closure): so bleibt die
/// Fehlerformatierung des Aufrufers erhalten (z. B. „Navigation timeout after
/// …"), und die gemessene Navigationszeit bleibt die der Navigation selbst —
/// nicht die des Gates.
pub(crate) fn gated_navigation<N>(
    driver: &mut dyn PageDriver,
    limits: &GateLimits,
    phase: &str,
    reveal: Option<RevealCallback<'_>>,
    navigate: N,
) -> Result<(), String>
where
    N: FnOnce(&mut dyn PageDriver) -> Result<(), String>,
{
    let path = StallPath::new(*limits);
    if let Err(first) = path.guard(driver, phase, 2) {
        let Some(reveal) = reveal else {
            return Err(first);
        };
        // Fenster onscreen holen. Der Fehler wird **nicht** uebernommen: ein
        // misslungenes Reveal ist kein Grund, den Pfad zu beenden — der
        // Schnellcheck entscheidet.
        let _ = reveal(&path);
        path.guard(driver, &format!("{phase}-after-reveal"), 1)?;
    }
    navigate(driver)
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

    fn limits(total_ms: u64) -> GateLimits {
        GateLimits {
            probe: Duration::from_millis(50),
            pointer: Duration::from_millis(10),
            total: Duration::from_millis(total_ms),
        }
    }

    /// **Entscheidung (produktiver Pfad):** ein lebender Renderer passiert das
    /// Gate — und die Navigation **laeuft danach wirklich** (per URL belegt).
    /// Der Test ruft nicht selbst `navigate` auf: die Navigation gehoert zur
    /// Entscheidung, die geprueft wird.
    #[test]
    fn lebender_renderer_passiert_das_gate_und_navigiert() {
        let state = healthy_state();
        let mut driver = MockPageDriver::new(state.clone());
        gated_navigation(&mut driver, &limits(5_000), "test", None, |driver| {
            driver
                .navigate("https://example.com/", Duration::from_secs(30))
                .map_err(|e| e.to_string())
        })
        .expect("lebender Renderer muss passieren");
        // Der Nudge ist Pflicht (bekanntes Gegenmittel gegen den Freeze).
        assert_eq!(state.move_pointer_calls(), 3);
        assert_eq!(
            state.current_url(),
            "https://example.com/",
            "nach bestandenem Gate muss die Navigation wirklich laufen"
        );
    }

    /// **Entscheidung (negativ):** ein eingefrorener Renderer wird **nicht**
    /// navigiert — der Fehler nennt die Ursache statt eines Timeouts.
    #[test]
    fn eingefrorener_renderer_blockiert_die_navigation_mit_ursache() {
        let state = MockPageState::new().with_url("about:blank"); // kein "1+1"-Skript
        let mut driver = MockPageDriver::new(state.clone());
        let err = gated_navigation(&mut driver, &limits(5_000), "test", None, |driver| {
            driver
                .navigate("https://example.com/", Duration::from_secs(30))
                .map_err(|e| e.to_string())
        })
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
            state.current_url(),
            "about:blank",
            "der Aufrufer darf bei einem Stall nicht navigieren"
        );
    }

    /// **Entscheidung:** nach dem Onscreen-Holen wird **doch** navigiert, wenn
    /// der Renderer wieder antwortet. Der Reveal ist Teil des Pfades.
    #[test]
    fn nach_dem_reveal_wird_navigiert_wenn_der_renderer_wieder_lebt() {
        let state = MockPageState::new().with_url("about:blank"); // zunächst tot
        let reveal_state = state.clone();
        let mut driver = MockPageDriver::new(state.clone());
        let mut reveal_calls = 0usize;
        let mut reveal = |_: &StallPath| {
            reveal_calls += 1;
            // Der Reveal holt das Fenster onscreen — der Renderer antwortet
            // danach wieder.
            reveal_state.set_eval("1+1", json!(2));
            Ok(())
        };
        gated_navigation(
            &mut driver,
            &limits(5_000),
            "test",
            Some(&mut reveal),
            |driver| {
                driver
                    .navigate("https://example.com/", Duration::from_secs(30))
                    .map_err(|e| e.to_string())
            },
        )
        .expect("nach dem Reveal muss die Navigation laufen");
        assert_eq!(reveal_calls, 1, "der Reveal muss genau einmal laufen");
        assert_eq!(
            state.current_url(),
            "https://example.com/",
            "nach dem Reveal muss die Navigation wirklich laufen"
        );
    }

    /// **Entscheidung:** ein Reveal, der den Renderer nicht weckt, fuehrt
    /// **nicht** zur Navigation — der Fehler nennt die Ursache.
    #[test]
    fn ein_reveal_ohne_wirkung_navigiert_nicht() {
        let state = MockPageState::new().with_url("about:blank");
        let mut driver = MockPageDriver::new(state.clone());
        let mut reveal = |_: &StallPath| Ok(());
        let err = gated_navigation(
            &mut driver,
            &limits(5_000),
            "test",
            Some(&mut reveal),
            |driver| {
                driver
                    .navigate("https://example.com/", Duration::from_secs(30))
                    .map_err(|e| e.to_string())
            },
        )
        .expect_err("ohne Antwort bleibt es ein Stall");
        assert!(err.contains(RENDERER_STALL_MARKER), "war: {err}");
        assert_eq!(
            state.current_url(),
            "about:blank",
            "trotz Reveal darf nicht navigiert werden"
        );
    }

    /// Der Schnellcheck nach dem Onscreen-Holen nutzt **eine** Stufe.
    #[test]
    fn schnellcheck_nutzt_nur_eine_stufe() {
        let state = MockPageState::new().with_url("about:blank");
        let mut driver = MockPageDriver::new(state.clone());
        let path = StallPath::new(limits(5_000));
        let err = path
            .guard(&mut driver, "test-after-wake", 1)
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

    /// **Entscheidung (Zeitbudget):** die Deadline beendet den Stall-Pfad,
    /// auch wenn der Treiber langsam antwortet. Ohne Deadline wuerde die
    /// zweite Stufe noch einmal proben — das Gate waere dann laenger als
    /// das Navigationsbudget, das es sparen soll.
    #[test]
    fn die_deadline_beendet_den_stall_pfad() {
        let state = MockPageState::new()
            .with_url("about:blank")
            .with_eval_delay(Duration::from_millis(120));
        let mut driver = MockPageDriver::new(state.clone());
        let tight = GateLimits {
            probe: Duration::from_millis(100),
            pointer: Duration::from_millis(5),
            total: Duration::from_millis(100),
        };
        let err = gated_navigation(&mut driver, &tight, "test", None, |driver| {
            driver
                .navigate("https://example.com/", Duration::from_secs(30))
                .map_err(|e| e.to_string())
        })
        .expect_err("ohne Antwort bleibt es ein Stall");
        assert!(err.contains(RENDERER_STALL_MARKER), "war: {err}");
        assert_eq!(
            state.eval_count_for("1+1"),
            1,
            "nach der Deadline darf keine zweite Probe laufen"
        );
        assert_eq!(
            state.current_url(),
            "about:blank",
            "auch bei Deadline-Ablauf darf nicht navigiert werden"
        );
    }
}
