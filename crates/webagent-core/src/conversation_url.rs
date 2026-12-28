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
