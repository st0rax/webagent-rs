//! Reine Controller-Helfer und gemeinsame Konstanten.

use webagent_core::brain::SessionState;
use webagent_core::protocol;

pub(super) const CONTROLLER_HEARTBEAT_INTERVAL_SECONDS: f64 = 30.0;

/// Wie oft bei „fertig ohne durchgelaufenen Edit" nachgehakt wird, bevor der
/// Run als `false_done` endet. Zwei Versuche reichen: wer den Anker nach dem
/// zweiten Hinweis nicht trifft, trifft ihn auch beim fuenften nicht.
pub(super) const MAX_NO_CHANGE_NUDGES: u32 = 2;

/// Länge, unter der eine Antwort ohne Protokoll-Nutzlast als „fast leer"
/// gilt (#11, abgestimmt 02.08., Daten 06.08.). Solche Antworten werden als
/// `brain_unavailable` verbucht statt als `protocol_invalid` — ein
/// Repair-Prompt („antworte im richtigen Format") kann nichts reparieren,
/// was nie begonnen wurde, und kostet 10-35 s Roundtrip.
pub(super) const FAST_EMPTY_RESPONSE_CHARS: usize = 20;

pub(super) fn is_send_failure_turn(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|v| {
            v.get("stage")
                .and_then(serde_json::Value::as_str)
                .map(|s| s == "send")
        })
        .unwrap_or(false)
}

pub(super) fn is_provider_limit_response(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "daily usage limit",
        "you have reached the daily",
        "rate limit",
        "capacity limit",
        "too many requests",
        "please wait 20 hours",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

pub(super) fn protocol_completes_unstable_response(
    generation_complete: bool,
    backend_status: &str,
    text: &str,
) -> bool {
    !generation_complete
        && backend_status == "timeout_unstable"
        && !protocol::is_possibly_truncated(text)
        && protocol::parse(text).valid
}

/// Kanonische Run-Store-Statuswerte für beobachtete Browser-Sitzungszustände.
/// Debug-Darstellungen wie `LoginRequired` sind kein Persistenzvertrag.
pub(super) fn session_state_run_status(state: SessionState) -> &'static str {
    match state {
        SessionState::Ready => "running",
        SessionState::LoginRequired => "login_required",
        SessionState::Cloudflare => "cloudflare",
        SessionState::Unbestimmt => "brain_incomplete",
        SessionState::Error => "error",
    }
}

/// Nach so vielen reinen Leseaktionen ohne erfolgreichen Datei-Write wird das
/// Brain aus variierender Exploration in die Umsetzung geschoben.
pub(super) const READ_BUDGET_ACTIONS: u32 = 5;
