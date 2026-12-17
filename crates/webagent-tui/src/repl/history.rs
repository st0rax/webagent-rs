//! Verlauf/History der REPL: Persistenz und Suche über den MemoryStore.
//!
//! Aus `repl::slash` extrahiert (T-1081) — reine Moves, keine Logikänderung.
//! Bedient die Befehle `/memory`, `/remember` und `/forget`.

use webagent_core::char_prefix;

use super::session::ReplSession;

/// `/memory [query]` — Erinnerungen auflisten oder durchsuchen.
pub(crate) fn handle_memory(session: &mut ReplSession, query: Option<String>) {
    let scopes = ["shared", session.brain_id.as_str()];
    let entries = if let Some(q) = query.filter(|s| !s.is_empty()) {
        session.memory.search(&q, &scopes, 20).unwrap_or_default()
    } else {
        session.memory.list(20).unwrap_or_default()
    };
    if entries.is_empty() {
        println!("[memory] Keine Erinnerungen gefunden.");
    }
    for entry in entries {
        let preview: String = entry
            .content
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let preview = if preview.chars().count() > 180 {
            format!("{}...", char_prefix(&preview, 177))
        } else {
            preview
        };
        println!(
            "[memory:{}] {}/{} {}",
            entry.id, entry.kind, entry.scope, preview
        );
    }
}

/// `/remember <text>` — eine Erinnerung explizit speichern.
pub(crate) fn handle_remember(session: &mut ReplSession, text: String) {
    if text.is_empty() {
        println!("[memory] Nutzung: /remember <fakt oder präferenz>");
        return;
    }
    match session.memory.add(&text, "shared", "explicit", None, 0.9) {
        Ok(id) => println!("[memory] Gespeichert als memory:{id}"),
        Err(e) => eprintln!("[memory] Fehler: {e}"),
    }
}

/// `/forget <id>` — eine Erinnerung löschen.
pub(crate) fn handle_forget(session: &mut ReplSession, id: u64) {
    if id == 0 {
        println!("[memory] Nutzung: /forget <id>");
        return;
    }
    match session.memory.delete(id) {
        Ok(true) => println!("[memory] memory:{id} gelöscht."),
        Ok(false) => println!("[memory] memory:{id} nicht gefunden."),
        Err(e) => eprintln!("[memory] Fehler: {e}"),
    }
}
