//! Screenshots und Oberflaechen-Survey
//!
//! Extrahiert aus `src/commands/ui.rs` im Refactoring T-1080 (commands/ui/ Module, Verhalten unverändert).
//!
pub fn cmd_shot(brain: Option<&str>, out: Option<&str>, open: Option<&str>, headless: bool) -> i32 {
    use webagent::browser::WebBrainBackend;

    let dir = match out {
        Some(o) => std::path::PathBuf::from(o),
        None => webagent::config::data_dir().join("shots"),
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("[shot] Zielverzeichnis nicht anlegbar: {e}");
        return 2;
    }
    let targets: Vec<String> = match brain {
        Some(b) => vec![b.to_string()],
        None => webagent::config::available_brain_ids(),
    };
    let mut failures = 0;
    for id in &targets {
        let mut backend = match WebBrainBackend::from_config(id) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("[shot] {id}: {e}");
                failures += 1;
                continue;
            }
        };
        println!("[shot] {id}: nehme Oberflaeche auf (headless={headless})…");
        match backend.live_screenshot_with(headless, open) {
            Ok(png) => {
                let path = dir.join(format!("{id}.png"));
                match std::fs::write(&path, &png) {
                    Ok(()) => {
                        println!("  {:<10} {} KB -> {}", id, png.len() / 1024, path.display())
                    }
                    Err(e) => {
                        eprintln!("[shot] {id}: Schreiben fehlgeschlagen: {e}");
                        failures += 1;
                    }
                }
            }
            Err(e) => {
                eprintln!("[shot] {id}: Fehler: {e}");
                failures += 1;
            }
        }
    }
    if failures > 0 {
        eprintln!("[shot] {failures}/{} fehlgeschlagen", targets.len());
        1
    } else {
        0
    }
}

pub fn cmd_survey(
    brain: Option<&str>,
    write: bool,
    headless: bool,
    dump: bool,
    open: Option<&str>,
) -> i32 {
    use webagent::browser::WebBrainBackend;

    let targets: Vec<String> = match brain {
        Some(b) => vec![b.to_string()],
        None => webagent::config::available_brain_ids(),
    };
    let mut failures = 0;
    for id in &targets {
        let mut backend = match WebBrainBackend::from_config(id) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("[survey] {id}: {e}");
                failures += 1;
                continue;
            }
        };
        println!("[survey] {id}: oeffne Oberflaeche (headless={headless})…");
        let report = match backend.live_survey_with(headless, open) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("[survey] {id}: Fehler: {e}");
                failures += 1;
                continue;
            }
        };
        let buttons = report
            .get("buttons")
            .and_then(|b| b.as_array())
            .cloned()
            .unwrap_or_default();
        let has_composer = report
            .get("counts")
            .and_then(|c| c.get("composer"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0)
            > 0;
        let options = webagent::capability::detect_ui_options(&buttons, has_composer);

        if dump {
            // Rohe Beschriftungen zeigen, damit die Stichwortlisten an echten
            // Texten wachsen statt an geratenen.
            let mut seen: Vec<String> = Vec::new();
            for b in &buttons {
                let label = ["al", "ti", "dt", "tp"]
                    .iter()
                    .filter_map(|k| b.get(*k).and_then(|v| v.as_str()))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" | ");
                if !label.is_empty() && !seen.contains(&label) {
                    seen.push(label);
                }
            }
            println!("  --- {id}: ROH (erste 5) ---");
            for b in buttons.iter().take(40) {
                println!("      {b}");
            }
            println!(
                "  --- {id}: counts = {} ---",
                report
                    .get("counts")
                    .map(|c| c.to_string())
                    .unwrap_or_default()
            );
            // Upload controls are frequently icon-only `div`s and therefore
            // absent from the regular button inventory.  The media inventory
            // is scoped to the composer area and includes file-input attrs,
            // coordinates and ancestor classes so provider-specific
            // selectors can be derived from evidence instead of guesses.
            if let Some(media) = report.get("media") {
                let file_inputs = media
                    .get("file_inputs")
                    .and_then(|v| v.as_array())
                    .map(|v| v.len())
                    .unwrap_or(0);
                let roots = media
                    .get("composer_roots")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                println!("  --- {id}: media file_inputs={file_inputs}, composer_roots={roots} ---");
                if let Some(inputs) = media.get("file_inputs").and_then(|v| v.as_array()) {
                    for input in inputs.iter().take(40) {
                        println!("      file-input {input}");
                    }
                }
                if let Some(controls) = media.get("controls").and_then(|v| v.as_array()) {
                    println!("  --- {id}: media controls={} ---", controls.len());
                    for control in controls.iter().take(120) {
                        println!("      media-control {control}");
                    }
                }
            }
            println!("  --- {id}: {} beschriftete Elemente ---", seen.len());
            for l in seen.iter().take(60) {
                println!("      {l}");
            }
        }

        if options.is_empty() {
            // Kein Fund ist ein Messfehler, kein Ergebnis — sonst schriebe man
            // eine leere Wahrheit fest und das Brain stuende dauerhaft auf [n/0].
            eprintln!(
                "[survey] {id}: nichts erkannt ({} Buttons, composer={}) — nicht geschrieben",
                buttons.len(),
                has_composer
            );
            eprintln!(
                "[survey] {id}: url={} title={:?}",
                report
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("<keine>"),
                report.get("title").and_then(|v| v.as_str()).unwrap_or("")
            );
            failures += 1;
            continue;
        }

        println!(
            "  {:<10} {} Optionen aus {} Buttons: {}",
            id,
            options.len(),
            buttons.len(),
            options.join(", ")
        );

        if write {
            match write_ui_options(id, &options) {
                Ok(p) => println!("             geschrieben nach {}", p.display()),
                Err(e) => {
                    eprintln!("[survey] {id}: Schreiben fehlgeschlagen: {e}");
                    failures += 1;
                }
            }
        }
    }
    if failures > 0 {
        eprintln!("[survey] {failures}/{} fehlgeschlagen", targets.len());
        1
    } else {
        0
    }
}

/// Schreibt die gefundenen `ui_options` in die Nutzer-Selektordatei.
/// Bewusst die Nutzer-Kopie unter `<stable_root>/selectors`: der Quellbaum ist
/// bei einer deployten exe evtl. gar nicht da, und mitgelieferte Dateien
/// sollen von der Automatik nicht ueberschrieben werden.
///
/// Der Fund wird mit dem bekannten Angebot VEREINIGT, nicht dagegen getauscht.
/// `detect_ui_options` liefert eine Untergrenze; eine ausgeloggte Sitzung sieht
/// keinen Composer und haette sonst `chat` aus der Datei geloescht — genau der
/// Weg, auf dem kimi lokal stumm wurde. Streichen bleibt Handarbeit.
pub fn write_ui_options(brain: &str, options: &[String]) -> Result<std::path::PathBuf, String> {
    let known: Vec<String> = webagent::config::load_selectors(brain)
        .ok()
        .as_ref()
        .and_then(webagent::capability::available_options)
        .unwrap_or_default();
    // Basis ist die Nutzer-Datei allein: die mitgelieferten Selektoren gehoeren
    // nicht als eingefrorene Kopie in das lokale Overlay.
    let mut sel = webagent::config::user_selectors(brain)
        .map_err(|e| format!("Selektoren nicht lesbar: {e}"))?
        .unwrap_or_else(|| serde_json::json!({}));
    let obj = sel
        .as_object_mut()
        .ok_or_else(|| "Selektordatei ist kein JSON-Objekt".to_string())?;
    obj.insert(
        "ui_options".to_string(),
        serde_json::Value::Array(
            webagent::capability::union_ui_options(&known, options)
                .iter()
                .map(|o| serde_json::Value::String(o.clone()))
                .collect(),
        ),
    );
    let dir = webagent::config::user_selectors_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("{e}"))?;
    let path = dir.join(format!("{brain}.json"));
    let body = serde_json::to_string_pretty(&sel).map_err(|e| format!("{e}"))?;
    std::fs::write(&path, body).map_err(|e| format!("{e}"))?;
    Ok(path)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survey_schreibt_ui_options_nur_dazu() {
        // Regression: eine ausgeloggte Sitzung sieht keinen Composer und meldet
        // nur eine Handvoll Knoepfe. Frueher ersetzte genau dieser Fund die
        // Datei — `chat` verschwand und das Brain galt als stumm. Der Fund darf
        // heben, nicht kuerzen.
        //
        // `user_selectors_dir()` zeigt unter cargo test ins Temp, die echten
        // Nutzerdaten dieser Maschine bleiben unangetastet.
        let arm = vec!["new_chat".to_string(), "model_switch".to_string()];
        let path = write_ui_options("mistral", &arm).expect("schreiben");
        let raw = std::fs::read_to_string(&path).expect("lesen");
        let _ = std::fs::remove_file(&path);
        let written: serde_json::Value = serde_json::from_str(&raw).expect("json");
        let opts: Vec<&str> = written["ui_options"]
            .as_array()
            .expect("ui_options")
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert!(opts.contains(&"chat"), "chat ueberlebt einen mageren Lauf");
        assert!(opts.contains(&"stop_generation"), "genauso der Rest");
        assert!(opts.contains(&"model_switch"), "der Fund steht auch drin");
    }
}
