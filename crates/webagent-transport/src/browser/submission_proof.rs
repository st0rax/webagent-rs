//! Gemeinsames Absende-Urteil fuer Send-Verify und Capability-Proof.
//!
//! T-1036: aus `send` herausgezogen, damit Poll-/Proof-Logik nicht in
//! parallelen State-Machines verdoppelt wird.

/// Entscheidet, ob ein Absendeversuch als bewiesen gilt.
pub(crate) fn submission_is_proven(
    chatgpt_user_baseline_known: bool,
    user_echo: bool,
    composer_consumed: bool,
    stop_visible: bool,
    assistant_grew: bool,
    url_changed: bool,
) -> bool {
    if chatgpt_user_baseline_known {
        stop_visible || (composer_consumed && (user_echo || url_changed))
    } else {
        stop_visible || assistant_grew || (url_changed && composer_consumed)
    }
}
