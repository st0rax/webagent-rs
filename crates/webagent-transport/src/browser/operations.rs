//! Freie Funktionen über ``PageDriver`` + ``Selectors`` — der Arbeitsteil der
//! Diagnose, ohne Backend-`&self`.
//!
//! Schritt 2 des Entkoppelns: `is_logged_in`, `any_visible`, `assistant_count`,
//! `is_cloudflare_blocked`, `get_conversation_ref` waren Methoden am
//! `WebBrainBackend`. Als freie Funktionen sind sie mit dem `MockPageDriver`
//! testbar — die Testlücke am Fundament schließt sich, statt nur eingestanden
//! zu werden.
//!
//! Schritt 4 (Familie „diagnose"): auch `live_diagnose` und
//! `live_diagnose_with_shot` laufen hier als freie Funktionen; das Backend
//! bleibt nur noch Hülle für den Browser-Lebenszyklus
//! (`start`/`ensure_ready`/`stop`).
//!
//! Jede Funktion bekommt das, was sie braucht, explizit: den Driver und die
//! Selektoren. Der Browser-Lebenszyklus (`start`/`stop`) bleibt beim Backend.

use std::time::{Duration, Instant};

use serde_json::Value;

use crate::browser::js;
use crate::browser::selectors::Selectors;
use crate::browser::LiveDiagnosis;
use crate::page_driver::PageDriver;
use webagent_core::brain::SessionState;

/// Rumpf der Sichtbarkeitsprüfung: das erste Element, das eine reale Fläche
/// hat, gewinnt.
const VISIBLE_BODY: &str =
    "var el=Q(S[i]);if(el){var r=el.getBoundingClientRect();if(r.width>0&&r.height>0)return true;}";

/// Ist mindestens ein Selektor aus der Liste im DOM sichtbar?
pub fn any_visible(driver: &mut dyn PageDriver, sel: &Selectors, key: &str) -> bool {
    let sels = sel.list(key);
    if sels.is_empty() {
        return false;
    }
    let expr = js::js_scan(&js::js_selectors(&sels), VISIBLE_BODY, "false");
    driver
        .evaluate(&expr)
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Ist der Brain angemeldet?
///
/// Ein sichtbarer Anmelden-Knopf schlaegt JEDEN positiven Indikator (siehe
/// Geschichte am 2026-07-28: geminis `login_indicator` war der Composer, den
/// auch die ausgeloggte Startseite zeigt). Ohne konfigurierten Indikator
/// Composer/New-Chat als grobe Naeherung.
pub fn is_logged_in(driver: &mut dyn PageDriver, sel: &Selectors) -> bool {
    // Ein sichtbarer Anmelden-Knopf schlaegt JEDEN positiven Indikator.
    // (Geschichte: geminis login_indicator war der Composer, den auch die
    // ausgeloggte Startseite zeigt - deshalb darf der Composer NIE als
    // Login-Beweis zaehlen, und ein sichtbarer login_button widerlegt alles.)
    if any_visible(driver, sel, "login_button") {
        return false;
    }
    let indicator = sel.list("login_indicator");
    if !indicator.is_empty() {
        return any_visible(driver, sel, "login_indicator");
    }
    // Ohne konfigurierten Indikator: Composer/New-Chat als grobe Naeherung.
    any_visible(driver, sel, "composer") || any_visible(driver, sel, "new_chat_button")
}

/// T-948: Stabiler Marker fuer eine abgemeldete Seite. Der Aufrufer bekommt
/// ihn statt eines 92-s-Timeouts, damit Fuellfehler und Anmeldebedarf nicht
/// denselben Fehlertext teilen.
pub const LOGIN_REQUIRED_MARKER: &str = "login_required";

/// T-948: Stabiler Marker fuer einen offenen Nutzungsbedingungen-Dialog.
/// Zustimmen bleibt dem Menschen vorbehalten; die Bridge bricht ab, statt
/// den Zustimmungsknopf zu klicken oder den Prompt in den blockierten
/// Composer zu schreiben.
pub const TERMS_CONSENT_REQUIRED_MARKER: &str = "terms_consent_required";

/// T-948: Vorab-Pruefung des Sendepfads (nur lesend).
///
/// Ein sichtbarer Nutzungsbedingungen-Dialog oder Anmeldeknopf wird VOR dem
/// Fuellen erkannt und als benannter Grund gemeldet. Damit andere Brains von
/// weichen Login-Zweifeln (T-946/T-953: Selektor-Drift, gerade noch ladende
/// Seite) nicht betroffen sind, schaltet allein das Brain den Guard ein, das
/// `send_preflight_guard` deklariert. Ein sichtbarer Anmeldeknopf schlaegt auch
/// hier jeden positiven Indikator — genau wie in `is_logged_in`.
pub(crate) fn pre_send_block_reason(
    driver: &mut dyn PageDriver,
    sel: &Selectors,
) -> Option<&'static str> {
    if sel.list("send_preflight_guard").is_empty() {
        return None;
    }
    if !sel.list("terms_consent_dialog").is_empty()
        && any_visible(driver, sel, "terms_consent_dialog")
    {
        return Some(TERMS_CONSENT_REQUIRED_MARKER);
    }
    if any_visible(driver, sel, "login_button") {
        return Some(LOGIN_REQUIRED_MARKER);
    }
    None
}

/// Anzahl der Assistenten-Nachrichten (robust über die Selektorliste).
pub fn assistant_count(driver: &mut dyn PageDriver, sel: &Selectors) -> i32 {
    let list = sel.js("assistant_message", &["div.prose"]);
    let expr = js::js_scan(&list, "var n=QA(S[i]).length;if(n>0)return n;", "0");
    driver
        .evaluate(&expr)
        .ok()
        .and_then(|v| v.as_i64())
        .unwrap_or(0) as i32
}

/// Ist mindestens ein Send-Button aus der Selektorliste sichtbar?
/// Prueft nur Sichtbarkeit (BoundingBox > 0), nicht disabled-Status.
pub fn send_button_visible(driver: &mut dyn PageDriver, sel: &Selectors) -> bool {
    let sels = sel.list("send_button");
    if sels.is_empty() {
        return false;
    }
    let expr = js::js_scan(&js::js_selectors(&sels), VISIBLE_BODY, "false");
    driver
        .evaluate(&expr)
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Ist der Send-Button deaktiviert? Prueft `disabled`, `aria-disabled`
/// und `pointer-events: none` am ersten sichtbaren Treffer.
/// Gibt `None` zurueck, wenn kein Send-Button konfiguriert oder gefunden wurde.
pub fn send_button_disabled(driver: &mut dyn PageDriver, sel: &Selectors) -> Option<bool> {
    let sels = sel.list("send_button");
    if sels.is_empty() {
        return None;
    }
    let expr = js::js_scan(
        &js::js_selectors(&sels),
        "var els=QA(S[i]);for(var k=0;k<els.length;k++){var el=els[k];var b=el.closest('button')||el;var r=b.getBoundingClientRect();if(r.width<=0||r.height<=0)continue;var st=window.getComputedStyle(b);if(st.display==='none'||st.visibility==='hidden')continue;return (b.disabled===true)||b.getAttribute('aria-disabled')==='true'||st.pointerEvents==='none';}",
        "null",
    );
    driver.evaluate(&expr).ok().and_then(|v| v.as_bool())
}

/// Cloudflare-Challenge-Erkennung: `__cf_chl` in der URL, oder ein
/// „Just a moment"-Titel (DE+EN). Geteilt zwischen Implementierung und Test —
/// der Mock-Driver matcht auf die EXAKTE Zeichenkette.
const CF_CHALLENGE_EXPR: &str = r#"(function(){var u=location.href||"";if(u.indexOf("__cf_chl")>=0)return true;var t=(document.title||"").toLowerCase();return t.indexOf("just a moment")>=0||t.indexOf("nur einen moment")>=0;})()"#;

/// Ist die Seite von Cloudflare blockiert (`__cf_chl`-URL oder Challenge-Titel)?
pub fn is_cloudflare_blocked(driver: &mut dyn PageDriver) -> bool {
    driver
        .evaluate(CF_CHALLENGE_EXPR)
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Aktuelle Konversations-URL als Referenz; `None` für leere/`about:blank`.
pub fn get_conversation_ref(driver: &mut dyn PageDriver) -> Option<String> {
    let url = driver.current_url().ok()?;
    let url = url.trim();
    if url.is_empty() || url == "about:blank" {
        None
    } else {
        Some(url.to_string())
    }
}

/// Live-Diagnose der offenen Seite (Selektoren + Cloudflare). Der
/// Browser-Lebenszyklus (`start`/`ensure_ready`/`stop`) liegt beim Backend;
/// hier wird nur der bereits gesicherte Zustand ausgelesen.
///
/// Im Nicht-Test-Build ungenutzt: die Backend-Methode `live_diagnose` ruft
/// ihren `_with_shot`-Zwilling auf, diese freie Variante ist der bequemere
/// Test-Einstieg und wird von den `MockPageDriver`-Tests genutzt.
#[allow(dead_code)]
pub(crate) fn live_diagnose(
    driver: &mut dyn PageDriver,
    sel: &Selectors,
    brain_id: &str,
    session_state: SessionState,
) -> Result<LiveDiagnosis, String> {
    live_diagnose_with_shot(driver, sel, brain_id, session_state, false).map(|(d, _)| d)
}

/// Wie [`live_diagnose`], zusätzlich optional ein Bildschirmfoto. Ein
/// Fehlschlag des Fotos darf die Diagnose nicht wegwerfen — der Zustand ist
/// die wichtigere Information.
pub(crate) fn live_diagnose_with_shot(
    driver: &mut dyn PageDriver,
    sel: &Selectors,
    brain_id: &str,
    session_state: SessionState,
    with_shot: bool,
) -> Result<(LiveDiagnosis, Option<Vec<u8>>), String> {
    let sb_visible = send_button_visible(driver, sel);
    let sb_disabled = send_button_disabled(driver, sel).unwrap_or(false);
    let diag = LiveDiagnosis {
        brain_id: brain_id.to_string(),
        url: get_conversation_ref(driver).unwrap_or_default(),
        cloudflare: is_cloudflare_blocked(driver),
        logged_in: is_logged_in(driver, sel),
        login_button_visible: any_visible(driver, sel, "login_button"),
        composer_found: any_visible(driver, sel, "composer"),
        send_button_visible: sb_visible,
        send_button_disabled: sb_disabled,
        send_button_clickable: sb_visible && !sb_disabled,
        assistant_count: assistant_count(driver, sel),
        session_state,
        email: None,
    };
    let shot = if with_shot {
        driver.capture_png().ok()
    } else {
        None
    };
    Ok((diag, shot))
}

/// Führt ein JS im Seitenkontext aus.
pub(crate) fn eval(driver: &mut dyn PageDriver, expr: &str) -> Result<Value, String> {
    driver.evaluate(expr).map_err(|e| e.to_string())
}

/// Wie [`eval`], aber `false` statt Fehler.
pub(crate) fn eval_bool(driver: &mut dyn PageDriver, expr: &str) -> bool {
    eval(driver, expr)
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Wie [`eval`], aber `0` statt Fehler.
pub(crate) fn eval_i64(driver: &mut dyn PageDriver, expr: &str) -> i64 {
    eval(driver, expr)
        .ok()
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
}

/// Klickt das erste sichtbare Element aus der Selektorliste.
pub(crate) fn click_first(driver: &mut dyn PageDriver, sel: &Selectors, key: &str) -> bool {
    let sels = sel.list(key);
    if sels.is_empty() {
        return false;
    }
    let expr = js::js_scan(
        &js::js_selectors(&sels),
        "var el=Q(S[i]);if(el){el.click();return true;}",
        "false",
    );
    eval_bool(driver, &expr)
}

/// Beschriftungen, die eine Zustimmung zu Bedingungen bedeuten. Ein
/// automatischer Klick darauf waere eine rechtliche Bindung (AGENTS.md,
/// Direktive 6). Die Liste ist die einzige Quelle fuer die Entscheidung in
/// `is_agreement_label` und den Test-Spiegel in `dismiss_consent_tests`.
///
/// Nicht enthalten: `ok` allein (mistral hat ein harmloses `button:has-text('OK')`)
/// und `necessary`/`only necessary` — die Nur-notwendige-Cookies-Auswahl ist
/// ausdruecklich erlaubt (T-949 non-goal).
const AGREEMENT_LABEL_WORDS: &[&str] = &[
    "accept",
    "agree",
    "i agree",
    "agree and continue",
    "akzeptier",
    "zustimm",
    "stimm",
    "einverstanden",
];

/// Ausnahmen, die vor der Zustimmungs-Pruefung greifen: Cookie-Ablehnung und
/// Nur-notwendige-Cookies sind datensparsam und ausdruecklich erlaubt
/// (T-949 non-goal). Enthaelt der Text z.B. `Accept only necessary cookies`
/// oder `Continue without accepting`, ist er KEINE Zustimmung zu Bedingungen.
const NON_AGREEMENT_MARKERS: &[&str] = &[
    "without accepting",
    "ohne zu akzeptieren",
    "necessary",
    "notwendig",
    "erforderlich",
    "essential",
    "reject",
    "ablehnen",
    "decline",
    "no thanks",
    "not now",
];

/// Erkennt Zustimmungs-Beschriftungen anhand der gemeinsamen Wortlisten.
fn is_agreement_label(label: &str) -> bool {
    let lowered = label.trim().to_lowercase();
    if NON_AGREEMENT_MARKERS
        .iter()
        .any(|marker| lowered.contains(*marker))
    {
        return false;
    }
    AGREEMENT_LABEL_WORDS
        .iter()
        .any(|word| lowered.contains(*word))
}

/// Rumpf der Beschriftungslese: geht vom Treffer zum klickbaren Vorfahren
/// (dasselbe Muster wie beim Zustandsauslesen in `js.rs`) und liefert dessen
/// Text. Leer, wenn kein Treffer existiert.
const DIALOG_LABEL_BODY: &str = "var el=Q(S[i]);if(el){var t=el.closest('button,[role=button]')||el;return ((t.innerText||t.textContent||'')+'').trim();}return '';";

/// Rumpf des Klicks auf den ersten Treffer der Dialog-Schliesser-Liste.
const DIALOG_CLICK_BODY: &str = "var el=Q(S[i]);if(el){el.click();return true;}";

/// Baut das Lese- und das Klick-Expression fuer `dialog_dismiss_button` aus
/// derselben Selektorliste, damit beide auf dasselbe Element wirken.
fn dialog_dismiss_exprs(sels: &[String]) -> (String, String) {
    let list = js::js_selectors(sels);
    (
        js::js_scan(&list, DIALOG_LABEL_BODY, "\"\""),
        js::js_scan(&list, DIALOG_CLICK_BODY, "false"),
    )
}

/// Klickt einen konfigurierten Dialog-Schliesser NUR, wenn die Beschriftung
/// des Treffers keine Zustimmung enthaelt (T-949). Die Beschriftung wird vor
/// dem Klick gelesen; ist sie nicht lesbar, wird im Zweifel nicht geklickt.
fn click_dialog_dismiss_guarded(driver: &mut dyn PageDriver, sel: &Selectors) -> bool {
    let sels = sel.list("dialog_dismiss_button");
    if sels.is_empty() {
        return false;
    }
    let (label_expr, click_expr) = dialog_dismiss_exprs(&sels);
    let label = match eval(driver, &label_expr)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
    {
        Some(label) => label,
        None => return false,
    };
    if is_agreement_label(&label) {
        return false;
    }
    eval_bool(driver, &click_expr)
}

/// Schliesst Consent- und Werbe-Dialoge; zusätzliche Signale kommen aus dem Profil.
pub(crate) fn dismiss_age_gate(driver: &mut dyn PageDriver) -> bool {
    // Altersverifikation (qwen u.a.): Dialog "Bestaetigen Sie Ihr Alter ...
    // In welchem Jahr sind Sie geboren? 2000 Fortsetzen". Jahr setzen, dann
    // Fortsetzen. Deckt Phrasen DE/EN/CN; sucht zuerst in Dialogen/Overlays,
    // sonst seitenweit. Jahr kann Input, Select ODER klickbarer Chip/Button sein.
    let js = r#"(function(){
var body=document.body?document.body.innerText:'';
var low=(body||'').toLowerCase();
var phrases=['bestaetigen sie ihr alter','bestätigen sie ihr alter','in welchem jahr',
  'confirm your age','verify your age','age verification','year were you born',
  'when were you born','are you 18','over 18','出生年份','确认年龄','请确认您的年龄'];
var hit=false;for(var p=0;p<phrases.length;p++){if(low.indexOf(phrases[p])!==-1){hit=true;break;}}
if(!hit)return false;
function vis(el){if(!el||!el.getBoundingClientRect)return false;var r=el.getBoundingClientRect();
  if(r.width<4||r.height<4)return false;var st=window.getComputedStyle(el);
  return st.visibility!=='hidden'&&st.display!=='none'&&st.opacity!=='0';}
function roots(){var out=[],sels=['[role=dialog]','[aria-modal=true]','.ant-modal','.ant-modal-wrap',
  '[class*="modal"]','[class*="Modal"]','[class*="dialog"]','[class*="Dialog"]',
  '[class*="overlay"]','[class*="popup"]','[class*="Popup"]'];
  for(var i=0;i<sels.length;i++){try{document.querySelectorAll(sels[i]).forEach(function(e){if(vis(e))out.push(e);});}catch(e){}}
  if(!out.length)out.push(document.body);return out;}
function setYear(scope){
  var inputs=scope.querySelectorAll('input,select,textarea');
  for(var i=0;i<inputs.length;i++){var inp=inputs[i];if(!vis(inp))continue;
    if(inp.tagName==='SELECT'){var opts=inp.options||[];var found=false;
      for(var o=0;o<opts.length;o++){if(String(opts[o].value)==='2000'||(opts[o].textContent||'').indexOf('2000')!==-1){inp.value=opts[o].value;found=true;break;}}
      if(!found)inp.value='2000';inp.dispatchEvent(new Event('change',{bubbles:true}));inp.dispatchEvent(new Event('input',{bubbles:true}));return true;}
    try{var setter=Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype,'value').set;if(setter)setter.call(inp,'2000');else inp.value='2000';}
    catch(e){try{inp.value='2000';}catch(e2){}}
    try{inp.focus();}catch(e){}
    inp.dispatchEvent(new Event('input',{bubbles:true}));
    inp.dispatchEvent(new Event('change',{bubbles:true}));
    try{inp.dispatchEvent(new InputEvent('input',{bubbles:true,data:'2000',inputType:'insertText'}));}catch(e){}
    return true;}
  // Jahr-Chips / Buttons mit "2000"
  var nodes=scope.querySelectorAll('button,a,[role=button],[role=option],li,div,span');
  for(var j=0;j<nodes.length;j++){var n=nodes[j];if(!vis(n))continue;
    var t=(n.innerText||n.textContent||'').trim();if(t==='2000'){n.click();return true;}}
  return false;}
function clickContinue(scope){
  var labels=['fortsetzen','continue','confirm','submit','bestätigen','bestaetigen',
    'i am 18','i\'m 18','yes','ok','进入','确认','继续'];
  var btns=scope.querySelectorAll('button,a,[role=button],input[type=submit],input[type=button]');
  for(var j=0;j<btns.length;j++){var b=btns[j];if(!vis(b))continue;
    var t=(b.innerText||b.textContent||b.value||'').trim().toLowerCase();
    for(var k=0;k<labels.length;k++){if(t===labels[k]||t.indexOf(labels[k])!==-1){b.click();return true;}}}
  return false;}
var R=roots();
for(var r=0;r<R.length;r++){setYear(R[r]);if(clickContinue(R[r]))return true;}
setYear(document.body);return clickContinue(document.body);})()"#;
    eval_bool(driver, js)
}

pub(crate) fn dismiss_consent(driver: &mut dyn PageDriver, sel: &Selectors) -> bool {
    // Cookie-Ablehnung / Nur-notwendige-Cookies bleiben unangetastet (non-goal).
    let mut dismissed = click_first(driver, sel, "consent_reject_button");
    // Konfigurierte Dialog-Schliesser: mit Zustimmungs-Guard, weil mistral hier
    // offene `has-text('Continue')`/`has-text('OK')`-Selektoren trägt (T-949).
    dismissed |= click_dialog_dismiss_guarded(driver, sel);
    // Generischer Werbe-/Ankuendigungs-Modal-Schliesser. mistral warf z.B. ein
    // "Mistral Vibe CLI"-Announcement ueber den Composer, das jede Eingabe
    // blockierte — der Grund fuer konsistente mistral-Timeouts. Nur Buttons
    // INNERHALB offener Dialoge/Overlays, damit nichts Legitimes getroffen wird.
    dismissed |= dismiss_modal_buttons(driver);
    dismissed |= click_first(driver, sel, "notice_close_button");
    dismissed |= click_first(driver, sel, "profile_block_button");
    // Altersverifikation (qwen): Dialog "Bestaetigen Sie Ihr Alter ... In welchem
    // Jahr sind Sie geboren? 2000 Fortsetzen" blockiert den Composer. Den
    // Fortsetzen-Button klicken, damit der Chat nutzbar wird.
    dismissed |= dismiss_age_gate(driver);
    dismissed
}

#[cfg(test)]
mod dismiss_consent_tests {
    use super::*;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;

    fn dialog_sel() -> Selectors {
        Selectors::from_value(json!({
            "dialog_dismiss_button": ["div[role='dialog'] button:has-text('OK')"]
        }))
    }

    fn exprs() -> (String, String) {
        let sel = dialog_sel();
        dialog_dismiss_exprs(&sel.list("dialog_dismiss_button"))
    }

    #[test]
    fn zustimmungsbeschriftungen_werden_erkannt() {
        for label in [
            "Accept and Continue",
            "OK, I agree",
            "Akzeptieren",
            "Zustimmen",
            "Ich bin einverstanden",
            "I accept the terms",
        ] {
            assert!(is_agreement_label(label), "Label: {label}");
        }
    }

    #[test]
    fn harmlose_beschriftungen_bleiben_erlaubt() {
        // Hinweis: `OK` allein und Nur-notwendige-Cookies duerfen nicht blockiert werden.
        for label in [
            "Got it",
            "Close",
            "OK",
            "Continue on web",
            "Accept only necessary cookies",
            "Nur notwendige Cookies",
            "Alle unbedingt erforderlichen Cookies akzeptieren",
            "Continue without accepting",
            "Reject non-essential cookies",
        ] {
            assert!(!is_agreement_label(label), "Label: {label}");
        }
    }

    /// Mock-DOM: der Treffer im offenen Dialog traegt die gegebene
    /// Beschriftung; der Klick-Expression ist im Mock `true`, d.h. er wuerde
    /// zuklicken, wenn `dismiss_consent` ihn aufriefe.
    fn dismisses(label: &str) -> bool {
        let (label_expr, click_expr) = exprs();
        let mut driver = MockPageDriver::new(
            MockPageState::new()
                .on_eval(&label_expr, json!(label))
                .on_eval(&click_expr, json!(true)),
        );
        dismiss_consent(&mut driver, &dialog_sel())
    }

    #[test]
    fn mock_dom_klickt_accept_and_continue_nicht() {
        assert!(!dismisses("Accept and Continue"));
    }

    #[test]
    fn mock_dom_klickt_ok_i_agree_nicht() {
        assert!(!dismisses("OK, I agree"));
    }

    #[test]
    fn mock_dom_klickt_got_it_und_close_weiterhin() {
        assert!(dismisses("Got it"));
        assert!(dismisses("Close"));
    }

    #[test]
    fn nicht_lesbare_beschriftung_klickt_nicht() {
        // Fail-closed: ohne Beschriftungs-Mock bleibt der Klick aus.
        let (_label_expr, click_expr) = exprs();
        let mut driver =
            MockPageDriver::new(MockPageState::new().on_eval(&click_expr, json!(true)));
        assert!(!dismiss_consent(&mut driver, &dialog_sel()));
    }
}

/// Schliesst Werbe-/Ankuendigungs-Modals: klickt einen „Spaeter/Later/Skip/Got
/// it"-artigen Button, aber NUR innerhalb eines offenen Dialogs/Overlays
/// (`[role=dialog]`, `[data-state=open]`, `*modal*`/`*overlay*`), damit auf der
/// normalen Seite nichts faelschlich geklickt wird.
pub(crate) fn dismiss_modal_buttons(driver: &mut dyn PageDriver) -> bool {
    let generic = eval_bool(
        driver,
        r#"(function(){
              var hit=false;
              var scopes=document.querySelectorAll('[role=dialog],[role=alertdialog],[aria-modal=true],[data-state="open"],[class*="modal"],[class*="Modal"],[class*="overlay"],[class*="Overlay"]');
              var words=['später','spater','later','not now','maybe later','skip','überspringen','uberspringen','got it','no thanks','dismiss','verstanden','vielleicht später','nur notwendige','nur notwendige cookies','notwendige','necessary','essenziell','accept necessary','reject all','ablehnen','erforderlich'];
              for(var s=0;s<scopes.length;s++){
                var btns=scopes[s].querySelectorAll('button,a,[role=button]');
                for(var i=0;i<btns.length;i++){
                  var t=(btns[i].innerText||btns[i].textContent||'').trim().toLowerCase();
                  if(!t||t.length>28)continue;
                  for(var w=0;w<words.length;w++){
                    if(t.indexOf(words[w])>=0){try{btns[i].click();hit=true;}catch(e){}break;}
                  }
                }
              }
              return hit;
            })()"#,
    );
    // ChatGPT „Antworten vergleichen / Welche Option bevorzugst du?“ — liegt
    // oft ueber dem Composer und blockiert Absenden (Live 2026-12-12).
    let compare = dismiss_compare_answers(driver);
    generic || compare
}

/// ChatGPT A/B-Vergleichsdialog: „Überspringen“ / „Skip“ klicken.
///
/// Nicht nur `[role=dialog]`: Live 2026-12-12 war der Vergleich oft ein
/// Inline-Panel ohne Dialog-Rolle — Send blieb grau (`ABSENDEKNOPF_DEAKTIVIERT`).
fn dismiss_compare_answers(driver: &mut dyn PageDriver) -> bool {
    eval_bool(
        driver,
        r#"(function(){
function vis(el){if(!el||!el.getBoundingClientRect)return false;var r=el.getBoundingClientRect();
  if(r.width<8||r.height<8)return false;var st=window.getComputedStyle(el);
  return st.visibility!=='hidden'&&st.display!=='none'&&st.opacity!=='0';}
var phrases=['antworten vergleichen','welche option bevorzugst','which option do you prefer','compare responses','improve your experience','option 1','option 2','ich bevorzuge diese option','bevorzugte antwort','preferred response','help us improve','was war besser','which was better','rate this'];
var skip=['überspringen','uberspringen','skip','not now','maybe later','schließen','schliessen','close','dismiss','weiter','continue'];
function clickSkip(root){
  var btns=root.querySelectorAll('button,a,[role=button]');
  for(var j=0;j<btns.length;j++){
    var b=btns[j];if(!vis(b))continue;
    var t=((b.innerText||b.textContent||b.getAttribute('aria-label')||'')+'').trim().toLowerCase();
    if(!t||t.length>48)continue;
    for(var s=0;s<skip.length;s++){
      if(t===skip[s]||t.indexOf(skip[s])!==-1){try{b.click();return true;}catch(err){}}
    }
  }
  return false;
}
var nodes=document.querySelectorAll('[role=dialog],[role=alertdialog],[aria-modal=true],dialog[open],[class*="modal" i],[class*="popover" i],[class*="Portal"]');
for(var i=0;i<nodes.length;i++){
  var e=nodes[i];if(!vis(e))continue;
  var body=((e.innerText||'')+'').toLowerCase();
  var hit=false;for(var p=0;p<phrases.length;p++){if(body.indexOf(phrases[p])!==-1){hit=true;break;}}
  if(hit&&clickSkip(e))return true;
}
// Inline-Panel: Phrase irgendwo auf der Seite → nur Skip/Überspringen seitenweit
// (nicht Close — das trifft sonst legitime UI).
var page=((document.body&&document.body.innerText)||'').toLowerCase();
var pageHit=false;for(var q=0;q<phrases.length;q++){if(page.indexOf(phrases[q])!==-1){pageHit=true;break;}}
if(!pageHit)return false;
var onlySkip=['überspringen','uberspringen','skip','not now','maybe later'];
var btns=document.querySelectorAll('button,a,[role=button]');
for(var k=0;k<btns.length;k++){
  var b=btns[k];if(!vis(b))continue;
  var t=((b.innerText||b.textContent||b.getAttribute('aria-label')||'')+'').trim().toLowerCase();
  if(!t||t.length>40)continue;
  for(var s=0;s<onlySkip.length;s++){
    if(t===onlySkip[s]||t.indexOf(onlySkip[s])!==-1){try{b.click();return true;}catch(err){}}
  }
}
return false;
})()"#,
    )
}

/// Zaehlt beschriftete Bedienelemente in einem Scan. Geteilt zwischen
/// Implementierung und Test — der Mock-Driver matcht auf die EXAKTE
/// Zeichenkette.
const LABELED_CONTROLS_EXPR: &str = "(function(){var n=0;document.querySelectorAll('button,[role=button],[aria-label],[data-testid]').forEach(function(e){var t=((e.innerText||e.textContent||'')+'').trim();if(e.getAttribute('aria-label')||e.getAttribute('title')||t)n++;});return n;})()";

/// Wartet, bis die Oberflaeche beschriftete Bedienelemente zeigt.
/// Ein Lade-Skelett bringt sofort Dutzende leerer Platzhalter mit; ein Scan
/// darauf sah real 107 Elemente ohne einen einzigen Namen.
pub(crate) fn wait_for_labeled_controls(driver: &mut dyn PageDriver) {
    let start = Instant::now();
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut last_labeled = 0i64;
    while Instant::now() < deadline {
        let labeled = eval_i64(driver, LABELED_CONTROLS_EXPR);
        last_labeled = labeled;
        if labeled >= 5 {
            std::thread::sleep(Duration::from_millis(1500));
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
        let t = start.elapsed().as_secs_f64();
        println!(
            "[verify] trace +{t:>7.2}s  wait_labeled: DEADLINE (letzte Zaehlung {last_labeled})"
        );
    }
}

/// Ein einzelner Scan gegen die offene Seite (Browser muss laufen).
pub(crate) fn scan_once(
    driver: &mut dyn PageDriver,
) -> Result<
    (
        Vec<crate::brain_probe::Candidate>,
        Vec<crate::brain_probe::Proposal>,
    ),
    String,
> {
    let raw = driver
        .evaluate(crate::brain_probe::PROBE_SCRIPT)
        .map_err(|e| e.to_string())?;
    let candidates: Vec<crate::brain_probe::Candidate> =
        serde_json::from_value(raw).unwrap_or_default();
    let proposals = crate::brain_probe::classify(&candidates);
    Ok((candidates, proposals))
}

/// `--open <key>`-Schritt des Probers: den Vorschlag anklicken und erneut
/// scannen, damit Menue-Eintraege (`model_option` etc.) sichtbar werden —
/// sie existieren im DOM erst, wenn das Menue offen ist.
///
/// Wie `open_menu`/`toggle_option` in ui.rs faehrt der Oeffner zwei Schienen:
/// erst der synthetische `element.click()`; bleibt der Zustand (aria-*/data-*/
/// Klasse des klickbaren Vorfahren) unveraendert, folgt ein echter Mausklick
/// an den Koordinaten, der den vollstaendigen Ereignisweg geht. Perplexitys
/// Modellmenue lauscht nur auf pointerdown und bliebe sonst zu (am 2026-08-12
/// an der offenen Seite gemessen).
fn open_and_rescan(
    driver: &mut dyn PageDriver,
    props: &[crate::brain_probe::Proposal],
    cands: Vec<crate::brain_probe::Candidate>,
    key: &str,
) -> Result<
    (
        Vec<crate::brain_probe::Candidate>,
        Vec<crate::brain_probe::Proposal>,
    ),
    String,
> {
    let Some(p) = props.iter().find(|p| p.selector_key == key) else {
        eprintln!("[probe] {key}: kein Vorschlag gefunden ({})", cands.len());
        return Ok((cands, props.to_vec()));
    };
    let selectors = vec![p.selector.clone()];
    let state_expr = js::toggle_state_expr_for(&selectors);
    let click_expr = js::click_toggle_expr_for(&selectors);
    let read_state = |driver: &mut dyn PageDriver| -> String {
        eval(driver, &state_expr)
            .ok()
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .unwrap_or_default()
    };
    let before = read_state(driver);
    let clicked = eval_bool(driver, &click_expr);
    if !clicked {
        eprintln!("[probe] {key}: nichts anzuklicken ({})", cands.len());
        return Ok((cands, props.to_vec()));
    }
    std::thread::sleep(Duration::from_millis(1200));
    if read_state(driver) == before {
        eprintln!("[probe] {key}: synthetischer Klick ohne Zustandswechsel — echter Mausklick…");
        if let Some((x, y)) = crate::brain_probe::click_point_of(driver, &selectors) {
            if driver.click_at(x, y).is_ok() {
                std::thread::sleep(Duration::from_millis(1200));
            }
        }
    }
    eprintln!("[probe] {key} geklickt — scanne nach den Menue-Eintraegen…");
    scan_once(driver)
}

/// Diagnose des echten DOM gegen die offene Seite — ein einzelner
/// [`dom_report`] ohne vorher ein Menue zu oeffnen.
///
/// Der Backend-Wrapper delegiert an [`live_survey_with`], deshalb ist diese
/// Konvenienz-Variante ausserhalb der Tests unbenutzt (nur Test-getrieben).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn live_survey(driver: &mut dyn PageDriver, sel: &Selectors) -> Result<Value, String> {
    live_survey_with(driver, sel, None)
}

/// Mittelpunkt des ersten sichtbaren Treffers einer Selektorliste.
fn first_element_point(driver: &mut dyn PageDriver, sels: &[String]) -> Option<(f64, f64)> {
    let body = "var el=Q(S[i]);if(el){var r=el.getBoundingClientRect();if(r.width>0&&r.height>0)return JSON.stringify([r.left+r.width/2,r.top+r.height/2]);}";
    let expr = js::js_scan(&js::js_selectors(sels), body, "null");
    let v = eval(driver, &expr).ok()?;
    let arr = v.as_array()?;
    Some((arr.first()?.as_f64()?, arr.get(1)?.as_f64()?))
}

/// Oeffnet eine Kette von Aufklappmenues (`model_menu > effort_submenu`).
///
/// Ein einzelner Klick erreicht nur die erste Ebene. Verschachtelte Menues —
/// Kimis Denkaufwand sitzt im Modellmenue — brauchen beide Klicks, sonst
/// vermisst der Scan die Untermenue-Eintraege gar nicht erst. Der Trenner `>`
/// ist derselbe wie in `menu --set`. Kimis Untermenue oeffnet erst auf echte
/// Pointer-Bewegung, deshalb geht der Klick ueber den trusted CDP-Pfad.
fn click_key_chain(
    driver: &mut dyn PageDriver,
    sel: &Selectors,
    chain: &str,
) -> Result<(), String> {
    let mut any = false;
    for key in chain.split('>').map(str::trim).filter(|k| !k.is_empty()) {
        any = true;
        let sels = sel.list(key);
        if sels.is_empty() {
            return Err(format!("'{key}' nicht konfiguriert"));
        }
        let _ = eval_bool(driver, &js::hover_pointer_expr_for(&sels));
        std::thread::sleep(Duration::from_millis(500));
        let clicked = first_element_point(driver, &sels)
            .and_then(|(x, y)| driver.click_at_trusted(x, y).ok())
            .is_some()
            || eval_bool(driver, &js::click_pointer_expr_for(&sels))
            // Der Mock-Treiber kennt weder CDP noch Pointer-Events; der
            // einfache DOM-Klick haelt die Fixture-Pfade gruen und bleibt
            // live nur die letzte Reserve.
            || click_first(driver, sel, key);
        if !clicked {
            return Err(format!("'{key}' nicht anklickbar"));
        }
        std::thread::sleep(Duration::from_millis(1200));
    }
    if !any {
        return Err("leerer Menuepfad".into());
    }
    Ok(())
}

/// Wie [`live_survey`], oeffnet vorher optional ein Menue — sonst fehlen
/// dessen Eintraege im DOM und man raet ihre Selektoren.
///
/// `open_key` darf eine Kette sein (`model_menu > effort_submenu`), damit
/// auch verschachtelte Menues im Scan auftauchen.
pub(crate) fn live_survey_with(
    driver: &mut dyn PageDriver,
    sel: &Selectors,
    open_key: Option<&str>,
) -> Result<Value, String> {
    wait_for_labeled_controls(driver);
    if let Some(key) = open_key {
        click_key_chain(driver, sel, key)?;
    }
    dom_report(driver, sel)
}

/// Oberflaechen-Analyse wie die Link-Analyse in JDownloader: die offene Seite
/// nach Bedienelementen scannen und sie per [`crate::brain_probe`] deuten. Der
/// Aufrufer entscheidet, ob die Funde als Selektoren uebernommen werden.
///
/// Das Backend kapselt die Browser-Lebensdauer selbst (siehe
/// `WebBrainBackend::probe_surface`); diese freie Funktion wird deshalb im
/// Nicht-Test-Build nicht aufgerufen — ihre Tests in `probe_surface_tests`
/// belegen trotzdem, dass sie [`probe_surface_with_raw`] nur zusammenfaltet.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn probe_surface(
    driver: &mut dyn PageDriver,
    sel: &Selectors,
) -> Result<Vec<crate::brain_probe::Proposal>, String> {
    let (_, proposals) = probe_surface_with_raw(driver, sel, None)?;
    Ok(proposals)
}

/// Wie [`probe_surface`], gibt aber auch die rohen DOM-Kandidaten mit zurueck —
/// fuer die Analyse von Fehlfunden (Warum wurde der Absende-Knopf nicht erkannt?).
///
/// `open_key`: nach dem ersten Scan diesen Vorschlag anklicken und einen
/// weiteren Scan ausloesen — Menue-Eintraege (`model_option` etc.) sind erst
/// sichtbar, wenn das Menue offen ist.
///
/// `sel` wird hier nicht gebraucht (der Scan braucht keine Selektoren); der
/// Parameter bleibt der einheitlichen Signatur aller Operationen wegen.
pub(crate) fn probe_surface_with_raw(
    driver: &mut dyn PageDriver,
    sel: &Selectors,
    open_key: Option<&str>,
) -> Result<
    (
        Vec<crate::brain_probe::Candidate>,
        Vec<crate::brain_probe::Proposal>,
    ),
    String,
> {
    let _ = sel;
    wait_for_labeled_controls(driver);
    let result = scan_once(driver);
    match (open_key, result) {
        (Some(key), Ok((cands, props))) => open_and_rescan(driver, &props, cands, key),
        (None, r) => r,
        (_, Err(e)) => Err(e),
    }
}

/// Einzeiliges JS, das den Composer mit dem Testwort "test" fuellt — geteilt
/// zwischen Implementierung und Test, der Mock-Driver matcht auf die EXAKTE
/// Zeichenkette.
const FILL_COMPOSER_JS: &str = "(function(){var el=document.querySelector('#ask-input')||document.querySelector('[contenteditable=true]')||document.querySelector('textarea');if(!el)return false;el.focus();if(el.isContentEditable){if(document.execCommand&&document.execCommand('insertText',false,'test')){return true;}el.innerText='test';var ev=new Event('input',{bubbles:true});el.dispatchEvent(ev);return true;}if(el.tagName==='TEXTAREA'||el.tagName==='INPUT'){var set=Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value')||Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value');if(set&&set.set){set.set.call(el,'test');var ev2=new Event('input',{bubbles:true});el.dispatchEvent(ev2);return true;}}return false;})()";

/// Oberflaechen-Analyse wie [`probe_surface_with_raw`], aber mit einer zweiten
/// Runde: wird ein Composer gefunden, aber kein Absende-Knopf, fuellt ein
/// Testwort den Editor und scannt erneut. Viele SPAs (z.B. Perplexity)
/// rendern den Send-Button erst, wenn Text drinsteht.
///
/// `open_key`: nach dem ersten Scan diesen Vorschlag anklicken und einen
/// weiteren Scan ausloesen — Menue-Eintraege (`model_option` etc.) sind erst
/// sichtbar, wenn das Menue offen ist.
///
/// `sel` wird hier nicht gebraucht (der Scan braucht keine Selektoren); der
/// Parameter bleibt der einheitlichen Signatur aller Operationen wegen.
pub(crate) fn probe_surface_with_fill(
    driver: &mut dyn PageDriver,
    sel: &Selectors,
    open_key: Option<&str>,
) -> Result<
    (
        Vec<crate::brain_probe::Candidate>,
        Vec<crate::brain_probe::Proposal>,
    ),
    String,
> {
    let _ = sel;
    wait_for_labeled_controls(driver);
    let first = scan_once(driver);
    let has_composer = first
        .as_ref()
        .is_ok_and(|(_, p)| p.iter().any(|p| p.selector_key == "composer"));
    let has_send = first
        .as_ref()
        .is_ok_and(|(_, p)| p.iter().any(|p| p.selector_key == "send_button"));
    let result = if has_composer && !has_send {
        eprintln!(
            "[probe] Composer gefunden, Send-Button nicht — fuelle Editor und scanne erneut…"
        );
        let _ = eval(driver, FILL_COMPOSER_JS);
        std::thread::sleep(Duration::from_millis(1200));
        scan_once(driver)
    } else {
        first
    };
    if let Some(key) = open_key {
        let opened = match result {
            Ok((cands, props)) => open_and_rescan(driver, &props, cands, key),
            Err(e) => Err(e),
        };
        return opened;
    }
    result
}

/// Diagnose des echten DOM: wie viele Elemente matchen die konfigurierten
/// Selektoren, welche Buttons/Kandidaten-Container gibt es? Deckt Selektor-Drift
/// auf (der Hauptgrund, warum die Antworterkennung eine fertige Nachricht
/// "nicht sieht").
///
/// Grundlage der Fähigkeits-Vermessung, und zwar notgedrungen: Selbstauskunft
/// der Brains ist dafür unbrauchbar — real getestet am 2026-07-27 gab
/// deepseek die komplette abgefragte Liste zurück, inklusive Optionen, die
/// seine Oberfläche gar nicht hat.
pub(crate) fn dom_report(driver: &mut dyn PageDriver, sel: &Selectors) -> Result<Value, String> {
    eval(driver, &dom_report_expr(sel))
}

/// Baut das DOM-Report-Expression — getrennt, damit der Mock-Test denselben
/// Ausdruck registrieren kann (der Mock matcht auf die EXAKTE Zeichenkette).
fn dom_report_expr(sel: &Selectors) -> String {
    let keys = [
        "composer",
        "assistant_message",
        "stop_button",
        "send_button",
        "new_chat_button",
        "login_indicator",
    ];
    let mut counts_js = String::from("var counts={};");
    for k in keys {
        let list = js::js_selectors(&sel.list(k));
        counts_js.push_str(&format!(
            "counts[{k:?}]=(function(){{var S={list};var n=0;for(var i=0;i<S.length;i++){{try{{n+=QA(S[i]).length;}}catch(e){{}}}}return n;}})();"
        ));
    }
    let composer_selectors = js::js_selectors(&sel.list("composer"));
    format!(
        r#"(function(){{
{prelude}
{counts_js}
// innerText haengt am Layout und ist headless haeufig leer — textContent nicht.
// Icon-only-Knoepfe (deepseek: div.ds-button--icon, svg, kein Text, kein
// aria-label) tragen ihren Namen anderswo: im <title>/<desc> des SVG, in der
// id, in data-*-Attributen oder am Elternelement. `ex` sammelt genau das,
// sonst ist so ein Knopf nicht identifizierbar.
function nm(el){{if(!el)return '';return ((el.getAttribute('aria-label')||'')+' '+(el.getAttribute('title')||'')+' '+(el.getAttribute('id')||'')).trim();}}
function inf(el){{
  var t=((el.innerText||el.textContent||'')+'').replace(/\s+/g,' ').trim();
  var ex=[];
  try{{var st=el.querySelector('svg title,svg desc');if(st)ex.push((st.textContent||'').trim());}}catch(e){{}}
  try{{var u=el.querySelector('svg use');if(u)ex.push(u.getAttribute('href')||u.getAttribute('xlink:href')||'');}}catch(e){{}}
  try{{for(var a=0;a<el.attributes.length;a++){{var at=el.attributes[a];if(at.name.indexOf('data-')===0||at.name.indexOf('aria-')===0)ex.push(at.name+'='+at.value);}}}}catch(e){{}}
  ex.push(el.getAttribute('id')||'');
  ex.push(nm(el.parentElement));
  return {{tag:el.tagName,cls:(el.className||'').toString().slice(0,90),al:el.getAttribute('aria-label')||'',ti:el.getAttribute('title')||'',dt:el.getAttribute('data-testid')||'',ex:ex.filter(function(s){{return s&&s.length;}}).join(' ').slice(0,160),svg:!!el.querySelector('svg'),tl:t.length,tp:t.slice(0,50)}};}}
var btns=[],seen=[];
['button','[role=button]','[role=switch]','[role=checkbox]','[role=menuitem]','[role=tab]','label','input[type=file]','[aria-label]','[data-testid]','[aria-pressed]','[aria-checked]','[aria-expanded]'].forEach(function(s){{
  try{{document.querySelectorAll(s).forEach(function(b){{
    if(seen.indexOf(b)>=0)return;
    // Verlaufseintraege der Seitenleiste sind keine Bedienelemente: sie tragen
    // frei getexteten Gespraechstitel und keinerlei Steuer-Attribut.
    var lab=(b.getAttribute('aria-label')||'')+(b.getAttribute('title')||'')+(b.getAttribute('data-testid')||'');
    var txt=((b.innerText||b.textContent||'')+'').replace(/\s+/g,' ').trim();
    if(!lab&&txt.length>28)return;
    seen.push(b);btns.push(inf(b));
  }});}}catch(e){{}}
}});
var msgs=[];document.querySelectorAll('[class*=message]').forEach(function(m){{msgs.push(inf(m));}});
var cand=[];['[data-message-author-role]','[data-testid]','.markdown','[class*=markdown]','[class*=message]','[class*=assistant]','[class*=chat]','div.prose','[class*=answer]','[class*=response]','[class*=bubble]'].forEach(function(s){{try{{var n=document.querySelectorAll(s).length;if(n>0)cand.push({{sel:s,n:n}});}}catch(e){{}}}});
var tb=[];document.querySelectorAll('div,p,article,section,li').forEach(function(e){{var t=(e.innerText||'').trim();if(t.length<40)return;var cm=0;for(var k=0;k<e.children.length;k++){{var ct=(e.children[k].innerText||'').length;if(ct>cm)cm=ct;}}if(cm<t.length*0.75){{tb.push(inf(e));}}}});tb.sort(function(a,b){{return b.tl-a.tl;}});
// Media controls are often neither `button` nor labelled.  DeepSeek, for
// example, renders icon-only `div.ds-button` elements next to the composer.
// Keep a separate, deliberately narrow inventory so a normal survey can show
// those controls without turning the whole page into an unbounded DOM dump.
function vis(el){{if(!el)return false;var r=el.getBoundingClientRect(),s=getComputedStyle(el);return r.width>0&&r.height>0&&s.display!=='none'&&s.visibility!=='hidden';}}
function mediaInfo(el){{
  var r=el.getBoundingClientRect(),text=((el.innerText||el.textContent||'')+'').replace(/\s+/g,' ').trim();
  var attrs={{}};
  ['aria-label','title','data-testid','data-tooltip','data-tip','for','accept','multiple','name','id','role'].forEach(function(k){{var v=el.getAttribute(k);if(v!==null&&v!=='')attrs[k]=v;}});
  var svg=el.querySelector('svg'),svgText='';
  if(svg){{var st=svg.querySelector('title,desc');if(st)svgText=(st.textContent||'').trim();}}
  var parents=[];var p=el.parentElement;
  for(var pi=0;p&&pi<3;pi++,p=p.parentElement){{parents.push(((p.tagName||'')+'.'+((p.className||'')+'').toString().replace(/\s+/g,'.')).slice(0,120));}}
  return {{tag:el.tagName,cls:((el.className||'')+'').toString().slice(0,140),attrs:attrs,text:text.slice(0,100),svg:!!svg,svgText:svgText.slice(0,100),x:Math.round(r.x),y:Math.round(r.y),w:Math.round(r.width),h:Math.round(r.height),disabled:!!el.disabled,parents:parents}};
}}
var mediaInputs=[];document.querySelectorAll('input[type=file]').forEach(function(e){{mediaInputs.push(mediaInfo(e));}});
var composerRoots=[],CS={composer_selectors};
// A profile may not yet have a composer selector (or may use Playwright text
// syntax), hence the generic fallbacks through Q()/QA() below.
if(!CS.length)CS=['div[contenteditable="true"]','textarea','[role="textbox"]'];
for(var ci=0;ci<CS.length;ci++){{try{{QA(CS[ci]).forEach(function(e){{if(!vis(e))return;var root=e;for(var up=0;root.parentElement&&up<4;up++)root=root.parentElement;composerRoots.push(root);}});}}catch(e){{}}}}
function inRoot(el){{for(var ri=0;ri<composerRoots.length;ri++)if(composerRoots[ri]===el||composerRoots[ri].contains(el))return true;return false;}}
var mediaControls=[],mediaSeen=[];
var controlSelectors=['button','[role=button]','label','input[type=file]','[aria-label]','[title]','[data-testid]','[data-tooltip]','[class*="button" i]','[class*="upload" i]','[class*="attach" i]','[class*="file" i]','[class*="image" i]'];
for(var si=0;si<controlSelectors.length;si++){{try{{document.querySelectorAll(controlSelectors[si]).forEach(function(e){{
  if(mediaSeen.indexOf(e)>=0||!vis(e)||(!inRoot(e)&&mediaControls.length>120))return;
  var r=e.getBoundingClientRect();
  // When no composer root was identified, restrict the fallback to the lower
  // viewport where attachment controls normally live.
  if(!composerRoots.length&&r.y<window.innerHeight*0.55)return;
  var text=((e.innerText||e.textContent||'')+'').replace(/\s+/g,' ').trim();
  if(text.length>120&&!(e.getAttribute('aria-label')||e.getAttribute('title')||e.getAttribute('data-testid')))return;
  mediaSeen.push(e);mediaControls.push(mediaInfo(e));
}});}}catch(e){{}}}}
return {{url:location.href,title:document.title,w:window.innerWidth,h:window.innerHeight,wd:navigator.webdriver,ua:(navigator.userAgent||'').slice(0,90),counts:counts,buttons:btns.slice(0,200),messages:msgs.slice(0,20),candidates:cand,textblocks:tb.slice(0,8),media:{{file_inputs:mediaInputs.slice(0,40),composer_roots:composerRoots.length,controls:mediaControls.slice(0,160)}}}};
}})()"#,
        prelude = js::JS_SEL_PRELUDE
    )
}

/// Öffnet die Oberfläche und nimmt sie als PNG auf.
///
/// Der Gegenentwurf zur DOM-Vermessung: was keinen Namen im DOM hat, hat
/// trotzdem ein Bild. Gedacht als Vorlage für ein sehendes Brain — damit
/// der Schwarm Oberflächen selbst vermisst, statt dass jemand die Optionen
/// von Hand einträgt.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn live_screenshot(
    driver: &mut dyn PageDriver,
    sel: &Selectors,
) -> Result<Vec<u8>, String> {
    live_screenshot_with(driver, sel, None)
}

/// Wie `live_screenshot`, oeffnet vorher optional ein Menue.
///
/// Ein geschlossenes Menue hat keine Eintraege im DOM — und auf einem
/// Screenshot des Startbildschirms sieht man sie ebenso wenig. Wer wissen
/// will, was hinter `model_menu` steckt, muss es aufklappen und DANN
/// aufnehmen, statt Rollen-Selektoren zu raten. `open_key` darf wie bei
/// [`live_survey_with`] eine Kette sein (`model_menu > effort_submenu`).
pub(crate) fn live_screenshot_with(
    driver: &mut dyn PageDriver,
    sel: &Selectors,
    open_key: Option<&str>,
) -> Result<Vec<u8>, String> {
    wait_for_labeled_controls(driver);
    if let Some(key) = open_key {
        click_key_chain(driver, sel, key)?;
    }
    driver.capture_png().map_err(|e| e.to_string())
}

/// Faehrt einen Vorschlag aus [`crate::brain_probe::classify`] live an der
/// offenen Seite: klicken, messbarer Zustandswechsel als Beleg, Rueckweg
/// wiederherstellen. Kein `sel`-Parameter — die Original-Methode hat die
/// Selektoren nie benutzt; der Selektoren-Satz ist der einzelne Vorschlag.
pub(crate) fn verify_surface(
    driver: &mut dyn PageDriver,
    proposal: &crate::brain_probe::Proposal,
) -> Result<crate::brain_probe::Verdict, String> {
    wait_for_labeled_controls(driver);
    crate::brain_probe::verify(driver, proposal).map_err(|e| e.to_string())
}

#[cfg(test)]
mod verify_surface_tests {
    use super::*;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;

    fn proposal() -> crate::brain_probe::Proposal {
        crate::brain_probe::Proposal {
            capability_key: "chat",
            selector_key: "send_button",
            selector: "button[data-testid='send-button']".to_string(),
            confidence: 90,
            disabled: false,
            evidence: "aria-label 'Nachricht senden'".to_string(),
        }
    }

    fn verify_exprs() -> (String, String) {
        let selectors = vec![proposal().selector];
        (
            crate::browser::js::toggle_state_expr_for(&selectors),
            crate::browser::js::click_toggle_expr_for(&selectors),
        )
    }

    #[test]
    fn belegt_zustandswechsel_und_wiederherstellung() {
        let (state_expr, click_expr) = verify_exprs();
        let mut driver = MockPageDriver::new(
            MockPageState::new()
                .on_eval(LABELED_CONTROLS_EXPR, json!(5))
                .on_eval_seq(
                    &state_expr,
                    vec![json!("before"), json!("after"), json!("before")],
                )
                .on_eval(&click_expr, json!(true)),
        );
        let verdict = verify_surface(&mut driver, &proposal()).unwrap();
        assert_eq!(
            verdict,
            crate::brain_probe::Verdict {
                capability_key: "chat",
                selector_key: "send_button",
                selector: "button[data-testid='send-button']".to_string(),
                before: "before".to_string(),
                after: "after".to_string(),
                proven: true,
                restored: Some(true),
                note: "Zustandswechsel belegt, Ausgangszustand wiederhergestellt".to_string(),
            }
        );
    }

    #[test]
    fn nicht_anklickbar_ist_ok_ohne_beleg() {
        let (state_expr, click_expr) = verify_exprs();
        let mut driver = MockPageDriver::new(
            MockPageState::new()
                .on_eval(LABELED_CONTROLS_EXPR, json!(5))
                .on_eval(&state_expr, json!("x"))
                .on_eval(&click_expr, json!(false)),
        );
        let verdict = verify_surface(&mut driver, &proposal()).unwrap();
        assert!(!verdict.proven);
        assert_eq!(verdict.restored, None);
    }

    #[test]
    fn fehler_wenn_kein_mock_skript_registriert() {
        let mut driver =
            MockPageDriver::new(MockPageState::new().on_eval(LABELED_CONTROLS_EXPR, json!(5)));
        assert!(verify_surface(&mut driver, &proposal()).is_err());
    }
}

#[cfg(test)]
mod any_visible_tests {
    use super::*;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;

    fn sel_with(key: &str, selectors: &[&str]) -> Selectors {
        Selectors::from_value(json!({ key: selectors }))
    }

    #[test]
    fn true_wenn_element_sichtbar() {
        let sel = sel_with("key", &["div.x"]);
        let expr = js::js_scan(
            &js::js_selectors(&["div.x".to_string()]),
            VISIBLE_BODY,
            "false",
        );
        let mut driver = MockPageDriver::new(MockPageState::new().on_eval(&expr, json!(true)));
        assert!(any_visible(&mut driver, &sel, "key"));
    }

    #[test]
    fn false_wenn_nicht_sichtbar() {
        let sel = sel_with("key", &["div.x"]);
        let expr = js::js_scan(
            &js::js_selectors(&["div.x".to_string()]),
            VISIBLE_BODY,
            "false",
        );
        let mut driver = MockPageDriver::new(MockPageState::new().on_eval(&expr, json!(false)));
        assert!(!any_visible(&mut driver, &sel, "key"));
    }

    #[test]
    fn false_bei_leerem_schluessel() {
        let sel = sel_with("key", &[]);
        let mut driver = MockPageDriver::new(MockPageState::new());
        assert!(!any_visible(&mut driver, &sel, "key"));
    }

    #[test]
    fn false_wenn_eval_scheitert() {
        let sel = sel_with("key", &["div.x"]);
        let mut driver = MockPageDriver::new(MockPageState::new());
        assert!(!any_visible(&mut driver, &sel, "key"));
    }
}

#[cfg(test)]
mod is_logged_in_tests {
    use super::*;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;

    fn expr_for(selectors: &[&str]) -> String {
        let sels: Vec<String> = selectors.iter().map(|s| s.to_string()).collect();
        js::js_scan(&js::js_selectors(&sels), VISIBLE_BODY, "false")
    }

    fn sel_with(key: &str, selectors: &[&str]) -> Selectors {
        Selectors::from_value(json!({ key: selectors }))
    }

    #[test]
    fn true_wenn_login_indicator_sichtbar() {
        let sel = sel_with("login_indicator", &["div.avatar"]);
        let indicator_expr = expr_for(&["div.avatar"]);
        let mut driver =
            MockPageDriver::new(MockPageState::new().on_eval(&indicator_expr, json!(true)));
        assert!(is_logged_in(&mut driver, &sel));
    }

    #[test]
    fn false_wenn_login_button_sichtbar_trotz_indikator() {
        let sel = Selectors::from_value(json!({
            "login_button": ["button.login"],
            "login_indicator": ["div.avatar"],
        }));
        let button_expr = expr_for(&["button.login"]);
        let indicator_expr = expr_for(&["div.avatar"]);
        let mut driver = MockPageDriver::new(
            MockPageState::new()
                .on_eval(&button_expr, json!(true))
                .on_eval(&indicator_expr, json!(true)),
        );
        assert!(!is_logged_in(&mut driver, &sel));
    }

    #[test]
    fn fallback_auf_composer_ohne_indikator() {
        let sel = sel_with("composer", &["textarea.prompt"]);
        let composer_expr = expr_for(&["textarea.prompt"]);
        let mut driver =
            MockPageDriver::new(MockPageState::new().on_eval(&composer_expr, json!(true)));
        assert!(is_logged_in(&mut driver, &sel));
    }

    #[test]
    fn fallback_auf_new_chat_button() {
        let sel = sel_with("new_chat_button", &["button.new-chat"]);
        let new_chat_expr = expr_for(&["button.new-chat"]);
        let mut driver =
            MockPageDriver::new(MockPageState::new().on_eval(&new_chat_expr, json!(true)));
        assert!(is_logged_in(&mut driver, &sel));
    }

    #[test]
    fn fallback_false_wenn_nichts_sichtbar() {
        let sel = Selectors::from_value(json!({
            "composer": ["textarea.prompt"],
            "new_chat_button": ["button.new-chat"],
        }));
        let composer_expr = expr_for(&["textarea.prompt"]);
        let new_chat_expr = expr_for(&["button.new-chat"]);
        let mut driver = MockPageDriver::new(
            MockPageState::new()
                .on_eval(&composer_expr, json!(false))
                .on_eval(&new_chat_expr, json!(false)),
        );
        assert!(!is_logged_in(&mut driver, &sel));
    }

    #[test]
    fn false_bei_unbekannten_oder_leeren_selektoren() {
        let sel = Selectors::from_value(json!({
            "composer": [],
            "new_chat_button": [],
        }));
        let mut driver = MockPageDriver::new(MockPageState::new());
        assert!(!is_logged_in(&mut driver, &sel));
    }
}

#[cfg(test)]
mod assistant_count_tests {
    use super::*;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;

    fn count_expr_for(sel: &Selectors) -> String {
        let list = sel.js("assistant_message", &["div.prose"]);
        js::js_scan(&list, "var n=QA(S[i]).length;if(n>0)return n;", "0")
    }

    #[test]
    fn returns_count_when_js_returns_number() {
        let sel = Selectors::from_value(json!({ "assistant_message": ["div.prose"] }));
        let expr = count_expr_for(&sel);
        let mut driver = MockPageDriver::new(MockPageState::new().on_eval(&expr, json!(5)));
        assert_eq!(assistant_count(&mut driver, &sel), 5);
    }

    #[test]
    fn returns_zero_when_js_returns_zero() {
        let sel = Selectors::from_value(json!({ "assistant_message": ["div.prose"] }));
        let expr = count_expr_for(&sel);
        let mut driver = MockPageDriver::new(MockPageState::new().on_eval(&expr, json!(0)));
        assert_eq!(assistant_count(&mut driver, &sel), 0);
    }

    #[test]
    fn returns_zero_when_eval_fails() {
        let sel = Selectors::from_value(json!({ "assistant_message": ["div.prose"] }));
        let mut driver = MockPageDriver::new(MockPageState::new());
        assert_eq!(assistant_count(&mut driver, &sel), 0);
    }

    #[test]
    fn uses_fallback_list_when_key_absent() {
        let sel = Selectors::from_value(json!({}));
        let expr = count_expr_for(&sel);
        let mut driver = MockPageDriver::new(MockPageState::new().on_eval(&expr, json!(3)));
        assert_eq!(assistant_count(&mut driver, &sel), 3);
    }
}

#[cfg(test)]
mod is_cloudflare_blocked_tests {
    use super::*;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;

    #[test]
    fn true_wenn_js_true_liefert() {
        let mut driver =
            MockPageDriver::new(MockPageState::new().on_eval(CF_CHALLENGE_EXPR, json!(true)));
        assert!(is_cloudflare_blocked(&mut driver));
    }

    #[test]
    fn false_wenn_js_false_liefert() {
        let mut driver =
            MockPageDriver::new(MockPageState::new().on_eval(CF_CHALLENGE_EXPR, json!(false)));
        assert!(!is_cloudflare_blocked(&mut driver));
    }

    #[test]
    fn false_wenn_eval_scheitert() {
        let mut driver = MockPageDriver::new(MockPageState::new());
        assert!(!is_cloudflare_blocked(&mut driver));
    }
}

#[cfg(test)]
mod get_conversation_ref_tests {
    use super::*;
    use crate::mock_page::{MockPageDriver, MockPageState};

    #[test]
    fn normale_url_ergibt_some() {
        let mut driver =
            MockPageDriver::new(MockPageState::new().with_url("https://chatgpt.com/c/abc"));
        assert_eq!(
            get_conversation_ref(&mut driver),
            Some("https://chatgpt.com/c/abc".to_string())
        );
    }

    #[test]
    fn about_blank_ergibt_none() {
        let mut driver = MockPageDriver::new(MockPageState::new().with_url("about:blank"));
        assert_eq!(get_conversation_ref(&mut driver), None);
    }

    #[test]
    fn leere_url_ergibt_none() {
        let mut driver = MockPageDriver::new(MockPageState::new().with_url(""));
        assert_eq!(get_conversation_ref(&mut driver), None);
    }

    #[test]
    fn whitespace_um_url_wird_getrimmt() {
        let mut driver =
            MockPageDriver::new(MockPageState::new().with_url("  https://chatgpt.com/c/def\t\n"));
        assert_eq!(
            get_conversation_ref(&mut driver),
            Some("https://chatgpt.com/c/def".to_string())
        );
    }
}

#[cfg(test)]
mod live_diagnose_tests {
    use super::*;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;

    fn visibility_expr_for(sel: &Selectors, key: &str) -> String {
        js::js_scan(&js::js_selectors(&sel.list(key)), VISIBLE_BODY, "false")
    }

    fn count_expr_for(sel: &Selectors) -> String {
        let list = sel.js("assistant_message", &["div.prose"]);
        js::js_scan(&list, "var n=QA(S[i]).length;if(n>0)return n;", "0")
    }

    fn diagnose_sel() -> Selectors {
        Selectors::from_value(json!({
            "login_button": ["button.login"],
            "composer": ["textarea.prompt"],
            "assistant_message": ["div.prose"],
        }))
    }

    fn diagnose_state(url: &str, sel: &Selectors) -> MockPageState {
        MockPageState::new()
            .with_url(url)
            .on_eval(CF_CHALLENGE_EXPR, json!(false))
            .on_eval(visibility_expr_for(sel, "login_button"), json!(false))
            .on_eval(visibility_expr_for(sel, "composer"), json!(true))
            .on_eval(count_expr_for(sel), json!(3))
    }

    #[test]
    fn live_diagnose_voll_befuellt() {
        let sel = diagnose_sel();
        let state = diagnose_state("https://chatgpt.com/c/abc", &sel);
        let mut driver = MockPageDriver::new(state);
        let diag = live_diagnose(&mut driver, &sel, "chatgpt", SessionState::Ready).unwrap();
        assert_eq!(diag.brain_id, "chatgpt");
        assert_eq!(diag.url, "https://chatgpt.com/c/abc");
        assert!(!diag.cloudflare);
        assert!(diag.logged_in);
        assert!(!diag.login_button_visible);
        assert!(diag.composer_found);
        assert_eq!(diag.assistant_count, 3);
        assert_eq!(diag.session_state, SessionState::Ready);
    }

    #[test]
    fn sichtbarer_login_button_setzt_login_button_visible() {
        let sel = diagnose_sel();
        let state = diagnose_state("https://chatgpt.com/c/abc", &sel)
            .on_eval(visibility_expr_for(&sel, "login_button"), json!(true));
        let mut driver = MockPageDriver::new(state);
        let diag =
            live_diagnose(&mut driver, &sel, "chatgpt", SessionState::LoginRequired).unwrap();
        assert!(diag.login_button_visible);
        assert!(!diag.logged_in);
    }

    #[test]
    fn cloudflare_erkannt() {
        let sel = diagnose_sel();
        let state = diagnose_state("https://chatgpt.com/c/abc", &sel)
            .on_eval(CF_CHALLENGE_EXPR, json!(true));
        let mut driver = MockPageDriver::new(state);
        let diag = live_diagnose(&mut driver, &sel, "chatgpt", SessionState::Cloudflare).unwrap();
        assert!(diag.cloudflare);
    }

    #[test]
    fn mit_shot_liefert_none_aber_volle_diagnose() {
        let sel = diagnose_sel();
        let state = diagnose_state("https://chatgpt.com/c/abc", &sel);
        let mut driver = MockPageDriver::new(state);
        let (diag, shot) =
            live_diagnose_with_shot(&mut driver, &sel, "chatgpt", SessionState::Ready, true)
                .unwrap();
        assert!(shot.is_none());
        assert_eq!(diag.brain_id, "chatgpt");
        assert_eq!(diag.url, "https://chatgpt.com/c/abc");
        assert!(!diag.cloudflare);
        assert!(diag.logged_in);
        assert!(!diag.login_button_visible);
        assert!(diag.composer_found);
        assert_eq!(diag.assistant_count, 3);
        assert_eq!(diag.session_state, SessionState::Ready);
    }

    #[test]
    fn session_state_wird_durchgereicht() {
        let sel = diagnose_sel();
        let state = diagnose_state("https://chatgpt.com/c/abc", &sel);
        let mut driver = MockPageDriver::new(state);
        let diag =
            live_diagnose(&mut driver, &sel, "chatgpt", SessionState::LoginRequired).unwrap();
        assert_eq!(diag.session_state, SessionState::LoginRequired);
    }

    #[test]
    fn ohne_shot_kein_capture_png() {
        let sel = diagnose_sel();
        let state = diagnose_state("https://chatgpt.com/c/abc", &sel);
        let mut driver = MockPageDriver::new(state);
        let (diag, shot) =
            live_diagnose_with_shot(&mut driver, &sel, "chatgpt", SessionState::Ready, false)
                .unwrap();
        assert!(shot.is_none());
        assert_eq!(diag.assistant_count, 3);
    }
}

#[cfg(test)]
mod live_screenshot_tests {
    use super::*;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;

    fn sel_with(key: &str, selectors: &[&str]) -> Selectors {
        Selectors::from_value(json!({ key: selectors }))
    }

    fn click_expr_for(sel: &Selectors) -> String {
        js::js_scan(
            &js::js_selectors(&sel.list("model_menu")),
            "var el=Q(S[i]);if(el){el.click();return true;}",
            "false",
        )
    }

    #[test]
    fn nimmt_png_ohne_menue() {
        let sel = sel_with("model_menu", &["button.xyz"]);
        let mut driver = MockPageDriver::new(
            MockPageState::new()
                .on_eval(LABELED_CONTROLS_EXPR, json!(5))
                .with_png(vec![1, 2, 3]),
        );
        assert_eq!(live_screenshot(&mut driver, &sel), Ok(vec![1, 2, 3]));
    }

    #[test]
    fn oeffnet_menue_und_nimmt_png() {
        let sel = sel_with("model_menu", &["button.xyz"]);
        let click_expr = click_expr_for(&sel);
        let mut driver = MockPageDriver::new(
            MockPageState::new()
                .on_eval(LABELED_CONTROLS_EXPR, json!(5))
                .on_eval(&click_expr, json!(true))
                .with_png(vec![9, 8, 7]),
        );
        assert_eq!(
            live_screenshot_with(&mut driver, &sel, Some("model_menu")),
            Ok(vec![9, 8, 7])
        );
    }

    #[test]
    fn fehler_wenn_menue_nicht_anklickbar() {
        let sel = sel_with("model_menu", &["button.xyz"]);
        let click_expr = click_expr_for(&sel);
        let mut driver = MockPageDriver::new(
            MockPageState::new()
                .on_eval(LABELED_CONTROLS_EXPR, json!(5))
                .on_eval(&click_expr, json!(false))
                .with_png(vec![1, 2, 3]),
        );
        let err = live_screenshot_with(&mut driver, &sel, Some("model_menu"))
            .expect_err("Menue muss unklickbar fehlschlagen");
        assert!(
            err.contains("nicht anklickbar"),
            "Fehler muss 'nicht anklickbar' enthalten: {err}"
        );
    }

    #[test]
    fn fehler_ohne_png_unterstuetzung() {
        let sel = sel_with("model_menu", &["button.xyz"]);
        let mut driver =
            MockPageDriver::new(MockPageState::new().on_eval(LABELED_CONTROLS_EXPR, json!(5)));
        assert!(live_screenshot(&mut driver, &sel).is_err());
    }
}

#[cfg(test)]
mod live_survey_tests {
    use super::*;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;

    fn sel_with(key: &str, selectors: &[&str]) -> Selectors {
        Selectors::from_value(json!({ key: selectors }))
    }

    /// Ausgangszustand, in dem die Warteschleife sofort (nach dem einen
    /// 1,5 s-Schlaf) zurueckkehrt: `LABELED_CONTROLS_EXPR` liefert >= 5.
    /// Nur diese Expression ist registriert — der DOM-Report scheitert.
    fn wait_only_state() -> MockPageState {
        MockPageState::new().on_eval(LABELED_CONTROLS_EXPR, json!(5))
    }

    /// Baut das Klick-Expression genau wie [`click_first`].
    fn click_expr_for(selectors: &[&str]) -> String {
        let sels: Vec<String> = selectors.iter().map(|s| s.to_string()).collect();
        js::js_scan(
            &js::js_selectors(&sels),
            "var el=Q(S[i]);if(el){el.click();return true;}",
            "false",
        )
    }

    #[test]
    fn liefert_den_canned_report_verbatim() {
        let sel = sel_with("composer", &["textarea.prompt"]);
        let canned = json!({
            "url": "https://chatgpt.com/",
            "counts": {"composer": 1},
            "buttons": []
        });
        let mut driver =
            MockPageDriver::new(wait_only_state().on_eval(dom_report_expr(&sel), canned.clone()));
        assert_eq!(live_survey(&mut driver, &sel), Ok(canned));
    }

    #[test]
    fn mit_open_key_klickt_das_menue_vor_dem_report() {
        let sel = sel_with("model_menu", &["button.xyz"]);
        let click_expr = click_expr_for(&["button.xyz"]);
        let canned = json!({
            "url": "https://chatgpt.com/",
            "counts": {"model_menu": 1},
            "buttons": ["button.xyz"]
        });
        let mut driver = MockPageDriver::new(
            wait_only_state()
                .on_eval(&click_expr, json!(true))
                .on_eval(dom_report_expr(&sel), canned.clone()),
        );
        assert_eq!(
            live_survey_with(&mut driver, &sel, Some("model_menu")),
            Ok(canned)
        );
    }

    #[test]
    fn mit_open_key_fehler_wenn_menue_nicht_anklickbar() {
        let sel = sel_with("model_menu", &["button.xyz"]);
        let click_expr = click_expr_for(&["button.xyz"]);
        let mut driver = MockPageDriver::new(wait_only_state().on_eval(&click_expr, json!(false)));
        let err = live_survey_with(&mut driver, &sel, Some("model_menu")).unwrap_err();
        assert!(err.contains("nicht anklickbar"), "err={err}");
    }

    #[test]
    fn leeres_mock_state_ergibt_err() {
        let sel = sel_with("composer", &["textarea.prompt"]);
        let mut driver = MockPageDriver::new(wait_only_state());
        assert!(live_survey(&mut driver, &sel).is_err());
    }
}

#[cfg(test)]
mod probe_surface_tests {
    use super::*;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;

    /// Mock-Basis mit sofort voller Beschriftungs-Zaehlung, damit
    /// `wait_for_labeled_controls` nicht 30 Sekunden gegen einen leeren Mock
    /// schleift.
    fn labeled_state() -> MockPageState {
        MockPageState::new().on_eval(LABELED_CONTROLS_EXPR, json!(5))
    }

    fn sel_with(key: &str, selectors: &[&str]) -> Selectors {
        Selectors::from_value(json!({ key: selectors }))
    }

    #[test]
    fn leerer_scan_ergibt_leere_vorschlaege() {
        let sel = sel_with("composer", &["div.prose"]);
        let mut driver = MockPageDriver::new(
            labeled_state().on_eval(crate::brain_probe::PROBE_SCRIPT, json!([])),
        );
        let proposals = probe_surface(&mut driver, &sel).expect("probe_surface");
        assert!(proposals.is_empty());
    }

    #[test]
    fn ein_kandidat_wird_gedeutet() {
        let sel = sel_with("composer", &["div.prose"]);
        let dom = json!([
            {"tag": "button", "aria_label": "Antwort stoppen", "visible": true}
        ]);
        let mut driver =
            MockPageDriver::new(labeled_state().on_eval(crate::brain_probe::PROBE_SCRIPT, dom));
        let proposals = probe_surface(&mut driver, &sel).expect("probe_surface");
        assert_eq!(proposals.len(), 1);
        assert_eq!(proposals[0].selector_key, "stop_button");
        assert_eq!(
            proposals[0].selector,
            "button[aria-label*='Antwort stoppen' i]"
        );
    }

    #[test]
    fn fehlender_scan_liefert_err() {
        let sel = sel_with("composer", &["div.prose"]);
        let mut driver = MockPageDriver::new(labeled_state());
        let err = probe_surface_with_raw(&mut driver, &sel, None).unwrap_err();
        assert!(err.contains("kein Mock-Skript"), "{err}");
    }

    #[test]
    fn fill_runde_liefert_den_zweiten_scan() {
        let sel = sel_with("composer", &["div.prose"]);
        let composer = json!([{"tag": "div", "contenteditable": true, "visible": true}]);
        let mit_send = json!([{"tag": "button", "aria_label": "Senden", "visible": true}]);
        let state = labeled_state()
            .on_eval(FILL_COMPOSER_JS, json!(true))
            .on_eval_seq(crate::brain_probe::PROBE_SCRIPT, vec![composer, mit_send]);
        let mut driver = MockPageDriver::new(state);
        let (cands, props) =
            probe_surface_with_fill(&mut driver, &sel, None).expect("probe_surface_with_fill");
        assert!(cands.iter().any(|c| c.tag == "button"), "{cands:?}");
        assert!(
            props.iter().any(|p| p.selector_key == "send_button"),
            "{props:?}"
        );
    }

    #[test]
    fn ohne_composer_keine_fill_runde() {
        let sel = sel_with("composer", &["div.prose"]);
        let nur_send = json!([{"tag": "button", "aria_label": "Senden", "visible": true}]);
        let mut driver = MockPageDriver::new(
            labeled_state().on_eval(crate::brain_probe::PROBE_SCRIPT, nur_send),
        );
        let (_, props) =
            probe_surface_with_fill(&mut driver, &sel, None).expect("probe_surface_with_fill");
        assert!(
            props.iter().any(|p| p.selector_key == "send_button"),
            "{props:?}"
        );
    }

    #[test]
    fn open_key_loest_rescan_aus() {
        let sel = sel_with("composer", &["div.prose"]);
        let first = json!([{"tag": "button", "aria_label": "Senden", "visible": true}]);
        let second = json!([{"tag": "button", "aria_label": "Modell", "visible": true}]);
        // Der Oeffner nutzt seit dem pointerdown-Fix dieselben Bausteine wie
        // der Umschaltpfad (`click_toggle_expr_for`/`toggle_state_expr_for`)
        // statt eines eigenen `el.click()`-Ausdrucks.
        let sels = vec!["button[aria-label*='Senden' i]".to_string()];
        let state_expr = js::toggle_state_expr_for(&sels);
        let click_expr = js::click_toggle_expr_for(&sels);
        let mut driver = MockPageDriver::new(
            labeled_state()
                .on_eval_seq(crate::brain_probe::PROBE_SCRIPT, vec![first, second])
                .on_eval(state_expr, json!("aria-pressed=false|"))
                .on_eval(click_expr, json!(true)),
        );
        let (_, props) = probe_surface_with_raw(&mut driver, &sel, Some("send_button"))
            .expect("probe_surface_with_raw");
        assert!(
            props.iter().any(|p| p.selector_key == "model_menu"),
            "{props:?}"
        );
    }

    #[test]
    fn open_key_ohne_treffer_gibt_ersten_scan_zurueck() {
        let sel = sel_with("composer", &["div.prose"]);
        let first = json!([{"tag": "button", "aria_label": "Senden", "visible": true}]);
        let mut driver =
            MockPageDriver::new(labeled_state().on_eval(crate::brain_probe::PROBE_SCRIPT, first));
        let (_, props) = probe_surface_with_raw(&mut driver, &sel, Some("stop_button"))
            .expect("probe_surface_with_raw");
        assert!(
            props.iter().any(|p| p.selector_key == "send_button"),
            "{props:?}"
        );
    }
}
