//! Fehlertexte und Trace-Screenshots fuer Attach/Submit.

use super::super::WebBrainBackend;
use super::SEND_DISABLED_MARKER;

impl WebBrainBackend {
    /// Einheitlicher Fehler, wenn kein Absende-Beweis (URL-Wechsel / Stop-Button /
    /// neue Antwort) zustande kam. WICHTIG: `send_generic` MUSS diesen Fehler
    /// zurückgeben statt `Ok(baseline)`, sonst hält `wait_response` den
    /// stehengebliebenen (oft STALE) Bildschirmtext für die Antwort — genau die
    /// Konversations-Vergiftung, die gemini/deepseek im Swarm zeigten
    /// ("gemini lebt um 11:19:06" aus einem alten Chat).
    pub(crate) fn submit_failed_error(&self, attempts: u32) -> String {
        self.capture_submit_failure_trace();
        // T-936: fehlgeschlagener Submit meldet Phase; der Banner-Text geht
        // gekuerzt und ohne PII in den Turn-Record (events.jsonl).
        webagent_core::brain_score::update_pending_turn(|obs| {
            obs.phase = webagent_core::brain_score::SendPhase::Submit;
            obs.pasted_chars = Some(self.composer_char_count());
        });
        if let Some(banner) = self.detect_block_banner() {
            webagent_core::brain_score::update_pending_turn(|obs| {
                obs.banner = Some(webagent_core::brain_score::turn_banner(&banner));
            });
            return format!(
                "send_phase=submit: blockiert: kein Absende-Beweis nach {attempts} Versuchen -- Seite zeigt: {banner}"
            );
        }
        // Keine BEKANNTE Phrase getroffen. Frueher endete die Meldung hier — und
        // damit war das Entscheidende verschwiegen: WAS steht denn da?
        //
        // Real beobachtet am 05.08.2026 bei der Laengenmessung von claude: ab
        // 400.000 Zeichen schlug das Absenden fuenfmal fehl, Grund unbekannt.
        // Womoeglich war es genau die gesuchte Laengenablehnung, nur anders
        // formuliert als die Phrasenliste sie kennt. Ohne den Text laesst sich
        // die Liste nie erweitern, und die Messung raet weiter.
        // Erst die naheliegendste Frage beantworten: steht der Text ueberhaupt
        // im Composer? Am 05.08.2026 scheiterte das Absenden bei claude und
        // mistral reproduzierbar ab 400.000 Zeichen, und die Meldung behauptete
        // einen blockierenden Dialog. Es gab keinen — der Editor hatte den Text
        // schlicht nicht angenommen. Eine Vermutung als Ursache auszugeben, hat
        // die Suche in die falsche Richtung geschickt.
        let sent = self.last_sent.borrow();
        let intended = sent.chars().count();
        let reserve = WebBrainBackend::composer_length_reserve(&sent);
        let actual = self.composer_char_count();
        if intended > 0 && actual.saturating_add(reserve) < intended {
            return format!(
                "send_phase=submit: Absenden fehlgeschlagen nach {attempts} Versuchen: der Composer enthaelt \
                 nur {actual} von {intended} Zeichen — die Eingabe wurde von der \
                 Oberflaeche gekuerzt oder gar nicht uebernommen, es ist KEINE Blockade"
            );
        }
        // Eine Laengenablehnung muss kein Text sein. Am 05.08.2026 stand bei
        // mistral und claude ab 400.000 Zeichen die Eingabe VOLLSTAENDIG im
        // Composer, es gab keinen Dialog, und trotzdem ging nichts raus — bei
        // 200.000 dagegen reibungslos. Die Oberflaeche deaktiviert schlicht den
        // Absendeknopf. `looks_like_length_rejection` sucht in TEXTEN und kann
        // eine Ablehnung, die nur ein grauer Knopf ist, nie sehen.
        if self.send_button_disabled() == Some(true) {
            let hint = self
                .blocking_dialog_text()
                .map(|t| format!(" Dialog/Panel: \"{t}\""))
                .unwrap_or_default();
            return format!(
                "send_phase=submit: {SEND_DISABLED_MARKER}: Absendeknopf ist deaktiviert, obwohl der Text \
                 vollstaendig im Composer steht ({attempts} Versuche) — die Oberflaeche \
                 verweigert das Absenden ohne Meldung.{hint}"
            );
        }
        if let Some(overlay) = self.blocking_dialog_text() {
            return format!(
                "send_phase=submit: Absenden fehlgeschlagen: kein Absende-Beweis nach {attempts} Versuchen. \
                 Unbekannter Dialog ueber dem Composer, Text: \"{overlay}\" \
                 -- falls das eine Blockade ist, gehoert die Formulierung in BLOCK_PHRASES"
            );
        }
        format!(
            "send_phase=submit: Absenden fehlgeschlagen: kein Absende-Beweis nach {attempts} Versuchen \
             (Text steht vollstaendig im Composer, kein Dialog gefunden — moeglich \
             sind ein deaktivierter Absendeknopf oder eine stumm verworfene Eingabe)"
        )
    }

    /// Schreibt nur im expliziten Verifikationsmodus einen Screenshot und eine
    /// kompakte DOM-Diagnose. Das hält fehlgeschlagene Upload-Smokes
    /// untersuchbar, ohne im normalen Betrieb Chat-Inhalte mitzuschneiden.
    /// VERIFY_TRACE-only: DOM summary + screenshot after a failed trusted
    /// attach (qwen/zai/mistral). Keeps offscreen upload smokes diagnosable.
    pub(crate) fn capture_attach_failure_trace(&self) {
        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_none() {
            return;
        }
        let attach_selectors = Self::js_selectors(&self.sel("attach_button"));
        let upload_selectors = Self::js_selectors(&self.sel("file_upload_button"));
        let composer_selectors = Self::js_selectors(&self.sel("composer"));
        let expression = format!(
            r#"(function(){{
                function scan(selectors){{
                    var out=[];
                    for(var i=0;i<selectors.length;i++)try{{
                        var els=QA(selectors[i]);
                        for(var j=0;j<els.length;j++){{
                            var e=els[j],r=e.getBoundingClientRect(),s=getComputedStyle(e);
                            out.push({{selector:selectors[i],tag:e.tagName,
                                aria:e.getAttribute('aria-label'),title:e.getAttribute('title'),
                                cls:((e.className||'')+'').slice(0,120),
                                visible:r.width>0&&r.height>0&&s.display!=='none'&&s.visibility!=='hidden',
                                x:Math.round(r.x),y:Math.round(r.y),w:Math.round(r.width),h:Math.round(r.height)}});
                        }}
                    }}catch(error){{}}
                    return out;
                }}
                {prelude}
                var inputs=[];
                document.querySelectorAll('input[type=file]').forEach(function(i,idx){{
                    var r=i.getBoundingClientRect();
                    inputs.push({{idx:idx,multiple:!!i.multiple,files:i.files?i.files.length:0,
                        accept:i.accept||null,x:Math.round(r.x),y:Math.round(r.y),w:Math.round(r.width),h:Math.round(r.height)}});
                }});
                return {{
                    url:location.href,
                    inputs:inputs,
                    inputCount:inputs.length,
                    signalCards:document.querySelectorAll('[class*="image-thumbnail" i],[class*="attachment" i],[class*="file-preview" i],[data-attachment],img[src^="blob:"]').length,
                    attach:scan({attach}),
                    uploadMenu:scan({upload}),
                    composer:scan({composer})
                }};
            }})()"#,
            prelude = Self::JS_SEL_PRELUDE,
            attach = attach_selectors,
            upload = upload_selectors,
            composer = composer_selectors,
        );
        if let Ok(details) = self.eval(&expression) {
            eprintln!("[upload] attach failure DOM: {details}");
        } else {
            eprintln!(
                "[upload] attach failure summary: inputs={} files={} signal={}",
                self.file_input_count(),
                self.file_input_files_count(),
                self.attachment_signal_count()
            );
        }
        let path =
            std::env::temp_dir().join(format!("webagent-{}-attach-failure.png", self.brain_id));
        if let Some(driver) = self.driver.borrow_mut().as_mut() {
            match driver.capture_png() {
                Ok(png) => match std::fs::write(&path, png) {
                    Ok(()) => eprintln!("[upload] attach failure screenshot: {}", path.display()),
                    Err(error) => eprintln!("[upload] attach failure screenshot write: {error}"),
                },
                Err(error) => eprintln!("[upload] attach failure screenshot capture: {error}"),
            }
        }
    }

    pub(crate) fn capture_submit_failure_trace(&self) {
        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_none() {
            return;
        }
        let send_selectors = Self::js_selectors(&self.sel("send_button"));
        let composer_selectors = Self::js_selectors(&self.sel("composer"));
        let expression = format!(
            r#"(function(){{
                function scan(selectors){{
                    var out=[];
                    for(var i=0;i<selectors.length;i++)try{{
                        var els=QA(selectors[i]);
                        for(var j=0;j<els.length;j++){{
                            var e=els[j],r=e.getBoundingClientRect(),s=getComputedStyle(e);
                            var value=('value' in e)?(e.value||''):(e.innerText||e.textContent||'');
                            out.push({{selector:selectors[i],tag:e.tagName,cls:((e.className||'')+'').slice(0,180),
                                aria:e.getAttribute('aria-label'),disabled:e.disabled===true||e.getAttribute('aria-disabled')==='true',
                                pe:s.pointerEvents,parentPe:((e.parentElement&&getComputedStyle(e.parentElement))?getComputedStyle(e.parentElement).pointerEvents:null),
                                visible:r.width>0&&r.height>0&&s.display!=='none'&&s.visibility!=='hidden',x:r.x,y:r.y,w:r.width,h:r.height,
                                textLength:value.length,text:value.slice(0,500)}});
                        }}
                    }}catch(error){{}}
                    return out;
                }}
                {prelude}
                return {{send:scan({send}),composer:scan({composer})}};
            }})()"#,
            prelude = Self::JS_SEL_PRELUDE,
            send = send_selectors,
            composer = composer_selectors,
        );
        if let Ok(details) = self.eval(&expression) {
            eprintln!("[send] submit failure DOM: {details}");
        }
        let path =
            std::env::temp_dir().join(format!("webagent-{}-submit-failure.png", self.brain_id));
        if let Some(driver) = self.driver.borrow_mut().as_mut() {
            match driver.capture_png() {
                Ok(png) => match std::fs::write(&path, png) {
                    Ok(()) => eprintln!("[send] submit failure screenshot: {}", path.display()),
                    Err(error) => eprintln!("[send] submit failure screenshot write: {error}"),
                },
                Err(error) => eprintln!("[send] submit failure screenshot capture: {error}"),
            }
        }
    }

    /// Read-only DOM-Trace, wenn im Pflicht-Thread kein konfigurierter
    /// Send-Button getroffen wurde. Liefert Attribute/BoundingBox der
    /// interaktiven Elemente im Composer-Bereich, damit Selektor-Drift belegt
    /// statt geraten wird. Kein Textinhalt, kein Klick, kein Fill.
    pub(crate) fn capture_required_thread_send_failure_trace(&self) {
        let send_selectors = Self::js_selectors(&self.sel("send_button"));
        let composer_selectors = Self::js_selectors(&self.sel("composer"));
        let expression = format!(
            r#"(function(){{{prelude}
                function attrs(e){{
                    var d={{}};
                    for(var i=0;i<e.attributes.length;i++){{
                        var a=e.attributes[i];
                        if(/^(data-|aria-|type$|disabled$)/.test(a.name)) d[a.name]=a.value;
                    }}
                    return d;
                }}
                function info(e){{
                    var r=e.getBoundingClientRect(),s=getComputedStyle(e);
                    return {{tag:e.tagName.toLowerCase(),
                        visible:r.width>0&&r.height>0&&s.display!=='none'&&s.visibility!=='hidden',
                        disabled:e.disabled===true||e.getAttribute('aria-disabled')==='true',
                        pe:s.pointerEvents,
                        rect:[Math.round(r.x),Math.round(r.y),Math.round(r.width),Math.round(r.height)],
                        attrs:attrs(e)}};
                }}
                var c=null;
                for(var i=0;i<{composer}.length&&!c;i++)try{{c=Q({composer}[i]);}}catch(e){{}}
                var host=c?(c.closest('[data-hatch-composer-root]')||(c.parentElement&&c.parentElement.parentElement)||document.body):document.body;
                var all=document.querySelectorAll('button,[role=button],[data-pel-click],[data-testid],textarea');
                var out=[];
                for(var j=0;j<all.length;j++){{
                    var e=all[j];
                    if(e===c||(host.contains(e)&&(/send|senden|submit|chat_send_message/i.test(JSON.stringify(attrs(e)))||e.tagName==='BUTTON'))){{
                        if(out.length<40) out.push(info(e));
                    }}
                }}
                var matched=[];
                for(var k=0;k<{send}.length;k++)try{{
                    var m=QA({send}[k]);
                    for(var q=0;q<m.length;q++) matched.push(info(m[q]));
                }}catch(e){{}}
                return {{composerHost:(host&&host.getAttribute('data-testid'))||null,
                    sendSelectorMatches:matched,composerButtons:out}};
            }})()"#,
            prelude = Self::JS_SEL_PRELUDE,
            send = send_selectors,
            composer = composer_selectors,
        );
        if let Ok(details) = self.eval(&expression) {
            eprintln!("[send] required-thread send-button failure DOM: {details}");
        }
    }
}
