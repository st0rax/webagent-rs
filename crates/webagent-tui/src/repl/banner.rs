//! Bildschirmausgaben der REPL: Willkommensbox, Hilfe, Status und Zusammenfassung.
//!
//! Aus `repl::mod` extrahiert (T-1081) — reine Moves, keine Logikänderung.

use webagent_core::brain::{BrainBackend, SessionState};
use webagent_core::brain_score::leaderboard;
use webagent_core::char_prefix;
use webagent_core::config::available_brain_ids;

use super::session::ReplSession;
use super::text::{boxed, fmt_duration, fmt_est_tokens};

impl ReplSession {
    /// Willkommensbox à la grok CLI / pi.dev: Wortmarke, Brain-Roster mit
    /// hervorgehobenem aktiven Modul, angemeldeter Account, stehendes Ziel und
    /// ein Schnellstart-Hinweis. Der Befehlsindex folgt darunter, damit die Box
    /// ruhig bleibt.
    pub(crate) fn print_banner(&mut self, state: SessionState) {
        const INNER: usize = 72;
        let brains = available_brain_ids();
        let roster: String = brains
            .iter()
            .map(|id| {
                if id == &self.brain_id {
                    format!("\x1b[1;36m▸{id}\x1b[0m")
                } else {
                    format!("\x1b[2m{id}\x1b[0m")
                }
            })
            .collect::<Vec<_>>()
            .join("  ");
        let account = self.brain().account_label();
        let who = match &account {
            Some(a) => format!("angemeldet als \x1b[1m{a}\x1b[0m"),
            None => Self::state_label(state).to_string(),
        };
        let goal_line = match &self.goal {
            Some(g) => format!("\x1b[2mZiel:\x1b[0m    {}", char_prefix(g, 52)),
            None => "\x1b[2mZiel:\x1b[0m    \x1b[2m—\x1b[0m".to_string(),
        };

        let content = vec![
            "\x1b[1m▚▞ webagent\x1b[0m  \x1b[2mlokaler Browser-Agent — Chat & autonome Aufgaben\x1b[0m".to_string(),
            String::new(),
            format!("\x1b[2mBrains:\x1b[0m  {roster}"),
            format!("\x1b[2mAktiv:\x1b[0m   \x1b[1;36m{}\x1b[0m — {who}", self.brain_id),
            goal_line,
            String::new(),
            "\x1b[2mTippe eine Aufgabe — oder\x1b[0m /help \x1b[2mfür alle Befehle,\x1b[0m /pool \x1b[2mfür das Dashboard.\x1b[0m".to_string(),
        ];
        println!();
        for line in boxed(&content, INNER) {
            println!("  {line}");
        }
        println!();
    }

    /// Voller Befehlsindex (`/help`) — aus dem Banner ausgelagert, damit der
    /// Start ruhig ist und die Referenz bei Bedarf komplett kommt.
    pub(crate) fn print_help(&self) {
        println!("\n  \x1b[1mBefehle\x1b[0m");
        let rows = [
            ("<Aufgabe>", "autonom bearbeiten (Plan/Act/Observe)"),
            ("/chat <text>", "einmalige Frage ans aktive Brain"),
            ("/model <brain>", "aktives Brain wechseln"),
            (
                "/goal <text>",
                "stehendes Ziel setzen (Kontext jeder Aufgabe)",
            ),
            ("/swarm <text>", "alle Brains fragen + Synthese"),
            ("/pool [n]", "Worker-Pool-Dashboard (TUI)"),
            ("/diff", "Git-Änderungen im Arbeitsverzeichnis"),
            (
                "/autoresearch.self [N] [--rounds R] [--implement]",
                "Swarm-Selbstbewertung (Prioritäten)",
            ),
            ("/wiki [suche|lint]", "Wiki-Gedächtnis"),
            ("/score", "Leistungsindex je Brain"),
            ("/canary", "alle Brains kurz anpingen"),
            ("/brains  /whoami", "Roster · aktiver Account"),
            ("/memory  /remember  /forget", "Erinnerungen"),
            ("/new", "neue Konversation"),
            (
                "/quelle <brain> [src]",
                "Quelle setzen (Session; --save persistiert)",
            ),
            (
                "/login  /login-all",
                "Login-Fenster öffnen  (/login-all [parallel=N]: alle Brains, max 3)",
            ),
            ("/help  /exit", "diese Hilfe · beenden"),
        ];
        for (cmd, desc) in rows {
            println!("    \x1b[1;36m{cmd:<28}\x1b[0m \x1b[2m{desc}\x1b[0m");
        }
        println!();
    }

    /// Aktuellen Account + Zustand des aktiven Brains ausgeben (`/whoami`).
    pub(crate) fn print_whoami(&mut self) {
        let state = self
            .brain_mut()
            .ensure_ready(5.0)
            .unwrap_or(SessionState::Error);
        let account = self.brain().account_label();
        match account {
            Some(a) => println!(
                "[whoami] {}: angemeldet als {a} (session {:?})",
                self.brain_id, state
            ),
            None => println!(
                "[whoami] {}: {} (session {:?})",
                self.brain_id,
                Self::state_label(state),
                state
            ),
        }
    }

    /// Leistungsindex-Tabelle ausgeben (`/score`) -- Reliability aus echten
    /// swarm/relay-Aufrufen, nicht aus einem separaten Benchmark. Brains ohne
    /// Ereignisse (noch nie ueber /swarm oder relay befragt) fehlen schlicht,
    /// statt mit einer erfundenen 0 zu erscheinen.
    pub(crate) fn print_score(&self) {
        let board = leaderboard();
        if board.is_empty() {
            println!("[score] Noch keine Daten -- /swarm oder relay muessen erst laufen.");
            return;
        }
        println!("[score] Leistungsindex (Reliability aus den letzten Aufrufen je Brain):");
        for s in board {
            let reason = s
                .last_reason
                .map(|r| format!("  letzter Fehlschlag: {r}"))
                .unwrap_or_default();
            println!(
                "  {:<10} reliability={:.2}  {}/{} Erfolge  ⌀{}ms{reason}",
                s.brain_id, s.reliability, s.window_successes, s.window_events, s.avg_latency_ms
            );
        }
    }

    /// Canary-Tabelle ausgeben (`/canary`).
    pub(crate) fn print_canary(&self) {
        let results = crate::canary::run_canary();
        if results.is_empty() {
            println!("[canary] keine Brains registriert");
            return;
        }
        println!("[canary] {} Brains:", results.len());
        for r in results {
            let status = if r.ok { "ok" } else { "FAIL" };
            println!(
                "  {:<10} {status:<4}  latency_ms={}  reason={}",
                r.brain_id, r.latency_ms, r.reason
            );
        }
    }

    /// Abschluss-Zusammenfassung der Session (qwen-code-Vorbild).
    pub(crate) fn print_summary(&self, elapsed_secs: u64) {
        const INNER: usize = 72;
        let s = &self.stats;
        let mut content = vec![
            "\x1b[1m▚▞ Session-Zusammenfassung\x1b[0m".to_string(),
            String::new(),
            format!("\x1b[2mDauer\x1b[0m     {}", fmt_duration(elapsed_secs)),
        ];
        if s.requests() == 0 {
            content.push("\x1b[2mAnfragen\x1b[0m  keine — bis zum nächsten Mal.".to_string());
        } else {
            content.push(format!(
                "\x1b[2mAnfragen\x1b[0m  \x1b[1m{}\x1b[0m gesamt  ·  {} Aufgaben (\x1b[32m{} ok\x1b[0m, \x1b[31m{} Fehler\x1b[0m)",
                s.requests(),
                s.tasks,
                s.tasks_ok,
                s.tasks_failed,
            ));
            content.push(format!(
                "\x1b[2m         \x1b[0m  {} Chats  ·  {} Swarms",
                s.chats, s.swarms
            ));
            if s.cycles > 0 {
                content.push(format!(
                    "\x1b[2mZyklen\x1b[0m    {} \x1b[2m(Plan/Act/Observe)\x1b[0m",
                    s.cycles
                ));
            }
            content.push(format!(
                "\x1b[2mTokens\x1b[0m    {} rein · {} raus \x1b[2m(≈ Zeichen/4)\x1b[0m",
                fmt_est_tokens(s.chars_in),
                fmt_est_tokens(s.chars_out)
            ));
            if !s.brains_used.is_empty() {
                let brains: Vec<&str> = s.brains_used.iter().map(String::as_str).collect();
                content.push(format!("\x1b[2mBrains\x1b[0m    {}", brains.join(", ")));
            }
        }
        println!();
        for line in boxed(&content, INNER) {
            println!("  {line}");
        }
    }
}
