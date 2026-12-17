//! REPL-Hauptschleife: `show_welcome` und `run_repl`.
//!
//! Aus `repl::mod` extrahiert (T-1081) — reine Moves, keine Logikänderung.

use std::io::{self, BufRead, Write};
use std::time::Instant;

use super::commands::ReplAction;
use super::session::ReplSession;
use webagent_api::api_bridge::select_auto_brain_for_cli;
use webagent_core::config::{available_brain_ids, data_dir};
use webagent_core::now_rfc3339;

/// Startet die REPL. Liest Aufgaben von stdin, bis `/exit` oder EOF.
/// Startübersicht vor der ersten Eingabe: welche Brains da sind, welche
/// wirklich einsatzbereit sind und was sie können — live geprüft, nicht aus
/// der Konfiguration gelesen.
///
/// Überspringbar mit `WEBAGENT_NO_WELCOME=1`; acht Browserstarts dauern, und
/// wer nur schnell etwas fragen will, braucht den Bericht nicht jedes Mal.
fn show_welcome() {
    if std::env::var("WEBAGENT_NO_WELCOME")
        .map(|v| v == "1")
        .unwrap_or(false)
    {
        return;
    }
    let brains = available_brain_ids();
    if brains.is_empty() {
        return;
    }
    println!("\n  webagent — prüfe {} Brains live…", brains.len());
    let shots = data_dir().join("shots");
    let statuses = crate::welcome::probe_all_with_shots(&brains, true, 4, Some(&shots));
    print!("{}", crate::welcome::render(&statuses, &now_rfc3339()));
    // Failover zuerst: nur wenn KEIN Brain benutzbar ist, wird angemeldet.
    // Solange eins laeuft, arbeitet der Pool damit weiter und niemand wird
    // unterbrochen.
    let _ = crate::welcome::login_if_nothing_usable(&statuses, std::time::Duration::from_secs(600));
    // Kachelseite gleich mitschreiben: die Bilder liegen ja schon da.
    let _ = crate::welcome::write_wall_html(&shots, &brains, 0, 1);
    println!("\n  Bilderwand: {}", shots.join("wall.html").display());
    println!("\n  [Enter] weiter zur Eingabe");
    let mut buf = String::new();
    let _ = io::stdin().read_line(&mut buf);
}

pub fn run_repl(brain_id: &str, headless: bool) -> i32 {
    let brain_id = if brain_id == "auto" {
        match select_auto_brain_for_cli("") {
            Ok(b) => b,
            Err(e) => {
                eprintln!("[repl] {e}");
                return 2;
            }
        }
    } else {
        brain_id.to_string()
    };
    show_welcome();
    let session_start = Instant::now();
    let mut session = match ReplSession::new(&brain_id, headless) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[repl] {e}");
            return 2;
        }
    };

    match session.start_brain() {
        Ok(state) => session.print_banner(state),
        Err(e) => {
            eprintln!("[repl] Start fehlgeschlagen: {e}");
            return 2;
        }
    }

    let stdin = io::stdin();
    let mut read_error = None;
    loop {
        print!("\n> ");
        let _ = io::stdout().flush();

        let mut line = String::new();
        match stdin.lock().read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) => {
                read_error = Some(error);
                break;
            }
        }

        if session.handle_line(line.trim()) == ReplAction::Exit {
            break;
        }
    }

    session.print_summary(session_start.elapsed().as_secs());
    let shutdown_error = session.shutdown().err();
    if let Some(error) = read_error {
        eprintln!("[repl] Eingabe fehlgeschlagen: {error}");
        if let Some(error) = shutdown_error {
            eprintln!("[repl] Shutdown fehlgeschlagen: {error}");
        }
        return 2;
    }
    if let Some(error) = shutdown_error {
        eprintln!("[repl] Shutdown fehlgeschlagen: {error}");
        return 2;
    }
    println!("[repl] beendet.");
    0
}
