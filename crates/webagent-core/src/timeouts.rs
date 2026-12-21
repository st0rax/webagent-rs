//! Timeout-Politik: bevorzugt GEMESSEN, nur notfalls geschaetzt.
//!
//! Die frueheren Werte waren durchweg Schaetzungen — feste Basiszeiten je
//! Operation und eine handgepflegte Multiplikatoren-Tabelle je Brain. Die
//! aktuelle Politik vermeidet diese Brain-Sonderbehandlung und nutzt nur noch
//! operationelle Basiszeiten plus gemessene p95-Werte, damit neue Provider
//! nicht wieder in eine handgeschriebene Schublade fallen.
//!
//! Deshalb kommt der Brain-Anteil jetzt aus der tatsaechlichen p95-Latenz
//! erfolgreicher Aufrufe (`brain_score`). Die statische Tabelle dient nur noch
//! als Kaltstart, solange zu wenig Messwerte vorliegen. Jede Konstante ist per
//! Umgebungsvariable ueberschreibbar — nichts hier ist unveraenderlich.

use std::collections::HashMap;

const CHARS_PER_EXTRA_BLOCK: f64 = 500.0;
const SECONDS_PER_BLOCK: f64 = 15.0;
const MAX_MESSAGE_EXTRA: f64 = 180.0;

/// Compute timeout from operation, brain speed, and message size.
///
/// `override_timeout` > 0 sets a minimum (CLI `--timeout`); `None` or `0.0` = auto only.
pub fn resolve_timeout(
    operation: &str,
    brain_id: &str,
    message: &str,
    override_timeout: Option<f64>,
) -> f64 {
    resolve_from(
        operation,
        brain_id,
        message,
        override_timeout,
        measured_p95_cached(operation, brain_id),
    )
}

/// Kern der Berechnung mit EXPLIZIT uebergebenem Messwert.
///
/// Getrennt, damit Tests nicht von der Ereignisdatei der jeweiligen Maschine
/// abhaengen — genau das machte `resolve_timeout` sonst umgebungsabhaengig und
/// die Testaussage wertlos.
pub(crate) fn resolve_from(
    operation: &str,
    brain_id: &str,
    message: &str,
    override_timeout: Option<f64>,
    p95: Option<f64>,
) -> f64 {
    let base = match p95 {
        Some(p) => (p * env_float("WEBAGENT_TIMEOUT_P95_FACTOR", 1.6))
            .max(env_float("WEBAGENT_TIMEOUT_MEASURED_FLOOR", 30.0)),
        None => static_base(operation, brain_id),
    };
    resolve_with(operation, message, override_timeout, base)
}

/// p95 aus `brain_score`, einmal je Prozess eingelesen.
///
/// Ohne Cache laege bei JEDEM Timeout-Aufruf ein vollstaendiger Durchlauf der
/// Ereignisdatei (hier: 2435 Zeilen) — die Datei aendert sich waehrend eines
/// Laufs kaum, ein Snapshot beim ersten Zugriff genuegt.
fn measured_p95_cached(operation: &str, brain_id: &str) -> Option<f64> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    // `login` ist Wartezeit auf einen MENSCHEN, keine Modellantwort — die
    // Antwortlatenz sagt darueber nichts aus.
    if operation == "login" {
        return None;
    }
    static CACHE: OnceLock<Mutex<HashMap<String, Option<f64>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = brain_id.to_lowercase();
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = guard.get(&key) {
        return *v;
    }
    let min_samples = env_float("WEBAGENT_TIMEOUT_MIN_SAMPLES", 20.0).max(1.0) as usize;
    let v = crate::brain_score::latency_p95_secs(&key, min_samples);
    guard.insert(key, v);
    v
}

fn resolve_with(_operation: &str, message: &str, override_timeout: Option<f64>, base: f64) -> f64 {
    let msg_extra = if message.is_empty() {
        0.0
    } else {
        let blocks = message.chars().count() as f64 / CHARS_PER_EXTRA_BLOCK;
        (blocks * SECONDS_PER_BLOCK).min(MAX_MESSAGE_EXTRA)
    };

    let mut computed = base + msg_extra;
    computed *= env_float("WEBAGENT_TIMEOUT_MULT", 1.0);

    let min_t = env_float("WEBAGENT_TIMEOUT_MIN", 30.0);
    let max_t = env_float("WEBAGENT_TIMEOUT_MAX", 600.0);
    computed = computed.max(min_t).min(max_t);

    if let Some(ovr) = override_timeout {
        if ovr > 0.0 {
            return computed.max(ovr.min(max_t));
        }
    }
    computed
}

/// Kaltstart-Schaetzung: reine Operationsbasis. Brain-spezifische Multiplikatoren
/// sind bewusst entfernt.
fn static_base(operation: &str, brain_id: &str) -> f64 {
    let base = get_operation_base()
        .get(operation)
        .copied()
        .unwrap_or_else(|| env_float("WEBAGENT_TIMEOUT_BASE_DEFAULT", 90.0));
    let _ = brain_id;
    base
}

fn get_operation_base() -> HashMap<&'static str, f64> {
    let mut map = HashMap::new();
    // Startwerte, jeweils per Env ueberschreibbar — keine Zahl hier ist fix.
    map.insert(
        "ensure_ready",
        env_float("WEBAGENT_TIMEOUT_ENSURE_READY", 45.0),
    );
    map.insert(
        "wait_response",
        env_float("WEBAGENT_TIMEOUT_WAIT_RESPONSE", 90.0),
    );
    map.insert("relay", env_float("WEBAGENT_TIMEOUT_RELAY", 90.0));
    map.insert("login", env_float("WEBAGENT_TIMEOUT_LOGIN", 300.0));
    map
}

/// Budget fuer AutoRouter+Attachment: an das Ziel-Brain gekoppelt, aber hart
/// gedeckelt, damit Clients nicht ~240s in eine leere Antwort laufen.
///
/// `override_timeout` (Bridge `--timeout-secs`) kann weiter verkleinern, nicht
/// verlaengern — fail-closed vor dem Client-Hang.
pub fn resolve_auto_attach_budget(
    brain_id: &str,
    message: &str,
    override_timeout: Option<f64>,
) -> f64 {
    let brain_budget = resolve_timeout("wait_response", brain_id, message, None);
    let attach_cap = env_float("WEBAGENT_AUTO_ATTACH_TIMEOUT", 90.0);
    let min_t = env_float("WEBAGENT_TIMEOUT_MIN", 30.0);
    let mut budget = brain_budget.min(attach_cap).max(min_t);
    if let Some(ovr) = override_timeout {
        if ovr > 0.0 {
            budget = budget.min(ovr).max(min_t);
        }
    }
    budget
}

fn env_float(name: &str, default: f64) -> f64 {
    std::env::var(name)
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .unwrap_or(default)
}

/// Zentrale Einzeldauern des Relay-/Browser-Pfads (Millisekunden).
///
/// Alles, was einen Turn abbrechen oder merklich verlaengern kann, steht hier
/// statt verstreut an den Aufrufstellen. Jede Dauer ist per Umgebungsvariable
/// ueberschreibbar; `0`/ungueltig faellt auf den Default zurueck, damit ein
/// Tippfehler nie ein Zeitlimit aufhebt. Damit gibt es weiterhin genau EINE
/// Timeout-Politik — die bereits bestehende `resolve_timeout` Familie und
/// diese Dauern liegen im selben Modul.
fn env_ms(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(default)
}

macro_rules! env_duration {
    ($getter:ident, $env_name:literal, $default_ms:expr) => {
        #[doc = concat!("Per `", $env_name, "` ueberschreibbar.")]
        pub fn $getter() -> std::time::Duration {
            std::time::Duration::from_millis(env_ms($env_name, $default_ms))
        }
    };
}

/// Sichtbarkeits-Preflight in Sekunden (frueher an neun Stellen hart 15.0 s).
/// Per `WEBAGENT_PREFLIGHT_TIMEOUT_SECS` ueberschreibbar; 0/ungueltig faellt
/// auf den Default zurueck, damit ein Tippfehler kein Zeitlimit aufhebt.
pub fn preflight_timeout_secs() -> f64 {
    std::env::var("WEBAGENT_PREFLIGHT_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(15.0)
}

// Relay: Abfrageintervalle waehrend Bild-/Antwortwarten.
env_duration!(relay_image_poll, "WEBAGENT_RELAY_IMAGE_POLL_MS", 750);
env_duration!(relay_response_poll, "WEBAGENT_RELAY_RESPONSE_POLL_MS", 700);
// Browser: Navigation und Sichtphasen.
env_duration!(
    browser_nav_timeout,
    "WEBAGENT_BROWSER_NAV_TIMEOUT_MS",
    30_000
);
env_duration!(
    browser_navigate_timeout,
    "WEBAGENT_BROWSER_NAVIGATE_TIMEOUT_MS",
    30_000
);
env_duration!(browser_settle, "WEBAGENT_BROWSER_SETTLE_MS", 1_500);
// Senden: harte Deadlines der einzelnen Phasen.
env_duration!(
    send_submit_deadline,
    "WEBAGENT_SEND_SUBMIT_DEADLINE_MS",
    10_000
);
env_duration!(
    send_response_deadline,
    "WEBAGENT_SEND_RESPONSE_DEADLINE_MS",
    4_000
);
env_duration!(
    send_verify_deadline,
    "WEBAGENT_SEND_VERIFY_DEADLINE_MS",
    5_000
);
// Surface: Warten auf Start und stabile Seite.
env_duration!(
    surface_startup_deadline,
    "WEBAGENT_SURFACE_STARTUP_DEADLINE_MS",
    60_000
);
env_duration!(
    surface_stable_deadline,
    "WEBAGENT_SURFACE_STABLE_DEADLINE_MS",
    180_000
);
env_duration!(
    surface_stable_grace,
    "WEBAGENT_SURFACE_STABLE_GRACE_MS",
    20_000
);
env_duration!(
    surface_stable_hold,
    "WEBAGENT_SURFACE_STABLE_HOLD_MS",
    4_000
);
// WebView-Bruecke: Wake, Kanal und JS-Ausfuehrung.
env_duration!(
    webview_wake_timeout,
    "WEBAGENT_WEBVIEW_WAKE_TIMEOUT_MS",
    15_000
);
env_duration!(
    webview_recv_timeout,
    "WEBAGENT_WEBVIEW_RECV_TIMEOUT_MS",
    8_000
);
env_duration!(
    webview_eval_timeout,
    "WEBAGENT_WEBVIEW_EVAL_TIMEOUT_MS",
    35_000
);
// D-2: kurzer Liveness-Ping vor jeder harten Navigation. Ein eingefrorener
// Renderer darf nicht das volle Navigationsbudget (30 s) verbrauchen, sondern
// muss in Sekunden erkannt werden — sonst stirbt der Turn an einem Timeout,
// dessen Ursache (Renderer-Freeze) im Fehlertext nicht auftaucht.
env_duration!(
    webview_probe_timeout,
    "WEBAGENT_WEBVIEW_PROBE_TIMEOUT_MS",
    3_000
);
// D-2 (Runde 2): der gesamte Stall-Pfad — Liveness-Gate, Fenster onscreen und
// Schnellcheck — haelt sich an EINE Deadline. Ohne diese Deadline waere der
// Stall-Pfad ungebunden: drei Pointer-Bewegungen mit Standard-Kanal-Timeout
// (8 s) je Stufe, zwei Stufen, ein Reveal (15 s je Runtime-Kommando) und ein
// Schnellcheck ergaeben rechnerisch ueber 90 s — das Gate waere dann
// langsamer als die Navigation (30 s), die es verhindern soll. Mit der
// Deadline liegt der komplette Stall-Pfad unterhalb des Navigationsbudgets.
env_duration!(
    webview_gate_budget,
    "WEBAGENT_WEBVIEW_GATE_BUDGET_MS",
    15_000
);
// D-2 (Runde 2): Budget fuer EINE Pointer-Bewegung im Gate. Der Nudge ist ein
// Wake-Hinweis, keine Abfrage: es reicht, den Befehl abzusetzen und nicht auf
// die Antwort zu warten. 400 ms liegen deutlich unter dem Standard-Recv
// (8 s) und unter dem etablierten `nudge_wake`-Budget (800 ms).
env_duration!(
    webview_gate_pointer_budget,
    "WEBAGENT_WEBVIEW_GATE_POINTER_MS",
    400
);
// D-2 (Runde 2): Budget fuer das Onscreen-Holen im Stall-Pfad. Das Fenster ist
// eine Win32-Operation — wenn der UI-Thread haengt, darf das Gate nicht
// 15 s (Standard-Wake-Timeout) warten, sondern bricht nach 1.5 s ab.
env_duration!(
    webview_gate_reveal_budget,
    "WEBAGENT_WEBVIEW_GATE_REVEAL_MS",
    1_500
);
// Worker: Startup-Grace, bevor ein Heartbeat als stale gilt.
env_duration!(startup_grace_min, "WEBAGENT_STARTUP_GRACE_MIN_MS", 30_000);
env_duration!(startup_grace_max, "WEBAGENT_STARTUP_GRACE_MAX_MS", 120_000);

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // resolve_timeout liest prozess-globale Env-Vars (WEBAGENT_TIMEOUT_*). Da Rust
    // Tests parallel ausführt, würde test_env_multiplier sonst die anderen Tests
    // verfälschen. Alle env-empfindlichen Tests laufen daher über dieses Lock seriell.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn env_guard() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Kaltstart (keine Messwerte): die Operationsbasis gilt fuer alle gleich.
    #[test]
    fn kaltstart_nutzt_die_operationsbasis() {
        let _g = env_guard();
        let chatgpt = resolve_from("wait_response", "chatgpt", "hi", None, None);
        let claude = resolve_from("wait_response", "claude", "hi", None, None);
        assert_eq!(
            claude, chatgpt,
            "brain-spezifische Multiplikatoren sind entfernt"
        );
    }

    /// Sobald Messwerte vorliegen, schlagen sie die Schaetzung — und das
    /// gilt unabhängig vom Brain-Namen.
    #[test]
    fn messwerte_schlagen_die_schaetztabelle() {
        let _g = env_guard();
        let geschaetzt = resolve_from("wait_response", "claude", "hi", None, None);
        let gemessen = resolve_from("wait_response", "claude", "hi", None, Some(20.0));
        assert!(
            gemessen < geschaetzt,
            "Messwert wurde ignoriert: gemessen={gemessen} geschaetzt={geschaetzt}"
        );
        // Der Aufschlag auf die p95 muss drauf sein (20s * 1.6 = 32s),
        // aber der Boden von 30s darf nicht unterschritten werden.
        assert!(gemessen >= 30.0, "Untergrenze verletzt: {gemessen}");
    }

    #[test]
    fn test_long_message_increases_timeout() {
        let _g = env_guard();
        let short_msg = "x".repeat(100);
        let long_msg = "x".repeat(5000);
        let short = resolve_timeout("wait_response", "chatgpt", &short_msg, None);
        let long = resolve_timeout("wait_response", "chatgpt", &long_msg, None);
        assert!(long > short);
    }

    #[test]
    fn test_override_is_minimum() {
        let _g = env_guard();
        let auto = resolve_timeout("relay", "kimi", "test", None);
        let with_override = resolve_timeout("relay", "kimi", "test", Some(300.0));
        assert!(with_override >= 300.0);
        assert!(with_override >= auto);
    }

    #[test]
    fn test_env_multiplier() {
        let _g = env_guard();
        std::env::set_var("WEBAGENT_TIMEOUT_MULT", "2");
        // `resolve_timeout` mischt echte p95-Messwerte aus <data>/brain_score ein;
        // die sind hier bewusst ausgeschaltet, damit der Test die Formel und
        // nicht den Zustand der Test-Maschine prueft.
        let base = resolve_from("ensure_ready", "chatgpt", "", None, None);
        assert!(base >= 80.0); // 45.0 * 1.0 * 2.0 = 90.0, clamped by min 30.0
        std::env::remove_var("WEBAGENT_TIMEOUT_MULT");
    }

    #[test]
    fn zentrale_dauern_sind_env_ueberschreibbar_und_fail_closed() {
        let _g = env_guard();
        let name = "WEBAGENT_WEBVIEW_WAKE_TIMEOUT_MS";
        std::env::set_var(name, "4200");
        assert_eq!(
            webview_wake_timeout(),
            std::time::Duration::from_millis(4_200)
        );
        // 0 und ungueltig duerfen das Limit nicht aufheben.
        std::env::set_var(name, "0");
        assert_eq!(
            webview_wake_timeout(),
            std::time::Duration::from_millis(15_000)
        );
        std::env::set_var(name, "nonsense");
        assert_eq!(
            webview_wake_timeout(),
            std::time::Duration::from_millis(15_000)
        );
        std::env::remove_var(name);
    }

    #[test]
    fn auto_attach_budget_is_capped_tighter_than_client_hang() {
        let _g = env_guard();
        let budget = resolve_auto_attach_budget("gemini", "hi", None);
        assert!(budget <= 90.0, "default cap 90s, got {budget}");
        assert!(budget >= 30.0, "floor 30s, got {budget}");
        let tighter = resolve_auto_attach_budget("gemini", "hi", Some(45.0));
        assert!(tighter <= 45.0, "override may only shrink, got {tighter}");
    }

    #[test]
    fn d2_probe_timeout_ist_kurz_und_fail_closed() {
        let _g = env_guard();
        let name = "WEBAGENT_WEBVIEW_PROBE_TIMEOUT_MS";
        // Default: der Ping muss deutlich unter dem Navigationsbudget (30 s)
        // liegen, sonst verbraucht die Diagnose den Timeout, den sie spart.
        assert_eq!(
            webview_probe_timeout(),
            std::time::Duration::from_millis(3_000)
        );
        assert!(
            webview_probe_timeout() < browser_nav_timeout(),
            "Probe-Budget muss kleiner als das Navigationsbudget sein"
        );
        std::env::set_var(name, "1200");
        assert_eq!(
            webview_probe_timeout(),
            std::time::Duration::from_millis(1_200)
        );
        // 0 und ungueltig duerfen das Limit nicht aufheben.
        std::env::set_var(name, "0");
        assert_eq!(
            webview_probe_timeout(),
            std::time::Duration::from_millis(3_000)
        );
        std::env::set_var(name, "nonsense");
        assert_eq!(
            webview_probe_timeout(),
            std::time::Duration::from_millis(3_000)
        );
        std::env::remove_var(name);
    }

    #[test]
    fn d2_gate_budget_bleibt_unter_dem_navigationsbudget() {
        let _g = env_guard();
        // Der komplette Stall-Pfad (Gate + Reveal + Schnellcheck) teilt sich EINE
        // Deadline. Sie muss unter dem Navigationsbudget liegen, sonst waere das
        // Gate langsamer als die Navigation, die es verhindern soll.
        assert_eq!(
            webview_gate_budget(),
            std::time::Duration::from_millis(15_000)
        );
        assert!(
            webview_gate_budget() < browser_nav_timeout(),
            "Gate-Deadline muss kleiner als das Navigationsbudget sein"
        );
        // Der Nudge ist ein Wake-Hinweis, keine Abfrage: das Pointer-Budget
        // muss unter dem Standard-Kanal-Timeout (8 s) liegen.
        assert_eq!(
            webview_gate_pointer_budget(),
            std::time::Duration::from_millis(400)
        );
        assert!(
            webview_gate_pointer_budget() < webview_recv_timeout(),
            "Pointer-Budget muss kleiner als der Standard-Kanal-Timeout sein"
        );
        // Das Reveal darf den Standard-Wake-Timeout (15 s) nicht erreichen.
        assert_eq!(
            webview_gate_reveal_budget(),
            std::time::Duration::from_millis(1_500)
        );
        assert!(
            webview_gate_reveal_budget() < webview_wake_timeout(),
            "Reveal-Budget muss kleiner als der Standard-Wake-Timeout sein"
        );
        assert!(
            webview_gate_reveal_budget() < webview_gate_budget(),
            "Reveal-Budget muss in die Gate-Deadline passen"
        );
        // 0 und ungueltig duerfen kein Budget aufheben.
        for name in [
            "WEBAGENT_WEBVIEW_GATE_BUDGET_MS",
            "WEBAGENT_WEBVIEW_GATE_POINTER_MS",
            "WEBAGENT_WEBVIEW_GATE_REVEAL_MS",
        ] {
            std::env::set_var(name, "0");
            std::env::set_var(name, "nonsense");
        }
        assert_eq!(
            webview_gate_budget(),
            std::time::Duration::from_millis(15_000)
        );
        assert_eq!(
            webview_gate_pointer_budget(),
            std::time::Duration::from_millis(400)
        );
        assert_eq!(
            webview_gate_reveal_budget(),
            std::time::Duration::from_millis(1_500)
        );
        for name in [
            "WEBAGENT_WEBVIEW_GATE_BUDGET_MS",
            "WEBAGENT_WEBVIEW_GATE_POINTER_MS",
            "WEBAGENT_WEBVIEW_GATE_REVEAL_MS",
        ] {
            std::env::remove_var(name);
        }
    }

    #[test]
    fn preflight_timeout_ist_ueberschreibbar_und_fail_closed() {
        let _g = env_guard();
        let name = "WEBAGENT_PREFLIGHT_TIMEOUT_SECS";
        std::env::set_var(name, "42.5");
        assert_eq!(preflight_timeout_secs(), 42.5);
        // 0, negativ und ungueltig duerfen das Limit nicht aufheben.
        std::env::set_var(name, "0");
        assert_eq!(preflight_timeout_secs(), 15.0);
        std::env::set_var(name, "-3");
        assert_eq!(preflight_timeout_secs(), 15.0);
        std::env::set_var(name, "nonsense");
        assert_eq!(preflight_timeout_secs(), 15.0);
        std::env::remove_var(name);
    }
}
