//! Oberflaechen-Probe, Selektor-Erhebung und URL -> Brain-ID
//!
//! Extrahiert aus `src/commands/ui.rs` im Refactoring T-1080
//! (commands/ui/ Module, Verhalten unverändert).
//!

/// Leitfaehigkeit: ableiten einer Brain-ID aus einer URL (host bis zum ersten
/// `.com/.ai/.dev/...`). Rein regelbasiert, keine Raten.
fn brain_id_from_url(url: &str) -> String {
    let host = url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or(url)
        .split(':')
        .next()
        .unwrap_or(url);
    let domain = host.split('.').collect::<Vec<_>>();
    // `www.perplexity.ai` → perplexity, nicht www; `chat.deepseek.com` → chat.
    let first = match domain.as_slice() {
        ["www", rest, ..] => rest,
        [first, ..] => first,
        [] => host,
    };
    webagent::config::sanitize_brain_id(first)
}

/// Baut die Selektor-JSON eines Brains aus den Proposals zusammen.
fn selectors_from_proposals(proposals: &[webagent::brain_probe::Proposal]) -> serde_json::Value {
    let mut obj = serde_json::Map::new();
    for p in proposals {
        obj.entry(p.selector_key.to_string())
            .or_insert_with(|| serde_json::Value::Array(Vec::new()))
            .as_array_mut()
            .unwrap()
            .push(serde_json::Value::String(p.selector.clone()));
    }
    serde_json::Value::Object(obj)
}

/// `webagent probe`: Oberflaechen-Analyse wie die Link-Analyse in JDownloader.
///
/// Erkennt Bedienelemente einer Chat-Oberflaeche und macht daraus Selektoren —
/// fuer einen neuen Brain (`--url`) oder als Nachvermessung eines bestehenden
/// (`--brain`). Mit `--write` wird das Brain automatisch eingebunden.
#[allow(clippy::too_many_arguments)]
pub fn cmd_probe(
    url: Option<&str>,
    brain_id: Option<&str>,
    brain: Option<&str>,
    write: bool,
    verify: bool,
    open: Option<&str>,
    dump: bool,
    dump_text: bool,
    generating: bool,
    stop_diff: bool,
    headless: bool,
) -> i32 {
    use webagent::brain_probe::{Proposal, Verdict};
    use webagent::browser::verify::probe_message;
    use webagent::browser::WebBrainBackend;

    let (id, url, is_new) = match (brain, url) {
        (Some(b), None) => (b.to_string(), None, false),
        (None, Some(u)) => {
            let id = brain_id
                .map(webagent::config::sanitize_brain_id)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| brain_id_from_url(u));
            (id, Some(u.to_string()), true)
        }
        (Some(_), Some(_)) => {
            eprintln!("[probe] --brain und --url schliessen sich aus");
            return 2;
        }
        (None, None) => {
            eprintln!("[probe] bitte --url <chat-url> (neuer Brain) oder --brain <id> angeben");
            return 2;
        }
    };

    // Für einen bestehenden Brain brauchen wir einen brauchbaren Ausgangs-
    // Selektorsatz, sonst ist die Analyse gegen einen leeren Katalog sinnlos.
    let mut backend = match (is_new, url.clone()) {
        (true, Some(u)) => match WebBrainBackend::from_url(&id, &u) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("[probe] {id}: {e}");
                return 1;
            }
        },
        (true, None) => {
            eprintln!("[probe] {id}: keine URL fuer neues Brain");
            return 2;
        }
        (false, _) => match WebBrainBackend::from_config(&id) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("[probe] {id}: {e}");
                return 1;
            }
        },
    };

    if stop_diff {
        println!("[probe] {id}: Probe senden, waehrend + nach der Generierung scannen…");
        return match backend
            .probe_stop_by_disappearance(headless, &probe_message(&webagent::now_rfc3339()))
        {
            Ok((during, after, only_during)) => {
                let vis =
                    |v: &[webagent::brain_probe::Candidate]| v.iter().filter(|c| c.visible).count();
                println!(
                    "  --- {id}: waehrend {} sichtbar, danach {} sichtbar ---",
                    vis(&during),
                    vis(&after)
                );
                if only_during.is_empty() {
                    println!("  Weder verschwunden noch veraendert — der Stop-Knopf war");
                    println!("  entweder nie da, oder er ist von den uebrigen nicht");
                    println!("  unterscheidbar (dann hilft nur SVG-/Elternketten-Analyse).");
                    return 1;
                }
                println!(
                    "  Nur waehrend der Generierung vorhanden ODER dort anders ({}) — \
                     darunter ist der Stop-Knopf:",
                    only_during.len()
                );
                for c in &only_during {
                    println!(
                        "      <{}> role={} pos=({},{}) {}x{} al={:?} txt={:?} title={:?} id={:?} cls={:?}",
                        c.tag, c.role, c.x, c.y, c.w, c.h,
                        c.aria_label, c.text, c.title, c.id, c.class
                    );
                }
                0
            }
            Err(e) => {
                eprintln!("[probe] {id}: Fehler: {e}");
                1
            }
        };
    }

    println!("[probe] {id}: oeffne Oberflaeche (headless={headless})…");
    // `--dump-text` ist ein eigener Lauf: Er sucht den ANTWORT-Container, den
    // der regulaere Scan strukturell nicht sehen kann, und endet danach.
    if dump_text {
        println!("[probe] {id}: sende Probe und sammle Textcontainer…");
        let kandidaten = match backend
            .probe_text_generating(headless, &probe_message(&webagent::now_rfc3339()))
        {
            Ok(k) => k,
            Err(e) => {
                eprintln!("[probe] {id}: Fehler: {e}");
                return 1;
            }
        };
        if kandidaten.is_empty() {
            eprintln!("[probe] {id}: kein Textcontainer gefunden.");
            return 1;
        }
        println!("  --- {id}: Textcontainer ({}) ---", kandidaten.len());
        println!(
            "  {:>6} {:>6} {:>4}  {:<34} Textanfang",
            "eigen", "gesamt", "kids", "Selektor-Vorschlag"
        );
        for k in kandidaten.iter().take(20) {
            let sel = webagent::brain_probe::text_selector_for(k)
                .unwrap_or_else(|| format!("{} (ohne Anker)", k.tag));
            let text: String = k.text.chars().take(48).collect();
            println!(
                "  {:>6} {:>6} {:>4}  {:<34} {}",
                k.own_text,
                k.len,
                k.kids,
                sel,
                text.replace('\n', " ")
            );
            if !k.parents.is_empty() {
                println!("           ^ in: {}", k.parents);
            }
        }
        return 0;
    }
    // `--dump` zeigt die Rohehebung (ohne Fill-Runde, sonst ist der Composer
    // schon gefuellt und die Antwort verdraengt die echten Bedienelemente).
    let (candidates, proposals) = if generating {
        // Der Stop-Knopf existiert nur waehrend einer laufenden Antwort; ein
        // Scan im Ruhezustand kann ihn nicht finden. Kostet eine echte
        // Nachricht — deshalb nur auf ausdrueckliche Anforderung.
        println!("[probe] {id}: sende Probe und scanne waehrend der Generierung…");
        match backend.probe_surface_generating(headless, &probe_message(&webagent::now_rfc3339())) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("[probe] {id}: Fehler: {e}");
                return 1;
            }
        }
    } else if dump {
        match backend.probe_surface_with_raw(headless, open) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("[probe] {id}: Fehler: {e}");
                return 1;
            }
        }
    } else {
        match backend.probe_surface_with_fill(headless, open) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("[probe] {id}: Fehler: {e}");
                return 1;
            }
        }
    };

    if dump {
        // Nur die sichtbaren: unsichtbare Treffer sind Rauschen (deepseek
        // liefert 212 Kandidaten, davon eine Handvoll sichtbar).
        let visible: Vec<_> = candidates.iter().filter(|c| c.visible).collect();
        println!(
            "  --- {id}: ROHE DOM-KANDIDATEN ({} sichtbar von {}) ---",
            visible.len(),
            candidates.len()
        );
        for c in visible {
            // `cls` und `title` gehoeren dazu: bei Icon-only-Oberflaechen
            // (deepseek rendert `div[role=button]` ohne Label, Text, id und
            // data-*) sind sie das EINZIGE, woran ein Selektor sich festmachen
            // kann. Ohne sie zeigt der Abzug lauter identische Leerzeilen und
            // ist wertlos — genau der Zustand am 2026-08-10.
            println!(
                "      <{}> role={} al={:?} txt={:?} title={:?} tid={:?} id={:?} ph={:?} ce={} cls={:?}",
                c.tag,
                c.role,
                c.aria_label,
                c.text,
                c.title,
                c.test_id,
                c.id,
                c.placeholder,
                c.contenteditable,
                c.class
            );
        }
    }

    if proposals.is_empty() {
        println!("[probe] {id}: keine Bedienelemente gefunden — ist ein Login noetig?");
        println!("[probe] Tipp: ohne --headless laeuft der Browser sichtbar; dann einloggen.");
        return 1;
    }

    // Nachvermessung eines bestehenden Brains: nur Funde zeigen, die es noch
    // nicht gibt — die schon vorhandenen Selektoren sind die Wahrheit.
    let known: Vec<String> = if is_new {
        Vec::new()
    } else {
        webagent::config::load_selectors(&id)
            .ok()
            .and_then(|s| s.as_object().map(|o| o.keys().cloned().collect()))
            .unwrap_or_default()
    };

    println!("  --- {id}: Oberflaechen-Analyse ({}) ---", proposals.len());
    for p in &proposals {
        let is_new_find = !known.contains(&p.selector_key.to_string());
        let marker = if is_new_find { "+" } else { "=" };
        let disabled = if p.disabled { " [deaktiviert]" } else { "" };
        println!(
            "   {marker} {:<22} {:>3}%  {:<14} {}{}",
            p.selector_key, p.confidence, p.evidence, p.selector, disabled
        );
    }

    // Verifikation: nur die Vorschlaege, die einen messbaren Zustandswechsel
    // versprechen — Auswahl ueber die Beleg-Form (§8 des Capability-Proof-
    // Plans), nicht ueber ein Namensmuster auf `selector_key`. Composer/Senden
    // wuerden Nebenwirkungen erzeugen — die bleiben ein Fund, kein Beleg. Die
    // Beleg-Form entscheidet: nur Round-Trip-Belege passen in den Prober
    // (zustandslokal, auf der Startseite), Generation/Navigation/Induced
    // gehoeren zu `webagent verify`.
    let mut verdicts: Vec<Verdict> = Vec::new();
    if verify {
        println!();
        for p in proposals.iter().filter(|p| {
            matches!(
                webagent::capability::capability(p.capability_key).map(|c| c.proof),
                Some(
                    webagent::capability::ProofKind::RoundTripToggle
                        | webagent::capability::ProofKind::RoundTripMenu
                        | webagent::capability::ProofKind::RoundTripSegment
                )
            )
        }) {
            println!("   pruefe {} ({})…", p.selector_key, p.selector);
            match backend.verify_surface(headless, p) {
                Ok(v) => {
                    let proven = v.proven;
                    let note = v.note.clone();
                    verdicts.push(v);
                    println!(
                        "   {:<22} {}",
                        p.selector_key,
                        if proven { "PASS" } else { "FAIL" }
                    );
                    println!("        {note}");
                }
                Err(e) => eprintln!("   {:<22} FEHLER: {e}", p.selector_key),
            }
        }
    }

    if !write {
        println!();
        println!("[probe] kein Schreiben (--write fehlt). Funde oben = Vorschlaege.");
        return 0;
    }

    // Schreiben: die Vorschlaege als Selektoren-Datei ablegen und das Brain
    // (falls neu) in custom_brains.json registrieren.
    //
    // FAIL-Selektoren landen NICHT in der Datei (§3 des Plans): ein Selektor,
    // dessen Round-Trip keinen Zustandswechsel belegt hat, ist ein Fund ohne
    // Beweis — in die Nutzerdatei gehoert er nicht. Unverifizierte Funde
    // (Composer, Senden …) bleiben: das sind Beobachtungen, keine Behauptungen.
    let failed: Vec<&str> = verdicts
        .iter()
        .filter(|v| !v.proven)
        .map(|v| v.selector_key)
        .collect();
    let all: Vec<Proposal> = proposals
        .into_iter()
        .filter(|p| !failed.contains(&p.selector_key))
        .collect();
    let fresh = selectors_from_proposals(&all);
    let dir = webagent::config::user_selectors_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("[probe] {id}: Selektoren-Verzeichnis nicht anlegbar: {e}");
        return 1;
    }
    let path = dir.join(format!("{id}.json"));

    // Bestehende Datei mergen statt ueberschreiben: der Prober ist ein
    // Ergaenzungs-Tool, keine Neuschreibung. Basis ist bewusst die NUTZER-Datei
    // und nicht die zusammengefuehrte Sicht aus `load_selectors` — sonst friert
    // dieser Lauf den mitgelieferten Stand als lokale Kopie ein und spaetere
    // Pflege im Repo erreicht diese Maschine nie wieder.
    let mut merged = match webagent::config::user_selectors(&id) {
        Ok(Some(mut existing)) => {
            if let (Some(map), Some(fresh_map)) = (existing.as_object_mut(), fresh.as_object()) {
                for (k, v) in fresh_map {
                    map.entry(k.clone()).or_insert_with(|| v.clone());
                }
            }
            existing
        }
        _ => fresh,
    };

    // `ui_options` = Nenner des Levels: die Faehigkeiten, die die Oberflaeche
    // nachweisbar anbietet. Ohne sie gilt das Brain als unvermessen ([n/?]).
    // `chat` gehoert dazu, obwohl es hinter jedem composer/send_button-Fund
    // steckt: `capability::available_options` liest `ui_options` als das
    // VOLLSTAENDIGE Angebot des Brains. Was hier fehlt, kann dort nie zaehlen —
    // eine Datei ohne `chat` macht das Brain stumm, egal wie gut die
    // Composer-Selektoren sind. Genau so ist kimi umgefallen.
    let capability_keys: Vec<String> = {
        let mut seen: Vec<String> = Vec::new();
        for p in &all {
            let k = p.capability_key.to_string();
            if !seen.contains(&k) {
                seen.push(k);
            }
        }
        seen
    };
    if !capability_keys.is_empty() {
        // Nur heben, nie kuerzen: dieser Lauf ist eine Untergrenze (ausgeloggt,
        // eingeklappt, icon-only), kein Beweis fuer das Fehlen einer Option.
        let known: Vec<String> = webagent::config::load_selectors(&id)
            .ok()
            .as_ref()
            .and_then(webagent::capability::available_options)
            .unwrap_or_default();
        let union = webagent::capability::union_ui_options(&known, &capability_keys);
        if let Some(map) = merged.as_object_mut() {
            map.insert(
                "ui_options".to_string(),
                serde_json::Value::Array(
                    union
                        .iter()
                        .map(|k| serde_json::Value::String(k.clone()))
                        .collect(),
                ),
            );
        }
    }

    let body = match serde_json::to_string_pretty(&merged) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[probe] {id}: JSON-Fehler: {e}");
            return 1;
        }
    };
    if let Err(e) = std::fs::write(&path, body) {
        eprintln!("[probe] {id}: schreiben fehlgeschlagen: {e}");
        return 1;
    }
    println!(
        "             Selektoren geschrieben nach {}",
        path.display()
    );

    if is_new {
        match webagent::config::register_custom_brain(&id, &url.unwrap_or_default()) {
            Ok(true) => println!("             Brain '{id}' registriert (custom_brains.json)"),
            Ok(false) => eprintln!("[probe] {id}: ID bereits vergeben — nicht ueberschrieben"),
            Err(e) => {
                eprintln!("[probe] {id}: Registrierung fehlgeschlagen: {e}");
                return 1;
            }
        }
    } else {
        println!("             Brain '{id}' (bestehend) um Selektoren ergaenzt");
    }

    if !verdicts.is_empty() {
        let passed = verdicts.iter().filter(|v| v.proven).count();
        println!(
            "             Verifikation: {passed}/{} belegt",
            verdicts.len()
        );

        // Belege in den Store: JEDER probe --verify-Lauf schreibt sein Urteil.
        // `brain_probe::verdict_outcome` ist die einzige Uebersetzung: belegt
        // -> Passed, nicht belegt -> Unreachable. Eine Messluecke ist kein
        // Gegenbeweis — die Probe widerlegt nie (Plan-Luecke 19:
        // failed/unreachable bleiben getrennt). Nur probe-interne Urteile
        // landen hier; die reichen Befunde des Verify-Pfads entstehen in
        // browser/verify.rs mit eigener Begruendung.
        // Der Selektor-Hash wird erst NACH dem Schreiben ueber
        // `load_selectors` gebildet: die Datei ist die Wahrheit, die das Level
        // naechste Runde liest. Wuerde man vorher hashieren, verfiele der
        // frische Beleg sofort als "Selektoren geaendert".
        let sel_now = webagent::config::load_selectors(&id).ok();
        for v in &verdicts {
            let m: webagent::capability_proof::Measurement = v.into();
            let hash = webagent::capability::capability(v.capability_key)
                .and_then(|c| {
                    sel_now
                        .as_ref()
                        .map(|s| webagent::capability_proof::selector_hash_for(c, s))
                })
                .unwrap_or(0);
            let outcome = webagent::brain_probe::verdict_outcome(v);
            webagent::capability_proof::record_measurement(&id, &m, outcome, hash, 0);
        }
    }
    0
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brain_id_wird_aus_url_abgeleitet() {
        assert_eq!(
            brain_id_from_url("https://www.perplexity.ai/"),
            "perplexity"
        );
        assert_eq!(brain_id_from_url("https://chat.deepseek.com/"), "chat");
        assert_eq!(brain_id_from_url("https://gemini.google.com/app"), "gemini");
        assert_eq!(brain_id_from_url("https://chat.qwen.ai/"), "chat");
        // Kaputte URLs werden nicht schlimmer: kein Panic, ein brauchbarer Fallback.
        assert_eq!(brain_id_from_url(""), "");
    }

    #[test]
    fn brain_id_aus_url_wird_sanitisiert() {
        assert_eq!(brain_id_from_url("https://www.mistral.ai/chat"), "mistral");
        assert_eq!(brain_id_from_url("https://chat.deepseek.com/"), "chat");
    }

    #[test]
    fn selectors_from_proposals_sammelt_schluessel() {
        let p = |key: &'static str, sel: &'static str| webagent::brain_probe::Proposal {
            capability_key: "chat",
            selector_key: key,
            selector: sel.to_string(),
            confidence: 90,
            disabled: false,
            evidence: "test".into(),
        };
        let json = selectors_from_proposals(&[
            p("composer", "[contenteditable]"),
            p("send_button", "button.send"),
        ]);
        let obj = json.as_object().unwrap();
        assert_eq!(obj["composer"][0], "[contenteditable]");
        assert_eq!(obj["send_button"][0], "button.send");
    }
}
