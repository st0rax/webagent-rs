//! Kommando-Einstiegspunkte fuer eine Brain-Oberflaeche
//!
//! Extrahiert aus `src/commands/ui.rs` im Refactoring T-1080
//! (commands/ui/ Module, Verhalten unverändert).
//!

pub fn cmd_wall(interval: u64, once: bool, only: &[String]) -> i32 {
    use webagent::browser::WebBrainBackend;

    let dir = webagent::config::data_dir().join("shots");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("[wall] Zielverzeichnis nicht anlegbar: {e}");
        return 2;
    }
    let brains: Vec<String> = if only.is_empty() {
        webagent::config::available_brain_ids()
    } else {
        only.to_vec()
    };
    if brains.is_empty() {
        eprintln!("[wall] keine Brains");
        return 2;
    }

    let mut round: u64 = 0;
    loop {
        round += 1;
        let mut ok = 0usize;
        for id in &brains {
            match WebBrainBackend::from_config(id).and_then(|mut b| b.live_screenshot(true)) {
                Ok(png) => match std::fs::write(dir.join(format!("{id}.png")), &png) {
                    Ok(()) => ok += 1,
                    Err(e) => eprintln!("[wall] {id}: schreiben fehlgeschlagen: {e}"),
                },
                // Ein Brain, das gerade nicht will, darf die Wand nicht
                // aufhalten — die alte Kachel bleibt dann einfach stehen.
                Err(e) => eprintln!("[wall] {id}: {e}"),
            }
        }
        match webagent::welcome::write_wall_html(&dir, &brains, interval, round) {
            Ok(path) => {
                println!(
                    "[wall] Runde {round}: {ok}/{} aufgenommen -> {}",
                    brains.len(),
                    path.display()
                );
                if round == 1 {
                    println!("[wall] im Browser oeffnen: {}", path.display());
                }
            }
            Err(e) => {
                eprintln!("[wall] wall.html nicht schreibbar: {e}");
                return 1;
            }
        }
        if once {
            return 0;
        }
        std::thread::sleep(std::time::Duration::from_secs(interval.max(5)));
    }
}

pub fn cmd_section(brain: &str, key: &str, headless: bool) -> i32 {
    use webagent::browser::WebBrainBackend;

    let mut backend = match WebBrainBackend::from_config(brain) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[section] {brain}: {e}");
            return 2;
        }
    };
    if let Err(e) = backend.open_for_ui(headless) {
        eprintln!("[section] {brain}: {e}");
        return 2;
    }
    let code = match backend.open_section(key) {
        Ok((before, after)) => {
            println!("[section] {brain}/{key}: ''{before}'' -> ''{after}''");
            // `open_section` bricht ab, wenn die URL sich nicht aendert —
            // ein Ok ist also bereits der Beleg einer echten Navigation.
            webagent::capability_proof::record_route_proof(
                brain,
                key,
                &format!("cmd_section '{key}'"),
                0,
            );
            0
        }
        Err(e) => {
            eprintln!("[section] {brain}/{key}: {e}");
            1
        }
    };
    let _ = backend.close_ui();
    code
}

pub fn cmd_mode(brain: &str, set: &str, options: &str, headless: bool) -> i32 {
    use webagent::browser::WebBrainBackend;

    let mut backend = match WebBrainBackend::from_config(brain) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[mode] {brain}: {e}");
            return 2;
        }
    };
    if let Err(e) = backend.open_for_ui(headless) {
        eprintln!("[mode] {brain}: {e}");
        return 2;
    }
    let code = match backend.select_segment(options, set) {
        Ok(state) => {
            println!("[mode] {brain}: ''{set}'' aktiv ({state})");
            0
        }
        Err(e) => {
            eprintln!("[mode] {brain}: {e}");
            1
        }
    };
    let _ = backend.close_ui();
    code
}

pub fn cmd_menu(brain: &str, key: &str, options: &str, set: Option<&str>, headless: bool) -> i32 {
    use webagent::browser::WebBrainBackend;

    let mut backend = match WebBrainBackend::from_config(brain) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[menu] {brain}: {e}");
            return 2;
        }
    };
    if let Err(e) = backend.open_for_ui(headless) {
        eprintln!("[menu] {brain}: {e}");
        return 2;
    }
    let code = match set {
        None => {
            println!(
                "[menu] {brain}/{key}: aktuell ''{}''",
                backend.menu_label(key)
            );
            match backend.list_menu(key, options) {
                Ok(list) if !list.is_empty() => {
                    for m in &list {
                        println!("    {m}");
                    }
                    0
                }
                Ok(_) => {
                    eprintln!("[menu] {brain}/{key}: Menue lieferte keine Eintraege");
                    1
                }
                Err(e) => {
                    eprintln!("[menu] {brain}/{key}: {e}");
                    1
                }
            }
        }
        Some(want) if want.contains('>') => {
            // Pfad durch Untermenues: "Aufwand > Hoch". Claude legt die
            // Denkstufe eine Ebene tiefer als das Modell.
            let path: Vec<&str> = want
                .split('>')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            match backend.select_in_menu_path(key, options, &path) {
                Ok(now) => {
                    record_menu_proof(brain, key, &now);
                    println!("[menu] {brain}/{key}: ''{now}''");
                    0
                }
                Err(e) => {
                    eprintln!("[menu] {brain}/{key}: {e}");
                    1
                }
            }
        }
        Some(want) => match backend.select_in_menu(key, options, want) {
            Ok(now) => {
                record_menu_proof(brain, key, &now);
                println!("[menu] {brain}/{key}: ''{now}''");
                0
            }
            Err(e) => {
                eprintln!("[menu] {brain}/{key}: {e}");
                1
            }
        },
    };
    let _ = backend.close_ui();
    code
}

/// Live-Beweis nach einem erfolgreichen Menue-Wechsel aufzeichnen — aber nur,
/// wenn wirklich gewechselt wurde. „bereits aktiv" ist kein gemessener Wechsel
/// (die Beschriftung trug das Ziel schon vorher), und nur ein gemessener
/// Wechsel ist ein Beleg. Gleiche Grenze wie in `cmd_model`.
fn record_menu_proof(brain: &str, key: &str, now: &str) {
    if now.contains("bereits aktiv") {
        return;
    }
    webagent::capability_proof::record_route_proof(brain, key, &format!("cmd_menu '{key}'"), 0);
}

pub fn cmd_toggle(brain: &str, option: &str, headless: bool) -> i32 {
    use webagent::browser::WebBrainBackend;

    let mut backend = match WebBrainBackend::from_config(brain) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[toggle] {brain}: {e}");
            return 2;
        }
    };
    if let Err(e) = backend.open_for_ui(headless) {
        eprintln!("[toggle] {brain}: {e}");
        return 2;
    }
    // Der Faehigkeitsname aus `capability.rs` muss hier ankommen, sonst ist der
    // Antrieb zwar gebaut, aber von aussen nur ueber den internen Selektornamen
    // erreichbar — und damit praktisch unbenutzt.
    let code = match if option == "temporary_chat" {
        backend.toggle_temporary_chat()
    } else {
        backend.toggle_option(option)
    } {
        Ok((before, after)) => {
            println!("[toggle] {brain}/{option}: '{before}' -> '{after}'");
            // Ein Ok ist hier bereits der Beleg: `toggle_option` bricht ab,
            // wenn kein Zustandswechsel messbar ist und wenn das Element danach
            // verschwindet. Was nach dieser Pruefung noch gilt, faellt als
            // Live-Beweis — aber nur fuer Faehigkeiten, die ins Level zaehlen
            // (nicht-fahrbare wie `temporary_chat` loest der Mapper zu `None`
            // auf, dann passiert hier nichts).
            webagent::capability_proof::record_route_proof(
                brain,
                option,
                &format!("cmd_toggle '{option}' ({before} -> {after})"),
                0,
            );
            0
        }
        Err(e) => {
            eprintln!("[toggle] {brain}/{option}: {e}");
            1
        }
    };
    let _ = backend.close_ui();
    code
}

pub fn cmd_model(brain: &str, set: Option<&str>, headless: bool) -> i32 {
    use webagent::browser::WebBrainBackend;

    let mut backend = match WebBrainBackend::from_config(brain) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[model] {brain}: {e}");
            return 2;
        }
    };
    if let Err(e) = backend.open_for_ui(headless) {
        eprintln!("[model] {brain}: {e}");
        return 2;
    }
    let code = match set {
        None => {
            println!("[model] {brain}: aktuell '{}'", backend.current_model());
            match backend.list_models() {
                Ok(list) if !list.is_empty() => {
                    for m in &list {
                        println!("    {m}");
                    }
                    0
                }
                Ok(_) => {
                    // Leeres Menue ist ein Messfehler, kein Ergebnis: entweder
                    // greift model_option nicht oder das Menue ging nicht auf.
                    eprintln!("[model] {brain}: Menue lieferte keine Eintraege");
                    1
                }
                Err(e) => {
                    eprintln!("[model] {brain}: {e}");
                    1
                }
            }
        }
        Some(want) => match backend.switch_model(want) {
            Ok(now) => {
                // „bereits aktiv" ist kein gemessener Wechsel — nur der faellt
                // als Live-Beweis. (Der Antrieb prueft ohnehin per Menue-
                // Beschriftung nach, hier nur die No-op-Falle.)
                if !now.contains("bereits aktiv") {
                    webagent::capability_proof::record_route_proof(
                        brain,
                        "model_switch",
                        &format!("cmd_model --set '{want}'"),
                        0,
                    );
                }
                println!("[model] {brain}: umgestellt auf '{now}'");
                0
            }
            Err(e) => {
                eprintln!("[model] {brain}: {e}");
                1
            }
        },
    };
    let _ = backend.close_ui();
    code
}
