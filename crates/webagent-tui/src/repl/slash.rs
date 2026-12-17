//! Slash-Befehl-Dispatch der REPL: `/help`, `/exit` und alle Builtin-Befehle.
//!
//! Aus `repl::mod` extrahiert (T-1081) — reine Moves, keine Logikänderung.
//! Der reine Parser bleibt in `commands.rs`; hier leben die Seiteneffekte.

use super::commands::{parse_slash_command, ReplAction, SlashCommand};
use super::history::{handle_forget, handle_memory, handle_remember};
use super::session::ReplSession;
use super::text::{display_chat_text, get_facts_string};
use webagent_api::source_scope::parse_quelle_args;
use webagent_core::brain::BrainBackend;
use webagent_core::timeouts::resolve_timeout;
use webagent_transport::browser::WebBrainBackend;

impl ReplSession {
    pub(crate) fn handle_line(&mut self, line: &str) -> ReplAction {
        if let Some(cmd) = parse_slash_command(line) {
            return self.handle_slash(cmd);
        }
        let task = line.trim();
        if task.is_empty() {
            return ReplAction::Continue;
        }
        self.run_autonomous(task);
        ReplAction::Continue
    }

    pub(crate) fn handle_slash(&mut self, cmd: SlashCommand) -> ReplAction {
        match cmd {
            SlashCommand::Exit => ReplAction::Exit,
            SlashCommand::Help => {
                self.print_help();
                ReplAction::Continue
            }
            SlashCommand::New => {
                if let Err(e) = self.brain_mut().new_chat() {
                    eprintln!("[repl] /new Fehler: {e}");
                } else {
                    self.resume = None;
                    println!("[repl] Neue Konversation.");
                }
                ReplAction::Continue
            }
            SlashCommand::Memory { query } => {
                handle_memory(self, query);
                ReplAction::Continue
            }
            SlashCommand::Remember { text } => {
                handle_remember(self, text);
                ReplAction::Continue
            }
            SlashCommand::Forget { id } => {
                handle_forget(self, id);
                ReplAction::Continue
            }
            SlashCommand::Switch { target } => {
                let available = available_brain_ids().join(", ");
                let Some(target) = target.filter(|t| !t.is_empty()) else {
                    println!("[switch] Verfügbar: {available}");
                    println!("[switch] Nutzung: /switch <brain>");
                    return ReplAction::Continue;
                };
                if !available_brain_ids().iter().any(|id| id == &target) {
                    println!("[switch] Unbekannt: {target}. Verfügbar: {available}");
                    return ReplAction::Continue;
                }
                if target == self.brain_id {
                    println!("[switch] {target} ist bereits aktiv.");
                    return ReplAction::Continue;
                }
                let old = self.brain_id.clone();
                if let Err(e) = self.stop_brain() {
                    eprintln!("[switch] Aktives Brain konnte nicht gestoppt werden: {e}");
                    return ReplAction::Continue;
                }
                let backend = match WebBrainBackend::from_config(&target) {
                    Ok(b) => b,
                    Err(e) => {
                        eprintln!("[switch] Wechsel fehlgeschlagen: {e}");
                        let _ = self.start_brain();
                        return ReplAction::Continue;
                    }
                };
                *self.controller.brain_mut() = backend;
                self.brain_id = target.clone();
                match self.start_brain() {
                    Ok(state) => {
                        self.resume = None;
                        self.stats.brains_used.insert(target.clone());
                        println!("[switch] Gehirn={target} session_state={state:?}");
                    }
                    Err(e) => {
                        eprintln!("[switch] Wechsel fehlgeschlagen: {e}");
                        if let Ok(fallback) = WebBrainBackend::from_config(&old) {
                            *self.controller.brain_mut() = fallback;
                            self.brain_id = old;
                            let _ = self.start_brain();
                            println!("[switch] Fallback zu {}", self.brain_id);
                        }
                    }
                }
                ReplAction::Continue
            }
            SlashCommand::Login => {
                match self.brain_mut().click_login() {
                    Ok(()) => println!("[system] Anmelden geklickt."),
                    Err(e) => eprintln!("[system] Fehler: {e}"),
                }
                ReplAction::Continue
            }
            SlashCommand::LoginAll { parallel } => {
                // Pausiert die REPL-Session, loggt alle Brains ein (sequenziell
                // oder parallel via Kindprozesse), startet das aktive Brain danach
                // wieder. `parallel` 1..=3 = je Brain ein eigener Kindprozess,
                // 0/None = sequenziell (siehe login::MAX_PARALLEL).
                if let Err(e) = self.stop_brain() {
                    eprintln!("[login-all] Aktives Brain konnte nicht gestoppt werden: {e}");
                    return ReplAction::Continue;
                }
                let p = parallel.unwrap_or(0);
                if p > 0 {
                    println!(
                        "[login-all] Parallel login (max 3) für alle Brains (profiles/<brain>)…"
                    );
                } else {
                    println!("[login-all] Sequentielles Login für alle Brains (profiles/<brain>)…");
                }
                let results = webagent_transport::login::login_all(
                    std::time::Duration::from_secs(300),
                    p,
                    false,
                );
                let ok = results.iter().filter(|r| r.ok).count();
                let skip = results.iter().filter(|r| r.skipped).count();
                for r in &results {
                    let tag = if r.skipped {
                        "skip"
                    } else if r.ok {
                        "ok"
                    } else {
                        "FAIL"
                    };
                    println!("[login-all] [{tag}] {}: {}", r.brain_id, r.message);
                }
                println!(
                    "[login-all] fertig: {ok}/{} ok ({skip} übersprungen)",
                    results.len()
                );
                if let Err(e) = self.start_brain() {
                    eprintln!("[login-all] aktives Brain nicht neu gestartet: {e}");
                }
                ReplAction::Continue
            }
            SlashCommand::Whoami => {
                self.print_whoami();
                ReplAction::Continue
            }
            SlashCommand::Brains => {
                println!("[brains] Verfügbar: {}", available_brain_ids().join("  "));
                println!(
                    "[brains] Aktiv: {} (/switch <brain> zum Wechseln)",
                    self.brain_id
                );
                ReplAction::Continue
            }
            SlashCommand::Score => {
                self.print_score();
                ReplAction::Continue
            }
            SlashCommand::Canary => {
                self.print_canary();
                ReplAction::Continue
            }
            SlashCommand::Goal { arg } => {
                self.handle_goal(arg);
                ReplAction::Continue
            }
            SlashCommand::Swarm {
                orchestrator,
                prompt,
            } => {
                if !prompt.trim().is_empty() {
                    self.stats.swarms += 1;
                    self.stats.chars_in += prompt.chars().count();
                }
                self.run_swarm(orchestrator, &prompt);
                ReplAction::Continue
            }
            SlashCommand::Diff => {
                self.print_diff();
                ReplAction::Continue
            }
            SlashCommand::Facts => {
                let facts = get_facts_string();
                println!("{}", facts);
                ReplAction::Continue
            }
            SlashCommand::Autoresearch { eval_cmd, goal } => {
                self.run_autoresearch(&eval_cmd, &goal);
                ReplAction::Continue
            }
            SlashCommand::AutoresearchSelf {
                suggestions,
                top,
                rounds,
                implement,
            } => {
                self.run_self_research(suggestions, top, rounds, implement);
                ReplAction::Continue
            }
            SlashCommand::Wiki { arg } => {
                self.handle_wiki(arg.as_deref());
                ReplAction::Continue
            }
            SlashCommand::Pool { active } => {
                // Pool übernimmt Terminal + Browser-Profile; eigenes Brain vorher
                // freigeben, danach wieder starten.
                let n = active.unwrap_or(8);
                println!("[pool] Starte Worker-Pool-TUI ({n} aktiv, headless) — 'q' kehrt zum Chat zurück.");
                if let Err(e) = self.stop_brain() {
                    eprintln!("[pool] Aktives Brain konnte nicht gestoppt werden: {e}");
                    return ReplAction::Continue;
                }
                let code = crate::tui::run_tui(n, "", 5, true, 0, None, None, false);
                if code != 0 {
                    println!("[pool] TUI beendet mit Code {code}.");
                }
                match self.start_brain() {
                    Ok(state) => println!(
                        "[pool] Zurück im Chat. Aktiv: {} (session {state:?})",
                        self.brain_id
                    ),
                    Err(e) => eprintln!("[pool] Brain-Neustart fehlgeschlagen: {e}"),
                }
                ReplAction::Continue
            }
            SlashCommand::Chat { message } => {
                if message.is_empty() {
                    println!("[system] Nutzung: /chat <nachricht>");
                    return ReplAction::Continue;
                }
                self.stats.chats += 1;
                self.stats.chars_in += message.chars().count();
                self.stats.brains_used.insert(self.brain_id.clone());
                match self.brain_mut().send(&message) {
                    Ok(baseline) => {
                        println!("[brain] ...");
                        let timeout =
                            resolve_timeout("wait_response", &self.brain_id, &message, None);
                        // Derselbe Ereignisstrom wie Controller/Relay/Swarm/UI:
                        // wachsende Snapshots als Append-Deltas live, Replace bei
                        // Revision. Gepufferte Endantworten liefert das Backend
                        // trotzdem als finalen Snapshot.
                        let mut last: String = String::new();
                        let on_update = &mut |snapshot: &str| {
                            match webagent_core::observer::classify_stream_delta(&last, snapshot) {
                                webagent_core::observer::StreamDelta::Identical => {}
                                webagent_core::observer::StreamDelta::AppendDelta { addition } => {
                                    print!("{addition}");
                                    let _ = io::stdout().flush();
                                    last = snapshot.to_string();
                                }
                                webagent_core::observer::StreamDelta::Replace { .. } => {
                                    print!("\n[brain:revision] ");
                                    let _ = io::stdout().flush();
                                    last = snapshot.to_string();
                                }
                            }
                        };
                        match self
                            .brain_mut()
                            .wait_response_streaming(baseline, timeout, on_update)
                        {
                            Ok(resp) => {
                                let display = display_chat_text(&resp.text);
                                self.stats.chars_out += display.chars().count();
                                println!("[brain] {display}");
                                if !resp.generation_complete {
                                    println!("[brain] Hinweis: status={}", resp.backend_status);
                                }
                            }
                            Err(e) => eprintln!("[brain] Fehler: {e}"),
                        }
                    }
                    Err(e) => eprintln!("[brain] Fehler: {e}"),
                }
                ReplAction::Continue
            }
            SlashCommand::Status => {
                println!(
                    "[status] brain={} tasks={}",
                    self.brain_id, self.stats.tasks
                );
                ReplAction::Continue
            }
            SlashCommand::Resume { id } => {
                match id {
                    Some(id) if !id.trim().is_empty() => {
                        self.resume = Some(id.clone());
                        println!("[resume] nächster Task setzt Run {} explizit fort.", id);
                    }
                    _ => {
                        self.resume = None;
                        println!("[resume] deaktiviert; der nächste Task startet frisch.");
                    }
                }
                ReplAction::Continue
            }
            SlashCommand::Dashboard => {
                let _ = crate::tui::run_tui(2, "", 5, true, 0, None, Some("workers"), false);
                ReplAction::Continue
            }
            SlashCommand::Evolve { args } => {
                println!("[evolve] starte Benchmark (dieselbe Pipeline wie /benchmark).");
                let candidates = available_brain_ids();
                crate::tui::run_evolve(&args, &candidates);
                ReplAction::Continue
            }
            SlashCommand::Brute { url } => {
                match crate::repl::commands::brute_http_url(&url) {
                    None => {
                        println!("[brute] Nutzung: /brute <https://chat-url>");
                    }
                    Some(u) => {
                        println!("[brute] {u} — probe --write (derselbe Einstieg wie die CLI).");
                        let code = crate::bin_hooks::run_brute_write(&u, true);
                        if code != 0 {
                            println!("[brute] probe beendet mit Code {code}.");
                        }
                    }
                }
                ReplAction::Continue
            }
            SlashCommand::Compact => {
                match webagent_core::transcript::compact_latest_run() {
                    Ok(summary) => println!("[compact]\n{summary}"),
                    Err(e) => println!("[compact] {e}"),
                }
                ReplAction::Continue
            }
            SlashCommand::Quelle { rest } => {
                match parse_quelle_args(&rest) {
                    Ok(cmd) => match self.source_scope.apply(&cmd) {
                        Ok(report) => println!("{}", report.text),
                        Err(e) => println!("[quelle] {e}"),
                    },
                    Err(e) => println!("[quelle] {e}"),
                }
                ReplAction::Continue
            }
            SlashCommand::Unknown { raw } => {
                println!("[repl] Unbekannter Befehl: {raw}");
                ReplAction::Continue
            }
        }
    }

    /// `/wiki` — Index anzeigen, `/wiki <suchbegriff>` — Suche,
    /// `/wiki lint` — mechanischer Lint-Report. Rein lokal, braucht kein Brain.
    fn handle_wiki(&self, arg: Option<&str>) {
        let wiki =
            webagent_core::wiki_memory::WikiMemory::new(data_dir().join("memory").join("wiki"));
        match arg.map(str::trim).filter(|s| !s.is_empty()) {
            None => match wiki.context_block(usize::MAX) {
                Ok(index) if index.trim().is_empty() => {
                    println!(
                        "[wiki] Wiki ist leer. Seiten liegen unter data/memory/wiki/<slug>.md \
(erste Zeile '# Titel'); der Index wird von write_page gepflegt."
                    );
                }
                Ok(index) => {
                    println!("[wiki] Index (data/memory/wiki/index.md):");
                    println!("{index}");
                }
                Err(e) => eprintln!("[wiki] Fehler: {e}"),
            },
            Some("lint") => match wiki.lint() {
                Ok(report) if report.is_clean() => {
                    println!("[wiki] Lint sauber — keine Befunde.");
                }
                Ok(report) => {
                    for (page, target) in &report.broken_links {
                        println!("[wiki] kaputter Link: [[{target}]] in Seite '{page}'");
                    }
                    for page in &report.orphan_pages {
                        println!("[wiki] Orphan (nirgends verlinkt): '{page}'");
                    }
                    for page in &report.empty_pages {
                        println!("[wiki] leere Seite (nur Titel): '{page}'");
                    }
                    for page in &report.index_missing {
                        println!("[wiki] fehlt im index.md: '{page}'");
                    }
                }
                Err(e) => eprintln!("[wiki] Lint-Fehler: {e}"),
            },
            Some(query) => match wiki.search(query, 10) {
                Ok(hits) if hits.is_empty() => {
                    println!("[wiki] Keine Treffer für '{query}'.");
                }
                Ok(hits) => {
                    for page in hits {
                        let first_line = page.body.lines().next().unwrap_or("").trim();
                        println!("[wiki:{}] {} — {}", page.slug, page.title, first_line);
                    }
                }
                Err(e) => eprintln!("[wiki] Such-Fehler: {e}"),
            },
        }
    }

    /// `/goal` — stehendes Ziel setzen, anzeigen oder löschen.
    fn handle_goal(&mut self, arg: Option<String>) {
        match arg.as_deref().map(str::trim) {
            None | Some("") => match &self.goal {
                Some(g) => println!("[goal] Aktuelles Ziel: {g}"),
                None => println!("[goal] Kein Ziel gesetzt. Nutzung: /goal <text>  ·  /goal clear"),
            },
            Some("clear") | Some("löschen") | Some("loeschen") => {
                self.goal = None;
                println!("[goal] Ziel gelöscht.");
            }
            Some(text) => {
                self.goal = Some(text.to_string());
                println!(
                    "[goal] Ziel gesetzt: {text}\n[goal] Fließt ab jetzt als Kontext in jede autonome Aufgabe ein (/goal clear zum Entfernen)."
                );
            }
        }
    }
}

use std::io::{self, Write};

use webagent_core::config::available_brain_ids;
use webagent_core::config::data_dir;
