//! Slash-Befehle der REPL: Grammatik und Parser.
//!
//! Kindmodul von `repl`. Reine Textverarbeitung ohne Browser, Zustand oder
//! Seiteneffekte — der am leichtesten pruefbare Teil der REPL und deshalb der
//! erste, der aus der 2090-Zeilen-Datei herausgeloest wird.

/// Ergebnis der Zeilenverarbeitung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplAction {
    Continue,
    Exit,
}

/// Slash-Befehl und optionales Argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlashCommand {
    Exit,
    Help,
    New,
    Memory {
        query: Option<String>,
    },
    Remember {
        text: String,
    },
    Forget {
        id: u64,
    },
    Switch {
        target: Option<String>,
    },
    Login,
    Chat {
        message: String,
    },
    Whoami,
    Brains,
    /// Leistungsindex-Tabelle (Reliability aus echten swarm/relay-Aufrufen).
    Score,
    /// Canary-Health-Tabelle (`/canary`).
    Canary,
    /// Einheitliches Login für alle Brains, schreibt profiles/{brain}.
    /// `parallel` = 0 (sequenziell/Default); 1..=3 = je Brain ein eigener Kindprozess.
    LoginAll {
        parallel: Option<usize>,
    },
    /// Stehendes Ziel setzen/anzeigen/löschen (fließt in autonome Aufgaben ein).
    Goal {
        arg: Option<String>,
    },
    /// Multi-Brain-Swarm: alle antworten, dann führt ein Orchestrator zusammen.
    /// `orchestrator = Some(n)` wählt Brain n (1-basiert) fest; `None` = Konsens.
    Swarm {
        orchestrator: Option<usize>,
        prompt: String,
    },
    /// Worker-Pool-TUI aus dem Chat heraus starten (`/pool [n]`, n = active).
    Pool {
        active: Option<usize>,
    },
    /// Git-Änderungen im Arbeitsverzeichnis zeigen (`/diff`).
    Diff,
    Facts,
    /// Autoresearch mit dem aktiven Session-Brain: `/autoresearch <eval-cmd> :: <goal>`.
    /// Leere Felder = fehlender ` :: `-Trenner → Usage-Hinweis im Handler.
    Autoresearch {
        eval_cmd: String,
        goal: String,
    },
    /// Swarm-Selbstbewertung: `/autoresearch.self [N] [--top K] [--rounds R] [--implement]`
    /// — der Pool bewertet die eigenen nächsten Verbesserungen.
    /// `None` = Default (N=10, K=10, Runden=3).
    AutoresearchSelf {
        suggestions: Option<usize>,
        top: Option<usize>,
        rounds: Option<usize>,
        implement: bool,
    },
    /// Wiki-Memory: `/wiki` (Index), `/wiki <suchbegriff>` (Suche),
    /// `/wiki lint` (mechanischer Lint-Report).
    Wiki {
        arg: Option<String>,
    },
    /// Session-Statuszeile (`/status`, `/info`).
    Status,
    /// Letzten oder genannten Run wieder laden (`/resume [id]`).
    Resume {
        id: Option<String>,
    },
    /// Zur Pool/Wand-Ansicht (`/dashboard`).
    Dashboard,
    /// Code-Benchmark (`/evolve`, Alias von `/benchmark`).
    Evolve {
        args: String,
    },
    /// Chat-URL analysieren und als Brain einbinden (`/brute <url>`).
    Brute {
        url: String,
    },
    /// Transcript-Kurzfassung (`/compact`) — bestehender Trim-Pfad.
    Compact,
    Unknown {
        raw: String,
    },
    /// Manuelle Quellenwahl: `/quelle <brain> <quelle|list|default> [--save]`.
    Quelle {
        rest: String,
    },
}

/// Was die Session-TUI mit einem bereits geparsten Slash macht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionSlashEffect {
    Quit,
    NewSession,
    Resume(Option<String>),
    Status,
    SwitchBrain(Option<String>),
    Dashboard,
    Evolve(String),
    Brute(String),
    Compact,
    Swarm {
        orchestrator: Option<usize>,
        prompt: String,
    },
    Unhandled,
}

/// `/brute` akzeptiert nur echte http(s)-Chat-URLs — sonst kein Probe.
pub fn brute_http_url(raw: &str) -> Option<String> {
    let u = raw.trim();
    if u.starts_with("http://") || u.starts_with("https://") {
        Some(u.to_string())
    } else {
        None
    }
}

pub fn session_slash_effect(cmd: &SlashCommand) -> SessionSlashEffect {
    match cmd {
        SlashCommand::Exit => SessionSlashEffect::Quit,
        SlashCommand::New => SessionSlashEffect::NewSession,
        SlashCommand::Resume { id } => SessionSlashEffect::Resume(id.clone()),
        SlashCommand::Status => SessionSlashEffect::Status,
        SlashCommand::Switch { target } => SessionSlashEffect::SwitchBrain(target.clone()),
        SlashCommand::Dashboard | SlashCommand::Pool { .. } => SessionSlashEffect::Dashboard,
        SlashCommand::Evolve { args } => SessionSlashEffect::Evolve(args.clone()),
        SlashCommand::Brute { url } => SessionSlashEffect::Brute(url.clone()),
        SlashCommand::Compact => SessionSlashEffect::Compact,
        SlashCommand::Swarm {
            orchestrator,
            prompt,
        } => SessionSlashEffect::Swarm {
            orchestrator: *orchestrator,
            prompt: prompt.clone(),
        },
        SlashCommand::Quelle { .. } => SessionSlashEffect::Unhandled,
        _ => SessionSlashEffect::Unhandled,
    }
}

/// Parst eine REPL-Zeile in einen Slash-Befehl oder `None` (autonomer Task).
pub fn parse_slash_command(line: &str) -> Option<SlashCommand> {
    let trimmed = line.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    if trimmed == "/help" || trimmed == "/?" {
        return Some(SlashCommand::Help);
    }
    if trimmed == "/exit" || trimmed == "/quit" {
        return Some(SlashCommand::Exit);
    }
    if trimmed == "/new" {
        return Some(SlashCommand::New);
    }
    if trimmed == "/status" || trimmed == "/info" {
        return Some(SlashCommand::Status);
    }
    if trimmed == "/resume" {
        return Some(SlashCommand::Resume { id: None });
    }
    if let Some(rest) = trimmed.strip_prefix("/resume ") {
        return Some(SlashCommand::Resume {
            id: Some(rest.trim().to_string()),
        });
    }
    if trimmed == "/dashboard" || trimmed == "/sessions" {
        return Some(SlashCommand::Dashboard);
    }
    if trimmed == "/compact" {
        return Some(SlashCommand::Compact);
    }
    if trimmed == "/evolve" || trimmed == "/benchmark" {
        return Some(SlashCommand::Evolve {
            args: String::new(),
        });
    }
    if let Some(rest) = trimmed
        .strip_prefix("/evolve ")
        .or_else(|| trimmed.strip_prefix("/benchmark "))
    {
        return Some(SlashCommand::Evolve {
            args: rest.trim().to_string(),
        });
    }
    if trimmed == "/brute" {
        return Some(SlashCommand::Brute { url: String::new() });
    }
    if let Some(rest) = trimmed.strip_prefix("/brute ") {
        return Some(SlashCommand::Brute {
            url: rest.trim().to_string(),
        });
    }
    if trimmed == "/memory" {
        return Some(SlashCommand::Memory { query: None });
    }
    if let Some(rest) = trimmed.strip_prefix("/memory ") {
        return Some(SlashCommand::Memory {
            query: Some(rest.trim().to_string()),
        });
    }
    if let Some(rest) = trimmed.strip_prefix("/remember ") {
        return Some(SlashCommand::Remember {
            text: rest.trim().to_string(),
        });
    }
    if trimmed == "/remember" {
        return Some(SlashCommand::Remember {
            text: String::new(),
        });
    }
    if let Some(rest) = trimmed.strip_prefix("/forget ") {
        if let Ok(id) = rest.trim().parse::<u64>() {
            return Some(SlashCommand::Forget { id });
        }
        return Some(SlashCommand::Forget { id: 0 });
    }
    if trimmed == "/forget" {
        return Some(SlashCommand::Forget { id: 0 });
    }
    // /switch und /model sind synonym — ein „Brain" ist das Modell/der Provider,
    // wie der /model-Parameter bei anderen Agenten.
    if trimmed == "/switch" || trimmed == "/model" {
        return Some(SlashCommand::Switch { target: None });
    }
    if let Some(rest) = trimmed
        .strip_prefix("/switch ")
        .or_else(|| trimmed.strip_prefix("/model "))
    {
        return Some(SlashCommand::Switch {
            target: Some(rest.trim().to_lowercase()),
        });
    }
    if trimmed == "/goal" {
        return Some(SlashCommand::Goal { arg: None });
    }
    if let Some(rest) = trimmed.strip_prefix("/goal ") {
        return Some(SlashCommand::Goal {
            arg: Some(rest.trim().to_string()),
        });
    }
    if trimmed == "/swarm" {
        return Some(SlashCommand::Swarm {
            orchestrator: None,
            prompt: String::new(),
        });
    }
    if let Some(rest) = trimmed.strip_prefix("/swarm ") {
        let rest = rest.trim();
        // Optionaler Orchestrator-Index: „/swarm 3 <prompt>" (1-8). Nur wenn das
        // erste Token eine Zahl 1-8 ist UND ein Prompt folgt — sonst ganzer Rest = Prompt.
        if let Some((head, tail)) = rest.split_once(char::is_whitespace) {
            if let Ok(n) = head.parse::<usize>() {
                if (1..=8).contains(&n) && !tail.trim().is_empty() {
                    return Some(SlashCommand::Swarm {
                        orchestrator: Some(n),
                        prompt: tail.trim().to_string(),
                    });
                }
            }
        }
        return Some(SlashCommand::Swarm {
            orchestrator: None,
            prompt: rest.to_string(),
        });
    }
    if trimmed == "/diff" {
        return Some(SlashCommand::Diff);
    }
    if trimmed == "/facts" {
        return Some(SlashCommand::Facts);
    }
    // WICHTIG: vor dem `/autoresearch`-Zweig prüfen, sonst schluckt der (bzw. der
    // Unknown-Fallback) den `.self`-Befehl.
    // Syntax: /autoresearch.self [N] [--top K] [--rounds R] [--implement].
    if trimmed == "/autoresearch.self" || trimmed.starts_with("/autoresearch.self ") {
        let rest = trimmed
            .strip_prefix("/autoresearch.self")
            .unwrap_or("")
            .trim();
        let mut suggestions: Option<usize> = None;
        let mut top: Option<usize> = None;
        let mut rounds: Option<usize> = None;
        let mut implement = false;
        let mut it = rest.split_whitespace();
        while let Some(tok) = it.next() {
            if tok == "--top" {
                top = it
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .filter(|n| *n >= 1);
            } else if let Some(v) = tok.strip_prefix("--top=") {
                top = v.parse::<usize>().ok().filter(|n| *n >= 1);
            } else if tok == "--rounds" || tok == "--consensus-rounds" {
                rounds = it
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .filter(|n| *n >= 1);
            } else if let Some(v) = tok
                .strip_prefix("--rounds=")
                .or_else(|| tok.strip_prefix("--consensus-rounds="))
            {
                rounds = v.parse::<usize>().ok().filter(|n| *n >= 1);
            } else if tok == "--implement" {
                implement = true;
            } else if suggestions.is_none() {
                // Erstes freies Token als N (Vorschläge je Brain), nur wenn Zahl >= 1.
                suggestions = tok.parse::<usize>().ok().filter(|n| *n >= 1);
            }
        }
        return Some(SlashCommand::AutoresearchSelf {
            suggestions,
            top,
            rounds,
            implement,
        });
    }
    if trimmed == "/autoresearch" || trimmed.starts_with("/autoresearch ") {
        // Syntax: /autoresearch <eval-cmd> :: <goal> — der Trenner " :: " macht
        // Eval-Befehle mit Leerzeichen/Pipes eindeutig vom Ziel unterscheidbar.
        let rest = trimmed.strip_prefix("/autoresearch").unwrap_or("").trim();
        if let Some((cmd, goal)) = rest.split_once(" :: ") {
            let (cmd, goal) = (cmd.trim(), goal.trim());
            if !cmd.is_empty() && !goal.is_empty() {
                return Some(SlashCommand::Autoresearch {
                    eval_cmd: cmd.to_string(),
                    goal: goal.to_string(),
                });
            }
        }
        // Fehlender Trenner oder leere Teile → Usage-Pfad.
        return Some(SlashCommand::Autoresearch {
            eval_cmd: String::new(),
            goal: String::new(),
        });
    }
    if trimmed == "/wiki" {
        return Some(SlashCommand::Wiki { arg: None });
    }
    if let Some(rest) = trimmed.strip_prefix("/wiki ") {
        return Some(SlashCommand::Wiki {
            arg: Some(rest.trim().to_string()),
        });
    }
    if trimmed == "/pool" || trimmed == "/tui" || trimmed == "/workers" {
        return Some(SlashCommand::Pool { active: None });
    }
    if let Some(rest) = trimmed
        .strip_prefix("/pool ")
        .or_else(|| trimmed.strip_prefix("/tui "))
        .or_else(|| trimmed.strip_prefix("/workers "))
    {
        let active = rest.trim().parse::<usize>().ok().filter(|n| *n >= 1);
        return Some(SlashCommand::Pool { active });
    }
    if trimmed == "/login" {
        return Some(SlashCommand::Login);
    }
    if trimmed == "/whoami" {
        return Some(SlashCommand::Whoami);
    }
    if trimmed == "/brains" || trimmed == "/modules" {
        return Some(SlashCommand::Brains);
    }
    if trimmed == "/score" || trimmed == "/leaderboard" {
        return Some(SlashCommand::Score);
    }
    if trimmed == "/canary" {
        return Some(SlashCommand::Canary);
    }
    if trimmed == "/login-all" {
        return Some(SlashCommand::LoginAll { parallel: None });
    }
    if let Some(rest) = trimmed.strip_prefix("/login-all ") {
        // Reine Textverarbeitung ohne Seiteneffekte: ungueltige Argumente
        // erzwingen einen Unknown-Befehl (nichts wird ausgefuehrt), statt
        // ungewollt einen langen sequenziellen Login zu starten.
        let rest = rest.trim();
        if rest.is_empty() {
            return Some(SlashCommand::LoginAll { parallel: None });
        }
        if let Some(p) = rest.strip_prefix("parallel=") {
            return match p.trim().parse::<usize>() {
                Ok(n) => Some(SlashCommand::LoginAll { parallel: Some(n) }),
                Err(_) => Some(SlashCommand::Unknown {
                    raw: trimmed.to_string(),
                }),
            };
        }
        return Some(SlashCommand::Unknown {
            raw: trimmed.to_string(),
        });
    }
    if let Some(rest) = trimmed.strip_prefix("/chat ") {
        return Some(SlashCommand::Chat {
            message: rest.trim().to_string(),
        });
    }
    if trimmed == "/quelle" {
        return Some(SlashCommand::Quelle {
            rest: String::new(),
        });
    }
    if let Some(rest) = trimmed.strip_prefix("/quelle ") {
        return Some(SlashCommand::Quelle {
            rest: rest.trim().to_string(),
        });
    }
    Some(SlashCommand::Unknown {
        raw: trimmed.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_facts_command() {
        assert!(matches!(
            parse_slash_command("/facts"),
            Some(SlashCommand::Facts)
        ));
    }

    #[test]
    fn session_pflicht_slash_nutzt_denselben_parser() {
        assert!(matches!(
            parse_slash_command("/new"),
            Some(SlashCommand::New)
        ));
        assert!(matches!(
            parse_slash_command("/quit"),
            Some(SlashCommand::Exit)
        ));
        assert!(matches!(
            parse_slash_command("/status"),
            Some(SlashCommand::Status)
        ));
        assert_eq!(
            parse_slash_command("/resume abc"),
            Some(SlashCommand::Resume {
                id: Some("abc".into())
            })
        );
        assert_eq!(
            parse_slash_command("/model claude"),
            Some(SlashCommand::Switch {
                target: Some("claude".into())
            })
        );
        assert!(matches!(
            parse_slash_command("/dashboard"),
            Some(SlashCommand::Dashboard)
        ));
        assert_eq!(
            session_slash_effect(&SlashCommand::Exit),
            SessionSlashEffect::Quit
        );
        assert_eq!(
            session_slash_effect(&SlashCommand::Dashboard),
            SessionSlashEffect::Dashboard
        );
        assert_eq!(
            session_slash_effect(&parse_slash_command("/new").unwrap()),
            SessionSlashEffect::NewSession
        );
    }

    #[test]
    fn evolve_und_brute_nutzen_denselben_parser() {
        assert_eq!(
            parse_slash_command("/evolve"),
            Some(SlashCommand::Evolve {
                args: String::new()
            })
        );
        assert_eq!(
            parse_slash_command("/evolve --rounds 1"),
            Some(SlashCommand::Evolve {
                args: "--rounds 1".into()
            })
        );
        assert_eq!(
            parse_slash_command("/benchmark --headed"),
            Some(SlashCommand::Evolve {
                args: "--headed".into()
            })
        );
        assert_eq!(
            session_slash_effect(&parse_slash_command("/evolve").unwrap()),
            SessionSlashEffect::Evolve(String::new())
        );
        assert_eq!(
            parse_slash_command("/brute https://chat.example.com/app"),
            Some(SlashCommand::Brute {
                url: "https://chat.example.com/app".into()
            })
        );
        assert_eq!(
            brute_http_url("https://chat.example.com/app").as_deref(),
            Some("https://chat.example.com/app")
        );
        assert_eq!(brute_http_url("ftp://x"), None);
        assert_eq!(brute_http_url(""), None);
        assert_eq!(
            session_slash_effect(&parse_slash_command("/brute https://chat.example.com").unwrap()),
            SessionSlashEffect::Brute("https://chat.example.com".into())
        );
    }

    #[test]
    fn compact_und_swarm_nutzen_denselben_parser() {
        assert_eq!(parse_slash_command("/compact"), Some(SlashCommand::Compact));
        assert_eq!(
            session_slash_effect(&parse_slash_command("/compact").unwrap()),
            SessionSlashEffect::Compact
        );
        assert_eq!(
            session_slash_effect(&parse_slash_command("/swarm 2 hallo").unwrap()),
            SessionSlashEffect::Swarm {
                orchestrator: Some(2),
                prompt: "hallo".into()
            }
        );
    }

    #[test]
    fn quelle_slash_wird_erkannt() {
        assert_eq!(
            parse_slash_command("/quelle"),
            Some(SlashCommand::Quelle {
                rest: String::new()
            })
        );
        assert_eq!(
            parse_slash_command("/quelle claude openrouter --save"),
            Some(SlashCommand::Quelle {
                rest: "claude openrouter --save".into()
            })
        );
        assert_eq!(
            session_slash_effect(&parse_slash_command("/quelle claude default").unwrap()),
            SessionSlashEffect::Unhandled
        );
    }

    // --- aus repl::mod (T-1081) mitgezogene Parser-Tests -------------------

    #[test]
    fn parse_slash_commands() {
        assert_eq!(parse_slash_command("/exit"), Some(SlashCommand::Exit));
        assert_eq!(parse_slash_command("/help"), Some(SlashCommand::Help));
        assert_eq!(parse_slash_command("/?"), Some(SlashCommand::Help));
        assert_eq!(parse_slash_command("/new"), Some(SlashCommand::New));
        assert_eq!(
            parse_slash_command("/memory foo"),
            Some(SlashCommand::Memory {
                query: Some("foo".into())
            })
        );
        assert_eq!(
            parse_slash_command("/remember test"),
            Some(SlashCommand::Remember {
                text: "test".into()
            })
        );
        assert_eq!(
            parse_slash_command("/forget 42"),
            Some(SlashCommand::Forget { id: 42 })
        );
        assert_eq!(
            parse_slash_command("/switch claude"),
            Some(SlashCommand::Switch {
                target: Some("claude".into())
            })
        );
        assert_eq!(parse_slash_command("/login"), Some(SlashCommand::Login));
        assert_eq!(
            parse_slash_command("/login-all"),
            Some(SlashCommand::LoginAll { parallel: None })
        );
        assert_eq!(
            parse_slash_command("/login-all parallel=2"),
            Some(SlashCommand::LoginAll { parallel: Some(2) })
        );
        assert_eq!(
            parse_slash_command("/login-all parallel=99"),
            Some(SlashCommand::LoginAll { parallel: Some(99) }) // Cap greift erst in login_all
        );
        assert_eq!(
            parse_slash_command("/login-all parallel=foo"),
            Some(SlashCommand::Unknown {
                raw: "/login-all parallel=foo".into()
            }) // ungueltiger Wert -> verwirft statt sequenziell zu laufen
        );
        assert_eq!(
            parse_slash_command("/login-all unsinn"),
            Some(SlashCommand::Unknown {
                raw: "/login-all unsinn".into()
            }) // nicht-paralleles Argument -> verwirft (kann sonst 40 min sequenziell sein)
        );
        assert_eq!(
            parse_slash_command("/login-all   "),
            Some(SlashCommand::LoginAll { parallel: None })
        ); // nur Whitespace -> Default-sequenziell
        assert_eq!(
            parse_slash_command("/login-all 2"),
            Some(SlashCommand::Unknown {
                raw: "/login-all 2".into()
            }) // Zahl ohne parallel=-Prefix -> verwirft
        );
        assert_eq!(
            parse_slash_command("/chat hi"),
            Some(SlashCommand::Chat {
                message: "hi".into()
            })
        );
        assert_eq!(parse_slash_command("run task"), None);
    }

    #[test]
    fn parse_model_is_switch_alias() {
        assert_eq!(
            parse_slash_command("/model claude"),
            Some(SlashCommand::Switch {
                target: Some("claude".into())
            })
        );
        assert_eq!(
            parse_slash_command("/model"),
            Some(SlashCommand::Switch { target: None })
        );
    }

    #[test]
    fn parse_goal_and_swarm() {
        assert_eq!(
            parse_slash_command("/goal alles testen"),
            Some(SlashCommand::Goal {
                arg: Some("alles testen".into())
            })
        );
        assert_eq!(
            parse_slash_command("/goal"),
            Some(SlashCommand::Goal { arg: None })
        );
        assert_eq!(
            parse_slash_command("/swarm Was ist 2+2?"),
            Some(SlashCommand::Swarm {
                orchestrator: None,
                prompt: "Was ist 2+2?".into()
            })
        );
        // Führender 1-8-Index wählt den Orchestrator fest.
        assert_eq!(
            parse_slash_command("/swarm 3 Fasse zusammen"),
            Some(SlashCommand::Swarm {
                orchestrator: Some(3),
                prompt: "Fasse zusammen".into()
            })
        );
        // Zahl außerhalb 1-8 ist Teil des Prompts, kein Orchestrator.
        assert_eq!(
            parse_slash_command("/swarm 42 Dinge"),
            Some(SlashCommand::Swarm {
                orchestrator: None,
                prompt: "42 Dinge".into()
            })
        );
    }

    #[test]
    fn parse_autoresearch() {
        // Regulärer Fall: Eval-Befehl (darf Leerzeichen/Pipes enthalten) :: Ziel.
        assert_eq!(
            parse_slash_command("/autoresearch cargo test --lib :: mehr Tests grün"),
            Some(SlashCommand::Autoresearch {
                eval_cmd: "cargo test --lib".into(),
                goal: "mehr Tests grün".into()
            })
        );
        // Fehlender " :: "-Trenner → leere Felder = Usage-Pfad.
        assert_eq!(
            parse_slash_command("/autoresearch nur text ohne trenner"),
            Some(SlashCommand::Autoresearch {
                eval_cmd: String::new(),
                goal: String::new()
            })
        );
        assert_eq!(
            parse_slash_command("/autoresearch"),
            Some(SlashCommand::Autoresearch {
                eval_cmd: String::new(),
                goal: String::new()
            })
        );
        // Leerer Goal-Teil zählt ebenfalls als Usage-Fall.
        assert_eq!(
            parse_slash_command("/autoresearch cargo test :: "),
            Some(SlashCommand::Autoresearch {
                eval_cmd: String::new(),
                goal: String::new()
            })
        );
    }

    #[test]
    fn parse_autoresearch_self() {
        // Ohne Argumente → Defaults (Handler nutzt N=10, K=10, Runden=3).
        assert_eq!(
            parse_slash_command("/autoresearch.self"),
            Some(SlashCommand::AutoresearchSelf {
                suggestions: None,
                top: None,
                rounds: None,
                implement: false,
            })
        );
        // Nur N.
        assert_eq!(
            parse_slash_command("/autoresearch.self 5"),
            Some(SlashCommand::AutoresearchSelf {
                suggestions: Some(5),
                top: None,
                rounds: None,
                implement: false,
            })
        );
        // N und --top K.
        assert_eq!(
            parse_slash_command("/autoresearch.self 8 --top 3"),
            Some(SlashCommand::AutoresearchSelf {
                suggestions: Some(8),
                top: Some(3),
                rounds: None,
                implement: false,
            })
        );
        // --top=K-Schreibweise, N kann fehlen.
        assert_eq!(
            parse_slash_command("/autoresearch.self --top=4"),
            Some(SlashCommand::AutoresearchSelf {
                suggestions: None,
                top: Some(4),
                rounds: None,
                implement: false,
            })
        );
        // --rounds + --implement.
        assert_eq!(
            parse_slash_command("/autoresearch.self 5 --top 3 --rounds 2 --implement"),
            Some(SlashCommand::AutoresearchSelf {
                suggestions: Some(5),
                top: Some(3),
                rounds: Some(2),
                implement: true,
            })
        );
        assert_eq!(
            parse_slash_command("/autoresearch.self --consensus-rounds=4"),
            Some(SlashCommand::AutoresearchSelf {
                suggestions: None,
                top: None,
                rounds: Some(4),
                implement: false,
            })
        );
        // Kollidiert NICHT mit dem metrik-getriebenen /autoresearch.
        assert_eq!(
            parse_slash_command("/autoresearch cargo test :: mehr grün"),
            Some(SlashCommand::Autoresearch {
                eval_cmd: "cargo test".into(),
                goal: "mehr grün".into()
            })
        );
    }

    #[test]
    fn parse_wiki() {
        // Ohne Argument: Index anzeigen.
        assert_eq!(
            parse_slash_command("/wiki"),
            Some(SlashCommand::Wiki { arg: None })
        );
        // Mit Suchbegriff (darf Leerzeichen enthalten).
        assert_eq!(
            parse_slash_command("/wiki deployment ablauf"),
            Some(SlashCommand::Wiki {
                arg: Some("deployment ablauf".into())
            })
        );
        // "lint" ist ein reguläres Argument; der Handler unterscheidet.
        assert_eq!(
            parse_slash_command("/wiki lint"),
            Some(SlashCommand::Wiki {
                arg: Some("lint".into())
            })
        );
        // Nur Whitespace hinter /wiki → leeres Argument (Handler zeigt Index).
        assert_eq!(
            parse_slash_command("/wiki   "),
            Some(SlashCommand::Wiki { arg: None })
        );
    }

    #[test]
    fn parse_score() {
        assert_eq!(parse_slash_command("/score"), Some(SlashCommand::Score));
        assert_eq!(
            parse_slash_command("/leaderboard"),
            Some(SlashCommand::Score)
        );
    }

    #[test]
    fn parse_canary() {
        assert_eq!(parse_slash_command("/canary"), Some(SlashCommand::Canary));
    }

    #[test]
    fn repl_action_roundtrip() {
        assert_eq!(parse_slash_command("/quit"), Some(SlashCommand::Exit));
        assert_eq!(
            parse_slash_command("/pool"),
            Some(SlashCommand::Pool { active: None })
        );
        assert_eq!(
            parse_slash_command("/tui"),
            Some(SlashCommand::Pool { active: None })
        );
        assert_eq!(
            parse_slash_command("/pool 4"),
            Some(SlashCommand::Pool { active: Some(4) })
        );
        assert_eq!(
            parse_slash_command("/pool quatsch"),
            Some(SlashCommand::Pool { active: None })
        );
    }
}
