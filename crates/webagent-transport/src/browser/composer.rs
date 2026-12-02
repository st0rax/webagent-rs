//! Eingabefeld bedienen: Text setzen, tippen, absenden, gegenpruefen.
//!
//! Kindmodul von `browser` — sieht dessen private Interna ohne
//! Sichtbarkeitsaenderungen.

use super::WebBrainBackend;
use serde_json::Value;
use std::time::Duration;

/// T-937: wie der Composer fokussiert wurde. Keyboard = Tab-Tastaturweg,
/// ElFocus = In-Page `focus()` (fuer tabindex=-1-Elemente), Click =
/// Koordinaten-Klick als letzter Rueckfall, None = keine Strategie griff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FocusMethod {
    Keyboard,
    ElFocus,
    Click,
    None,
}

/// T-937: Ergebnis der Fokusverifikation — Methode, ob der Fokus nachweislich
/// angekommen ist, verbrauchte Tab-Drucke und ob der tabindex=-1-Rueckfall
/// gegriffen hat (von "Fokus kam nie an" unterscheidbar).
#[derive(Debug, Clone, Copy)]
pub(super) struct FocusOutcome {
    pub method: FocusMethod,
    pub arrived: bool,
    pub tries: u32,
    pub tabindex_fallback: bool,
}

/// So viele Tab-Drucke maximal, bevor `el.focus()`/Klick als Rueckfall greift.
const FOCUS_TAB_TRIES: u32 = 5;

/// Ergebnis des Tastatur-Loops: Treffer-Versuchszahl (None = Composer kam nie
/// an) und ob der Fokus dabei auf genau einer Station haengen blieb (T-938:
/// modaler Dialog faengt den Fokus, die Runde kehrt nie zum Start zurueck).
#[derive(Debug, Clone, Copy)]
struct KeyboardFocus {
    tries: Option<u32>,
    trapped: bool,
}

impl WebBrainBackend {
    /// T-936: Koordinatenergebnis (Index, Masse, Clamp) in die laufende
    /// Turn-Beobachtung eintragen — die Metadaten, die heute berechnet und
    /// weggeworfen werden.
    fn note_composer_metrics(&self, coords: &Value) {
        let idx = coords.get("i").and_then(Value::as_u64).map(|i| i as u32);
        let w = coords.get("w").and_then(Value::as_f64);
        let h = coords.get("h").and_then(Value::as_f64);
        let clamp = coords
            .get("clamp")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        webagent_core::brain_score::update_pending_turn(|obs| {
            obs.phase = webagent_core::brain_score::SendPhase::Focus;
            obs.selector_index = idx;
            obs.element_w = w;
            obs.element_h = h;
            obs.clamp_triggered = clamp;
        });
    }

    /// Ausdruck, der prueft, ob der Composer gegen den Selektor den Fokus
    /// wirklich haelt (`document.activeElement === el`).
    fn composer_focus_probe_expr(&self, composer_js: &str) -> String {
        let probe =
            "var el=Q(S[i]);if(el){return (document.activeElement===el||el.matches(':focus'));}";
        Self::js_scan(composer_js, probe, "false")
    }

    /// Ein einzelner echter Tastendruck ueber den PageDriver (innerhalb der
    /// Seite, siehe press_key_script): moegliche Seiten-/Editor-Reaktionen
    /// (Menues, Fokuswechsel) werden damit ausgeloest, keine Koordinaten.
    fn press_simple_key(&self, key: &str, code: &str, vk: i64) -> Result<(), String> {
        let mut guard = self.driver.borrow_mut();
        let driver = guard
            .as_mut()
            .ok_or_else(|| "Backend nicht gestartet".to_string())?;
        driver
            .press_key(key, code, vk, "")
            .map_err(|e| e.to_string())
    }

    /// T-937: Composer per Tastatur fokussieren und nach jedem Druck gegen
    /// `document.activeElement` verifizieren (Tastatur-Loop, selbstkorrigierend).
    /// Liefert die Zahl der noetigen Tab-Drucke, sobald der Fokus angekommen ist.
    /// T-938: `trapped` meldet, wenn die Runde auf genau einer Station haengen
    /// blieb (nie auf dem Composer) — die Fokus-Falle des modalen Dialogs.
    fn focus_composer_keyboard(&self, composer_js: &str) -> KeyboardFocus {
        let probe = self.composer_focus_probe_expr(composer_js);
        let mut stations = std::collections::HashSet::new();
        for try_n in 1..=FOCUS_TAB_TRIES {
            if self.press_simple_key("Tab", "Tab", 9).is_err() {
                return KeyboardFocus {
                    tries: None,
                    trapped: false,
                };
            }
            if self.eval_bool(&probe) {
                return KeyboardFocus {
                    tries: Some(try_n),
                    trapped: false,
                };
            }
            let d = self.active_element_descriptor();
            if !d.is_empty() {
                stations.insert(d);
            }
        }
        KeyboardFocus {
            tries: None,
            trapped: !stations.is_empty() && stations.len() == 1,
        }
    }

    /// Beschreibung des aktuell fokussierten Elements (`tag#id|label|role`
    /// plus gekuerztem Text) fuer die T-938-Fallen-Erkennung.
    fn active_element_descriptor(&self) -> String {
        self.eval(&self.active_element_descriptor_expr())
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default()
    }

    fn active_element_descriptor_expr(&self) -> String {
        let body = "var el=document.activeElement||document.body;var lab=(el.getAttribute('aria-label')||el.getAttribute('placeholder')||el.getAttribute('name')||'').trim();var t=(el.textContent||'').replace(/\\s+/g,' ').trim().slice(0,40);return (el.tagName.toLowerCase())+'#'+(el.id||'')+'|'+lab+'|'+(el.getAttribute('role')||'')+'|'+t;";
        Self::js_scan("[]", body, "")
    }

    /// T-937 Rueckfallweg: In-Page `focus()` + Verifikation (Muster
    /// webview_runtime.rs:1198). Greift auch bei tabindex=-1 — dort ist
    /// `focus()` erlaubt, Tab nicht; der Erfolg heisst dann `tabindex_fallback`.
    fn focus_composer_el_focus(&self, composer_js: &str) -> bool {
        let body =
            "var el=Q(S[i]);if(el){el.focus();return (document.activeElement===el||el.matches(':focus'));}";
        self.eval_bool(&Self::js_scan(composer_js, body, "false"))
    }

    /// Bestehender Koordinaten-Klick (letzter Rueckfall, NOACTIVATE-tauglich).
    fn click_composer_coords(&self, x: f64, y: f64) {
        self.wake_renderer();
        let mut guard = self.driver.borrow_mut();
        if let Some(driver) = guard.as_mut() {
            let _ = driver.click_at(x, y);
        }
    }

    /// T-937: Composer fokussieren und VERIFIZIEREN — kein blinder Schuss.
    /// Reihenfolge: Tastatur (Tab), In-Page focus() (tabindex=-1), Klick.
    /// Der Klick wird beibehalten, bis der Tastaturweg gemessen besser ist
    /// (Non-Goal), aber auch nach dem Klick wird die Fokus-Lage aufgezeichnet.
    /// T-938: Gelingt keiner der Wege und es gibt keine Koordinaten, wird das
    /// Fokus-Inventar aufgenommen und fail-closed benannt (nie geraten).
    fn focus_composer_verified(&self, composer_js: &str, coords: &Value) -> FocusOutcome {
        let keyboard = self.focus_composer_keyboard(composer_js);
        if let Some(tries) = keyboard.tries {
            return FocusOutcome {
                method: FocusMethod::Keyboard,
                arrived: true,
                tries,
                tabindex_fallback: false,
            };
        }
        if self.focus_composer_el_focus(composer_js) {
            return FocusOutcome {
                method: FocusMethod::ElFocus,
                arrived: true,
                tries: FOCUS_TAB_TRIES,
                tabindex_fallback: true,
            };
        }
        if let (Some(x), Some(y)) = (
            coords.get("x").and_then(Value::as_f64),
            coords.get("y").and_then(Value::as_f64),
        ) {
            self.click_composer_coords(x, y);
            std::thread::sleep(Duration::from_millis(80));
            let arrived = self.eval_bool(&self.composer_focus_probe_expr(composer_js));
            return FocusOutcome {
                method: FocusMethod::Click,
                arrived,
                tries: FOCUS_TAB_TRIES,
                tabindex_fallback: false,
            };
        }
        // T-938: keine Koordinaten, kein Fokus — Fokus-Inventar aufnehmen und
        // fail-closed benennen statt zu raten oder einen unbekannten Knopf zu
        // klicken. Jede Abweichung wird in der Turn-Beobachtung protokolliert.
        let (diagnosis, detail, stations) = self.diagnose_focus_failure();
        webagent_core::brain_score::update_pending_turn(|obs| {
            obs.phase = webagent_core::brain_score::SendPhase::Focus;
            obs.focus_trap = keyboard.trapped;
            obs.focus_diagnosis = Some(diagnosis.to_string());
            obs.focus_stations = Some(stations);
            if !detail.is_empty() {
                obs.banner = Some(detail);
            }
        });
        FocusOutcome {
            method: FocusMethod::None,
            arrived: false,
            tries: FOCUS_TAB_TRIES,
            tabindex_fallback: false,
        }
    }

    /// T-938: Kategorien fuer das Fokus-Inventar aus den Selektordateien
    /// (`focus_consent`, `focus_login`, `focus_blocked`, `focus_quota`).
    /// Leere Listen sind erlaubt — dann faellt der Bereich auf fail-closed.
    fn focus_categories(&self) -> Vec<(String, Vec<String>)> {
        let keys = [
            ("focus_blocked", "blocked"),
            ("focus_quota", "quota"),
            ("focus_login", "login"),
            ("focus_consent", "consent"),
        ];
        keys.into_iter()
            .map(|(key, cat)| (cat.to_string(), self.selectors.list(key)))
            .collect()
    }

    /// T-938: Das Fokus-Inventar — alle sichtbaren fokussierbaren Elemente,
    /// klassifiziert gegen die Fokus-Kategorien (`{cat,tag,role,label,text,ae}`).
    /// Eine einzige Page-Eval-Runde (kein Klick mitten in der Diagnose).
    fn focus_inventory(&self) -> Vec<Value> {
        self.eval(&self.focus_inventory_expr())
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
    }

    fn focus_inventory_expr(&self) -> String {
        let cats = self.focus_categories();
        let map = cats
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>();
        let cser = serde_json::to_string(&map).unwrap_or_else(|_| "{}".into());
        let body = format!(
            "var cats={cser};var out=[];var all=document.querySelectorAll('input,textarea,select,button,[tabindex],[contenteditable],a[href],[role]');for(var i=0;i<all.length;i++){{var el=all[i];if(!el.offsetParent&&el.tagName!=='HTML'&&el.tagName!=='BODY')continue;var r=el.getBoundingClientRect();if(r.width<=0&&r.height<=0)continue;var cat='';for(var k in cats){{if(mm(el,cats[k])){{cat=k;break;}}}}var lab=(el.getAttribute('aria-label')||el.getAttribute('placeholder')||el.getAttribute('name')||'').trim();var txt=(el.textContent||'').replace(/\\s+/g,' ').trim();if(txt.length>60)txt=txt.slice(0,57)+'...';out.push({{'cat':cat,'tag':el.tagName.toLowerCase(),'role':el.getAttribute('role')||'','label':lab,'text':txt,'ae':(document.activeElement===el)}});}}return out;"
        );
        Self::js_scan("[]", &body, "[]")
    }

    /// T-938: Diagnose des Fokusfehlers — nie geraten. Prioritaet:
    /// blocked > quota > login (→ "not_logged_in"), sonst "unknown" mit
    /// woertlichem Bestandsauszug (bis 3 Elemente, im banner), nur bekannte
    /// harmlose Consent-Stationen → "consent_dialog", leeres Inventar →
    /// "no_focusable". Nie pauschal Accept/Upgrade (kann Kosten).
    fn diagnose_focus_failure(&self) -> (&'static str, String, u32) {
        let inv = self.focus_inventory();
        let stations = inv.len() as u32;
        let pick = |cat: &str| {
            inv.iter()
                .find(|e| e.get("cat").and_then(Value::as_str) == Some(cat))
        };
        if pick("blocked").is_some() {
            return ("blocked", String::new(), stations);
        }
        if pick("quota").is_some() {
            return ("quota", String::new(), stations);
        }
        if pick("login").is_some() {
            return ("not_logged_in", String::new(), stations);
        }
        if pick("consent").is_some() {
            return ("consent_dialog", String::new(), stations);
        }
        if inv.is_empty() {
            return ("no_focusable", String::new(), 0);
        }
        let mut detail = String::new();
        for item in inv.iter().take(3) {
            if !detail.is_empty() {
                detail.push_str(" | ");
            }
            let tag = item.get("tag").and_then(Value::as_str).unwrap_or("");
            let label = item
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let text = item.get("text").and_then(Value::as_str).unwrap_or_default();
            let piece = if !label.is_empty() {
                format!("{tag}#{label}")
            } else if !text.is_empty() {
                format!("{tag}:{text}")
            } else {
                format!(
                    "{tag}({})",
                    item.get("role").and_then(Value::as_str).unwrap_or("")
                )
            };
            detail.push_str(&piece);
        }
        ("unknown", detail, stations)
    }

    /// Fokus-Beobachtung (T-936/T-937) in die laufende Turn-Beobachtung eintragen.
    fn note_focus_outcome(&self, out: &FocusOutcome) {
        let method = match out.method {
            FocusMethod::Keyboard => "keyboard",
            FocusMethod::ElFocus => "el_focus",
            FocusMethod::Click => "click",
            FocusMethod::None => "none",
        };
        webagent_core::brain_score::update_pending_turn(|obs| {
            obs.phase = webagent_core::brain_score::SendPhase::Focus;
            obs.focus_arrived = Some(out.arrived);
            obs.focus_method = Some(method.to_string());
            obs.focus_tries = Some(out.tries);
            obs.tabindex_fallback = out.tabindex_fallback;
        });
    }

    /// Fuellt einen contenteditable Rich-Text-Editor absatzweise. Lexical
    /// verwirft bei `Input.insertText` alles hinter dem ersten Zeilenumbruch;
    /// `execCommand('insertParagraph')` geht dagegen durch seinen Editor-State.
    pub(super) fn fill_composer_rich_multiline(&self, composer_js: &str, text: &str) -> bool {
        // Viewport-clamped click target (see fill_composer): tall ProseMirror rects.
        let coord_body = "var el=Q(S[i]);if(el){var r=el.getBoundingClientRect();if(r.width>0&&r.height>0){var top=Math.max(r.top,0),bot=Math.min(r.bottom,window.innerHeight||r.bottom),left=Math.max(r.left,0),right=Math.min(r.right,window.innerWidth||r.right);var clamp=(bot-top<1||right-left<1);if(clamp){top=Math.min(Math.max((r.top+r.bottom)/2,2),(window.innerHeight||600)-2);left=Math.min(Math.max((r.left+r.right)/2,2),(window.innerWidth||800)-2);return {x:left,y:top,w:r.width,h:r.height,clamp:clamp,i:i};}return {x:(left+right)/2,y:(top+bot)/2,w:r.width,h:r.height,clamp:clamp,i:i};}}";
        let coords = self
            .eval(&Self::js_scan(composer_js, coord_body, "null"))
            .unwrap_or(Value::Null);
        if coords.get("x").and_then(Value::as_f64).is_some()
            && coords.get("y").and_then(Value::as_f64).is_some()
        {
            self.note_composer_metrics(&coords);
        }
        // T-937: erst Tastatur (Tab), dann In-Page focus(), zuletzt Klick —
        // und danach verifiziert. Meist (kimi/Lexical) ist der Composer per
        // Tab erreichbar; der Koordinaten-Klick bleibt als letzter Rueckfall.
        let out = self.focus_composer_verified(composer_js, &coords);
        self.note_focus_outcome(&out);
        match out.method {
            FocusMethod::Click => {
                // Eingeschlagener Klickweg: in-process CDP bevorzugt, sonst portabler Body.
                let mut guard = self.driver.borrow_mut();
                if let Some(driver) = guard.as_mut() {
                    if driver.replace_multiline_text(text).is_ok() {
                        return true;
                    }
                }
            }
            FocusMethod::None => return false,
            _ => {}
        }

        // Portabler Fallback fuer Treiber ohne in-process CDP.
        let serialized = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
        let body = format!(
            "var el=Q(S[i]);if(el){{var r=el.getBoundingClientRect();if(r.width<=0||r.height<=0)return false;\
             el.focus();try{{if('value' in el){{el.value='';el.dispatchEvent(new Event('input',{{bubbles:true}}));}}else{{\
             var selection=window.getSelection(),range=document.createRange();range.selectNodeContents(el);\
             selection.removeAllRanges();selection.addRange(range);document.execCommand('delete',false,null);}}\
             var parts={serialized}.replace(/\\r\\n/g,'\\n').split('\\n');\
             for(var p=0;p<parts.length;p++){{if(parts[p])document.execCommand('insertText',false,parts[p]);\
             if(p+1<parts.length)document.execCommand('insertParagraph',false,null);}}\
             el.dispatchEvent(new InputEvent('input',{{bubbles:true,inputType:'insertText'}}));return true;}}catch(error){{return false;}}}}"
        );
        self.eval_bool(&Self::js_scan(composer_js, &body, "false"))
    }

    /// Vergleicht den gesamten sichtbaren Editorinhalt, wobei nur die von
    /// Rich-Text-Editoren unterschiedlich gerenderte Leerraumstruktur
    /// normalisiert wird. Ein passender Anfang reicht fuer Maschinenprompts
    /// nicht: Kimi hatte dadurch still nur Absatz eins uebernommen.
    pub(super) fn composer_matches_text(&self, composer_js: &str, text: &str) -> bool {
        self.eval_bool(&Self::composer_exact_expr(composer_js, text))
    }

    /// Exakter Normalvergleich als JS-Ausdruck. Separat, damit der Beweis auch
    /// im Test gegen denselben Ausdruck scriptet werden kann.
    fn composer_exact_expr(composer_js: &str, text: &str) -> String {
        let expected = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let expected = serde_json::to_string(&expected).unwrap_or_else(|_| "\"\"".into());
        let body = format!(
            "var el=Q(S[i]);if(el){{var v=('value' in el)?(el.value||''):(el.innerText||el.textContent||'');\
             return v.replace(/\\s+/g,' ').trim()==={expected};}}"
        );
        Self::js_scan(composer_js, &body, "false")
    }

    /// T-1014: Fill-Nachweis fuer lange Prompts. Rich-Editern normalisieren
    /// Leerzeichen, NBSP oder Zeilenumbrueche, ohne Inhalt zu verlieren; der
    /// strikte Gleichheitsvergleich meldete deshalb live „Composer-Feld nicht
    /// gefunden (Timeout)" bei `pasted_chars=52.420` von 52.499 Zeichen.
    /// Ab 1.000 Zeichen genuegen Anfang, Ende und Zeichenzahl innerhalb des
    /// gemessenen Normalisierungs-Puffers (siehe [`Self::composer_length_reserve`])
    /// — nicht mehr im frueheren 10-%-Band, das bei 48k Zeichen rund 4.800
    /// fehlende Zeichen mitten im Prompt vertuscht hat.
    ///
    /// Fuer kurze Prompts bleibt der strikte Vergleich zwingend: die alte
    /// Kurzschluss-Bedingung lieferte ohne jeden Composer-Treffer `true` und
    /// liess damit „verbraucht"-Pruefungen sowie Fill-Nachweise falsch
    /// erfolgreich werden.
    pub(super) fn composer_holds_text(&self, composer_js: &str, text: &str) -> bool {
        let expected: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if self.composer_matches_text(composer_js, text) {
            return true;
        }
        if expected.chars().count() <= 1_000 {
            return false;
        }
        let expr = Self::js_scan(
            composer_js,
            "var el=Q(S[i]);if(el){var v=('value' in el)?(el.value||''):(el.innerText||el.textContent||'');var n=v.replace(/\\s+/g,' ').trim();var a=Array.from(n);return {len:a.length,head:a.slice(0,256).join(''),tail:a.slice(-256).join('')};}return null;",
            "null",
        );
        let Ok(value) = self.eval(&expr) else {
            return false;
        };
        let actual = value.get("len").and_then(Value::as_u64).unwrap_or(0) as usize;
        let head = value.get("head").and_then(Value::as_str).unwrap_or("");
        let tail = value.get("tail").and_then(Value::as_str).unwrap_or("");
        let reserve = Self::composer_length_reserve(text);
        Self::long_text_holds(&expected, actual, head, tail, reserve)
    }

    /// Puffer fuer Zeichen, die ein Rich-Editor beim Normalisieren von
    /// Leerraum tatsaechlich verliert. Der alte pauschale 10-%-Abzug war bei
    /// langen Prompts ein falsch positiver Fill-Nachweis: bei 48k Zeichen
    /// durften rund 4.800 Zeichen mitten im Text fehlen, solange Kopf und Ende
    /// stimmten. Jetzt zaehlt nur der gemessene Unterschied zwischen Roh- und
    /// normalisiertem Text, mit kleinem Boden fuer NBSP/Zero-Width-Varianten
    /// und einer Deckelung gegen Editor-Artefakte.
    pub(super) fn composer_length_reserve(text: &str) -> usize {
        const MIN: usize = 16;
        const MAX: usize = 256;
        let raw = text.chars().count();
        let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let measured = raw.saturating_sub(normalized.chars().count());
        measured.clamp(MIN, MAX)
    }

    /// Reine Vergleichslogik zu [`Self::composer_holds_text`], ohne Browserver.
    pub(super) fn long_text_holds(
        expected: &str,
        actual_len: usize,
        head: &str,
        tail: &str,
        reserve: usize,
    ) -> bool {
        let chars: Vec<char> = expected.chars().collect();
        let n = chars.len();
        let margin = reserve.min(n);
        if n == 0 || actual_len.saturating_add(margin) < n || actual_len > n.saturating_add(margin)
        {
            return false;
        }
        let wanted_head: String = chars.iter().take(256).collect();
        let wanted_tail: String = chars
            .iter()
            .rev()
            .take(256)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        head == wanted_head && tail == wanted_tail
    }

    /// Playwright-`fill()`-Äquivalent: DOM setzen + input/change-Events (Angular/React).
    pub(super) fn fill_composer_dom_set(&self, composer_js: &str, text: &str) -> bool {
        let coord_body = "var el=Q(S[i]);if(el){var r=el.getBoundingClientRect();if(r.width>0&&r.height>0){var top=Math.max(r.top,0),bot=Math.min(r.bottom,window.innerHeight||r.bottom),left=Math.max(r.left,0),right=Math.min(r.right,window.innerWidth||r.right);var clamp=(bot-top<1||right-left<1);if(clamp){top=Math.min(Math.max((r.top+r.bottom)/2,2),(window.innerHeight||600)-2);left=Math.min(Math.max((r.left+r.right)/2,2),(window.innerWidth||800)-2);return {x:left,y:top,w:r.width,h:r.height,clamp:clamp,i:i};}return {x:(left+right)/2,y:(top+bot)/2,w:r.width,h:r.height,clamp:clamp,i:i};}}";
        let coords = self
            .eval(&Self::js_scan(composer_js, coord_body, "null"))
            .unwrap_or(Value::Null);
        if coords.get("x").and_then(Value::as_f64).is_some()
            && coords.get("y").and_then(Value::as_f64).is_some()
        {
            self.note_composer_metrics(&coords);
        }
        // T-937: verifizierte Fokussierung statt blindem Koordinaten-Klick.
        let out = self.focus_composer_verified(composer_js, &coords);
        self.note_focus_outcome(&out);
        if out.method == FocusMethod::None {
            return false;
        }
        let t = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
        let set_body = format!(
            "var el=Q(S[i]);if(!el)return false;el.focus();\
            if(el.isContentEditable){{el.textContent={t};el.dispatchEvent(new InputEvent('input',{{bubbles:true,inputType:'insertText',data:{t}}}));}}\
            else if('value' in el){{el.value={t};el.dispatchEvent(new Event('input',{{bubbles:true}}));el.dispatchEvent(new Event('change',{{bubbles:true}}));}}\
            else return false;return true;"
        );
        self.eval_bool(&Self::js_scan(composer_js, &set_body, "false"))
    }

    pub(super) fn type_text_char_by_char(&self, text: &str) -> Result<(), String> {
        let mut guard = self.driver.borrow_mut();
        let driver = guard
            .as_mut()
            .ok_or_else(|| "Backend nicht gestartet".to_string())?;
        for ch in text.chars() {
            let s = ch.to_string();
            driver.press_key(&s, &s, 0, &s).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Provider-spezifische Unterbrechungen wegklicken, die den Antwortfluss
    /// blockieren — z.B. Geminis „Welche Antwort bevorzugst du?"-Vergleich
    /// (`response_preference_choice`) oder Hinweis-Dialoge (`notice_close_button`).
    /// Alle Aufrufe sind harmlos, wenn die Selektoren nicht konfiguriert sind.
    pub(super) fn handle_interruptions(&self) {
        self.click_first("response_preference_choice");
        self.click_first("notice_close_button");
    }

    /// Enter im aktuell fokussierten Element auslösen (echtes Tastatur-Event via CDP).
    pub(super) fn press_enter(&self) -> Result<(), String> {
        // Headed NOACTIVATE tiles freeze until a trusted pointer nudge — wake first.
        self.wake_renderer_or_err()?;
        let mut guard = self.driver.borrow_mut();
        let driver = guard
            .as_mut()
            .ok_or_else(|| "Backend nicht gestartet".to_string())?;
        driver
            .press_key("Enter", "Enter", 13, "\r")
            .map_err(|e| e.to_string())
    }

    /// Chunk-Groesse fuer trusted `insert_text`. Gross genug fuer Durchsatz,
    /// klein genug, damit der WebView-Loop zwischen Bloecken atmen kann.
    const INSERT_CHUNK_CHARS: usize = 2000;

    /// T-1029: Reine Suffix-Berechnung fuer Partial-Fill-Repair. Wenn der
    /// Composer bereits `actual_len` Zeichen haelt und das Ziel `expected`
    /// ist, liefert diese Funktion den fehlenden Rest — oder `None`, wenn
    /// nichts mehr fehlt (auch bei `actual_len >= expected`).
    pub(super) fn missing_suffix_to_append(expected: &str, actual_len: usize) -> Option<String> {
        let chars: Vec<char> = expected.chars().collect();
        if actual_len >= chars.len() {
            return None;
        }
        Some(chars[actual_len..].iter().collect())
    }

    /// T-1029: Ist die gemessene Composer-Laenge klar unter dem Ziel (ausserhalb
    /// der Normalisierungs-Reserve)? Dann ist der Fill unvollstaendig — nicht
    /// nur „leer".
    pub(super) fn composer_fill_is_short(intended: usize, actual: usize, reserve: usize) -> bool {
        intended > 0 && actual.saturating_add(reserve) < intended
    }

    /// Zeichenzahl im sichtbaren Composer (Unicode-Codepoints via `Array.from`).
    /// `None`, wenn die Eval-Antwort keine Zahl ist — dann kein Partial-Repair
    /// auf Basis eines Mock-/Parse-Fehlers (sonst verdoppeln Chunk-Tests).
    fn composer_len_now(&self, composer_js: &str) -> Option<usize> {
        let body = "var el=Q(S[i]);if(el){var v=('value' in el)?(el.value||''):(el.innerText||el.textContent||'');return Array.from(v).length;}return null;";
        match self.eval(&Self::js_scan(composer_js, body, "null")) {
            Ok(Value::Number(n)) => n.as_u64().map(|u| u as usize),
            _ => None,
        }
    }

    /// Trusted `insert_text` in Bloecken. Gibt `false`, wenn ein Chunk scheiterte
    /// (Aufrufer misst und repaired). Kleine Texte bleiben ein Aufruf.
    fn insert_text_chunked(&self, text: &str) -> bool {
        let mut guard = self.driver.borrow_mut();
        let Some(driver) = guard.as_mut() else {
            return false;
        };
        let chars: Vec<char> = text.chars().collect();
        if chars.len() <= Self::INSERT_CHUNK_CHARS {
            return driver.insert_text(text).is_ok();
        }
        for piece in chars.chunks(Self::INSERT_CHUNK_CHARS) {
            let part: String = piece.iter().collect();
            if driver.insert_text(&part).is_err() {
                return false;
            }
        }
        true
    }

    fn clear_composer_field(&self, composer_js: &str) {
        let clear_body = "var el=Q(S[i]);if(el){el.focus();try{if('value' in el){el.value='';}else{el.textContent='';}el.dispatchEvent(new InputEvent('input',{bubbles:true}));}catch(e){}return true;}";
        let _ = self.eval_bool(&Self::js_scan(composer_js, clear_body, "false"));
    }

    /// Chunked Insert + Suffix-Append bei messbarer Unterlaenge. Eine Runde, kein Clear.
    /// Rueckgabe: letzte gemessene Laenge, falls die Eval eine Zahl lieferte.
    fn fill_composer_insert_pass(&self, composer_js: &str, text: &str) -> Option<usize> {
        let _chunks_ok = self.insert_text_chunked(text);
        let intended = text.chars().count();
        let reserve = Self::composer_length_reserve(text);
        let mut measured = self.composer_len_now(composer_js);
        if let Some(actual) = measured {
            if Self::composer_fill_is_short(intended, actual, reserve) {
                if let Some(suffix) = Self::missing_suffix_to_append(text, actual) {
                    let _ = self.insert_text_chunked(&suffix);
                    measured = self.composer_len_now(composer_js);
                }
            }
        }
        measured
    }

    /// Setzt den Text in den Composer (fokussiert, `value`/`textContent`, feuert
    /// `input`). Gibt true, wenn ein Composer gefunden wurde.
    ///
    /// T-1029: Nach dem Chunk-Loop wird gemessen. Fehlt Material, wird nur der
    /// Suffix nachgelegt. Bleibt der Editor klar zu kurz, folgt **eine**
    /// Clear+Refill-Reparatur. Fallbacks (`execCommand` / DOM-set) greifen nicht
    /// nur bei leerem Feld, sondern auch bei nachweislicher Unterlaenge.
    pub(super) fn fill_composer(&self, composer_js: &str, text: &str) -> bool {
        // 1) Klickpunkt = Viewport-Schnitt des Composer-Rects (nicht gefunden -> false).
        //    ChatGPT-ProseMirror meldet bei grossen Prompts h=13k/y=-10k; geometrischer
        //    Mittelpunkt liegt dann ausserhalb der WebView (Live: Composer-Feld-Timeout).
        let coord_body = "var el=Q(S[i]);if(el){var r=el.getBoundingClientRect();if(r.width>0&&r.height>0){var top=Math.max(r.top,0),bot=Math.min(r.bottom,window.innerHeight||r.bottom),left=Math.max(r.left,0),right=Math.min(r.right,window.innerWidth||r.right);var clamp=(bot-top<1||right-left<1);if(clamp){top=Math.min(Math.max((r.top+r.bottom)/2,2),(window.innerHeight||600)-2);left=Math.min(Math.max((r.left+r.right)/2,2),(window.innerWidth||800)-2);return {x:left,y:top,w:r.width,h:r.height,clamp:clamp,i:i};}return {x:(left+right)/2,y:(top+bot)/2,w:r.width,h:r.height,clamp:clamp,i:i};}}";
        let coords = self
            .eval(&Self::js_scan(composer_js, coord_body, "null"))
            .unwrap_or(Value::Null);
        if coords.get("x").and_then(Value::as_f64).is_some()
            && coords.get("y").and_then(Value::as_f64).is_some()
        {
            self.note_composer_metrics(&coords);
        }
        // 2) Composer fokussieren UND verifizieren — kein blinder Klick mehr.
        //    T-937: erst Tastatur (Tab + activeElement-Prüfung nach jedem
        //    Druck), dann In-Page focus() (greift auch bei tabindex=-1), erst
        //    danach der bisherige Koordinaten-Klick als letzter Rueckfall.
        //    Ohne Koordinaten UND ohne erreichten Fokus: kein Composer erreichbar.
        let out = self.focus_composer_verified(composer_js, &coords);
        self.note_focus_outcome(&out);
        if out.method == FocusMethod::None {
            return false;
        }
        self.clear_composer_field(composer_js);
        // 3) Echt tippen via PageDriver::insert_text — in Bloecken, damit der
        //    WebView-Loop zwischen den Bloecken ansprechbar bleibt. Ein einziger
        //    25k-Zeichen-execCommand blockiert ihn synchron ueber Sekunden
        //    (ProseMirror-Reflow eines 13k-px-Editors): jeder andere Befehl
        //    (Klick, Navigation, Verify) liefe dann in den 8s-Page-Befehl-Timeout
        //    ("eingefroren"), obwohl die Seite lebt und der Cursor blinkt.
        //    Kleine Texte unveraendert in einem Aufruf (kein Verhaltenswechsel).
        //    T-1029: Nach Chunks messen; fehlenden Suffix nachlegen; bei weiter
        //    klarer Unterlaenge genau eine Clear+Refill-Reparatur.
        let intended = text.chars().count();
        let reserve = Self::composer_length_reserve(text);
        let mut measured = self.fill_composer_insert_pass(composer_js, text);
        if let Some(actual) = measured {
            if Self::composer_fill_is_short(intended, actual, reserve) {
                self.clear_composer_field(composer_js);
                measured = self.fill_composer_insert_pass(composer_js, text);
            }
        }
        let t = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
        // Nachweislich zu kurz (Messzahl liegt vor): clear + voller Fallback.
        // Keine Messzahl: bisheriges Verhalten — nur bei leerem Composer greifen.
        let known_short =
            measured.is_some_and(|a| Self::composer_fill_is_short(intended, a, reserve) || a == 0);
        // 4) Falls der Composer leer ODER klar zu kurz ist: execCommand('insertText').
        //    Das feuert beforeinput/input mit inputType 'insertText' — der Weg, den
        //    Rich-Text-Editoren (Lexical bei kimi, ProseMirror bei mistral) als echte
        //    Eingabe registrieren. Bei Unterlaenge vorher clearen, sonst Duplikat.
        //    Ein direktes textContent=… (Schritt 5) rendert zwar sichtbar, aber
        //    Lexical verwirft es beim naechsten Reconcile, sodass Enter nichts
        //    abschickt — genau das machte kimi frueher unzuverlaessig.
        if known_short {
            if measured.is_some_and(|a| a > 0) {
                self.clear_composer_field(composer_js);
            }
            let exec_body = format!(
                "var el=Q(S[i]);if(el){{el.focus();try{{document.execCommand('insertText',false,{t});}}catch(e){{}}return true;}}return false;"
            );
            let _ = self.eval_bool(&Self::js_scan(composer_js, &exec_body, "false"));
            measured = self.composer_len_now(composer_js);
        } else {
            let exec_body = format!(
                "var el=Q(S[i]);if(el){{var cur=('value' in el)?(el.value||''):(el.textContent||'');if(cur.trim().length===0){{el.focus();try{{document.execCommand('insertText',false,{t});}}catch(e){{}}}}return true;}}"
            );
            let _ = self.eval_bool(&Self::js_scan(composer_js, &exec_body, "false"));
            if measured.is_none() {
                measured = self.composer_len_now(composer_js);
            }
        }
        // 5) Letzter Ausweg: roh .value/.textContent setzen.
        let still_known_short =
            measured.is_some_and(|a| Self::composer_fill_is_short(intended, a, reserve) || a == 0);
        if still_known_short {
            if measured.is_some_and(|a| a > 0) {
                self.clear_composer_field(composer_js);
            }
            let set_body = format!(
                "var el=Q(S[i]);if(el){{if('value' in el){{el.value={t};}}else{{el.textContent={t};}}el.dispatchEvent(new InputEvent('input',{{bubbles:true}}));return true;}}return false;"
            );
            return self.eval_bool(&Self::js_scan(composer_js, &set_body, "false"));
        }
        if measured.is_none() {
            let set_body = format!(
                "var el=Q(S[i]);if(el){{var cur=('value' in el)?(el.value||''):(el.textContent||'');if(cur.trim().length===0){{if('value' in el){{el.value={t};}}else{{el.textContent={t};}}el.dispatchEvent(new InputEvent('input',{{bubbles:true}}));}}return true;}}"
            );
            return self.eval_bool(&Self::js_scan(composer_js, &set_body, "false"));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;

    /// activeElement-Sonde gegen den Composer-Selektor (zum Registrieren).
    fn focus_probe_expr(composer_js: &str) -> String {
        WebBrainBackend::js_scan(
            composer_js,
            "var el=Q(S[i]);if(el){return (document.activeElement===el||el.matches(':focus'));}",
            "false",
        )
    }

    /// In-Page-focus()-Sonde (tabindex=-1-faehiger Rueckfallweg).
    fn el_focus_expr(composer_js: &str) -> String {
        WebBrainBackend::js_scan(
            composer_js,
            "var el=Q(S[i]);if(el){el.focus();return (document.activeElement===el||el.matches(':focus'));}",
            "false",
        )
    }

    fn backend_for(provider: &str, state: MockPageState) -> WebBrainBackend {
        let backend = WebBrainBackend::from_config(provider).expect("Brain-Konfiguration");
        backend.attach_page_driver(Box::new(MockPageDriver::new(state)));
        backend
    }

    /// T-937: Der Composer wird per Tastatur fokussiert — der Fokus kommt nach
    /// dem dritten Tab-Druck nachweislich an (`activeElement`-Pruefung), und
    /// das gelingt **ohne jede Koordinate** (Musterfall des blinden Klicks,
    /// der hier ersetzt wird).
    #[test]
    fn tastaturfokus_erreicht_composer_ohne_koordinaten() {
        let sel = backend_for("qwen", MockPageState::new()).selectors.clone();
        let composer_js = sel.js("composer", &[]);
        // Keine coords registriert → coords eval liefert null. Die Sonde meldet
        // Treffer erst nach dem dritten Tab-Druck (2x false, danach true).
        let probe = focus_probe_expr(&composer_js);
        let state =
            MockPageState::new().on_eval_seq(probe, vec![json!(false), json!(false), json!(true)]);
        let state2 = state.clone();
        let backend = backend_for("qwen", state);

        backend.fill_composer(&composer_js, "Hallo Welt");

        // Fokusstrategie war keyboard, verifiziert, ohne Koordinaten gegriffen:
        // genau drei echte Tab-Drucke vor dem activeElement-Treffer.
        assert_eq!(state2.press_key_payloads().len(), 3);
        let obs = webagent_core::brain_score::pending_turn_snapshot().expect("Turn-Beobachtung");
        assert_eq!(obs.focus_method.as_deref(), Some("keyboard"));
        assert_eq!(obs.focus_arrived, Some(true));
        assert_eq!(obs.focus_tries, Some(3));
        assert!(!obs.tabindex_fallback);
    }

    /// T-937 Rueckfallweg: Composer mit tabindex=-1 ist per Tab nie erreichbar
    /// (5 Fehlversuche), `el.focus()` greift aber und wird verifiziert — das
    /// bleibt von "Fokus kam nie an" unterscheidbar.
    #[test]
    fn tabindex_rueckfall_erreicht_composer_und_bleibt_unterscheidbar() {
        let sel = backend_for("qwen", MockPageState::new()).selectors.clone();
        let composer_js = sel.js("composer", &[]);
        let probe = focus_probe_expr(&composer_js);
        let el_focus = el_focus_expr(&composer_js);
        let state = MockPageState::new()
            .on_eval_seq(
                probe,
                vec![
                    json!(false),
                    json!(false),
                    json!(false),
                    json!(false),
                    json!(false),
                ],
            )
            .on_eval(el_focus, json!(true));
        let state2 = state.clone();
        let backend = backend_for("qwen", state);

        backend.fill_composer(&composer_js, "Hallo Welt");

        // Alle 5 Tab-Versuche scheiterten (tabindex=-1), el_focus hat geholfen.
        assert_eq!(state2.press_key_payloads().len(), 5);
        let obs = webagent_core::brain_score::pending_turn_snapshot().expect("Turn-Beobachtung");
        assert_eq!(obs.focus_method.as_deref(), Some("el_focus"));
        assert_eq!(obs.focus_arrived, Some(true));
        assert_eq!(obs.focus_tries, Some(5));
        assert!(obs.tabindex_fallback);
    }

    /// T-937: Weder Tastatur noch el.focus greifen, und es gibt keine
    /// Koordinaten → fill_composer scheitert klar, die Beobachtung heisst
    /// "none" statt einer Klick-Luege.
    #[test]
    fn fokus_kam_nie_an_bleibt_als_none_unterscheidbar() {
        let sel = backend_for("qwen", MockPageState::new()).selectors.clone();
        let composer_js = sel.js("composer", &[]);
        let probe = focus_probe_expr(&composer_js);
        let el_focus = el_focus_expr(&composer_js);
        let state = MockPageState::new()
            .on_eval(probe, json!(false))
            .on_eval(el_focus, json!(false));
        let state2 = state.clone();
        let backend = backend_for("qwen", state);

        let filled = backend.fill_composer(&composer_js, "Hallo Welt");

        assert!(!filled);
        assert_eq!(state2.press_key_payloads().len(), 5);
        let obs = webagent_core::brain_score::pending_turn_snapshot().expect("Turn-Beobachtung");
        assert_eq!(obs.focus_method.as_deref(), Some("none"));
        assert_eq!(obs.focus_arrived, Some(false));
        assert!(!obs.tabindex_fallback);
    }

    /// T-937: Der letzte Rueckfall ist weiterhin der Koordinaten-Klick
    /// (Non-Goal: nicht entfernt, bis der Tastaturweg gemessen besser ist);
    /// er wird als `click`-Methode ausgewiesen. Der ProseMirror-Fall (h=13k,
    /// clamp aktiv) liefert Koordinaten, obwohl geometrisch nichts klickbar ist.
    #[test]
    fn klick_bleibt_als_letzter_rueckfall_ausgewiesen() {
        // Coord-Body identisch zu composer.rs (Test-Harness-Duplikat wie in verify).
        let coord_body = "var el=Q(S[i]);if(el){var r=el.getBoundingClientRect();if(r.width>0&&r.height>0){var top=Math.max(r.top,0),bot=Math.min(r.bottom,window.innerHeight||r.bottom),left=Math.max(r.left,0),right=Math.min(r.right,window.innerWidth||r.right);var clamp=(bot-top<1||right-left<1);if(clamp){top=Math.min(Math.max((r.top+r.bottom)/2,2),(window.innerHeight||600)-2);left=Math.min(Math.max((r.left+r.right)/2,2),(window.innerWidth||800)-2);return {x:left,y:top,w:r.width,h:r.height,clamp:clamp,i:i};}return {x:(left+right)/2,y:(top+bot)/2,w:r.width,h:r.height,clamp:clamp,i:i};}}";
        let sel = backend_for("qwen", MockPageState::new()).selectors.clone();
        let composer_js = sel.js("composer", &[]);
        let probe = focus_probe_expr(&composer_js);
        let el_focus = el_focus_expr(&composer_js);
        let coords_expr = WebBrainBackend::js_scan(&composer_js, coord_body, "null");
        let state = MockPageState::new()
            .on_eval(coords_expr, json!({"x": 10.0, "y": 12.0, "clamp": true}))
            .on_eval(probe, json!(false))
            .on_eval(el_focus, json!(false));
        let backend = backend_for("qwen", state);

        backend.fill_composer(&composer_js, "Hallo Welt");

        let obs = webagent_core::brain_score::pending_turn_snapshot().expect("Turn-Beobachtung");
        assert_eq!(obs.focus_method.as_deref(), Some("click"));
        assert_eq!(obs.focus_arrived, Some(false));
        assert!(!obs.tabindex_fallback);
    }

    /// T-938: Reauth-Login abfangen. Die Tab-Runde bleibt auf einer Station
    /// stehen (modaler Dialog / Anmeldefeld), der Composer kommt nie an, und
    /// das Fokus-Inventar stuft eine Station als `login` ein → benannter
    /// Abbruch "not_logged_in", keine Klicks, kein Raten.
    #[test]
    fn login_dialog_wird_als_nicht_angemeldet_benannt() {
        let backend = backend_for("qwen", MockPageState::new());
        let inv = backend.focus_inventory_expr();
        let state = MockPageState::new().on_eval(
            inv,
            json!([
                {"cat": "login", "tag": "button", "role": "", "label": "Anmelden", "text": "Anmelden", "ae": true},
                {"cat": "", "tag": "input", "role": "textbox", "label": "email", "text": "", "ae": false}
            ]),
        );
        let backend = backend_for("qwen", state);

        let (reason, _detail, stations) = backend.diagnose_focus_failure();

        assert_eq!(reason, "not_logged_in");
        assert_eq!(stations, 2);
    }

    /// T-938: Sperrbanner wird benannt, nicht als Sammelstring.
    #[test]
    fn sperrbanner_wird_als_blocked_benannt() {
        let backend = backend_for("qwen", MockPageState::new());
        let inv = backend.focus_inventory_expr();
        let state = MockPageState::new().on_eval(
            inv,
            json!([{"cat": "blocked", "tag": "div", "role": "banner", "label": "", "text": "Suspended", "ae": false}]),
        );
        let backend = backend_for("qwen", state);

        let (reason, _detail, stations) = backend.diagnose_focus_failure();

        assert_eq!(reason, "blocked");
        assert_eq!(stations, 1);
    }

    /// T-938: Unbekannte Stationen brechen fail-closed ab und melden woertlich
    /// statt zu raten oder einen unbekannten Knopf zu klicken.
    #[test]
    fn unbekannte_station_bricht_woertlich_ab() {
        let backend = backend_for("qwen", MockPageState::new());
        let inv = backend.focus_inventory_expr();
        let state = MockPageState::new().on_eval(
            inv,
            json!([
                {"cat": "", "tag": "button", "role": "button", "label": "", "text": "Weiter ohne Analyse", "ae": true},
                {"cat": "", "tag": "input", "role": "textbox", "label": "", "text": "", "ae": false}
            ]),
        );
        let backend = backend_for("qwen", state);

        let (reason, detail, stations) = backend.diagnose_focus_failure();

        assert_eq!(reason, "unknown");
        assert!(detail.contains("Weiter ohne Analyse"), "detail={detail}");
        assert_eq!(stations, 2);
    }

    /// T-938: Nur bekannte, harmlose Consent-Stationen → eigener benannter
    /// Grund (es wird NICHT pauschal akzeptiert; die Abwicklung ist protokolliert).
    #[test]
    fn consent_dialog_bleibt_benannt_ohne_pauschales_akzeptieren() {
        let backend = backend_for("qwen", MockPageState::new());
        let inv = backend.focus_inventory_expr();
        let state = MockPageState::new().on_eval(
            inv,
            json!([{"cat": "consent", "tag": "button", "role": "button", "label": "Accept all", "text": "Accept all", "ae": true}]),
        );
        let backend = backend_for("qwen", state);

        let (reason, _detail, stations) = backend.diagnose_focus_failure();

        assert_eq!(reason, "consent_dialog");
        assert_eq!(stations, 1);
    }

    /// T-938: Gar kein fokussierbares Element = Seite nicht fertig
    /// ("no_focusable"), kein Raten.
    #[test]
    fn leeres_inventar_heisst_seite_nicht_fertig() {
        let backend = backend_for("qwen", MockPageState::new());
        let inv = backend.focus_inventory_expr();
        let state = MockPageState::new().on_eval(inv, json!([]));
        let backend = backend_for("qwen", state);

        let (reason, _detail, stations) = backend.diagnose_focus_failure();

        assert_eq!(reason, "no_focusable");
        assert_eq!(stations, 0);
    }

    /// T-938: Der komplette Fehlweg — Tab-Runde bleibt auf genau einer Station
    /// stehen (Trap), kein Fokus, keine Koordinaten, Inventar sagt unknown:
    /// Beobachtung traegt focus_trap + focus_diagnosis + Stationszahl.
    #[test]
    fn fehlweg_erzeugt_trap_und_diagnose_in_der_beobachtung() {
        let sel = backend_for("qwen", MockPageState::new()).selectors.clone();
        let composer_js = sel.js("composer", &[]);
        let probe = focus_probe_expr(&composer_js);
        let el_focus = el_focus_expr(&composer_js);
        let backend_pre = backend_for("qwen", MockPageState::new());
        let desc = backend_pre.active_element_descriptor_expr();
        let inv = backend_pre.focus_inventory_expr();
        let state = MockPageState::new()
            .on_eval_seq(
                probe,
                vec![
                    json!(false),
                    json!(false),
                    json!(false),
                    json!(false),
                    json!(false),
                ],
            )
            .on_eval_seq(
                desc,
                vec![
                    json!("button#dlg|Accept all||dialog"),
                    json!("button#dlg|Accept all||dialog"),
                    json!("button#dlg|Accept all||dialog"),
                    json!("button#dlg|Accept all||dialog"),
                    json!("button#dlg|Accept all||dialog"),
                ],
            )
            .on_eval(el_focus, json!(false))
            .on_eval(
                inv,
                json!([{"cat": "", "tag": "button", "role": "dialog", "label": "Accept all", "text": "Accept all", "ae": true}]),
            );
        let backend = backend_for("qwen", state);

        let filled = backend.fill_composer(&composer_js, "Hallo Welt");

        assert!(!filled);
        let obs = webagent_core::brain_score::pending_turn_snapshot().expect("Turn-Beobachtung");
        assert_eq!(obs.focus_method.as_deref(), Some("none"));
        assert_eq!(obs.focus_arrived, Some(false));
        assert!(obs.focus_trap);
        assert_eq!(obs.focus_diagnosis.as_deref(), Some("unknown"));
        assert!(obs
            .banner
            .as_deref()
            .map(|b| b.contains("Accept all"))
            .unwrap_or(false));
    }

    /// T-1014: Normalisierung durch Rich-Editoren darf den Fill-Nachweis nicht
    /// kippen, solange Anfang, Ende und Laenge im gemessenen Band bleiben.
    #[test]
    fn langer_prompt_bleibt_bei_normalisierung_als_gefüllt_erkannt() {
        let expected = format!("{} MITTE {}", "A".repeat(300), "Z".repeat(300));
        let head: String = expected.chars().take(256).collect();
        let tail: String = expected
            .chars()
            .rev()
            .take(256)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        // 4 Zeichen weniger als erwartet (Whitespace-Kollaps), innerhalb des
        // gemessenen Puffers.
        let reserve = WebBrainBackend::composer_length_reserve(&expected);
        assert!(WebBrainBackend::long_text_holds(
            &expected,
            expected.chars().count() - 4,
            &head,
            &tail,
            reserve
        ));
    }

    /// Der Puffer kommt aus der tatsaechlichen Normalisierung, nicht aus einem
    /// Prozentsatz der Textlaenge: gemessen, minimal 16, maximal 256 Zeichen.
    #[test]
    fn normalisierungsreserve_ist_gemessen_und_gedeckelt() {
        assert_eq!(
            WebBrainBackend::composer_length_reserve(&"x".repeat(60_000)),
            16
        );
        let collapsed = format!("{} MITTE {}", "A".repeat(300), "Z".repeat(300));
        assert_eq!(WebBrainBackend::composer_length_reserve(&collapsed), 16);
        let many_breaks = format!("a{}b", "\n ".repeat(400));
        assert_eq!(WebBrainBackend::composer_length_reserve(&many_breaks), 256);
    }

    /// Eine echte Luecke mitten im langen Prompt darf nicht mehr durch den
    /// Puffer gedeckt werden — genau das war das 10-%-Band.
    #[test]
    fn lange_luecke_mit_intakten_raendern_wird_abgelehnt() {
        let expected = format!("{} MITTE {}", "A".repeat(300), "Z".repeat(300));
        let head: String = expected.chars().take(256).collect();
        let tail: String = expected
            .chars()
            .rev()
            .take(256)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let reserve = WebBrainBackend::composer_length_reserve(&expected);
        let len = expected.chars().count();
        assert!(!WebBrainBackend::long_text_holds(
            &expected,
            len - len / 20,
            &head,
            &tail,
            reserve
        ));
        assert!(!WebBrainBackend::long_text_holds(
            &expected,
            len - reserve - 1,
            &head,
            &tail,
            reserve
        ));
        assert!(WebBrainBackend::long_text_holds(
            &expected,
            len - reserve,
            &head,
            &tail,
            reserve
        ));
    }

    /// T-1014: Still gekuerzte Prompts oder vertauschte Raender duerfen nicht
    /// als gefuellt gelten — sonst sendet die Bridge die falsche Aufgabe.
    #[test]
    fn langer_prompt_bei_kuerzung_oder_falschen_raendern_abgelehnt() {
        let expected = format!("{} MITTE {}", "A".repeat(300), "Z".repeat(300));
        let head: String = expected.chars().take(256).collect();
        let tail: String = expected
            .chars()
            .rev()
            .take(256)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let reserve = WebBrainBackend::composer_length_reserve(&expected);
        assert!(!WebBrainBackend::long_text_holds(
            &expected,
            expected.chars().count() / 2,
            &head,
            &tail,
            reserve
        ));
        assert!(!WebBrainBackend::long_text_holds(
            &expected,
            expected.chars().count(),
            &tail,
            &head,
            reserve
        ));
    }

    /// T-1018: Der alte Kurzschluss lieferte bei kurzen Prompts ohne jeden
    /// Composer-Treffer `true`. Damit konnte ein leerer Editor als „gefuellt"
    /// und ein nicht konsumierter Prompt als „verbraucht" gelten.
    #[test]
    fn kurzer_prompt_ohne_composer_treffer_ist_kein_beweis() {
        let sel = backend_for("qwen", MockPageState::new()).selectors.clone();
        let composer_js = sel.js("composer", &[]);
        let text = "Antworte exakt mit OK.";
        let state = MockPageState::new().on_eval(
            WebBrainBackend::composer_exact_expr(&composer_js, text),
            json!(false),
        );
        let backend = backend_for("qwen", state);
        assert!(!backend.composer_holds_text(&composer_js, text));
    }

    /// T-1018: Der strikte Treffer bleibt der gueltige Beweis fuer kurze
    /// Prompts — die Verschärfung darf echte Fill-Erfolge nicht ablehnen.
    #[test]
    fn kurzer_prompt_mit_exaktem_composer_inhalt_ist_belegt() {
        let sel = backend_for("qwen", MockPageState::new()).selectors.clone();
        let composer_js = sel.js("composer", &[]);
        let text = "Antworte exakt mit OK.";
        let state = MockPageState::new().on_eval(
            WebBrainBackend::composer_exact_expr(&composer_js, text),
            json!(true),
        );
        let backend = backend_for("qwen", state);
        assert!(backend.composer_holds_text(&composer_js, text));
    }

    /// T-1029: Partial-Fill liefert genau den fehlenden Suffix; voller Stand
    /// liefert None.
    #[test]
    fn missing_suffix_to_append_schneidet_rest_ab() {
        let expected = "abcdefghij";
        assert_eq!(
            WebBrainBackend::missing_suffix_to_append(expected, 7).as_deref(),
            Some("hij")
        );
        assert_eq!(
            WebBrainBackend::missing_suffix_to_append(expected, 0).as_deref(),
            Some(expected)
        );
        assert!(WebBrainBackend::missing_suffix_to_append(expected, 10).is_none());
        assert!(WebBrainBackend::missing_suffix_to_append(expected, 99).is_none());
        // Live-Fall ~73k: Shortfall > Reserve 256 — Suffix bleibt berechenbar.
        let long = "π".repeat(1000) + &"x".repeat(72_000);
        let shortfall = 308;
        let actual = long.chars().count() - shortfall;
        let suffix = WebBrainBackend::missing_suffix_to_append(&long, actual).expect("suffix");
        assert_eq!(suffix.chars().count(), shortfall);
        assert!(long.ends_with(&suffix));
    }

    /// T-1029: Unterlaenge ist nicht nur „leer" — Reserve deckt Messrauschen,
    /// aber nicht hunderte fehlende Zeichen.
    #[test]
    fn composer_fill_is_short_achtet_reserve() {
        assert!(!WebBrainBackend::composer_fill_is_short(1000, 990, 16));
        assert!(WebBrainBackend::composer_fill_is_short(1000, 700, 256));
        assert!(!WebBrainBackend::composer_fill_is_short(1000, 800, 256));
        assert!(!WebBrainBackend::composer_fill_is_short(0, 0, 16));
    }
}
