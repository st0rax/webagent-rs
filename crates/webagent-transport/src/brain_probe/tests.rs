use super::*;

#[test]
fn model_trigger_surface_probe_cannot_certify_model_selection() {
    let cap = webagent_core::capability::capability("model_switch").unwrap();
    let proposal = super::proposal_from(cap, "#model-menu");
    let state = crate::mock_page::MockPageState::new()
        .on_eval_seq(
            crate::browser::js::toggle_state_expr_for(&["#model-menu".into()]),
            vec![
                serde_json::json!("closed"),
                serde_json::json!("open"),
                serde_json::json!("closed"),
            ],
        )
        .on_eval(
            crate::browser::js::click_toggle_expr_for(&["#model-menu".into()]),
            serde_json::json!(true),
        );
    let mut driver = crate::mock_page::MockPageDriver::new(state);
    let verdict = super::verify(&mut driver, &proposal).unwrap();
    assert!(!verdict.proven);
    assert!(verdict.note.contains("keinen Modellwechsel"));
}

fn verdict(capability_key: &'static str, proven: bool, note: &str) -> Verdict {
    Verdict {
        capability_key,
        selector_key: "a_selector",
        selector: "#a".into(),
        before: "vorher".into(),
        after: "nachher".into(),
        proven,
        restored: if proven { Some(true) } else { None },
        note: note.into(),
    }
}

#[test]
fn belegte_probe_ist_passed() {
    assert_eq!(
        verdict_outcome(&verdict("stop_generation", true, "belegt")),
        webagent_core::capability_proof::ProofOutcome::Passed
    );
}

#[test]
fn unbestimmte_probe_ist_unreachable_nie_failed() {
    // Drei Messluecken der Oberflaechen-Probe — jede darf einen
    // bestehenden Beleg NICHT widerrufen (Plan-Luecke 19).
    let faelle = [
        verdict(
            "stop_generation",
            false,
            "Selektor '#' war nicht anklickbar",
        ),
        verdict(
            "reasoning_toggle",
            false,
            "Klick kam an, Zustand unveraendert",
        ),
        verdict(
            "model_switch",
            false,
            "Menuebedienung belegt keinen Modellwechsel",
        ),
    ];
    for v in &faelle {
        assert_eq!(
            verdict_outcome(v),
            webagent_core::capability_proof::ProofOutcome::Unreachable,
            "note: {}",
            v.note
        );
    }
}

fn button(aria: &str) -> Candidate {
    Candidate {
        tag: "button".into(),
        aria_label: aria.into(),
        visible: true,
        ..Default::default()
    }
}

#[test]
fn deutsche_beschriftungen_werden_gefunden() {
    // Der Kern: die Oberflaechen laufen hier auf Deutsch. Ein rein
    // englisches Muster findet claudes Stopp-Knopf nie.
    let found = classify(&[button("Antwort stoppen")]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].capability_key, "stop_generation");
    assert_eq!(found[0].selector_key, "stop_button");
}

#[test]
fn englische_beschriftungen_ebenso() {
    let found = classify(&[button("Stop streaming")]);
    assert_eq!(found[0].capability_key, "stop_generation");
}

#[test]
fn testid_schlaegt_aria_label() {
    // Zwei Kandidaten fuer dieselbe Faehigkeit: der stabilere gewinnt.
    let candidates = vec![
        button("Nachricht senden"),
        Candidate {
            tag: "button".into(),
            test_id: "send-button".into(),
            text: "Senden".into(),
            visible: true,
            ..Default::default()
        },
    ];
    let found = classify(&candidates);
    let send = found
        .iter()
        .find(|p| p.selector_key == "send_button")
        .unwrap();
    assert_eq!(send.selector, "[data-testid='send-button']");
    assert!(send.confidence >= 95);
}

#[test]
fn unsichtbare_elemente_zaehlen_nicht() {
    let hidden = Candidate {
        visible: false,
        ..button("Antwort stoppen")
    };
    assert!(classify(&[hidden]).is_empty());
}

#[test]
fn falschfreunde_werden_ausgeschlossen() {
    // „Sprachnachricht senden" ist der Sprachdialog, nicht der Absendeknopf.
    assert!(classify(&[button("Sprachnachricht senden")])
        .iter()
        .all(|p| p.selector_key != "send_button"));
    // Ein temporaerer Chat ist kein neuer Chat.
    let found = classify(&[button("Temporärer Chat")]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].capability_key, "temporary_chat");
}

#[test]
fn findet_die_bisher_fehlenden_faehigkeiten() {
    // deep_research fehlte kimi als Selektor, temporary_chat qwen als Code.
    // Genau die soll die Analyse selbst finden.
    let found = classify(&[
        button("Deep Research"),
        button("Tiefe Recherche"),
        button("Temporärer Chat"),
    ]);
    let keys: Vec<&str> = found.iter().map(|p| p.capability_key).collect();
    assert!(keys.contains(&"deep_research"), "{keys:?}");
    assert!(keys.contains(&"temporary_chat"), "{keys:?}");
}

#[test]
fn tailwind_items_center_verdraengt_model_menu_nicht() {
    // Real aus dem Perplexity-DOM geerntet (headless, 2026-08-12): der
    // Modell-Knopf traegt die volle Tailwind-Klasse mit `items-center`.
    // Das alte Exclude „item" schlug dort zu — der echte Oeffner wurde
    // nie als model_menu klassifiziert und das Modell-Menue blieb fuer
    // die Analyse unsichtbar.
    let candidates = vec![Candidate {
            tag: "button".into(),
            aria_label: "Modell".into(),
            text: "Modell".into(),
            class: "reset interactable select-none [-webkit-user-drag:none] outline-none font-medium transition-[background-color,border-color,transform,color,opacity] duration-300 ease-out font-sans text-center items-center justify-center leading-loose whitespace-nowrap disabled:cursor-default disabled:opacity-50 data-[state=open]:text-primary data-[state=open]:bg-quiet h-8 text-sm cursor-pointer origin-center activ".into(),
            visible: true,
            ..Default::default()
        }];
    let found = classify(&candidates);
    let menu = found
        .iter()
        .find(|p| p.selector_key == "model_menu")
        .expect("Modell-Knopf muss model_menu bleiben, {found:?}");
    assert!(menu.selector.contains("Modell"), "{}", menu.selector);
}

#[test]
fn model_item_bleibt_vom_oeffner_ausgeschlossen() {
    // zai-Gegenprobe: `[data-testid='model-item']` ist ein EINTRAG in der
    // Liste, kein Oeffner — darf auch mit dem geschaerften Exclude nicht
    // als model_menu durchrutschen.
    let candidates = vec![Candidate {
        tag: "button".into(),
        test_id: "model-item".into(),
        visible: true,
        ..Default::default()
    }];
    let found = classify(&candidates);
    assert!(
        found.iter().all(|p| p.selector_key != "model_menu"),
        "{found:?}"
    );
}

#[test]
fn perplexity_deutsche_oberflaeche_wird_gedeutet() {
    // Real aus dem Perplexity-DOM geerntet (headless, 2026-07): deutsche
    // Beschriftungen, die die englischen Muster alle verfehlt haetten.
    let candidates = vec![
        Candidate {
            tag: "button".into(),
            aria_label: "Modell".into(),
            text: "Modell".into(),
            visible: true,
            ..Default::default()
        },
        Candidate {
            tag: "a".into(),
            aria_label: "Projekte".into(),
            visible: true,
            ..Default::default()
        },
        Candidate {
            tag: "button".into(),
            text: "Anmelden".into(),
            visible: true,
            ..Default::default()
        },
        Candidate {
            tag: "button".into(),
            aria_label: "Inkognito verwenden: Anonyme Sitzungen erstellen".into(),
            visible: true,
            ..Default::default()
        },
        Candidate {
            tag: "button".into(),
            aria_label: "Diktiermodus".into(),
            visible: true,
            ..Default::default()
        },
        Candidate {
            tag: "button".into(),
            text: "Nur notwendige".into(),
            visible: true,
            ..Default::default()
        },
    ];
    let found = classify(&candidates);
    let keys: Vec<(String, String)> = found
        .iter()
        .map(|p| (p.capability_key.to_string(), p.selector_key.to_string()))
        .collect();
    assert!(
        keys.contains(&("model_switch".into(), "model_menu".into())),
        "{keys:?}"
    );
    assert!(
        keys.contains(&("projects".into(), "projects_button".into())),
        "{keys:?}"
    );
    assert!(
        keys.contains(&("chat".into(), "login_button".into())),
        "{keys:?}"
    );
    assert!(
        keys.contains(&("temporary_chat".into(), "temporary_chat_button".into())),
        "{keys:?}"
    );
    assert!(
        keys.contains(&("voice_input".into(), "voice_input_button".into())),
        "{keys:?}"
    );
    assert!(
        keys.contains(&("chat".into(), "consent_reject_button".into())),
        "{keys:?}"
    );
}

#[test]
fn alle_zulassen_ist_kein_ablehnen() {
    // „Alle zulassen" (Perplexity-Cookie-Banner) ist Zustimmen — der
    // Ablehnen-Selektor muss es uebersehen.
    let found = classify(&[button("Alle zulassen")]);
    assert!(
        found
            .iter()
            .all(|p| p.selector_key != "consent_reject_button"),
        "{found:?}"
    );
}

#[test]
fn composer_wird_erkannt_auch_ohne_beschriftung() {
    let candidates = vec![Candidate {
        tag: "div".into(),
        contenteditable: true,
        visible: true,
        ..Default::default()
    }];
    let found = classify(&candidates);
    let composer = found.iter().find(|p| p.selector_key == "composer").unwrap();
    assert_eq!(composer.selector, "[contenteditable='true']");
}

#[test]
fn suchfeld_wird_nicht_als_composer_verwechselt() {
    let candidates = vec![Candidate {
        tag: "textarea".into(),
        placeholder: "Suchen".into(),
        visible: true,
        ..Default::default()
    }];
    assert!(classify(&candidates)
        .iter()
        .all(|p| p.selector_key != "composer"));
}

#[test]
fn probe_script_hat_keine_zeilenuebergreifenden_stringliterale() {
    // Diese Klasse Fehler faellt sonst durch JEDES Sieb: kein Unit-Test
    // fuehrt das JS aus, also meldet die Suite gruen, waehrend das Skript
    // im Browser an einem Syntaxfehler stirbt. Genau so ist es hier beim
    // ersten Wurf passiert — ein ueber zwei Zeilen gebrochenes
    // '...'-Literal. Der Test ist billig und faengt die Wiederholung.
    for (number, line) in PROBE_SCRIPT.lines().enumerate() {
        let code = line.split("//").next().unwrap_or(line);
        assert_eq!(
            code.matches('\'').count() % 2,
            0,
            "Zeile {}: unpaarige Anfuehrungszeichen — {line}",
            number + 1
        );
    }
}

#[test]
fn text_probe_script_hat_keine_zeilenuebergreifenden_stringliterale() {
    // Gleiche Falle wie beim PROBE_SCRIPT: kein Unit-Test fuehrt das JS
    // aus, ein gebrochenes Literal stirbt erst im Browser.
    for (number, line) in TEXT_PROBE_SCRIPT.lines().enumerate() {
        let code = line.split("//").next().unwrap_or(line);
        assert_eq!(
            code.matches('\'').count() % 2,
            0,
            "Zeile {}: unpaarige Anfuehrungszeichen — {line}",
            number + 1
        );
    }
}

fn text_kandidat(id: &str, test_id: &str, class: &str) -> TextCandidate {
    TextCandidate {
        tag: "div".into(),
        id: id.into(),
        test_id: test_id.into(),
        role: String::new(),
        class: class.into(),
        parents: String::new(),
        len: 200,
        own_text: 180,
        kids: 0,
        text: "Antwort".into(),
    }
}

/// Rangfolge wie bei Bedienelementen: `data-testid` vor `id` vor Klasse.
#[test]
fn text_selector_bevorzugt_das_haltbarste_merkmal() {
    assert_eq!(
        text_selector_for(&text_kandidat("x", "answer", "prose")),
        Some("[data-testid='answer']".to_string())
    );
    assert_eq!(
        text_selector_for(&text_kandidat("", "", "prose dark")),
        Some("div.prose".to_string())
    );
    assert_eq!(text_selector_for(&text_kandidat("", "", "")), None);
}

/// Durchnummerierte Antworten: die exakte `id` traefe nur die erste,
/// deshalb der Praefix. Perplexity vergibt `markdown-content-0`, `-1`, …
#[test]
fn durchnummerierte_id_wird_zum_praefix_selektor() {
    assert_eq!(
        text_selector_for(&text_kandidat("markdown-content-0", "", "")),
        Some("[id^='markdown-content-']".to_string())
    );
    // Ohne Zahlenendung bleibt es bei der exakten id.
    assert_eq!(
        text_selector_for(&text_kandidat("haupttext", "", "")),
        Some("#haupttext".to_string())
    );
}

/// Utility-Klassen (Tailwind) taugen nicht als Anker — sie tragen
/// Doppelpunkte, Klammern und Schraegstriche und wechseln mit jedem Theme.
#[test]
fn utility_klassen_werden_uebersprungen() {
    assert_eq!(
        text_selector_for(&text_kandidat(
            "",
            "",
            "md:flex hover:bg-soft w-1/2 antwort"
        )),
        Some("div.antwort".to_string())
    );
}

#[test]
fn test_empty_webview_response_returns_error() {
    let mut driver = crate::mock_page::MockPageDriver::new(crate::mock_page::MockPageState::new());
    let result = probe(&mut driver);
    assert!(
        result.is_err(),
        "probe sollte bei leerer Webview-Antwort einen Fehler liefern, bekam aber: {result:?}"
    );
}

#[test]
fn probe_faehrt_ueber_den_page_driver() {
    // Beweist die Verdrahtung ohne Browser: der Mock liefert die Rohdaten,
    // die Deutung passiert in Rust.
    let dom = serde_json::json!([
        {"tag": "button", "aria_label": "Antwort stoppen", "visible": true},
        {"tag": "div", "contenteditable": true, "visible": true}
    ]);
    let state = crate::mock_page::MockPageState::new().on_eval(PROBE_SCRIPT, dom);
    let mut driver = crate::mock_page::MockPageDriver::new(state);
    let found = probe(&mut driver).expect("probe");
    let keys: Vec<&str> = found.iter().map(|p| p.selector_key).collect();
    assert!(keys.contains(&"stop_button"), "{keys:?}");
    assert!(keys.contains(&"composer"), "{keys:?}");
}

// ── Gegenprobe gegen die gepflegten Selektordateien ──────────────────
//
// Der eigentliche Pruefstein: eine Regel, die zufaellig auf perplexity
// passt und bei den sieben eingetragenen Brains danebengreift, ist keine
// Regel. `selectors/*.json` ist die Referenz — dort steht, welche
// Beschriftungen die Oberflaechen wirklich tragen.
//
// Grenze dieses Tests, ehrlich benannt: er misst das WORTSCHATZ-Problem
// (findet die Regel den Knopf an seiner echten Beschriftung?), nicht das
// lebende DOM. Ein Selektor ohne jede Beschriftung — `button[type=submit]`,
// `a[href='/']`, `button:has(svg)` — ist hier grundsaetzlich nicht
// entscheidbar und wird deshalb ausgeklammert statt als Treffer gezaehlt.

/// Baut aus einem gepflegten Selektor den Kandidaten, den er meint.
/// `None`, wenn der Selektor keinerlei Beschriftung traegt.
fn candidate_from_selector(selector: &str) -> Option<Candidate> {
    let tag = selector
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect::<String>();
    let tag = if tag.is_empty() { "button".into() } else { tag };
    let mut c = Candidate {
        tag,
        visible: true,
        ..Default::default()
    };
    // Wert zwischen den Anfuehrungszeichen nach einem Attributnamen.
    let value_after = |needle: &str| -> Option<String> {
        let rest = selector.split_once(needle)?.1;
        let quote = rest.chars().find(|c| *c == '\'' || *c == '"')?;
        let rest = rest.split_once(quote)?.1;
        Some(rest.split(quote).next()?.to_string())
    };
    if let Some(v) = value_after("data-testid") {
        c.test_id = v;
    }
    if let Some(v) = value_after("aria-label") {
        c.aria_label = v;
    }
    if let Some(v) = value_after(":has-text(") {
        c.text = v;
    }
    if let Some(v) = selector.split_once("text=") {
        if !v.0.ends_with("has-") {
            c.text = v.1.to_string();
        }
    }
    if let Some(v) = selector.split_once('#') {
        c.id =
            v.1.chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_')
                .collect();
    }
    if selector.contains("contenteditable") {
        c.contenteditable = true;
    }
    if selector.contains("textarea") {
        c.tag = "textarea".into();
    }
    let labelled =
        !c.test_id.is_empty() || !c.aria_label.is_empty() || !c.text.is_empty() || !c.id.is_empty();
    if labelled || c.contenteditable || c.tag == "textarea" {
        Some(c)
    } else {
        None
    }
}

fn selector_files() -> Vec<(String, serde_json::Value)> {
    // The selector assets belong to webagent-core; ask that crate for the
    // path instead of deriving it from this crate's manifest directory.
    let dir = webagent_core::config::selectors_dir();
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).expect("selectors/ muss existieren") {
        let path = entry.expect("Eintrag").path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let body = std::fs::read_to_string(&path).expect("lesbar");
        out.push((name, serde_json::from_str(&body).expect("gueltiges JSON")));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[test]
fn gegenprobe_trifft_die_gepflegten_selektoren() {
    // Fuer jeden Selektorschluessel, fuer den es eine Regel gibt: erkennt
    // die Analyse das gemeinte Element an seiner echten Beschriftung?
    let interesting = [
        "composer",
        "send_button",
        "stop_button",
        "new_chat_button",
        "reasoning_toggle",
        "web_search_toggle",
        "temporary_chat_button",
    ];
    let mut misses: Vec<String> = Vec::new();
    for (brain, sel) in selector_files() {
        for key in interesting {
            let Some(list) = sel.get(key).and_then(|v| v.as_array()) else {
                continue;
            };
            let candidates: Vec<Candidate> = list
                .iter()
                .filter_map(|v| v.as_str())
                .filter_map(candidate_from_selector)
                .collect();
            if candidates.is_empty() {
                // Nur beschriftungslose Selektoren — nicht entscheidbar.
                continue;
            }
            // Jeden Kandidaten EINZELN pruefen waere zu streng: die Listen
            // sind Fallback-Ketten, in denen absichtlich auch grobe
            // Eintraege stehen. Es genuegt, dass die Analyse den Knopf an
            // IRGENDEINER seiner gepflegten Beschriftungen erkennt.
            let found = candidates.iter().any(|c| {
                classify(std::slice::from_ref(c))
                    .iter()
                    .any(|p| p.selector_key == key)
            });
            if !found {
                misses.push(format!("{brain}/{key}"));
            }
        }
    }
    // Bekannte, benannte Luecken statt einer geschoenten Zahl. Wer eine
    // Regel schaerft, muss diese Liste kuerzen — nicht verlaengern.
    let known: &[&str] = &[
        // deepseek beschriftet den Websuche-Knopf nur mit „Search". Ein
        // Muster auf das blosse Wort wuerde bei allen anderen Brains das
        // Suchfeld der Seitenleiste treffen — ein falscher Vorschlag ist
        // schlimmer als ein fehlender, also bleibt die Luecke stehen.
        "deepseek/web_search_toggle",
    ];
    let unexpected: Vec<&String> = misses
        .iter()
        .filter(|m| !known.contains(&m.as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "Analyse verfehlt gepflegte Selektoren: {unexpected:?}"
    );
}

#[test]
fn gegenprobe_schlaegt_nichts_falsches_vor() {
    // Die gefaehrlichere Haelfte: ein falscher Vorschlag verdrahtet
    // stillschweigend das falsche Element. Geprueft wird, dass ein
    // gepflegter Selektor NICHT einer fremden Faehigkeit zugeordnet wird.
    let mut wrong: Vec<String> = Vec::new();
    for (brain, sel) in selector_files() {
        let Some(obj) = sel.as_object() else { continue };
        for (key, list) in obj {
            let Some(list) = list.as_array() else {
                continue;
            };
            for raw in list.iter().filter_map(|v| v.as_str()) {
                let Some(c) = candidate_from_selector(raw) else {
                    continue;
                };
                for p in classify(std::slice::from_ref(&c)) {
                    // Composer-Vorschlag auf einem Textfeld ist richtig,
                    // egal unter welchem Schluessel es steht.
                    if p.selector_key == "composer" {
                        continue;
                    }
                    if p.selector_key != key.as_str() {
                        wrong.push(format!("{brain}/{key}: '{raw}' -> {}", p.selector_key));
                    }
                }
            }
        }
    }
    // Erwartete, harmlose Ueberschneidungen: `login_indicator` und
    // `login_button` zeigen bewusst auf dieselben Elemente wie composer
    // bzw. der Anmeldeknopf — das sind Zeiger, keine eigenen Knoepfe.
    // `file_upload_button` ist der Mistral-spezifische zweite Menü-Schritt
    // (Plus-Knopf -> "Upload files"), der dieselbe `attach_button`-
    // Faehigkeit bedient und daher als dessen Name klassifiziert wird.
    // T-938: `focus_*` sind Diagnose-Merkmale der Fokus-Falle, die bewusst
    // die gleichen Elemente wie login/consent/send benennen — sie werden
    // vom Klassifizierer daher denselben Faehigkeiten zugeordnet.
    let benign = |s: &String| {
        s.contains("/login_indicator")
                || s.contains("/login_button")
                || s.contains("/reasoning_effort_menu")
                || s.contains("/reasoning_effort_option")
                // T-968: der Aufwand-Trigger sitzt im Modellmenue und wird
                // deshalb vom Klassifizierer als `model_menu` gelesen; er
                // gehoert aber zur selben Faehigkeit `reasoning_effort`.
                || s.contains("/effort_submenu")
                || s.contains("/model_menu")
                || s.contains("/mode_option")
                || s.contains("/file_upload_button")
                || s.contains("/focus_")
    };
    let real: Vec<&String> = wrong.iter().filter(|s| !benign(s)).collect();
    assert!(real.is_empty(), "falsche Zuordnungen: {real:#?}");
}

fn proposal() -> Proposal {
    Proposal {
        capability_key: "reasoning_toggle",
        selector_key: "reasoning_toggle",
        selector: "[data-testid='think']".into(),
        confidence: 95,
        disabled: false,
        evidence: "data-testid=think".into(),
    }
}

#[test]
fn proposal_from_nimmt_den_gewinner_nicht_den_ersten_eintrag() {
    let cap = webagent_core::capability::CATALOG
        .iter()
        .find(|c| c.key == "reasoning_toggle")
        .expect("capability");
    let p = proposal_from(cap, "[data-testid='think']");
    assert_eq!(p.capability_key, "reasoning_toggle");
    assert_eq!(p.selector_key, "reasoning_toggle");
    assert_eq!(p.selector, "[data-testid='think']");
    assert_eq!(p.confidence, 100);
    assert!(p.evidence.contains("[data-testid='think']"));
}

/// Baut den Mock so, wie `verify` fragt: Zustandsauslese als Antwortfolge,
/// Klick als Festwert.
fn mock(states: Vec<&str>, click: bool) -> crate::mock_page::MockPageDriver {
    let sels = vec![proposal().selector];
    let state_expr = crate::browser::js::toggle_state_expr_for(&sels);
    let click_expr = crate::browser::js::click_toggle_expr_for(&sels);
    let state = crate::mock_page::MockPageState::new()
        .on_eval_seq(
            state_expr,
            states.into_iter().map(|s| serde_json::json!(s)).collect(),
        )
        .on_eval(click_expr, serde_json::json!(click));
    crate::mock_page::MockPageDriver::new(state)
}

#[test]
fn verify_belegt_zustandswechsel_und_raeumt_auf() {
    // vorher / nachher / nach dem Rueckklick wieder wie vorher.
    let mut driver = mock(
        vec![
            "aria-pressed=false|",
            "aria-pressed=true|",
            "aria-pressed=false|",
        ],
        true,
    );
    let verdict = verify(&mut driver, &proposal()).expect("verify");
    assert!(verdict.proven);
    assert_eq!(verdict.restored, Some(true));
    assert_ne!(verdict.before, verdict.after);
}

#[test]
fn verify_faehrt_echten_mausklick_wenn_synthetisch_ohne_wechsel() {
    // Perplexitys Modellmenue lauscht auf pointerdown: der synthetische
    // `element.click()` kommt an, aendert aber nichts. Erst der echte
    // Mausklick an den Koordinaten oeffnet es (data-state=open) — und
    // der Rueckweg nimmt dieselbe Strasse.
    let sels = vec![proposal().selector];
    let state_expr = crate::browser::js::toggle_state_expr_for(&sels);
    let click_expr = crate::browser::js::click_toggle_expr_for(&sels);
    let point_expr = crate::browser::js::js_scan(
            &crate::browser::js::js_selectors(&sels),
            "var el=Q(S[i]);if(el){var t=el.closest('button,[role=button],[role=switch],[role=checkbox],[class*=button],[class*=btn]')||el;var r=t.getBoundingClientRect();if(r.width>0&&r.height>0)return {x:r.left+r.width/2,y:r.top+r.height/2};}",
            "null",
        );
    let state = crate::mock_page::MockPageState::new()
        .on_eval_seq(
            state_expr,
            [
                "aria-pressed=false|",
                "aria-pressed=false|",
                "aria-pressed=true|",
                "aria-pressed=false|",
            ]
            .into_iter()
            .map(|s| serde_json::json!(s))
            .collect(),
        )
        .on_eval(click_expr, serde_json::json!(true))
        .on_eval(point_expr, serde_json::json!({"x": 100.0, "y": 50.0}));
    let mut driver = crate::mock_page::MockPageDriver::new(state);
    let verdict = verify(&mut driver, &proposal()).expect("verify");
    assert!(verdict.proven, "{verdict:?}");
    assert_eq!(verdict.restored, Some(true));
    assert!(
        verdict.note.contains("echtem Mausklick"),
        "{}",
        verdict.note
    );
}

#[test]
fn verify_ohne_wechsel_ist_kein_fehler() {
    // deepseeks mode_switch: die Segmente tragen keine Auswahlmarkierung.
    // Der Klick kommt an, der Zustand bleibt — das ist ein sauberes
    // Ergebnis (proven=false), kein Err.
    let mut driver = mock(vec!["|seg"], true);
    let verdict = verify(&mut driver, &proposal()).expect("verify darf hier nicht scheitern");
    assert!(!verdict.proven);
    assert_eq!(verdict.restored, None);
    assert_eq!(verdict.before, verdict.after);
    assert!(verdict.note.contains("unveraendert"), "{}", verdict.note);
}

#[test]
fn verify_meldet_misslungenen_rueckweg() {
    // Der dritte Wert bleibt beim geaenderten Zustand: der Rueckklick hat
    // nicht zurueckgeschaltet. Belegt ist die Faehigkeit trotzdem — aber
    // die Nebenwirkung muss sichtbar sein.
    let mut driver = mock(
        vec![
            "aria-pressed=false|",
            "aria-pressed=true|",
            "aria-pressed=true|",
        ],
        true,
    );
    let verdict = verify(&mut driver, &proposal()).expect("verify");
    assert!(verdict.proven);
    assert_eq!(verdict.restored, Some(false));
    assert!(
        verdict.note.contains("Rueckweg misslungen"),
        "{}",
        verdict.note
    );
}

#[test]
fn verify_meldet_nicht_anklickbaren_selektor() {
    let mut driver = mock(vec!["aria-pressed=false|"], false);
    let verdict = verify(&mut driver, &proposal()).expect("verify");
    assert!(!verdict.proven);
    assert!(
        verdict.note.contains("nicht anklickbar"),
        "{}",
        verdict.note
    );
}

#[test]
fn verify_nutzt_dieselbe_zustandsauslese_wie_der_toggle_pfad() {
    // Der Kern der Extraktion: haette verify eine eigene Kopie des JS,
    // wuerde dieser Vergleich auseinanderlaufen — und ein Fix am einen
    // Pfad am anderen vorbei.
    let sels = vec!["[data-testid='think']".to_string()];
    let expr = crate::browser::js::toggle_state_expr_for(&sels);
    assert!(expr.contains("closest("), "{expr}");
    assert!(expr.contains("data-"), "{expr}");
    assert!(crate::browser::js::click_toggle_expr_for(&sels).contains("t.click()"));
}

fn at(tag: &str, x: i32, y: i32, w: i32, h: i32) -> Candidate {
    Candidate {
        tag: tag.into(),
        x,
        y,
        w,
        h,
        visible: true,
        ..Default::default()
    }
}

/// Der Stop-Knopf erscheint waehrend der Generierung und verschwindet
/// danach — das ist seine zeitliche Signatur auf Icon-only-Oberflaechen.
#[test]
fn stop_diff_findet_das_verschwundene_element() {
    let during = vec![at("div", 10, 20, 30, 40), at("button", 5, 5, 20, 20)];
    // Der Button bleibt, das div verschwindet (der Stop-Knopf).
    let after = vec![at("button", 5, 5, 20, 20)];
    let found = stop_diff_candidates(&during, &after);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].x, found[0].y), (10, 20));
}

/// Bleibt alles gleich, ist nichts ein Kandidat — sonst meldete der
/// Vergleich bei jeder ruhigen Seite den halben DOM als „Stop".
#[test]
fn stop_diff_ignoriert_bleibende_elemente() {
    let both = vec![at("button", 5, 5, 20, 20)];
    let found = stop_diff_candidates(&both, &both);
    assert!(found.is_empty());
}

/// Gleiche Stelle, geaenderte Klasse/Beschriftung: manche Oberflaechen
/// benutzen EIN Element, das zwischen „senden" und „stoppen" wechselt.
#[test]
fn stop_diff_erkennt_die_verwandlung() {
    let mut during = at("button", 5, 5, 20, 20);
    during.class = "btn-send".into();
    let mut after = at("button", 5, 5, 20, 20);
    after.class = "btn-stop".into();
    let found = stop_diff_candidates(&[during], &[after]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].class, "btn-send");
}

/// Unsichtbare Elemente sind Rauschen und niemals Kandidaten — der
/// Zwei-Abzug soll den Stop-Knopf finden, nicht verstecktes DOM.
#[test]
fn stop_diff_ignoriert_unsichtbare() {
    let mut during = at("div", 10, 20, 30, 40);
    during.visible = false;
    let found = stop_diff_candidates(&[during], &[]);
    assert!(found.is_empty());
}

/// Ein reines Icon-`div` ohne jede Beschriftung (deepseek) wird ueber seine
/// Klasse gefunden — der einzige Anker, der dort bleibt.
#[test]
fn selector_for_faellt_auf_class_zurueck() {
    let c = Candidate {
        tag: "div".into(),
        class: "d4910adc".into(),
        visible: true,
        ..Default::default()
    };
    let (sel, conf, ev) = selector_for(&c).expect("class muss einen Selektor liefern");
    assert_eq!(sel, "[class*='d4910adc' i]");
    assert_eq!(ev, "class=d4910adc");
    assert!(conf < 50, "class ist der unbeständigste Anker: {conf}");
}

/// Ein Tooltip ist eine absichtliche Beschriftung und schlaegt die blosse
/// CSS-Klasse — beide aber erst, wenn text/id/aria-label leer sind.
#[test]
fn selector_for_nutzt_title_vor_class_aber_nach_aria_label() {
    let title_only = Candidate {
        tag: "button".into(),
        title: "Antwort stoppen".into(),
        visible: true,
        ..Default::default()
    };
    let (sel, conf, _) = selector_for(&title_only).unwrap();
    assert_eq!(sel, "[title*='Antwort stoppen' i]");
    assert!((45..50).contains(&conf), "{conf}");

    // Aria-label gewinnt: es ist stabiler als der Tooltip.
    let both = Candidate {
        tag: "button".into(),
        aria_label: "Stop".into(),
        title: "Antwort stoppen".into(),
        visible: true,
        ..Default::default()
    };
    let (sel, _, _) = selector_for(&both).unwrap();
    assert!(sel.contains("aria-label"), "{sel}");
}

/// Ein Platzhalter ist eine bewusste Beschriftung: er gewinnt gegen die
/// blosse Klassenkette (deepseek: Composer `placeholder='Message DeepSeek'`
/// gegen verfallende Hash-Klassen).
#[test]
fn selector_for_nutzt_placeholder_vor_klassen() {
    let c = Candidate {
        tag: "textarea".into(),
        placeholder: "Message DeepSeek".into(),
        class: "d96f2d2a _27c9245 ds-scroll-area".into(),
        visible: true,
        ..Default::default()
    };
    let (sel, conf, ev) = selector_for(&c).expect("placeholder muss einen Selektor liefern");
    assert_eq!(sel, "textarea[placeholder*='Message DeepSeek' i]");
    assert_eq!(ev, "placeholder=Message DeepSeek");
    assert!(
        (55..65).contains(&conf),
        "Placeholder ist ein starker Anker: {conf}"
    );
}

/// role-qualifizierter Text gewinnt gegen die Klassenkette (deepseek:
/// Segmente mit role=radio und Klartext). Der Selektor ist sichtbar — er
/// wurde nur nicht gebildet.
#[test]
fn selector_for_nutzt_role_text_vor_klassen() {
    let c = Candidate {
        tag: "div".into(),
        role: "radio".into(),
        text: "Instant".into(),
        class: "d4910adc".into(),
        visible: true,
        ..Default::default()
    };
    let (sel, conf, ev) = selector_for(&c).expect("role+text muss einen Selektor liefern");
    assert_eq!(sel, "[role='radio']:has-text('Instant')");
    assert_eq!(ev, "role=radio text=Instant");
    assert!(
        (50..60).contains(&conf),
        "role+text ist praeziser als nackter Text: {conf}"
    );
}

/// role ohne Text ist kein Selektor — ein blosser `[role=radio]` traefe
/// alle Segmente auf einmal. Dann gilt weiterhin die Klassenkette.
#[test]
fn selector_for_role_ohne_text_faellt_auf_klassen() {
    let c = Candidate {
        tag: "div".into(),
        role: "radio".into(),
        class: "d4910adc".into(),
        visible: true,
        ..Default::default()
    };
    let (sel, _, ev) = selector_for(&c).expect("class muss tragen");
    assert_eq!(sel, "[class*='d4910adc' i]");
    assert_eq!(ev, "class=d4910adc");
}

/// Ein deaktivierter Knopf ist ein Hinweis, kein Abfall: der Vorschlag
/// traegt den Zustand mit, statt das Element zu verschweigen (deepseek:
/// Send-Button traegt bei leerem Composer `ds-button--disabled`).
#[test]
fn deaktivierter_knopf_wird_nicht_verworfen_und_traegt_den_zustand() {
    let mut c = button("Nachricht senden");
    c.disabled = true;
    let found = classify(&[c]);
    let send = found
        .iter()
        .find(|p| p.selector_key == "send_button")
        .expect("deaktivierter Send-Button bleibt ein Fund");
    assert!(send.disabled, "{send:?}");
}

/// Ein aktiver Knopf bleibt ein aktiver Vorschlag — die Unterscheidung
/// ist der Sinn des Zustands.
#[test]
fn aktiver_knopf_traegt_disabled_false() {
    let found = classify(&[button("Nachricht senden")]);
    let send = found
        .iter()
        .find(|p| p.selector_key == "send_button")
        .expect("Send-Button");
    assert!(!send.disabled, "{send:?}");
}

// ── Sichere Serialisierung von Selektor-/Eingabewert-Inhalten in JS ───
//
// `selector_for` kann Beschriftungen (aria-label, Text, Klasse, ...)
// woertlich in den Selektor uebernehmen. Enthaelt eine Beschriftung
// Anfuehrungszeichen oder Backslashes, darf der daraus gebaute Selektor
// beim Umbau in JS (`crate::browser::js::js_selectors`, das intern
// `serde_json::to_string` nutzt) nicht aus seinem String-Literal
// ausbrechen koennen. Die folgenden Tests belegen das doppelt: der
// erzeugte Ausdruck enthaelt den GESAMTEN Selektor als EIN sicher
// escaptes JSON-Literal, und die betroffenen Funktionen (`verify`,
// `click_point_of`) laufen damit fehlerfrei durch statt an einer
// gebrochenen JS-Syntax zu scheitern.

#[test]
fn verify_mit_javascript_sonderzeichen_im_selektor_bleibt_sicher() {
    let gefaehrlich = Proposal {
        selector: r#"button[aria-label*='x\'; alert(1); "y' i]"#.to_string(),
        ..proposal()
    };
    let sels = vec![gefaehrlich.selector.clone()];
    let state_expr = crate::browser::js::toggle_state_expr_for(&sels);
    let click_expr = crate::browser::js::click_toggle_expr_for(&sels);
    let expected_literal = serde_json::to_string(&gefaehrlich.selector).unwrap();
    assert!(state_expr.contains(&expected_literal), "{state_expr}");
    assert!(click_expr.contains(&expected_literal), "{click_expr}");

    let state = crate::mock_page::MockPageState::new()
        .on_eval(state_expr, serde_json::json!("|"))
        .on_eval(click_expr, serde_json::json!(false));
    let mut driver = crate::mock_page::MockPageDriver::new(state);
    let verdict = verify(&mut driver, &gefaehrlich)
        .expect("verify darf an Sonderzeichen im Selektor nicht scheitern");
    assert!(!verdict.proven);
    assert!(
        verdict.note.contains("nicht anklickbar"),
        "{}",
        verdict.note
    );
}

#[test]
fn click_point_of_mit_javascript_sonderzeichen_im_selektor_bleibt_sicher() {
    let sels = vec![r#"button[aria-label*='x\'; alert(1); "y' i]"#.to_string()];
    let point_expr = crate::browser::js::js_scan(
            &crate::browser::js::js_selectors(&sels),
            "var el=Q(S[i]);if(el){var t=el.closest('button,[role=button],[role=switch],[role=checkbox],[class*=button],[class*=btn]')||el;var r=t.getBoundingClientRect();if(r.width>0&&r.height>0)return {x:r.left+r.width/2,y:r.top+r.height/2};}",
            "null",
        );
    let expected_literal = serde_json::to_string(&sels[0]).unwrap();
    assert!(point_expr.contains(&expected_literal), "{point_expr}");

    let state = crate::mock_page::MockPageState::new()
        .on_eval(point_expr, serde_json::json!({"x": 12.0, "y": 34.0}));
    let mut driver = crate::mock_page::MockPageDriver::new(state);
    let point = click_point_of(&mut driver, &sels);
    assert_eq!(point, Some((12.0, 34.0)));
}

#[test]
fn probe_liefert_bei_sonderzeichen_im_aria_label_einen_sicher_serialisierbaren_selektor() {
    // Ende-zu-Ende: eine reale Beschriftung mit Anfuehrungszeichen darf
    // den von `probe` gelieferten Selektor nicht in einen Selektor
    // verwandeln, der beim Umbau in JS aus seinem String-Literal
    // ausbrechen koennte.
    let dom = serde_json::json!([
        {"tag": "button", "aria_label": "Roger's \"Chat\" stoppen", "visible": true}
    ]);
    let state = crate::mock_page::MockPageState::new().on_eval(PROBE_SCRIPT, dom);
    let mut driver = crate::mock_page::MockPageDriver::new(state);
    let found = probe(&mut driver).expect("probe");
    let stop = found
        .iter()
        .find(|p| p.selector_key == "stop_button")
        .expect("stop_button muss trotz Anfuehrungszeichen im Label gefunden werden");

    let sels = vec![stop.selector.clone()];
    let state_expr = crate::browser::js::toggle_state_expr_for(&sels);
    let expected_literal = serde_json::to_string(&stop.selector).unwrap();
    assert!(
        state_expr.contains(&expected_literal),
        "Selektor mit Anfuehrungszeichen muss als EIN sicheres JSON-Literal landen: {state_expr}"
    );
}
