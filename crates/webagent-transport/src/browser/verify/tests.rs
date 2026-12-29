//! Unit tests for capability verify (T-1036 moved from verify.rs).

use super::*;
use crate::browser::selectors::Selectors;
use crate::mock_page::{MockPageDriver, MockPageState};
use serde_json::json;
use webagent_core::capability_proof::{Measurement, ProofOutcome};

const PROBE: &str =
    "webagent capability probe test-stamp — zaehle langsam von 1 bis 100, je Zahl eine Zeile.";

struct ModelFixture {
    current: String,
    initial: String,
    options: Vec<String>,
    calls: Vec<String>,
    ignore_switch: bool,
    fail_restore: bool,
    fail_after_change: bool,
    drift_on_list: bool,
    report_noop: bool,
    exact: bool,
}

impl ModelFixture {
    fn new(options: &[&str]) -> Self {
        Self {
            current: "Model A".into(),
            initial: "Model A".into(),
            options: options.iter().map(|s| (*s).into()).collect(),
            calls: Vec::new(),
            ignore_switch: false,
            fail_restore: false,
            fail_after_change: false,
            drift_on_list: false,
            report_noop: false,
            exact: false,
        }
    }
}

impl ModelMenuProbe for ModelFixture {
    fn selected(&self) -> String {
        self.current.clone()
    }
    fn options(&mut self) -> Result<Vec<String>, String> {
        if self.drift_on_list {
            self.current = "Model B".into();
        }
        Ok(self.options.clone())
    }
    fn select(&mut self, model: &str) -> Result<String, String> {
        self.calls.push(model.into());
        if self.fail_restore && model == "Model A" {
            return Err("restore failed".into());
        }
        if !self.ignore_switch {
            self.current = model.into();
        }
        if self.report_noop && model != "Model A" {
            return Ok(format!("{model} (bereits aktiv, kein Wechsel noetig)"));
        }
        if self.fail_after_change && model != "Model A" {
            return Err("late failure".into());
        }
        // The click's return value deliberately claims success even when
        // ignore_switch is set; only the independent read may prove it.
        Ok(model.into())
    }

    // ID-Pfad: nutzt die gleichen Labels mit Hang-IDs, wenn `exact` an.
    fn selected_id(&mut self) -> Result<Option<(String, String)>, String> {
        if !self.exact {
            return Ok(None);
        }
        Ok(Some((self.current.clone(), format!("id-{}", self.current))))
    }
    fn options_exact(&mut self) -> Result<Option<Vec<(String, String)>>, String> {
        if !self.exact {
            return Ok(None);
        }
        Ok(Some(
            self.options
                .iter()
                .map(|s| (s.clone(), format!("id-{s}")))
                .collect(),
        ))
    }
    fn select_exact(&mut self, id: &str) -> Result<String, String> {
        let label = id.trim_start_matches("id-").to_string();
        self.calls.push(id.into());
        // Ruecksetzen auf die Ausgangslage schlaegt bewusst fehl.
        if self.fail_restore && label == self.initial {
            return Err("restore failed".into());
        }
        if !self.ignore_switch {
            self.current = label.clone();
        }
        Ok(label)
    }
}

#[test]
fn model_roundtrip_requires_selected_model_and_restore() {
    let mut menu = ModelFixture::new(&["Model A", "Model B"]);
    let m = model_roundtrip(&mut menu);
    assert!(m.proven, "{m:?}");
    assert_eq!(m.before, "Model A");
    assert_eq!(m.after, "Model B");
    assert_eq!(m.restored, Some(true));
    assert_eq!(menu.calls, ["Model B", "Model A"]);
}

#[test]
fn model_roundtrip_ignores_click_success_without_selection_change() {
    let mut menu = ModelFixture::new(&["Model A", "Model B"]);
    menu.ignore_switch = true;
    let m = model_roundtrip(&mut menu);
    assert!(!m.proven);
    assert_eq!(m.before, m.after);
    assert_eq!(menu.calls, ["Model B"]);
}

#[test]
fn model_roundtrip_rejects_missing_alternative_or_unknown_current_model() {
    for options in [&["Model A"][..], &["Model B", "Model C"][..], &[][..]] {
        let mut menu = ModelFixture::new(options);
        assert!(!model_roundtrip(&mut menu).proven);
        assert!(menu.calls.is_empty());
    }
}

#[test]
fn model_roundtrip_restore_failure_is_not_passed() {
    let mut menu = ModelFixture::new(&["Model A", "Model B"]);
    menu.fail_restore = true;
    let m = model_roundtrip(&mut menu);
    assert!(!m.proven);
    assert_eq!(m.after, "Model B");
    assert_eq!(m.restored, Some(false));
}

#[test]
fn model_roundtrip_restores_after_selection_error_with_side_effect() {
    let mut menu = ModelFixture::new(&["Model A", "Model B"]);
    menu.fail_after_change = true;
    let m = model_roundtrip(&mut menu);
    assert!(!m.proven);
    assert_eq!(m.restored, Some(true));
    assert_eq!(menu.calls, ["Model B", "Model A"]);
}

#[test]
fn model_roundtrip_does_not_attempt_ambiguous_substring_pairs() {
    for original in ["Pro", "Pro Max"] {
        let mut menu = ModelFixture::new(&["Pro", "Pro Max"]);
        menu.current = original.into();
        assert!(!model_roundtrip(&mut menu).proven);
        assert!(
            menu.calls.is_empty(),
            "substring no-op could prevent restore"
        );
        assert_eq!(menu.current, original);
    }
}

#[test]
fn model_roundtrip_rejects_drift_during_listing() {
    let mut menu = ModelFixture::new(&["Model A", "Model B"]);
    menu.drift_on_list = true;
    assert!(!model_roundtrip(&mut menu).proven);
    assert!(menu.calls.is_empty());
}

#[test]
fn model_roundtrip_checks_all_options_for_substring_ambiguity() {
    let mut menu = ModelFixture::new(&["Pro Max", "Pro", "Lite"]);
    menu.current = "Pro".into();
    assert!(!model_roundtrip(&mut menu).proven);
    assert!(menu.calls.is_empty());
    assert_eq!(menu.current, "Pro");
}

#[test]
fn model_roundtrip_already_active_response_cannot_prove_switch() {
    let mut menu = ModelFixture::new(&["Model A", "Model B"]);
    menu.report_noop = true;
    let m = model_roundtrip(&mut menu);
    assert!(!m.proven);
    assert_eq!(m.restored, Some(true));
}

/// T-968: der Aufwand steht im Ganzlabel des Modell-triggers ("Schnell
/// Hoch"), die Optionen kommen aus dem Live-DOM. Die Fixture bildet genau
/// diese Trennung nach: `select` darf luegen, `selected` entscheidet.
struct EffortFixture {
    label: String,
    options: Vec<String>,
    calls: Vec<String>,
    ignore_switch: bool,
    fail_restore: bool,
    fail_after_change: bool,
    fail_options: bool,
    report_noop: bool,
}

impl EffortFixture {
    fn new() -> Self {
        Self {
            label: "Schnell Hoch".into(),
            options: vec!["Standard".into(), "Hoch".into()],
            calls: Vec::new(),
            ignore_switch: false,
            fail_restore: false,
            fail_after_change: false,
            fail_options: false,
            report_noop: false,
        }
    }
}

impl EffortMenuProbe for EffortFixture {
    fn selected(&self) -> String {
        self.label.clone()
    }
    fn options(&mut self) -> Result<Vec<String>, String> {
        if self.fail_options {
            return Err("DOM nicht geoeffnet".into());
        }
        Ok(self.options.clone())
    }
    fn select(&mut self, value: &str) -> Result<String, String> {
        self.calls.push(value.into());
        // Der Rueckweg zielt immer auf den Ausgangswert "Hoch".
        if self.fail_restore && value == "Hoch" {
            return Err("restore failed".into());
        }
        if !self.ignore_switch {
            self.label = format!("Schnell {value}");
        }
        if self.fail_after_change && value != "Hoch" {
            return Err("late failure".into());
        }
        if self.report_noop && value != "Hoch" {
            return Ok(format!("{value} (bereits aktiv, kein Wechsel noetig)"));
        }
        Ok(value.into())
    }
}

#[test]
fn effort_from_label_nimmt_den_laengsten_treffer() {
    let options = vec!["Hoch".into(), "Sehr Hoch".into()];
    assert_eq!(
        effort_from_label("Schnell Sehr Hoch", &options).as_deref(),
        Some("Sehr Hoch")
    );
    assert_eq!(
        effort_from_label("Schnell Hoch", &options).as_deref(),
        Some("Hoch")
    );
    assert_eq!(effort_from_label("Schnell", &options), None);
}

#[test]
fn effort_roundtrip_waehlt_alternative_und_restoriert() {
    let mut fixture = EffortFixture::new();
    let m = effort_roundtrip(&mut fixture);
    assert!(m.proven, "{m:?}");
    assert_eq!(m.before, "Schnell Hoch");
    assert_eq!(m.after, "Schnell Standard");
    assert_eq!(m.restored, Some(true));
    assert_eq!(fixture.calls, ["Standard", "Hoch"]);
    assert!(m.note.contains("Wechsel=true, Rueckweg=true"), "{m:?}");
}

#[test]
fn effort_roundtrip_verwirft_erfolgsmeldung_ohne_wechsel() {
    let mut fixture = EffortFixture::new();
    fixture.ignore_switch = true;
    let m = effort_roundtrip(&mut fixture);
    assert!(!m.proven);
    assert_eq!(m.before, m.after);
    assert_eq!(fixture.calls, ["Standard"], "kein Rueckweg noetig");
}

#[test]
fn effort_roundtrip_erkennt_fehlgeschlagenen_rueckweg() {
    let mut fixture = EffortFixture::new();
    fixture.fail_restore = true;
    let m = effort_roundtrip(&mut fixture);
    assert!(!m.proven);
    assert_eq!(m.after, "Schnell Standard");
    assert_eq!(m.restored, Some(false));
    assert!(m.note.contains("Wiederherstellungsfehler"), "{m:?}");
}

#[test]
fn effort_roundtrip_verlangt_optionen_alternative_und_lesbaren_trigger() {
    for mutate in [
        |f: &mut EffortFixture| f.options = vec!["Hoch".into()],
        |f: &mut EffortFixture| f.fail_options = true,
        |f: &mut EffortFixture| f.label = "Schnell".into(),
    ] {
        let mut fixture = EffortFixture::new();
        mutate(&mut fixture);
        let m = effort_roundtrip(&mut fixture);
        assert!(!m.proven, "{m:?}");
        assert!(fixture.calls.is_empty(), "kein Klick ohne Belegbasis");
    }
}

#[test]
fn effort_roundtrip_restoriert_nach_auswahlfehler_mit_seiteneffekt() {
    let mut fixture = EffortFixture::new();
    fixture.fail_after_change = true;
    let m = effort_roundtrip(&mut fixture);
    assert!(!m.proven);
    assert_eq!(m.restored, Some(true));
    assert_eq!(fixture.calls, ["Standard", "Hoch"]);
}

#[test]
fn effort_roundtrip_lehnt_noop_antwort_ab() {
    let mut fixture = EffortFixture::new();
    fixture.report_noop = true;
    let m = effort_roundtrip(&mut fixture);
    assert!(!m.proven);
    assert_eq!(m.restored, Some(true));
}

#[test]
fn model_roundtrip_exact_resolves_ambiguous_substring_pairs() {
    // GLM-5.3 vs GLM-5.3-Flash: im Label-Pfad unloesbar, im ID-Pfad
    // eindeutig ueber unterschiedliche IDs.
    let mut menu = ModelFixture::new(&["GLM-5.3-Flash", "GLM-5.3"]);
    menu.current = "GLM-5.3".into();
    menu.exact = true;
    let m = model_roundtrip(&mut menu);
    assert!(m.proven, "{m:?}");
    assert_eq!(m.after, "GLM-5.3-Flash");
    assert_eq!(m.restored, Some(true));
    assert_eq!(menu.calls, ["id-GLM-5.3-Flash", "id-GLM-5.3"]);
}

#[test]
fn model_roundtrip_exact_needs_two_distinct_ids() {
    let mut menu = ModelFixture::new(&["Model A", "Model B"]);
    menu.exact = true;
    menu.options.clear();
    menu.options.push("Model A".into());
    let m = model_roundtrip(&mut menu);
    assert!(!m.proven);
    assert!(menu.calls.is_empty());
}

#[test]
fn model_roundtrip_exact_ignores_click_without_id_change() {
    let mut menu = ModelFixture::new(&["GLM-5.3-Flash", "GLM-5.3"]);
    menu.current = "GLM-5.3".into();
    menu.initial = "GLM-5.3".into();
    menu.exact = true;
    menu.ignore_switch = true;
    let m = model_roundtrip(&mut menu);
    assert!(!m.proven, "{m:?}");
    assert!(m.after.contains("GLM-5.3"), "after={}", m.after);
    assert!(m.after.contains("ID wechselte nicht"), "after={}", m.after);
    assert_eq!(menu.calls, ["id-GLM-5.3-Flash"]);
}

#[test]
fn model_roundtrip_exact_restore_failure_is_not_passed() {
    let mut menu = ModelFixture::new(&["GLM-5.3-Flash", "GLM-5.3"]);
    menu.current = "GLM-5.3".into();
    menu.initial = "GLM-5.3".into();
    menu.exact = true;
    menu.fail_restore = true;
    let m = model_roundtrip(&mut menu);
    assert!(!m.proven);
    assert_eq!(m.after, "GLM-5.3-Flash");
    assert_eq!(m.restored, Some(false));
}

fn cap(key: &str) -> &'static Capability {
    webagent_core::capability::capability(key).expect("im Katalog")
}

fn backend_for(brain_id: &str, state: MockPageState) -> WebBrainBackend {
    let backend = WebBrainBackend::from_config(brain_id).expect("Brain-Konfiguration");
    backend.attach_page_driver(Box::new(MockPageDriver::new(state)));
    backend
}

fn qwen_with(state: MockPageState) -> WebBrainBackend {
    backend_for("qwen", state)
}

fn backend_with_selectors(
    brain_id: &str,
    selectors: Value,
    state: MockPageState,
) -> WebBrainBackend {
    let mut backend = backend_for(brain_id, state);
    backend.selectors = Selectors::from_value(selectors);
    backend
}

/// Baut den Zustand, der `session_state` zu `Ready` macht: Eval-Alive und
/// ein sichtbarer `login_indicator`.
fn ready_state(sel: &Selectors) -> MockPageState {
    let login = js::js_scan(
            &js::js_selectors(&sel.list("login_indicator")),
            "var el=Q(S[i]);if(el){var r=el.getBoundingClientRect();if(r.width>0&&r.height>0)return true;}",
            "false",
        );
    MockPageState::new()
        .on_eval("1", json!(1))
        .on_eval(login, json!(true))
}

fn composer_coords_expr(sel: &Selectors) -> String {
    // Sync mit coord_body in composer.rs (T-936): Rueckgabe enthaelt jetzt
    // w, h, clamp, i neben x/y; der Mock liefert x/y (note_composer_metrics
    // ignoriert fehlende Exoten via None).
    js::js_scan(
            &sel.js("composer", &[]),
            "var el=Q(S[i]);if(el){var r=el.getBoundingClientRect();if(r.width>0&&r.height>0){var top=Math.max(r.top,0),bot=Math.min(r.bottom,window.innerHeight||r.bottom),left=Math.max(r.left,0),right=Math.min(r.right,window.innerWidth||r.right);var clamp=(bot-top<1||right-left<1);if(clamp){top=Math.min(Math.max((r.top+r.bottom)/2,2),(window.innerHeight||600)-2);left=Math.min(Math.max((r.left+r.right)/2,2),(window.innerWidth||800)-2);return {x:left,y:top,w:r.width,h:r.height,clamp:clamp,i:i};}return {x:(left+right)/2,y:(top+bot)/2,w:r.width,h:r.height,clamp:clamp,i:i};}}",
            "null",
        )
}

fn composer_set_expr(sel: &Selectors, text: &str) -> String {
    let t = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
    js::js_scan(
            &sel.js("composer", &[]),
            &format!(
                "var el=Q(S[i]);if(el){{var cur=('value' in el)?(el.value||''):(el.textContent||'');if(cur.trim().length===0){{if('value' in el){{el.value={t};}}else{{el.textContent={t};}}el.dispatchEvent(new InputEvent('input',{{bubbles:true}}));}}return true;}}"
            ),
            "false",
        )
}

/// Der `composer_matches_text`-Ausdruck (ganzer Editorinhalt, nur Leerraum
/// normalisiert), den `send_generic`, `send_gemini` und `send_qwen` seit
/// T-939 als Fill-Nachweis und Consumed-Check evaluieren. Muss im Mock
/// registriert sein, seit die Send-Pfade den Inhalt nicht mehr nur ueber den
/// Fill-Rueckgabewert annehmen.
fn composer_matches_text_expr(sel: &Selectors, text: &str) -> String {
    let expected = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let expected = serde_json::to_string(&expected).unwrap_or_else(|_| "\"\"".into());
    js::js_scan(
            &sel.js("composer", &[]),
            &format!(
                "var el=Q(S[i]);if(el){{var r=el.getBoundingClientRect();if(r.width>0&&r.height>0){{var v=('value' in el)?(el.value||''):(el.innerText||el.textContent||'');if(v.replace(/\\s+/g,' ').trim()==={expected})return true;}}}}"
            ),
            "false",
        )
}

/// Der `composer_char_count`-Ausdruck (Zeichenzahl des Composerinhalts), den
/// `ensure_composer_full` (T-943) nach dem Fuellen gegen die gewuenschte
/// Textlaenge prueft. Muss im Mock den echten Text liefern, sonst schlaegt
/// die Vollstaendigkeitspruefung faelschlich als "gekuerzt" an.
fn composer_char_count_expr(sel: &Selectors) -> String {
    js::js_scan(
        &sel.js("composer", &[]),
        "var el=Q(S[i]);if(el){var r=el.getBoundingClientRect();if(r.width>0&&r.height>0){if(el.isContentEditable||'value' in el){var n=(el.value!==undefined?el.value:(el.innerText||'')).length;if(n>0)return n;}}}",
        "0",
    )
}

fn click_first_expr(sel: &Selectors, key: &str) -> String {
    js::js_scan(
        &js::js_selectors(&sel.list(key)),
        "var el=Q(S[i]);if(el){el.click();return true;}",
        "false",
    )
}

fn assistant_count_expr(sel: &Selectors) -> String {
    js::js_scan(
        &sel.js("assistant_message", &["div.prose"]),
        "var n=QA(S[i]).length;if(n>0)return n;",
        "0",
    )
}

fn gen(count: i32, text: &str, stop: bool) -> Value {
    json!({"count": count, "text": text, "stop": stop})
}

fn probe_expr(sel: &Selectors) -> String {
    let assistant_js = sel.js("assistant_message", &["div.prose"]);
    let stop_js = WebBrainBackend::js_selectors(&sel.list("stop_button"));
    WebBrainBackend::probe_generation_js(&assistant_js, &stop_js, "[]", -1)
}

fn fallback_expr(sel: &Selectors, needs: &[&str]) -> String {
    super::fallback_expr_for(sel, needs)
}

fn labeled_expr() -> String {
    js::js_scan(
        &js::js_selectors(&[
            "body [aria-label]".to_string(),
            "body [role=button]".to_string(),
            "body button".to_string(),
            "body [role=menuitem]".to_string(),
        ]),
        "var n=QA(S[i]).length;if(n>0)return n;",
        "0",
    )
}

/// Eine Sitzung belegt drei Fähigkeiten: new_chat (URL-Wechsel),
/// chat (Dreier-ODER) und stop_generation (Stop sichtbar → Klick → weg).
#[test]
fn eine_sitzung_belegt_new_chat_chat_und_stop() {
    let sel = backend_for("qwen", MockPageState::new()).selectors.clone();
    let mut state = ready_state(&sel);
    state = state
        // D-2: Liveness-Ping vor der Navigation. Ein Mock ohne diese Antwort
        // gilt als eingefrorener Renderer — dann navigiert der Browser nicht
        // (und der new_chat-Beleg waere nicht mehr messbar).
        .on_eval("1+1", json!(2))
        .on_eval(composer_coords_expr(&sel), json!({"x": 10.0, "y": 12.0}))
        .on_eval(composer_set_expr(&sel, PROBE), json!(true))
        .on_eval(composer_matches_text_expr(&sel, PROBE), json!(true))
        .on_eval(
            composer_char_count_expr(&sel),
            json!(PROBE.chars().count() as u64),
        )
        .on_eval(click_first_expr(&sel, "send_button"), json!(true))
        .on_eval(click_first_expr(&sel, "stop_button"), json!(true))
        // Drei Werte: der erste geht an die Hygiene-Pruefung (leerer Thread
        // → kein Klick), der zweite ist die Baseline vor dem Senden, der
        // dritte belegt das Absenden.
        .on_eval_seq(
            assistant_count_expr(&sel),
            vec![json!(0), json!(0), json!(1)],
        )
        .on_eval(
            fallback_expr(&sel, cap("chat").needs),
            json!({"i": 0, "v": "button[aria-label*='Send' i]"}),
        )
        .on_eval(
            fallback_expr(&sel, cap("new_chat").needs),
            json!({"i": 0, "v": "button[aria-label*='New chat' i]"}),
        )
        .on_eval(
            fallback_expr(&sel, cap("stop_generation").needs),
            json!({"i": 0, "v": "button[aria-label*='stoppen' i]"}),
        )
        .on_eval_seq(
            probe_expr(&sel),
            vec![
                gen(0, "", false),
                gen(1, "1\n2", false),
                gen(1, "1\n2", true),
                gen(1, "1\n2", false),
            ],
        );
    let mut backend = qwen_with(state);
    let results = verify_capabilities(
        &mut backend,
        false,
        &[cap("new_chat"), cap("chat"), cap("stop_generation")],
        PROBE,
        5.0,
    );

    assert_eq!(results.len(), 3, "drei Belege aus einem Lauf");
    let by = |k: &str| {
        results
            .iter()
            .find(|r| r.measurement.capability_key == k)
            .unwrap_or_else(|| panic!("kein Beleg für {k}: {results:?}"))
    };
    let nc = by("new_chat");
    assert!(nc.measurement.proven, "new_chat: {nc:?}");
    assert_eq!(nc.outcome, ProofOutcome::Passed);
    assert!(nc.measurement.after.contains("://"), "URL-Wechsel belegt");
    let ch = by("chat");
    assert!(ch.measurement.proven, "chat: {ch:?}");
    assert_eq!(ch.outcome, ProofOutcome::Passed);
    assert_eq!(
        ch.measurement.winning_selector.as_deref(),
        Some("button[aria-label*='Send' i]")
    );
    let st = by("stop_generation");
    assert!(st.measurement.proven, "stop_generation: {st:?}");
    assert_eq!(st.outcome, ProofOutcome::Passed);
    assert!(st.measurement.note.contains("Stop"));
}

/// `new_chat` hat zwei unabhängige Kriterien. Der URL-Zweig trägt bei den
/// meisten Brains, der Verlaufs-Zweig ist für die, die beim neuen Chat auf
/// derselben URL bleiben (gemini: `/app`).
#[test]
fn new_chat_belegt_auch_ohne_url_wechsel() {
    // Nur URL: klassischer Fall.
    let (o, n) = new_chat_outcome(true, 1, 1);
    assert_eq!(o, ProofOutcome::Passed);
    assert_eq!(n, "URL-Wechsel");

    // Nur Verlauf geleert: gemini-Fall — muss ebenfalls belegen, und das
    // evidence muss sagen, welches Kriterium getragen hat.
    let (o, n) = new_chat_outcome(false, 2, 0);
    assert_eq!(o, ProofOutcome::Passed);
    assert!(n.contains("Verlauf geleert"), "{n}");
    assert!(n.contains("URL unveraendert"), "{n}");

    // Beides: darf nicht als „nur URL" verbucht werden.
    let (o, n) = new_chat_outcome(true, 3, 0);
    assert_eq!(o, ProofOutcome::Passed);
    assert!(
        n.contains("URL-Wechsel") && n.contains("Verlauf geleert"),
        "{n}"
    );

    // Nichts von beidem: Failed.
    let (o, n) = new_chat_outcome(false, 2, 2);
    assert_eq!(o, ProofOutcome::Failed);
    assert!(n.contains("kein Beleg"), "{n}");
}

/// Ein ohnehin leerer Verlauf darf NICHT als „geleert" durchgehen — sonst
/// belegt jeder wirkungslose Klick die Fähigkeit. Das ist dieselbe
/// Trivialerfüllung, die der Round-Trip an anderer Stelle ausschließt.
#[test]
fn leerer_verlauf_ist_kein_geleerter_verlauf() {
    let (o, n) = new_chat_outcome(false, 0, 0);
    assert_eq!(o, ProofOutcome::Failed, "0 -> 0 ist kein Beleg: {n}");
}

/// Stop ist im Angebot, wird aber nie sichtbar: ehrliches Failed (toter
/// Selektor), nicht Unreachable — die Fähigkeit war ansprechbar.
#[test]
fn stop_nie_sichtbar_ist_failed() {
    let sel = backend_for("qwen", MockPageState::new()).selectors.clone();
    let mut state = ready_state(&sel);
    state = state
        .on_eval(composer_coords_expr(&sel), json!({"x": 10.0, "y": 12.0}))
        .on_eval(composer_set_expr(&sel, PROBE), json!(true))
        .on_eval(composer_matches_text_expr(&sel, PROBE), json!(true))
        .on_eval(
            composer_char_count_expr(&sel),
            json!(PROBE.chars().count() as u64),
        )
        .on_eval(click_first_expr(&sel, "send_button"), json!(true))
        // Drei Werte: der erste geht an die Hygiene-Pruefung (leerer Thread
        // → kein Klick), der zweite ist die Baseline vor dem Senden, der
        // dritte belegt das Absenden.
        .on_eval_seq(
            assistant_count_expr(&sel),
            vec![json!(0), json!(0), json!(1)],
        )
        .on_eval(
            fallback_expr(&sel, cap("chat").needs),
            json!({"i": 0, "v": "b"}),
        )
        .on_eval(
            fallback_expr(&sel, cap("stop_generation").needs),
            json!({"i": 0, "v": "button[aria-label*='stoppen' i]"}),
        )
        .on_eval_seq(
            probe_expr(&sel),
            vec![gen(0, "", false), gen(1, "1\n2", false)],
        );
    let mut backend = qwen_with(state);
    let results = verify_capabilities(
        &mut backend,
        false,
        &[cap("chat"), cap("stop_generation")],
        PROBE,
        5.0,
    );

    assert_eq!(results.len(), 2);
    let st = results
        .iter()
        .find(|r| r.measurement.capability_key == "stop_generation")
        .unwrap();
    assert_eq!(st.outcome, ProofOutcome::Failed);
    assert!(!st.measurement.proven);
    assert!(st.measurement.note.contains("nie sichtbar"));
    let ch = results
        .iter()
        .find(|r| r.measurement.capability_key == "chat")
        .unwrap();
    assert!(ch.measurement.proven, "chat läuft trotzdem: {ch:?}");
}

/// Stop ist sichtbar, aber der Klick kommt nicht an (unregistrierter
/// Mock-Klick): Unreachable, kein Failed — die Fähigkeit war nie im Spiel.
#[test]
fn stop_klick_kommt_nicht_an_ist_unreachable() {
    let sel = backend_for("qwen", MockPageState::new()).selectors.clone();
    let mut state = ready_state(&sel);
    state = state
        .on_eval(composer_coords_expr(&sel), json!({"x": 10.0, "y": 12.0}))
        .on_eval(composer_set_expr(&sel, PROBE), json!(true))
        .on_eval(composer_matches_text_expr(&sel, PROBE), json!(true))
        .on_eval(
            composer_char_count_expr(&sel),
            json!(PROBE.chars().count() as u64),
        )
        .on_eval(click_first_expr(&sel, "send_button"), json!(true))
        // Drei Werte: der erste geht an die Hygiene-Pruefung (leerer Thread
        // → kein Klick), der zweite ist die Baseline vor dem Senden, der
        // dritte belegt das Absenden.
        .on_eval_seq(
            assistant_count_expr(&sel),
            vec![json!(0), json!(0), json!(1)],
        )
        .on_eval(
            fallback_expr(&sel, cap("chat").needs),
            json!({"i": 0, "v": "b"}),
        )
        .on_eval(
            fallback_expr(&sel, cap("stop_generation").needs),
            json!({"i": 0, "v": "button[aria-label*='stoppen' i]"}),
        )
        // Stop bleibt sichtbar, aber `click_first` ist nicht registriert → false.
        .on_eval_seq(
            probe_expr(&sel),
            vec![gen(0, "", false), gen(1, "1\n2", true)],
        );
    let mut backend = qwen_with(state);
    let results = verify_capabilities(
        &mut backend,
        false,
        &[cap("chat"), cap("stop_generation")],
        PROBE,
        5.0,
    );

    let st = results
        .iter()
        .find(|r| r.measurement.capability_key == "stop_generation")
        .unwrap();
    assert_eq!(st.outcome, ProofOutcome::Unreachable);
    assert!(st.measurement.note.contains("Klick kam nicht an"));
    let ch = results
        .iter()
        .find(|r| r.measurement.capability_key == "chat")
        .unwrap();
    assert!(ch.measurement.proven);
}

/// Stop ist sichtbar und geklickt, bleibt aber sichtbar (Klick wirkungslos):
/// Unreachable — die Wirkung ist nicht belegbar.
#[test]
fn stop_klick_ohne_wirkung_ist_unreachable() {
    let sel = backend_for("qwen", MockPageState::new()).selectors.clone();
    let mut state = ready_state(&sel);
    state = state
        .on_eval(composer_coords_expr(&sel), json!({"x": 10.0, "y": 12.0}))
        .on_eval(composer_set_expr(&sel, PROBE), json!(true))
        .on_eval(composer_matches_text_expr(&sel, PROBE), json!(true))
        .on_eval(
            composer_char_count_expr(&sel),
            json!(PROBE.chars().count() as u64),
        )
        .on_eval(click_first_expr(&sel, "send_button"), json!(true))
        .on_eval(click_first_expr(&sel, "stop_button"), json!(true))
        // Drei Werte: der erste geht an die Hygiene-Pruefung (leerer Thread
        // → kein Klick), der zweite ist die Baseline vor dem Senden, der
        // dritte belegt das Absenden.
        .on_eval_seq(
            assistant_count_expr(&sel),
            vec![json!(0), json!(0), json!(1)],
        )
        .on_eval(
            fallback_expr(&sel, cap("chat").needs),
            json!({"i": 0, "v": "b"}),
        )
        .on_eval(
            fallback_expr(&sel, cap("stop_generation").needs),
            json!({"i": 0, "v": "button[aria-label*='stoppen' i]"}),
        )
        // Stop bleibt ewig sichtbar → nie `gone`, nie eingefroren.
        .on_eval_seq(
            probe_expr(&sel),
            vec![gen(0, "", false), gen(1, "1\n2", true)],
        );
    let mut backend = qwen_with(state);
    let results = verify_capabilities(
        &mut backend,
        false,
        &[cap("chat"), cap("stop_generation")],
        PROBE,
        5.0,
    );

    let st = results
        .iter()
        .find(|r| r.measurement.capability_key == "stop_generation")
        .unwrap();
    assert_eq!(st.outcome, ProofOutcome::Unreachable);
    assert!(st.measurement.note.contains("ohne belegbare Wirkung"));
}

/// Das Absenden scheitert: chat ist ein ehrliches Failed (der Beweis — kein
/// Absende-Signal — fehlt), nicht ein Unreachable.
#[test]
fn sendefehler_ist_chat_failed() {
    let sel = backend_for("qwen", MockPageState::new()).selectors.clone();
    let mut state = ready_state(&sel);
    state = state
        .on_eval(composer_coords_expr(&sel), json!({"x": 10.0, "y": 12.0}))
        .on_eval(composer_set_expr(&sel, PROBE), json!(true))
        .on_eval(composer_matches_text_expr(&sel, PROBE), json!(true))
        .on_eval(
            composer_char_count_expr(&sel),
            json!(PROBE.chars().count() as u64),
        )
        .on_eval(click_first_expr(&sel, "send_button"), json!(true))
        // Zaehler waechst nie → verify_submitted scheitert 4×, dann Fehler.
        .on_eval(assistant_count_expr(&sel), json!(0))
        .on_eval(
            fallback_expr(&sel, cap("chat").needs),
            json!({"i": 0, "v": "b"}),
        );
    let mut backend = qwen_with(state);
    let results = verify_capabilities(&mut backend, false, &[cap("chat")], PROBE, 5.0);

    assert_eq!(results.len(), 1);
    let r = &results[0];
    assert_eq!(r.measurement.capability_key, "chat");
    assert_eq!(r.outcome, ProofOutcome::Failed);
    assert!(!r.measurement.proven);
    assert!(
        r.measurement.note.contains("Absenden fehlgeschlagen"),
        "{:?}",
        r.measurement.note
    );
}

/// Fehlt ein `needs`-Selektor (new_chat_button), bleibt die Fähigkeit eine
/// Quest — kein erfundener Beleg, kein Eintrag (§13).
#[test]
fn new_chat_ohne_selektor_bleibt_quest() {
    let sel = json!({
        "login_indicator": ["textarea"],
    });
    let mut backend = backend_with_selectors(
        "qwen",
        sel,
        ready_state(&Selectors::from_value(
            json!({"login_indicator": ["textarea"]}),
        )),
    );
    let results = verify_capabilities(&mut backend, false, &[cap("new_chat")], PROBE, 0.5);
    assert!(results.is_empty(), "Quest ist kein Eintrag: {results:?}");
}

/// `reasoning_effort` ohne konfigurierten `reasoning_effort_path` bleibt
/// ehrlich eine Quest — Pfade sind Nacharbeit (§13).
#[test]
fn reasoning_effort_ohne_pfad_bleibt_quest() {
    let sel = json!({
        "login_indicator": ["textarea"],
        "reasoning_effort_menu": ["[aria-label='Denkstufe']"],
    });
    let state = ready_state(&Selectors::from_value(sel.clone()));
    let mut backend = backend_with_selectors("qwen", sel, state);
    let results = verify_capabilities(&mut backend, false, &[cap("reasoning_effort")], PROBE, 0.5);
    assert!(results.is_empty(), "Quest ist kein Eintrag: {results:?}");
}

/// RoundTrip (Toggle): `operations::verify_surface` mit aufgelöstem Gewinner
/// belegt Zustandswechsel + Rückweg, und der Gewinner landet im Record.
#[test]
fn roundtrip_toggle_belegt_wechsel_mit_gewinner() {
    let winner = "button[aria-label='DeepThink' i]";
    let sel = json!({
        "login_indicator": ["textarea"],
        "reasoning_toggle": [winner],
    });
    let state_expr = js::toggle_state_expr_for(&[winner.to_string()]);
    let click_expr = js::click_toggle_expr_for(&[winner.to_string()]);
    let fallback = fallback_expr(
        &Selectors::from_value(sel.clone()),
        cap("reasoning_toggle").needs,
    );
    let mut state = ready_state(&Selectors::from_value(sel.clone()));
    state = state
        .on_eval(labeled_expr(), json!(5))
        .on_eval(fallback, json!({"i": 0, "v": winner}))
        .on_eval_seq(state_expr, vec![json!("off"), json!("on"), json!("off")])
        .on_eval(click_expr, json!(true));
    let mut backend = backend_with_selectors("qwen", sel, state);
    let results = verify_capabilities(&mut backend, false, &[cap("reasoning_toggle")], PROBE, 0.5);

    assert_eq!(results.len(), 1);
    let r = &results[0];
    assert!(r.measurement.proven, "{:?}", r.measurement);
    assert_eq!(r.outcome, ProofOutcome::Passed);
    assert_eq!(r.measurement.restored, Some(true));
    assert_eq!(r.measurement.before, "off");
    assert_eq!(r.measurement.after, "on");
    assert_eq!(r.measurement.winning_selector.as_deref(), Some(winner));
}

/// Ausgeloggte Sitzung: alle Fähigkeiten Unreachable `logged_out` mit dem
/// festen Vokabular, kein erfundener Beleg und kein zweiter Lauf.
#[test]
fn ausgeloggt_ist_unreachable_logged_out() {
    let sel = json!({
        "login_button": ["button:text('Log in')"],
    });
    let login_btn = js::js_scan(
            &js::js_selectors(&["button:text('Log in')".to_string()]),
            "var el=Q(S[i]);if(el){var r=el.getBoundingClientRect();if(r.width>0&&r.height>0)return true;}",
            "false",
        );
    let state = MockPageState::new()
        .on_eval("1", json!(1))
        .on_eval(login_btn, json!(true));
    let mut backend = backend_with_selectors("qwen", sel, state);
    let results = verify_capabilities(
        &mut backend,
        false,
        &[cap("chat"), cap("new_chat")],
        PROBE,
        0.5,
    );
    assert_eq!(results.len(), 2);
    for r in &results {
        assert_eq!(r.outcome, ProofOutcome::Unreachable);
        assert_eq!(r.measurement.note, "logged_out");
        assert!(!r.measurement.proven);
    }
}

#[test]
fn ziele_leer_ist_ganzer_katalog() {
    let (targets, warnings) = resolve_verify_targets(&[]).expect("leer ist ok");
    assert!(warnings.is_empty());
    assert_eq!(targets.len(), webagent_core::capability::CATALOG.len());
    assert_eq!(targets.first().unwrap().key, "chat");
}

#[test]
fn stop_generation_zieht_chat_und_new_chat_mit() {
    let (targets, warnings) = resolve_verify_targets(&["stop_generation".to_string()]).expect("ok");
    assert!(warnings.is_empty());
    let keys: Vec<&str> = targets.iter().map(|c| c.key).collect();
    assert_eq!(keys, vec!["chat", "new_chat", "stop_generation"]);
}

#[test]
fn dedup_und_katalogreihenfolge() {
    let (targets, warnings) = resolve_verify_targets(&[
        "new_chat".to_string(),
        "chat".to_string(),
        "chat".to_string(),
        "stop_generation".to_string(),
    ])
    .expect("ok");
    assert!(warnings.is_empty());
    let keys: Vec<&str> = targets.iter().map(|c| c.key).collect();
    assert_eq!(keys, vec!["chat", "new_chat", "stop_generation"]);
}

#[test]
fn unbekannter_key_ist_fehlermit_gueltigen() {
    let err = resolve_verify_targets(&["kaefer".to_string()]).unwrap_err();
    assert!(err.starts_with("unbekannte Faehigkeit 'kaefer'"));
    assert!(err.contains("chat"));
    assert!(err.contains("projects"));
}

#[test]
fn nicht_fahrbare_werden_uebersprungen() {
    let (targets, warnings) = resolve_verify_targets(&["deep_research".to_string()]).expect("ok");
    assert!(targets.is_empty());
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].starts_with("deep_research"));
}

#[test]
fn records_sind_1zu1_inklusive_unreachable() {
    use std::time::Instant;
    let m = Measurement {
        capability_key: "chat".to_string(),
        before: "a".to_string(),
        after: "b".to_string(),
        proven: true,
        restored: Some(true),
        note: "ok".to_string(),
        winning_selector: None,
    };
    let result = VerifyResult::new(m, ProofOutcome::Passed, 42, Instant::now());
    let records = verify_records("qwen", &[result]);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].brain_id, "qwen");
    assert_eq!(records[0].capability, "chat");
    assert_eq!(records[0].outcome, ProofOutcome::Passed);
    assert_eq!(records[0].selector_hash, 42);
}

// ---- T-948: Preflight vor dem Senden --------------------------------

/// Sichtbarkeits-Ausdruck exakt wie `operations::any_visible`.
fn visible_expr(sel: &Selectors, key: &str) -> String {
    js::js_scan(
            &js::js_selectors(&sel.list(key)),
            "var el=Q(S[i]);if(el){var r=el.getBoundingClientRect();if(r.width>0&&r.height>0)return true;}",
            "false",
        )
}

/// Klick-Ausdruck des Dialog-Schliessers exakt wie
/// `operations::dialog_dismiss_exprs` (T-949).
fn consent_click_expr(sel: &Selectors) -> String {
    js::js_scan(
        &js::js_selectors(&sel.list("dialog_dismiss_button")),
        "var el=Q(S[i]);if(el){el.click();return true;}",
        "false",
    )
}

/// DoD T-948: der gemessene „Vibe Nutzungsbedingungen"-Dialog fuehrt zu
/// einem benannten Fehler, bevor irgendetwas in den Composer geschrieben
/// wird. Der Zustimmungsknopf wird nicht einmal anvisiert.
#[test]
fn mistral_terms_dialog_bricht_vor_dem_senden_ab() {
    let sel = backend_for("mistral", MockPageState::new())
        .selectors
        .clone();
    let terms = visible_expr(&sel, "terms_consent_dialog");
    let login = visible_expr(&sel, "login_button");
    let consent_click = consent_click_expr(&sel);
    let state = MockPageState::new()
        .on_eval("1", json!(1))
        .on_eval(terms, json!(true))
        .on_eval(login, json!(false))
        .on_eval(consent_click.clone(), json!(true));
    let mut backend = backend_for("mistral", state.clone());

    let error = backend.send(PROBE).expect_err("Dialog darf nicht senden");
    assert!(
        error.contains(operations::TERMS_CONSENT_REQUIRED_MARKER),
        "{error}"
    );
    assert_eq!(state.insert_text_calls(), 0, "kein Prompt geschrieben");
    assert_eq!(state.press_key_calls(), 0, "kein Enter gedrueckt");
    assert_eq!(
        state.eval_count_for(&consent_click),
        0,
        "Zustimmungsknopf nie geklickt"
    );
}

/// DoD T-948: die abgemeldete Seite mit dem gemessenen „Anmelden"-Knopf
/// meldet `login_required` statt nach drei Zeitbudgets zu verstummen.
#[test]
fn mistral_anmelden_knopf_bricht_vor_dem_senden_ab() {
    let sel = backend_for("mistral", MockPageState::new())
        .selectors
        .clone();
    let state = MockPageState::new()
        .on_eval("1", json!(1))
        .on_eval(visible_expr(&sel, "terms_consent_dialog"), json!(false))
        .on_eval(visible_expr(&sel, "login_button"), json!(true));
    let mut backend = backend_for("mistral", state.clone());

    let error = backend
        .send(PROBE)
        .expect_err("abgemeldet darf nicht senden");
    assert!(error.contains(operations::LOGIN_REQUIRED_MARKER), "{error}");
    assert_eq!(state.insert_text_calls(), 0, "kein Prompt geschrieben");
    assert_eq!(state.press_key_calls(), 0, "kein Enter gedrueckt");
}

/// DoD T-948: der neue `login_indicator` ist nur im angemeldeten Zustand
/// sichtbar. Die abgemeldete Seite hat den Composer, aber keinen
/// Profil-Knopf — genau das war der alte Fehlbefund.
#[test]
fn mistral_login_indicator_trifft_nicht_die_abgemeldete_seite() {
    let sel = backend_for("mistral", MockPageState::new())
        .selectors
        .clone();
    let composer = visible_expr(&sel, "composer");
    let login = visible_expr(&sel, "login_button");
    let indicator = visible_expr(&sel, "login_indicator");

    let logged_out = MockPageState::new()
        .on_eval("1", json!(1))
        .on_eval(composer, json!(true))
        .on_eval(login.clone(), json!(true))
        .on_eval(indicator.clone(), json!(false));
    assert!(!backend_for("mistral", logged_out).is_logged_in());

    let logged_in = MockPageState::new()
        .on_eval("1", json!(1))
        .on_eval(login, json!(false))
        .on_eval(indicator, json!(true));
    assert!(backend_for("mistral", logged_in).is_logged_in());
}

/// T-948 non-goal: andere Brains behalten ihr weiches Login-Verhalten;
/// der Guard greift nur, wenn er in der Selektordatei deklariert ist.
#[test]
fn preflight_guard_ist_nur_fuer_deklarierte_brains_aktiv() {
    let sel = Selectors::from_value(json!({
        "login_button": ["button:text('Log in')"],
    }));
    let login = visible_expr(&sel, "login_button");
    let state = MockPageState::new().on_eval(login, json!(true));
    let mut driver = MockPageDriver::new(state);
    assert_eq!(operations::pre_send_block_reason(&mut driver, &sel), None);
}
