//! Provider-Konversationen je Brain: Persistenz und Validierung.
//!
//! Der `session_log` schreibt URL-Ereignisse in prozesslokale JSONL-Logs unter
//! `data/logs/sessions/`; ein prozessuebergreifender Abruf der zuletzt
//! genutzten Konversation fehlt. Dieser Store haelt je Brain genau eine Datei
//! unter `data/sessions/<brain>.json` (atomar geschrieben), damit
//! `webagent relay --resume-last` in einem neuen Prozess in derselben
//! Unterhaltung weitersenden kann.
//!
//! Die Validierung ist absichtlich strenger als `is_durable_conversation_url`:
//! Origin und Conversation-Pfad muessen zum konfigurierten Provider passen.
//! Fuer ChatGPT ist damit ausschliesslich `https://chatgpt.com/c/<id>`
//! erlaubt.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

/// Verzeichnis der Konversations-Stores: `data/sessions/`.
pub fn provider_sessions_dir() -> PathBuf {
    crate::config::data_dir().join("sessions")
}

/// Store-Datei eines Brains (`data/sessions/<brain>.json`).
pub fn store_path(brain: &str) -> PathBuf {
    provider_sessions_dir().join(format!("{}.json", sanitize_store_id(brain)))
}

/// Dateiname eines Brain-IDs: kleingeschrieben, nur `[a-z0-9_-]`.
fn sanitize_store_id(brain: &str) -> String {
    brain
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Zuletzt gespeicherte Conversation-URL eines Brains lesen.
///
/// `None`, wenn noch nichts gespeichert wurde oder die Datei unlesbar ist.
pub fn last_conversation_url(brain: &str) -> Option<String> {
    last_conversation_url_at(&store_path(brain))
}

fn last_conversation_url_at(path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&raw).ok()?;
    value
        .get("url")
        .and_then(|u| u.as_str())
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(str::to_string)
}

/// Conversation-URL eines Brains atomar speichern.
///
/// Der Write erfolgt erst nach einem erfolgreichen Relay (Aufrufer-Vertrag).
pub fn save_last_conversation_url(brain: &str, url: &str) -> Result<(), String> {
    save_last_conversation_url_at(&store_path(brain), brain, url)
}

fn save_last_conversation_url_at(path: &Path, brain: &str, url: &str) -> Result<(), String> {
    let url = url.trim();
    if url.is_empty() {
        return Err("Conversation-URL ist leer".to_string());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("sessions-Verzeichnis nicht anlegbar: {e}"))?;
    }
    let payload = json!({
        "brain": brain,
        "url": url,
        "updated_unix_ms": now_unix_ms(),
    });
    let text = serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("Conversation-URL nicht serialisierbar: {e}"))?;
    crate::pool_state::atomic_write(path, text.as_bytes())
        .map_err(|e| format!("Conversation-URL nicht schreibbar: {e}"))
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Passt die URL zum konfigurierten Provider (Origin + Conversation-Pfad)?
///
/// Bei Erfolg kommt die bereinigte URL zurueck, bei einem Fehler eine
/// verstaendliche Begruendung. Die Meldung nennt kein Geheimnis — nur die
/// gepruefte URL und den erwarteten Provider.
pub fn validate_conversation_url(brain: &str, url: &str) -> Result<String, String> {
    validate_conversation_url_with(brain, url, &crate::config::brains())
}

fn validate_conversation_url_with(
    brain: &str,
    url: &str,
    brains: &HashMap<String, HashMap<String, String>>,
) -> Result<String, String> {
    let candidate = url.trim();
    if candidate.is_empty() {
        return Err("Conversation-URL ist leer".to_string());
    }
    if candidate.contains('?') || candidate.contains('#') {
        return Err(format!(
            "Conversation-URL darf weder Query noch Fragment enthalten: {candidate}"
        ));
    }
    let (scheme, rest) = candidate
        .split_once("://")
        .ok_or_else(|| format!("Conversation-URL ohne Schema: {candidate}"))?;
    if !scheme.eq_ignore_ascii_case("https") {
        return Err(format!("Conversation-URL muss https sein: {candidate}"));
    }
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => {
            return Err(format!(
                "Conversation-URL ohne Conversation-Pfad: {candidate}"
            ))
        }
    };
    if authority.is_empty() {
        return Err(format!("Conversation-URL ohne Host: {candidate}"));
    }
    let base = brains
        .get(brain)
        .and_then(|entry| entry.get("url"))
        .ok_or_else(|| format!("Unbekanntes Brain: {brain}"))?;
    let base_origin = origin_of(base)
        .ok_or_else(|| format!("Provider-URL nicht lesbar ({base}) — Brain {brain}"))?;
    let candidate_origin = origin_of(candidate)
        .ok_or_else(|| format!("Conversation-URL nicht lesbar: {candidate}"))?;
    if candidate_origin != base_origin {
        return Err(format!(
            "Conversation-URL passt nicht zum Provider {brain} (erwartet {base_origin}): {candidate}"
        ));
    }
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if segments.len() < 2 {
        return Err(format!(
            "Conversation-URL ohne Conversation-Pfad: {candidate}"
        ));
    }
    let id = segments.last().copied().unwrap_or_default();
    if !is_conversation_id(id) {
        return Err(format!("Conversation-ID unplausibel ({id}): {candidate}"));
    }
    if let Some(prefixes) = conversation_path_prefixes(brain) {
        if !prefixes.iter().any(|prefix| path.starts_with(prefix)) {
            return Err(format!(
                "Conversation-Pfad passt nicht zum Provider {brain} (erwartet {}): {candidate}",
                prefixes.join(" oder ")
            ));
        }
    }
    Ok(candidate.to_string())
}

/// Origin (`scheme://host[:port]`) einer URL, kleingeschrieben und ohne
/// Standardport.
fn origin_of(url: &str) -> Option<String> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return None;
    }
    let lower_scheme = scheme.to_ascii_lowercase();
    let authority = authority.to_ascii_lowercase();
    let authority = match lower_scheme.as_str() {
        "https" => authority
            .strip_suffix(":443")
            .unwrap_or(&authority)
            .to_string(),
        "http" => authority
            .strip_suffix(":80")
            .unwrap_or(&authority)
            .to_string(),
        _ => authority,
    };
    Some(format!("{lower_scheme}://{authority}"))
}

/// Conversation-Pfad-Praefixe je Provider.
///
/// `None` = kein providerspezifisches Praefix bekannt; dann gilt die
/// generische Regel (mindestens zwei Pfadsegmente, ID-artiges letztes
/// Segment).
fn conversation_path_prefixes(brain: &str) -> Option<&'static [&'static str]> {
    match brain.trim().to_ascii_lowercase().as_str() {
        "chatgpt" => Some(&["/c/"]),
        "gemini" => Some(&["/app/"]),
        "claude" => Some(&["/chat/"]),
        "mistral" => Some(&["/chat/"]),
        "muse" => Some(&["/thread/"]),
        _ => None,
    }
}

/// Ist das Segment eine plausible Conversation-ID?
fn is_conversation_id(id: &str) -> bool {
    (8..=128).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brains_fixture() -> HashMap<String, HashMap<String, String>> {
        let mut map = HashMap::new();
        for (id, url) in [
            ("chatgpt", "https://chatgpt.com/"),
            ("gemini", "https://gemini.google.com/app"),
            ("claude", "https://claude.ai/new"),
            ("deepseek", "https://chat.deepseek.com/"),
            ("muse", "https://muse.ai/"),
        ] {
            let mut entry = HashMap::new();
            entry.insert("url".to_string(), url.to_string());
            map.insert(id.to_string(), entry);
        }
        map
    }

    #[test]
    fn gueltige_conversation_urls_werden_angenommen() {
        let brains = brains_fixture();
        for (brain, url) in [
            (
                "chatgpt",
                "https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df",
            ),
            ("gemini", "https://gemini.google.com/app/a1814cba69170b1e"),
            (
                "claude",
                "https://claude.ai/chat/abcdef12-3456-7890-abcd-ef1234567890",
            ),
            (
                "deepseek",
                "https://chat.deepseek.com/a/chat/s/abcdef12-3456-7890",
            ),
            ("muse", "https://muse.ai/thread/abcdef12-3456"),
        ] {
            assert_eq!(
                validate_conversation_url_with(brain, url, &brains).as_deref(),
                Ok(url),
                "gueltige Conversation-URL wurde abgelehnt: {brain} {url}"
            );
        }
    }

    #[test]
    fn ungueltige_conversation_urls_werden_abgelehnt() {
        let brains = brains_fixture();
        for (brain, url, hinweis) in [
            ("chatgpt", "https://chatgpt.com/", "Landing ohne Pfad"),
            ("chatgpt", "https://chatgpt.com/c/", "ID fehlt"),
            ("chatgpt", "https://chatgpt.com/c/short", "ID zu kurz"),
            (
                "chatgpt",
                "https://chatgpt.com/backend-api/conversation",
                "falscher Pfad",
            ),
            (
                "chatgpt",
                "http://chatgpt.com/c/abcdef12-3456-7890",
                "kein https",
            ),
            (
                "chatgpt",
                "https://evil.example/c/abcdef12-3456-7890",
                "falscher Origin",
            ),
            (
                "chatgpt",
                "https://chatgpt.com/c/abcdef12-3456-7890?x=1",
                "Query nicht erlaubt",
            ),
            ("chatgpt", "chatgpt.com/c/abcdef12-3456-7890", "kein Schema"),
            (
                "chatgpt",
                "https://chatgpt.com/c/abcdef12 3456",
                "ID mit Leerzeichen",
            ),
            (
                "unknownbrain",
                "https://chatgpt.com/c/abcdef12-3456-7890",
                "unbekannt",
            ),
            ("muse", "https://muse.ai/", "Hauptchat ohne Thread-Pfad"),
            ("muse", "https://muse.ai/thread/new", "Entwurf ohne ID"),
            (
                "muse",
                "https://muse.ai/library/artifacts/abcdef12",
                "kein Thread-Pfad",
            ),
        ] {
            assert!(
                validate_conversation_url_with(brain, url, &brains).is_err(),
                "ungueltige Conversation-URL wurde angenommen ({hinweis}): {brain} {url}"
            );
        }
    }

    #[test]
    fn store_roundtrip_und_fehlende_datei() {
        let dir =
            std::env::temp_dir().join(format!("webagent_provider_sessions_{}", std::process::id()));
        let path = dir.join("chatgpt.json");
        let _ = std::fs::remove_file(&path);
        assert_eq!(last_conversation_url_at(&path), None);
        save_last_conversation_url_at(
            &path,
            "chatgpt",
            "https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df",
        )
        .expect("store schreibbar");
        assert_eq!(
            last_conversation_url_at(&path).as_deref(),
            Some("https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df")
        );
        // Ueberschreiben ersetzt den alten Wert.
        save_last_conversation_url_at(&path, "chatgpt", "https://chatgpt.com/c/abcdef12-3456")
            .expect("store ueberschreibbar");
        assert_eq!(
            last_conversation_url_at(&path).as_deref(),
            Some("https://chatgpt.com/c/abcdef12-3456")
        );
        // Kaputte Datei ist kein Treffer, aber auch kein Panic.
        std::fs::write(&path, "{kein json").expect("datei beschreibbar");
        assert_eq!(last_conversation_url_at(&path), None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn store_dateiname_ist_brainsicher() {
        assert_eq!(sanitize_store_id("ChatGPT"), "chatgpt");
        assert_eq!(sanitize_store_id("../evil"), "___evil");
        assert_eq!(sanitize_store_id("a b"), "a_b");
    }
}
