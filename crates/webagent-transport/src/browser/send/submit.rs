//! Fill, Submit-Loop und Absende-Beweis.

use std::time::{Duration, Instant};

use webagent_core::brain::BrainBackend;

use super::super::blocking::{
    banner_is_prompt_echo, block_banner_expr, is_technical_block_phrase_list,
};
use super::super::WebBrainBackend;
use super::{
    char_by_char_fallback_for, should_refill_after_unproven_empty, submission_is_proven,
    submit_verify_rounds,
};

impl WebBrainBackend {
    pub(crate) fn send_generic(&mut self, text: &str) -> Result<i32, String> {
        // T-948: vor dem Fuellen pruefen, ob die Seite ueberhaupt einen Prompt
        // annimmt. Ein offener Nutzungsbedingungen-Dialog oder eine abgemeldete
        // Seite lieferte frueher einen Absende-„Erfolg" und danach
        // `timeout_no_message`; jetzt bekommt der Aufrufer sofort einen
        // benannten Grund. Der Guard ist rein lesend und nur fuer Brains aktiv,
        // die ihn in ihrer Selektordatei deklarieren.
        {
            let mut guard = self.driver.borrow_mut();
            if let Some(driver) = guard.as_mut() {
                if let Some(reason) = super::super::operations::pre_send_block_reason(
                    driver.as_mut(),
                    &self.selectors,
                ) {
                    webagent_core::brain_score::update_pending_turn(|obs| {
                        obs.phase = webagent_core::brain_score::SendPhase::SelectorResolve;
                    });
                    return Err(format!(
                        "send_phase=preflight: {reason}: {} ist nicht bereit, den Prompt anzunehmen; Modals und Anmeldung bleiben beim Menschen",
                        self.brain_id
                    ));
                }
            }
        }
        // Whole send path (fill → click/enter) needs a live renderer first.
        self.wake_renderer();
        // Agent-Resume: vor dem Fuellen auf gepinnten Thread bleiben.
        self.reanchor_pinned_conversation()?;
        let baseline = self.prepare_send_baseline();
        let user_baseline = self.user_message_count();
        if self.sel("composer").is_empty() {
            webagent_core::brain_score::update_pending_turn(|obs| {
                obs.phase = webagent_core::brain_score::SendPhase::SelectorResolve;
            });
            return Err(webagent_core::brain_score::phase_error(
                webagent_core::brain_score::SendPhase::SelectorResolve,
                "Keine Composer-Selektoren konfiguriert",
            ));
        }
        // T-1034: gemini nutzte `handle_interruptions`, alle anderen `dismiss_consent`.
        // Beides bleibt selektorgetrieben — kein brain_id-Fork mehr.
        if self.strat_flag("send_handle_interruptions") {
            self.handle_interruptions();
        } else {
            // Werbe-/Consent-Modals wegklicken, bevor gefuellt wird — sonst blockiert
            // z.B. mistrals "Vibe CLI"-Announcement den Composer und jeder Versuch scheitert.
            self.dismiss_consent();
        }
        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
            eprintln!("[submit] composer fill begins");
        }
        let composer_js = self.sel_js("composer", &[]);
        let has_send_button = !self.sel("send_button").is_empty();
        // Fuellen und **bestaetigen**, dass der Text wirklich im Editor steht: bei
        // kimis Lexical-Editor meldete fill_composer frueher Erfolg, obwohl das Feld
        // leer blieb — dann ging Enter ins Leere und verify_submitted meldete
        // faelschlich "abgeschickt". Vor jedem Fuell-Versuch nochmal Modals schliessen.
        webagent_core::brain_score::update_pending_turn(|obs| {
            obs.phase = webagent_core::brain_score::SendPhase::Focus;
        });
        
        // Fill-Loop: normalerweise 1 Versuch; 2 Versuche nur wenn new_chat getriggert wurde
        let mut filled = false;
        let mut did_new_chat = false;
        'fill_loop: for fill_attempt in 0..2 {
            // VOR dem Fuellen: Pruefen ob Kontext erschöpft ist (nur chatgpt).
            if self.brain_id == "chatgpt" {
                if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                    eprintln!("[submit] fill attempt {}: checking context limit", fill_attempt + 1);
                }
                let disabled = self.send_button_disabled();
                if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                    eprintln!("[submit] fill attempt {}: send_button_disabled = {:?}", fill_attempt + 1, disabled);
                }
                if disabled == Some(true) {
                    if let Some(ctx_limit) = self.detect_context_limit() {
                        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                            eprintln!("[submit] context limit detected BEFORE fill: {} — attempting new_chat", ctx_limit);
                        }
                        if !self.sel("new_chat_button").is_empty() {
                            if let Err(e) = self.new_chat() {
                                if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                                    eprintln!("[submit] new_chat failed: {}", e);
                                }
                            } else {
                                did_new_chat = true;
                                std::thread::sleep(Duration::from_millis(900));
                                self.dismiss_consent();
                                // Nach new_chat: im Loop weitermachen und neu fuellen
                                continue 'fill_loop;
                            }
                        }
                    } else if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                        eprintln!("[submit] send_button disabled but no context limit banner found");
                    }
                }
            }
            
            // Wenn kein new_chat getriggert wurde, nur 1 Versuch
            if fill_attempt > 0 && !did_new_chat {
                if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                    eprintln!("[submit] no new_chat triggered, stopping after first attempt");
                }
                break 'fill_loop;
            }
            
            // Warten bis Composer leer ist (neuer Chat initialisierung) - max 5s
            let empty_expr = Self::js_scan(
                &composer_js,
                "var el=Q(S[i]);if(el){var v=('value' in el)?(el.value||''):(el.innerText||el.textContent||'');return v.length===0;}return false;",
                "false",
            );
            for _ in 0..20 {
                if self.eval_bool(&empty_expr) {
                    if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                        eprintln!("[submit] fill attempt {}: composer is empty", fill_attempt + 1);
                    }
                    break;
                }
                if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                    eprintln!("[submit] fill attempt {}: waiting for empty composer...", fill_attempt + 1);
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            
            // Primaerversuch: Fuellen.
            let attempt_filled = if self.strat_flag("composer_fill") {
                // kimi/Lexical: rich_multiline zuerst, dann Standard-Insert, dann
                // DOM-set (letzter Ausweg wenn Lexical execCommand verwirft).
                if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                    eprintln!("[fill] path=rich_multiline");
                }
                self.wait_fill_composer(&composer_js, text, |s, js, t| {
                    s.dismiss_consent();
                    s.fill_composer_rich_multiline(js, t) && s.composer_holds_text(js, t)
                }) || {
                    if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                        eprintln!("[fill] path=single_insert");
                    }
                    self.wait_fill_composer(&composer_js, text, |s, js, t| {
                        s.dismiss_consent();
                        s.fill_composer(js, t);
                        s.composer_holds_text(js, t)
                    })
                } || {
                    if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                        eprintln!("[fill] path=dom_set");
                    }
                    self.wait_fill_composer(&composer_js, text, |s, js, t| {
                        s.dismiss_consent();
                        s.fill_composer_dom_set(js, t) && s.composer_holds_text(js, t)
                    })
                }
            } else {
                // Chatgpt/ProseMirror: Clipboard-Paste zuerst (nutzt Editor-Paste-Handler
                // für exakte Zeilenumbrüche), dann CDP, dann JS-Rich-Pfad, dann
                // bestehender Fallback.
                let chatgpt_clipboard = self.brain_id == "chatgpt" && self.fill_composer_clipboard(&composer_js, text);
                let chatgpt_cdp = !chatgpt_clipboard && self.brain_id == "chatgpt" && self.fill_composer_cdp(&composer_js, text);
                let chatgpt_rich = !chatgpt_clipboard && !chatgpt_cdp
                    && self.brain_id == "chatgpt"
                    && self.fill_composer_rich_js(&composer_js, text)
                    && self.composer_holds_text(&composer_js, text);
                if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                    eprintln!(
                        "[fill] path=clipboard chatgpt={} cdp={} rich_js={}",
                        chatgpt_clipboard, chatgpt_cdp, chatgpt_rich
                    );
                }
                if chatgpt_clipboard || chatgpt_cdp || chatgpt_rich {
                    true
                } else {
                    self.wait_fill_composer(&composer_js, text, |s, js, t| {
                        s.dismiss_consent();
                        s.fill_composer(js, t);
                        s.composer_holds_text(js, t)
                    }) || self.wait_fill_composer(&composer_js, text, |s, js, t| {
                        s.dismiss_consent();
                        s.fill_composer_dom_set(js, t) && s.composer_holds_text(js, t)
                    })
                }
            };
            
            if attempt_filled {
                filled = true;
                break 'fill_loop;
            }
            // Fuellen fehlgeschlagen - ggf. weiter im Loop (nach new_chat)
        }
        if !filled {
            self.capture_submit_failure_trace();
            // T-936: der gemeinsame Fehlertext "Composer-Feld nicht gefunden"
            // meint je nach Lage mindestens zwei Zustaende. Durch die
            // Beobachtungen unterscheidbar: Elementmasse liegt vor = Klick daneben
            // / Inhalt nie akzeptiert (ContentCheck), keine Masse = Selektor
            // traf kein Element (Insert). Der alte Substring bleibt fuer externe
            // Erkennung im Detail erhalten.
            let phase = if webagent_core::brain_score::pending_turn_snapshot()
                .and_then(|obs| obs.element_w)
                .is_some()
            {
                webagent_core::brain_score::SendPhase::ContentCheck
            } else {
                webagent_core::brain_score::SendPhase::Insert
            };
            webagent_core::brain_score::update_pending_turn(|obs| {
                obs.phase = phase;
                obs.pasted_chars = Some(self.composer_char_count());
                obs.expected_chars = Some(text.chars().count());
            });
            return Err(webagent_core::brain_score::phase_error(
                phase,
                "Composer-Feld nicht gefunden (Timeout)",
            ));
        }
        self.ensure_composer_full(text)?;
        // T-1034 / gemini: ProseMirror laesst den Send-Button grau, wenn insertText
        // nicht griff — zweiter chunk-/char-Versuch statt eigener send_gemini-Pipeline.
        if self.strat_flag("submit_retry_when_disabled")
            && self.send_button_disabled() == Some(true)
        {
            if char_by_char_fallback_for(text) {
                let _ = self.type_text_char_by_char(text);
            } else {
                let _ = self.fill_composer(&composer_js, text);
            }
            self.ensure_composer_full(text)?;
        }
        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
            eprintln!("[submit] composer fill confirmed; dispatch begins");
        }
        // Fokus/Fill kann die SPA auf einen neuen Thread umbiegen — vor Submit
        // zurueck ankern und Text ggf. neu setzen (ggf. mehrfach).
        if webagent_core::session_log::pinned_agent_conversation().is_some() {
            for _ in 0..2 {
                let before = self.get_conversation_ref();
                self.reanchor_pinned_conversation()?;
                let after = self.get_conversation_ref();
                if before == after {
                    break;
                }
                self.dismiss_consent();
                let _ = self.fill_composer(&composer_js, text);
                self.ensure_composer_full(text)?;
            }
            webagent_core::bench_events::eprint_line(&format!(
                "[relay] {}: pre-submit url={}",
                self.brain_id,
                self.get_conversation_ref().as_deref().unwrap_or("(none)")
            ));
        }
        let settle_ms = self.strat_ms("submit_settle_ms", 150);
        std::thread::sleep(Duration::from_millis(settle_ms));
        // Flag um re-anchor zur gepinnten Conversation nach new_chat zu vermeiden
        let did_new_chat = false;
        // Nochmal unmittelbar vor dem Klick — ChatGPT forkt oft spaet.
        // Aber nicht wenn wir gerade ein new_chat gemacht haben (wuerde zur
        // erschöpften Conversation zurueck navigieren).
        if !did_new_chat {
            self.reanchor_pinned_conversation()?;
        }
        if !did_new_chat
            && webagent_core::session_log::pinned_agent_conversation().is_some()
            && !self.composer_holds_text(&composer_js, text)
        {
            let _ = self.fill_composer(&composer_js, text);
            self.ensure_composer_full(text)?;
        }
        let url_before = self.get_conversation_ref();
        // zai (und a priori andere Svelte-Oberflaechen) rendern den Send-Button
        // mit `pointer-events:none` auf Button UND Parent: er sieht enabled aus,
        // aber ein vertrauenswuerdiger Echtklick wird vom OS-Hit-Testing DURCH
        // ihn hindurchgeschickt und loest nie den Handler aus. Ein synthetisches
        // `el.click()` ignoriert das und trifft den Handler. Wird hier EINMAL vor
        // der Schleife ermittelt, damit die Versuche konsistent denselben
        // Absendeweg nehmen statt zwischen Echt- und Synthetik-Klick zu flippen.
        let pointer_transparent = self.send_button_pointer_transparent();
        let alternate = self.strat_first("submit_mode").as_deref() == Some("alternate_click_enter");
        let max_attempts = self.strat_ms("submit_max_attempts", 5).clamp(1, 20) as u32;
        let click_settle_ms = self.strat_ms("submit_click_settle_ms", 0);
        // T-936: Submit-Phase erreicht; die Beweiswartezeit ist die Settle-Phase.
        webagent_core::brain_score::update_pending_turn(|obs| {
            obs.phase = webagent_core::brain_score::SendPhase::Submit;
        });
        // Default 5 Versuche: Lexical-/contenteditable (kimi) greift oft erst spaeter.
        // gemini/qwen setzen `submit_max_attempts` in den Selektoren (3 bzw. 4).
        for attempt in 0..max_attempts {
            // Absendung ist im Gange, wenn der Composer die Eingabe schon
            // konsumiert hat (leer): zuerst NUR den Beweis abwarten — sonst
            // Doppel-Send bei langsamer Provider-Registrierung
            // (perplexity/deepseek ~20s).
            //
            // DeepSeek-Fall (2026-12-07): Enter leert den Draft OHNE Absenden
            // („0 von N“). Dann ist consumed=true, die alten Versuche haben
            // den Send-Button nie geklickt. Nach fehlgeschlagenem Beweis
            // deshalb neu fuellen und erneut absenden.
            let mut holds = self.composer_holds_text(&composer_js, text);
            if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                eprintln!(
                    "[submit] attempt {} holds={} chars={}",
                    attempt + 1,
                    holds,
                    self.composer_char_count()
                );
            }
            if !holds {
                let submission_proven =
                    self.verify_submitted(baseline, user_baseline, url_before.as_deref());
                if submission_proven {
                    if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                        eprintln!("[submit] submission proved (empty composer in-flight)");
                    }
                    webagent_core::brain_score::update_pending_turn(|obs| {
                        obs.phase = webagent_core::brain_score::SendPhase::Settle;
                    });
                    return Ok(baseline);
                }
                // Age-Gate (qwen) waehrend des Submit-Loops dismissen
                {
                    let mut guard = self.driver.borrow_mut();
                    if let Some(driver) = guard.as_mut() {
                        let _ = super::super::operations::dismiss_age_gate(driver.as_mut());
                    }
                }
                self.wake_renderer();
                if should_refill_after_unproven_empty(holds, submission_proven)
                    && !self.refill_composer_for_submit(&composer_js, text)
                {
                    continue;
                }
                holds = true;
            }
            if holds {
                // Send-Button deaktiviert, aber Composer hat Inhalt?
                // Prüfen auf Kontext-Limit (ChatGPT: "maximum length", "context limit", etc.)
                let disabled = self.send_button_disabled();
                if disabled == Some(true) {
                    if let Some(ctx_limit) = self.detect_context_limit() {
                        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                            eprintln!(
                                "[submit] context limit detected: {} — attempting new_chat",
                                ctx_limit
                            );
                        }
                        // new_chat versuchen, falls Selektor existiert
                        if !self.sel("new_chat_button").is_empty() {
                            if let Err(e) = self.new_chat() {
                                if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                                    eprintln!("[submit] new_chat failed: {}", e);
                                }
                            } else {
                                // Nach new_chat neu fokussieren und erneut fuellen
                                std::thread::sleep(Duration::from_millis(900));
                                self.dismiss_consent();
                                let _ = self.fill_composer(&composer_js, text);
                                if self.composer_holds_text(&composer_js, text) {
                                    // Erneut versuchen zu senden (der Loop geht weiter)
                                    continue;
                                }
                            }
                        }
                        // Falls kein new_chat oder fehlgeschlagen: klarer Fehler
                        return Err(format!(
                            "ChatGPT Kontext erschöpft ({}) — new_chat nicht verfügbar/fehlgeschlagen",
                            ctx_limit
                        ));
                    } else {
                        // Kein explizites Kontext-Limit gefunden, aber Button disabled.
                        // Als letzten Versuch new_chat probieren (kann bei ChatGPT helfen,
                        // wenn der Kontext voll ist aber keine Meldung angezeigt wird).
                        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                            eprintln!("[submit] send_button disabled without context limit banner — attempting new_chat as fallback");
                        }
                        if !self.sel("new_chat_button").is_empty() {
                            if let Err(e) = self.new_chat() {
                                if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                                    eprintln!("[submit] new_chat fallback failed: {}", e);
                                }
                            } else {
                                std::thread::sleep(Duration::from_millis(900));
                                self.dismiss_consent();
                                let _ = self.fill_composer(&composer_js, text);
                                if self.composer_holds_text(&composer_js, text) {
                                    continue;
                                }
                            }
                        }
                    }
                }
                
                if alternate {
                    // gemini/qwen: abwechselnd trusted Klick und Enter (Anti-Automation /
                    // wechselnde Send-Affordance nach dem ersten Turn).
                    if attempt % 2 == 0 {
                        if (self.click_visible_real("send_button")
                            || self.click_first("send_button"))
                            && click_settle_ms > 0
                        {
                            std::thread::sleep(Duration::from_millis(click_settle_ms));
                        }
                    } else {
                        let _ = self.press_enter();
                    }
                } else if self.strat_flag("composer_submit_button") && has_send_button {
                    // Kimi/DeepSeek: Enter ist Zeilenumbruch oder leert den Draft.
                    if !self.click_visible_real("send_button") {
                        self.click_first("send_button");
                    }
                } else if pointer_transparent && has_send_button {
                    // zai: pointer-events:none — nur synthetischer Klick trifft.
                    self.click_first("send_button");
                } else if attempt == 0 || !has_send_button {
                    self.press_enter().ok();
                } else if !self.click_visible_real("send_button") {
                    self.click_first("send_button");
                }
            }
            // T-1034 Drift-Schluss: immer user_baseline mitgeben (chatgpt-Echo-Proof),
            // auch fuer ehemalige gemini/qwen-Pfade die zuvor `None` uebergaben.
            if self.verify_submitted(baseline, user_baseline, url_before.as_deref()) {
                if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                    eprintln!("[submit] submission proved");
                }
                webagent_core::brain_score::update_pending_turn(|obs| {
                    obs.phase = webagent_core::brain_score::SendPhase::Settle;
                });
                return Ok(baseline);
            }
        }
        // Frueher: `Ok(baseline)`, auch wenn jeder Versuch scheiterte — der Aufrufer
        // lief dann in den vollen wait_response-Timeout (150s Stille). Jetzt ehrlicher
        // Fehler: es kam kein Absende-Beweis (URL-Wechsel / Stop-Button / neue
        // Antwort). Ursache ist meist ein blockierender Dialog/Overlay ueber dem
        // Composer -- z.B. kimis "gerade zu viele Nutzer"-Kapazitaetsmeldung. Statt
        // das nur zu vermuten: die Seite nach einem bekannten Block-Text absuchen und
        // den tatsaechlichen Text melden, falls vorhanden, damit der naechste
        // Auftritt im Log/`/score` diagnostizierbar ist statt ein Ratespiel zu bleiben.
        Err(self.submit_failed_error(max_attempts))
    }

    /// Ist der Absendeknopf fuer Pointer-Eingaben transparent (`pointer-events:
    /// none`)? Manche Svelte-Oberflaechen (zai) rendern den eigentlichen Send-
    /// Button mit `pointer-events:none` auf Button UND Parent: er sieht enabled
    /// aus, ein vertrauenswuerdiger CDP-Echtklick (OS-Hit-Testing) rauscht
    /// trotzdem DURCH ihn hindurch auf das dahinterliegende Element — der
    /// `on:click`-Handler feuert nie. Ein synthetisches `el.click()` ignoriert
    /// `pointer-events` und trifft den Handler zuverlaessig. Erkennung ist rein
    /// auf `pointer-events` gestuetzt — NUR hier, ohne `disabled`, damit die
    /// echte Deaktivierung (grauer Knopf) in `send_button_disabled` nicht
    /// verwischt wird.
    pub(crate) fn send_button_pointer_transparent(&self) -> bool {
        let list = Self::js_selectors(&self.sel("send_button"));
        let js = Self::js_scan(
            &list,
            "var el=Q(S[i]);if(el){var b=el.closest('button')||el;\
             return getComputedStyle(b).pointerEvents==='none';}",
            "false",
        );
        self.eval(&js)
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    /// Ist der Absendeknopf deaktiviert? `None` = kein Knopf gefunden.
    ///
    /// Prueft `disabled`, `aria-disabled` und `pointer-events: none` — die drei
    /// Arten, auf die Weboberflaechen einen Knopf stilllegen.
    pub(crate) fn send_button_disabled(&self) -> Option<bool> {
        let list = Self::js_selectors(&self.sel("send_button"));
        let js = Self::js_scan(
            &list,
            "var el=Q(S[i]);if(el){var b=el.closest('button')||el;\
             var st=window.getComputedStyle(b);\
             var cls=((b.className||'')+'').toLowerCase();\
             return (b.disabled===true)||b.getAttribute('aria-disabled')==='true'\
             ||st.pointerEvents==='none'||cls.indexOf('disabled')!==-1;}",
            "null",
        );
        self.eval(&js).ok().and_then(|v| v.as_bool())
    }

    /// Prueft, ob ChatGPT den Kontext als erschöpft meldet (Kontext-Limit).
    ///
    /// Sucht nach typischen Bannern/Texten wie "maximum length", "context limit",
    /// "conversation too long", "maximum context", "token limit" oder deutsche
    /// Entsprechungen. Liefert den gefundenen Text zur Diagnose zurueck.
    pub(crate) fn detect_context_limit(&self) -> Option<String> {
        let js = r#"(function(){
            var texts = [
                'maximum length', 'context limit', 'conversation too long',
                'maximum context', 'token limit', 'context window',
                'reached the maximum', 'exceeded the maximum',
                'maximum länge', 'kontext limit', 'kontext erschöpft',
                'kontext voll', 'gespräch zu lang', 'maximale länge',
                'token-maximum', 'context-limit', 'tokenlimit',
                'you have reached', 'you\'ve reached', 'limit reached',
                'too many tokens', 'input too long', 'message too long',
                'maximum tokens', 'context exhausted', 'conversation length'
            ];
            var all = document.body.innerText.toLowerCase();
            for (var i = 0; i < texts.length; i++) {
                if (all.indexOf(texts[i]) !== -1) {
                    return texts[i];
                }
            }
            // Auch in sichtbaren Elementen suchen (Banner, Toasts)
            var nodes = document.querySelectorAll('[role=alert],[role=status],[role=dialog],[aria-live],.toast,.banner,.notification,.alert,[data-testid*="toast"],[data-testid*="banner"],[data-testid*="alert"]');
            for (var j = 0; j < nodes.length; j++) {
                var t = (nodes[j].innerText || '').toLowerCase();
                for (var k = 0; k < texts.length; k++) {
                    if (t.indexOf(texts[k]) !== -1) {
                        return t.slice(0, 300);
                    }
                }
            }
            // ChatGPT-spezifisch: Prüfen auf Toast-Container
            var toastContainers = document.querySelectorAll('[data-testid="toast-container"],[role="region"][aria-live="polite"],[role="region"][aria-live="assertive"]');
            for (var m = 0; m < toastContainers.length; m++) {
                var t = (toastContainers[m].innerText || '').toLowerCase();
                for (var n = 0; n < texts.length; n++) {
                    if (t.indexOf(texts[n]) !== -1) {
                        return t.slice(0, 300);
                    }
                }
            }
            return null;
        })()"#;
        let value = self.eval(js).ok()?;
        value.as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }

    /// Wie viele Zeichen stehen tatsaechlich im Composer?
    ///
    /// Der billigste Weg, „Eingabe kam gar nicht an" von „Absenden blockiert"
    /// zu unterscheiden — und genau diese Unterscheidung fehlte.
    pub(crate) fn composer_char_count(&self) -> usize {
        let list = Self::js_selectors(&self.sel("composer"));
        let js = Self::js_scan(
            &list,
            "var el=Q(S[i]);if(el){return (el.value!==undefined?el.value:(el.innerText||'')).length;}",
            "0",
        );
        self.eval(&js).ok().and_then(|v| v.as_u64()).unwrap_or(0) as usize
    }

    /// T-943: Nach dem Fuellen gegenpruefen, dass der **vollstaendige** Text im
    /// Composer steht. Einige Oberflaechen kuertzen sehr lange Eingaben still
    /// (gemini z.B. bei ~32k Zeichen), waehrend das Fuellen aus Sicht des
    /// Verifizierers gelingt und der Absendeknopf aktiv bleibt — die Antwort war
    /// dann eine Rueckfrage statt der Aufgabe, aber es kam HTTP 200 zurueck.
    ///
    /// Die Pruefung vergleicht die Zeichenzahl des tatsaechlichen Composerinhalts
    /// mit der gewuenschten. Erlaubt ist nur der gemessene Normalisierungs-Puffer
    /// aus `composer::composer_length_reserve` (minimum 16, maximum 256 Zeichen),
    /// nicht mehr die frueheren pauschalen 10 %. Wird mehr gekuerzt, gibt es
    /// einen benannten ContentCheck-Fehler statt eines falschen Erfolgs.
    pub(crate) fn ensure_composer_full(&self, text: &str) -> Result<(), String> {
        let intended = text.chars().count();
        let reserve = WebBrainBackend::composer_length_reserve(text);
        let actual = self.composer_char_count();
        webagent_core::brain_score::update_pending_turn(|obs| {
            obs.phase = webagent_core::brain_score::SendPhase::ContentCheck;
            obs.pasted_chars = Some(actual);
            obs.expected_chars = Some(intended);
        });
        // Default: strikter gemessener Puffer (T-943). kimi/Lexical
        // (`composer_fill`) normalisiert aggressiver — dort grosszuegiger,
        // aber leerer Composer bleibt immer ein Fehler.
        let tolerance = if self.strat_flag("composer_fill") {
            reserve.saturating_mul(8).max(256)
        } else {
            reserve
        };
        if intended > 0 && actual == 0 {
            return Err(webagent_core::brain_score::phase_error(
                webagent_core::brain_score::SendPhase::ContentCheck,
                &format!(
                    "Composer enthaelt nur {} von {} Zeichen (Eingabe wurde gekuerzt)",
                    actual, intended
                ),
            ));
        }
        let truncated = if self.strat_flag("composer_fill") {
            actual.saturating_add(tolerance) < intended && actual < intended / 4
        } else {
            actual.saturating_add(tolerance) < intended
        };
        if intended > 0 && truncated {
            return Err(webagent_core::brain_score::phase_error(
                webagent_core::brain_score::SendPhase::ContentCheck,
                &format!(
                    "Composer enthaelt nur {} von {} Zeichen (Eingabe wurde gekuerzt)",
                    actual, intended
                ),
            ));
        }
        Ok(())
    }

    /// Text eines echten Dialogs ueber dem Composer, gekuerzt.
    ///
    /// Absichtlich OHNE Phrasenliste — hier geht es um den Fall, dass die Liste
    /// den Text nicht kennt. Aber MIT Dialog-Semantik: ein erster Versuch ueber
    /// „feste Positionierung + hoher z-index" fing bei mistral die Seitenleiste
    /// („Vibe Chat Work Code Neuer Chat Agenten …") und meldete sie als
    /// blockierenden Dialog. Eine Diagnose, die das Falsche zeigt, ist
    /// schlimmer als eine, die schweigt.
    pub(crate) fn blocking_dialog_text(&self) -> Option<String> {
        let js = r#"(function(){
var nodes=document.querySelectorAll('[role=dialog],[role=alertdialog],[aria-modal=true],dialog[open]');
var best='';
for(var i=0;i<nodes.length;i++){
  var e=nodes[i];var r=e.getBoundingClientRect();
  if(r.width<40||r.height<20)continue;
  var st=window.getComputedStyle(e);
  if(st.visibility==='hidden'||st.display==='none')continue;
  // Navigation ist kein Dialog, auch wenn sie modal aussieht.
  if(e.closest('nav,aside,[role=navigation]'))continue;
  var links=e.querySelectorAll('a,[role=link]').length;
  if(links>5)continue;
  var t=(e.innerText||'').replace(/\s+/g,' ').trim();
  if(t.length>best.length)best=t;
}
return best?best.slice(0,300):null;})()"#;
        let value = self.eval(js).ok()?;
        let text = value.as_str()?.trim().to_string();
        if text.is_empty() {
            return None;
        }
        let sent = self.last_sent.borrow().clone();
        if banner_is_prompt_echo(&text, &sent) {
            return None;
        }
        Some(text)
    }

    pub(crate) fn prepare_send_baseline(&mut self) -> i32 {
        let baseline = self.assistant_count();
        let bt = if baseline > 0 {
            self.assistant_text(baseline - 1)
        } else {
            String::new()
        };
        *self.baseline_text.borrow_mut() = bt;
        baseline
    }

    /// Nach False-Consume (Composer leer, kein Absende-Beweis): Text erneut setzen.
    pub(crate) fn refill_composer_for_submit(&self, composer_js: &str, text: &str) -> bool {
        let filled = if self.strat_flag("composer_fill") {
            self.dismiss_consent();
            self.fill_composer_rich_multiline(composer_js, text)
                && self.composer_holds_text(composer_js, text)
        } else {
            self.dismiss_consent();
            (self.fill_composer(composer_js, text) && self.composer_holds_text(composer_js, text))
                || (self.fill_composer_dom_set(composer_js, text)
                    && self.composer_holds_text(composer_js, text))
        };
        if !filled {
            return false;
        }
        if self.strat_flag("submit_retry_when_disabled")
            && self.send_button_disabled() == Some(true)
        {
            if char_by_char_fallback_for(text) {
                let _ = self.type_text_char_by_char(text);
            } else {
                let _ = self.fill_composer(composer_js, text);
            }
        }
        self.composer_holds_text(composer_js, text)
    }

    pub(crate) fn wait_fill_composer<F>(&self, composer_js: &str, text: &str, fill: F) -> bool
    where
        F: Fn(&Self, &str, &str) -> bool,
    {
        // Ein fehlender Composer ist ein lokaler UI-/Controller-Fehler. Zwölf
        // Sekunden pro Repair-Runde machten daraus die beobachteten Minuten-
        // langen Leerlaufphasen. Basis bleibt 4s; grosse Pi-/Tool-Prompts
        // (20k+ Zeichen) brauchen laenger, weil CDP Input.insertText in
        // ProseMirror sonst mitten im Fuellen den 4s-Deadline reisst und der
        // Retry dann in die Mitte eines 13k-px-hohen Editors klickt.
        let boost = (text.len() as u64 / 4000).min(26);
        let deadline = Instant::now()
            + webagent_core::timeouts::send_response_deadline()
            + Duration::from_secs(boost);
        while Instant::now() < deadline {
            self.wake_renderer();
            if fill(self, composer_js, text) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(400));
        }
        false
    }

    /// Wartet darauf, dass ein Absende-**Beweis** erscheint. `url_before` ist die URL
    /// vor dem Absenden.
    ///
    /// Ein leerer Composer allein ist **kein** Beweis: das Fuellen von Lexical-/
    /// contenteditable-Editoren (kimi) schlaegt manchmal still fehl, dann ist das Feld
    /// leer, obwohl nie etwas raus ging — `verify_submitted` meldete dann faelschlich
    /// Erfolg, und der Aufrufer lief in den vollen `wait_response`-Timeout. Echte
    /// Signale: die Seite navigiert in einen Chat (URL-Wechsel), ein Stop-Button
    /// erscheint, oder der Assistant-Zaehler waechst. Composer-leer zaehlt nur noch
    /// **zusammen** mit einem dieser Signale (gegen Fehlalarm), nicht fuer sich.
    /// Sucht auf der Seite nach einem **Block-Banner** (Rate-/Nachrichten-/Tageslimit,
    /// Login, Cloudflare) und gibt dessen Text zurueck. Nur aufrufen, wenn KEINE echte
    /// Antwort erkannt wurde — dann ist so ein Banner ein starkes Block-Indiz, kein
    /// False Positive. Diese Banner stehen auf der Seite (mistral:
    /// „Nachrichtenlimit erreicht", qwen: „daily usage limit"), NICHT im Antworttext,
    /// darum sieht sie eine reine Antwort-Text-Pruefung nicht.
    pub(crate) fn detect_block_banner(&self) -> Option<String> {
        let sent = self.last_sent.borrow().clone();
        self.detect_block_banner_excluding(&sent)
    }

    /// Wie `detect_block_banner`, ignoriert aber Treffer, die nur das Echo der
    /// gerade gesendeten Nachricht sind (siehe `banner_is_prompt_echo`).
    pub(crate) fn detect_block_banner_excluding(&self, sent: &str) -> Option<String> {
        let v = self.eval(&block_banner_expr()).ok()?;
        let banner = v
            .as_str()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())?;
        if banner_is_prompt_echo(&banner, sent) {
            // Unsere eigene Frage, kein Banner des Anbieters.
            return None;
        }
        if is_technical_block_phrase_list(&banner) {
            return None;
        }
        Some(banner)
    }

    pub(crate) fn verify_submitted(
        &self,
        baseline: i32,
        user_baseline: Option<i32>,
        url_before: Option<&str>,
    ) -> bool {
        let rounds = submit_verify_rounds(self.last_sent.borrow().chars().count());
        let composer_js = self.sel_js("composer", &[]);
        let sent = self.last_sent.borrow().clone();
        for _ in 0..rounds {
            std::thread::sleep(Duration::from_millis(250));
            let url_changed = match (url_before, self.get_conversation_ref()) {
                (Some(before), Some(now)) => now != before,
                _ => false,
            };
            // URL-Wechsel allein ist KEIN Beweis: chatgpt erzeugt /c/<uuid> schon
            // beim Fokussieren des Composers, bevor die Nachricht wirklich raus ist
            // — die UI "startet eine neue Session statt zu senden". Der Beweis steht
            // erst, wenn die Oberflaeche die Eingabe konsumiert hat (Composer leer)
            // ODER eine neue Antwort/Stop erschienen ist.
            let composer_consumed = !self.composer_holds_text(&composer_js, &sent);
            let user_echo = user_baseline
                .zip(self.user_message_count())
                .is_some_and(|(before, now)| now > before);
            let stop_visible = self.any_visible("stop_button");
            let assistant_grew = self.assistant_count() > baseline;
            // ChatGPTs Assistant-Zaehler schwankt bei DOM-Rehydration und
            // kann nach F5 wachsen, obwohl die neue User-Nachricht nie im
            // Chat angekommen ist. Fuer bestehende Chats gilt deshalb das
            // User-Echo als Beleg; ein sichtbarer Stop-Knopf bleibt ein
            // autoritatives Generierungssignal. URL-Wechsel gilt nur beim
            // Erzeugen eines neuen Chats und weiterhin nur konsumiert.
            let proven = submission_is_proven(
                user_baseline.is_some(),
                user_echo,
                composer_consumed,
                stop_visible,
                assistant_grew,
                url_changed,
            );
            // Kimi's landing page already contains decorative `.markdown`
            // nodes.  Their hydration can grow the generic assistant count
            // before anything was sent.  For this provider an answer/stop
            // signal only proves submission once the editor consumed text.
            let proven = if self.strat_flag("composer_proof_consumed_first") {
                composer_consumed && (stop_visible || assistant_grew || url_changed)
            } else {
                proven
            };
            if proven {
                return true;
            }
        }
        false
    }

    /// Optionaler User-Turn-Zaehler fuer den Absende-Beweis.
    /// Nur Provider mit einem `user_message`-Selektor in ihrer Profil-Datei
    /// liefern hier ein Signal; alle anderen behalten ihre vorhandenen Signale.
    pub(crate) fn user_message_count(&self) -> Option<i32> {
        if self.sel("user_message").is_empty() {
            return None;
        }
        let user_js = Self::js_selectors(&self.sel("user_message"));
        self.eval(&format!("document.querySelectorAll({user_js}).length"))
            .ok()
            .and_then(|value| value.as_i64())
            .and_then(|count| i32::try_from(count).ok())
    }
}
