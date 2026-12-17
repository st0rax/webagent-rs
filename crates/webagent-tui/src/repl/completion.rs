//! Tab-Vervollständigung für REPL-Eingaben (reserviert).
//!
//! Die REPL liest aktuell zeilenweise über stdin (`stdin::read_line`) ohne
//! Terminal-Raw-Mode oder Line-Editor. Deshalb sind die
//! Vervollständigungs-Kandidaten hier definiert, aber noch nicht an einen
//! Editor angebunden — das Verhalten der REPL ändert sich nicht.
//! Siehe T-1081 non-goals: kein Verhalten-/API-Bruch an der REPL.

/// Alle Slash-Befehls-Literale, die der REPL-Parser erkennt.
const SLASH_COMMANDS: &[&str] = &[
    "/autoresearch",
    "/autoresearch.self",
    "/brains",
    "/brute",
    "/canary",
    "/chat",
    "/compact",
    "/dashboard",
    "/diff",
    "/evolve",
    "/exit",
    "/facts",
    "/forget",
    "/goal",
    "/help",
    "/login",
    "/login-all",
    "/memory",
    "/model",
    "/new",
    "/pool",
    "/quit",
    "/remember",
    "/resume",
    "/score",
    "/status",
    "/switch",
    "/swarm",
    "/tui",
    "/wiki",
    "/quelle",
    "/workers",
    "/benchmark",
    "/info",
    "/sessions",
    "/modules",
    "/leaderboard",
    "/whoami",
];

/// Vervollständigt eine partielle Eingabe zu Slash-Befehlskandidaten.
#[must_use]
#[allow(dead_code)] // noch nicht an einen Line-Editor angebunden (siehe Modul-Doku)
pub(crate) fn complete_slash(prefix: &str) -> Vec<String> {
    let prefix = prefix.trim();
    if !prefix.starts_with('/') {
        return Vec::new();
    }
    SLASH_COMMANDS
        .iter()
        .filter(|cmd| cmd.starts_with(prefix))
        .map(|cmd| cmd.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_slash_liefert_bekannte_befehle() {
        let hits = complete_slash("/sw");
        assert!(hits.contains(&"/swarm".to_string()));
        assert!(!hits.is_empty());
    }

    #[test]
    fn complete_slash_ist_praefix_scharf() {
        // "/login" matcht "/login" und "/login-all", nicht aber "/logout" (nicht vorhanden).
        let hits = complete_slash("/login");
        assert!(hits.contains(&"/login".to_string()));
        assert!(hits.contains(&"/login-all".to_string()));
    }

    #[test]
    fn complete_slash_ignoriert_nicht_slash_eingaebe() {
        assert!(complete_slash("ganz normale eingabe").is_empty());
        assert!(complete_slash("").is_empty());
    }
}
