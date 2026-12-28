//! Reine Conversation-URL-Normalisierung ohne Session-Zustand.
//!
//! Eigenes rank-0-Modul, damit `webview_runtime` (rank 2) die Helfer nutzen
//! kann, ohne eine Aufwaertskante auf `session_log` (rank 5) zu erzeugen.

/// Query/Hash abstreifen — Kimi u.a. haengen `?chat_enter_method=…` an.
pub fn canonical_conversation_url(url: &str) -> String {
    let url = url.trim();
    match url.find(['?', '#']) {
        Some(i) => url[..i].trim_end_matches('/').to_string(),
        None => url.trim_end_matches('/').to_string(),
    }
}

/// True, wenn beide URLs denselben Thread meinen (Query/Hash egal).
pub fn same_conversation(a: &str, b: &str) -> bool {
    let ca = canonical_conversation_url(a);
    let cb = canonical_conversation_url(b);
    !ca.is_empty() && ca == cb
}

/// Umgebungsvariable fuer den harten Thread-Guard vor Fill und Send.
pub const REQUIRED_THREAD_ENV: &str = "WEBAGENT_REQUIRED_THREAD_ID";

fn is_thread_id(id: &str) -> bool {
    (8..=128).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Muse-Thread-URL aus einer nackten ID. `None`, wenn die ID unbrauchbar ist.
pub fn muse_thread_url(thread_id: &str) -> Option<String> {
    let id = thread_id.trim();
    if !is_thread_id(id) {
        return None;
    }
    Some(format!("https://muse.ai/thread/{id}"))
}

/// Exakte Thread-ID aus einem `/thread/<id>`-Pfad. Query und Hash zaehlen nicht.
/// Ein laengerer Pfad, ein fehlendes Segment oder die Startseite liefern `None`.
pub fn thread_id_from_url(url: &str) -> Option<String> {
    let canon = canonical_conversation_url(url);
    let rest = canon
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(canon.as_str());
    let path = rest.split_once('/').map(|(_, path)| path).unwrap_or("");
    let mut parts = path.split('/').filter(|part| !part.is_empty());
    while let Some(part) = parts.next() {
        if part == "thread" {
            let id = parts.next()?;
            if parts.next().is_some() || !is_thread_id(id) {
                return None;
            }
            return Some(id.to_string());
        }
    }
    None
}

/// True nur, wenn die fokussierte URL genau diese Thread-ID im `/thread/`-Pfad traegt.
pub fn focused_url_matches_thread_id(focused: &str, required_thread_id: &str) -> bool {
    let required = required_thread_id.trim();
    is_thread_id(required) && thread_id_from_url(focused).as_deref() == Some(required)
}

/// SHA-256 der fokussierten URL. Leere Eingabe hasht den Leerstring.
pub fn focused_url_sha256(focused: Option<&str>) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(focused.unwrap_or("").as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn thread_id_from_env_value(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if let Some(id) = thread_id_from_url(raw) {
        return Some(id);
    }
    if is_thread_id(raw) {
        return Some(raw.to_string());
    }
    // Gesetzte, aber unbrauchbare Vorgabe darf nicht still ignoriert werden.
    Some(raw.to_string())
}

/// Pflicht-Thread fuer den Guard.
///
/// Die Umgebungsvariable gilt nur fuer das Brain `muse`. Sonst zaehlt ein
/// bereits gepinnter Muse-Thread. Andere Brains ohne diese Vorgabe behalten
/// das bisherige Pin-Verhalten.
pub fn required_thread_id(
    brain_id: &str,
    env_thread_id: Option<&str>,
    pinned_url: Option<&str>,
) -> Option<String> {
    if !brain_id.trim().eq_ignore_ascii_case("muse") {
        return None;
    }
    if let Some(id) = env_thread_id.and_then(thread_id_from_env_value) {
        return Some(id);
    }
    pinned_url.and_then(thread_id_from_url)
}

/// `None`, wenn die fokussierte URL den Pflicht-Thread trifft. Sonst der Abbruchgrund.
/// Der Grund nennt den SHA-256 der fokussierten URL, nicht die URL selbst.
pub fn thread_guard_mismatch(
    phase: &str,
    focused: Option<&str>,
    required_thread_id: &str,
) -> Option<String> {
    let hash = focused_url_sha256(focused);
    let matched = focused.is_some_and(|url| focused_url_matches_thread_id(url, required_thread_id));
    if matched {
        None
    } else {
        Some(format!(
            "thread_url_guard: {phase}: focused_url_sha256={hash} matches required thread=false; send aborted"
        ))
    }
}

/// Strikte Resume-URL, wenn die Bridge keinen eigenen Resume-Wert gesetzt hat.
///
/// Eine gesetzte Muse-Thread-Vorgabe gewinnt. Sonst stellt der Fortsetzungsmodus
/// die zuletzt gespeicherte Muse-Thread-URL wieder her. Die Startseite ist kein
/// Resume-Ziel.
pub fn implied_muse_resume_url(
    brain_id: &str,
    env_thread_id: Option<&str>,
    continue_chat: bool,
    last_url: Option<&str>,
) -> Option<String> {
    if !brain_id.trim().eq_ignore_ascii_case("muse") {
        return None;
    }
    if let Some(id) = env_thread_id.and_then(thread_id_from_env_value) {
        return muse_thread_url(&id);
    }
    if !continue_chat {
        return None;
    }
    let id = last_url.and_then(thread_id_from_url)?;
    muse_thread_url(&id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_THREAD: &str = "68132a24-52af-4733-90dc-4967300632c2";
    const TEST_URL: &str = "https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2";

    #[test]
    fn home_chat_does_not_match_required_thread() {
        assert!(!focused_url_matches_thread_id(
            "https://muse.ai/",
            TEST_THREAD
        ));
        assert!(!focused_url_matches_thread_id(
            "https://muse.ai/thread/aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            TEST_THREAD
        ));
        assert!(
            thread_guard_mismatch("before-fill", Some("https://muse.ai/"), TEST_THREAD).is_some()
        );
    }

    #[test]
    fn exact_thread_matches_and_query_is_ignored() {
        assert!(focused_url_matches_thread_id(TEST_URL, TEST_THREAD));
        assert!(focused_url_matches_thread_id(
            "https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2?x=1#frag",
            TEST_THREAD
        ));
        assert!(thread_guard_mismatch("before-send", Some(TEST_URL), TEST_THREAD).is_none());
    }

    #[test]
    fn thread_id_prefix_is_not_enough() {
        assert!(!focused_url_matches_thread_id(
            "https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2-extra",
            TEST_THREAD
        ));
        assert!(!focused_url_matches_thread_id(
            "https://muse.ai/thread/68132a24",
            TEST_THREAD
        ));
    }

    #[test]
    fn focused_url_hash_is_stable_and_omits_raw_url() {
        let hash = focused_url_sha256(Some("https://muse.ai/"));
        assert_eq!(hash.len(), 64);
        assert_eq!(hash, focused_url_sha256(Some("https://muse.ai/")));
        assert_ne!(hash, focused_url_sha256(Some(TEST_URL)));
        let reason = thread_guard_mismatch("before-fill", Some("https://muse.ai/"), TEST_THREAD)
            .expect("home chat must abort");
        assert!(reason.contains(&hash), "{reason}");
        assert!(!reason.contains("https://muse.ai/"), "{reason}");
    }

    #[test]
    fn required_thread_prefers_env_then_muse_pin() {
        assert_eq!(
            required_thread_id("muse", Some(TEST_THREAD), Some("https://muse.ai/")).as_deref(),
            Some(TEST_THREAD)
        );
        assert_eq!(
            required_thread_id("muse", None, Some(TEST_URL)).as_deref(),
            Some(TEST_THREAD)
        );
        assert_eq!(
            required_thread_id("muse", None, Some("https://muse.ai/")),
            None
        );
        assert_eq!(
            required_thread_id("chatgpt", Some(TEST_THREAD), Some(TEST_URL)),
            None
        );
    }

    #[test]
    fn implied_resume_uses_required_thread_or_stored_muse_thread() {
        assert_eq!(
            implied_muse_resume_url("muse", Some(TEST_THREAD), false, Some("https://muse.ai/"))
                .as_deref(),
            Some(TEST_URL)
        );
        assert_eq!(
            implied_muse_resume_url("muse", None, true, Some(TEST_URL)).as_deref(),
            Some(TEST_URL)
        );
        assert_eq!(
            implied_muse_resume_url("muse", None, true, Some("https://muse.ai/")),
            None
        );
        assert_eq!(
            implied_muse_resume_url("muse", None, false, Some(TEST_URL)),
            None
        );
        assert_eq!(
            implied_muse_resume_url("chatgpt", Some(TEST_THREAD), true, Some(TEST_URL)),
            None
        );
    }
}
