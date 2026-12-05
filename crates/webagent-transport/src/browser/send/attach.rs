//! Attach / Upload / Image-Gen Pfade fuer den Send-Weg.

use std::time::{Duration, Instant};

use serde_json::{json, Value};
use webagent_core::brain::BrainBackend;
use webagent_core::inference_types::{BrowserAttachment, BrowserAttachmentKind};

use super::super::WebBrainBackend;

impl WebBrainBackend {
    /// Aktiviert den expliziten Bildgenerator aus dem Composer-Werkzeugmenue.
    /// ChatGPT und Gemini bieten beide einen sichtbaren Eintrag "Bild
    /// erstellen"/"Create image" an. Ein normaler Textprompt routet im
    /// aktuell ausgewaehlten Webmodell nicht zwingend zum Bildtool.
    pub fn enable_image_generation_mode(&self) -> Result<(), String> {
        if !self.strat_flag("image_gen_enabled") {
            return Ok(());
        }
        let provider = self
            .strat_first("image_gen_provider_name")
            .unwrap_or_else(|| "ChatGPT".to_string());
        let surface_opened = if self.strat_flag("image_gen_open_trusted") {
            let deadline = Instant::now() + webagent_core::timeouts::send_submit_deadline();
            let mut opened = false;
            while Instant::now() < deadline {
                if self.open_attachment_surface_trusted() {
                    opened = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(350));
            }
            opened
        } else {
            self.open_attachment_surface()
        };
        if !surface_opened {
            return Err(format!(
                "{provider}-Werkzeugmenue konnte nicht geoeffnet werden"
            ));
        }
        std::thread::sleep(Duration::from_millis(500));
        let target = self.eval(
            r#"(()=>{const visible=e=>{const r=e.getBoundingClientRect(),s=getComputedStyle(e);return r.width>0&&r.height>0&&s.display!=='none'&&s.visibility!=='hidden'};const labels=['bild erstellen','create image','generate image','image erstellen'];const candidates=[...document.querySelectorAll('button,[role="menuitem"],[role="option"]')].filter(visible);for(const e of candidates){const text=((e.innerText||e.textContent||'')+' '+(e.getAttribute('aria-label')||'')).trim().toLowerCase();if(!labels.some(label=>text.includes(label)))continue;const r=e.getBoundingClientRect();return{x:r.left+r.width/2,y:r.top+r.height/2,disabled:e.disabled===true||e.getAttribute('aria-disabled')==='true',text:text.slice(0,160)}}return null})()"#,
        )?;
        if target.is_null() {
            return Err(format!(
                "{provider} bietet im Werkzeugmenue kein 'Bild erstellen' an"
            ));
        }
        if target
            .get("disabled")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            return Err(format!(
                "{provider}-Bildgenerator ist in diesem Profil/Modell nicht verfuegbar ({})",
                target
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
            ));
        }
        let x = target
            .get("x")
            .and_then(Value::as_f64)
            .ok_or_else(|| "Bildtool-Ziel ohne x-Koordinate".to_string())?;
        let y = target
            .get("y")
            .and_then(Value::as_f64)
            .ok_or_else(|| "Bildtool-Ziel ohne y-Koordinate".to_string())?;
        self.wake_renderer();
        let mut guard = self.driver.borrow_mut();
        guard
            .as_mut()
            .ok_or_else(|| "Backend nicht gestartet".to_string())?
            .click_at_trusted(x, y)
            .map_err(|error| format!("{provider}-Bildtool nicht anklickbar: {error}"))?;
        std::thread::sleep(Duration::from_millis(500));
        Ok(())
    }

    /// Bringt Oberflaechen, die Uploads nur in einem eigenen Modus annehmen,
    /// vor der Dateiuebergabe in diesen Zustand. DeepSeek zeigt den
    /// Datei-Chooser zwar auch in anderen Segmenten, aktiviert den Sendeknopf
    /// mit einem Bild aber nur in `Vision`.
    pub(crate) fn prepare_attachment_mode(
        &mut self,
        attachments: &[BrowserAttachment],
    ) -> Result<(), String> {
        let wants_image = attachments
            .iter()
            .any(|attachment| attachment.kind == BrowserAttachmentKind::Image);
        let Some(mode) = self.strat_first("attach_image_mode_segment") else {
            return Ok(());
        };
        if !wants_image {
            return Ok(());
        }

        if self.select_segment("mode_option", &mode).is_ok() {
            return Ok(());
        }

        // Wenn der Zielmodus bereits aktiv war, gibt es durch einen erneuten
        // Klick keine Zustandsaenderung und `select_segment` kann den Erfolg
        // nicht belegen. Ein einmaliger Wechsel ueber den alternativen Modus
        // erzeugt in diesem Fall einen messbaren Zustand; anschließend muss der
        // Zielmodus belegbar sein.
        if let Some(reset) = self.strat_first("attach_image_mode_reset") {
            let _ = self.select_segment("mode_option", &reset);
        }
        self.select_segment("mode_option", &mode)
            .map(|_| ())
            .map_err(|error| format!("Bildmodus '{mode}' nicht aktivierbar: {error}"))
    }

    pub(crate) fn attach_files(&mut self, attachments: &[BrowserAttachment]) -> Result<(), String> {
        if attachments.is_empty() {
            return Ok(());
        }
        // Offscreen tiles often keep the renderer frozen until a pointer nudge;
        // trusted CDP FileChooser/Drag still needs a live document. Reveal is
        // only a last-resort fallback for qwen/zai/mistral (see below).
        self.wake_renderer();
        let native_image_paste = attachments
            .iter()
            .all(|attachment| attachment.kind == BrowserAttachmentKind::Image);
        let kimi_image_paste = self.strat_flag("attach_image_paste") && native_image_paste;
        let trusted_first = self.strat_flag("attach_trusted_cdp");
        let already_revealed = self.revealed.get();
        let mut revealed_for_attach = false;

        self.open_upload_surface_and_wait();
        // Provider wie Kimi hydrieren alte Draft-Karten erst beim Öffnen der
        // Attach-Oberfläche; erst jetzt sind sie zuverlässig löschbar.
        // qwen/zai/mistral only need a short settle before the trusted CDP path.
        let settle_ms = self.strat_ms("attach_settle_ms", 250);
        std::thread::sleep(Duration::from_millis(settle_ms));
        self.remove_all_attachment_previews();
        std::thread::sleep(Duration::from_millis(
            self.strat_ms("attach_draft_settle_ms", 50),
        ));
        // A failed Kimi upload leaves an error tile which disables Send and
        // cannot always be dismissed while the Vue uploader is still in its
        // failed state.  This is a stale *draft*, not part of the API
        // request.  Reset that draft once and continue in a clean chat rather
        // than replaying the stale files forever.
        if self.strat_flag("attach_reset_stale_drafts") && self.attachment_signal_count() > 0 {
            if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                eprintln!("[upload] Kimi stale failed attachment: reset clean draft");
            }
            self.new_chat()?;
            std::thread::sleep(Duration::from_millis(900));
            self.remove_all_attachment_previews();
            if self.attachment_signal_count() > 0 {
                return Err(
                    "Kimi konnte einen fehlgeschlagenen Altanhang auch nach dem Chat-Reset nicht verwerfen"
                        .into(),
                );
            }
        }
        let files: Vec<Value> = attachments
            .iter()
            .map(|attachment| {
                json!({
                    "name": attachment.file_name,
                    "mime": attachment.mime_type,
                    "data": base64_encode(&attachment.data),
                })
            })
            .collect();
        let serialized = serde_json::to_string(&files)
            .map_err(|error| format!("Dateianhaenge nicht serialisierbar: {error}"))?;
        let native_files: Vec<(String, Vec<u8>)> = attachments
            .iter()
            .map(|attachment| (attachment.file_name.clone(), attachment.data.clone()))
            .collect();

        // qwen/zai/mistral: synthetic FileList/paste is rejected by the SPA.
        // Prefer CDP FileChooser + Input.dispatchDragEvent (via PageDriver
        // set_file_input_files) even when the hidden input is not yet counted,
        // and only reveal onscreen as a fallback if that trusted path fails.
        if trusted_first {
            if self.confirm_native_cdp_upload(attachments, &native_files) {
                return Ok(());
            }
            // Mistral still accepts OS clipboard paste when the window is alive;
            // try it offscreen before paying for a reveal.
            if self.strat_flag("attach_clipboard_paste")
                && native_image_paste
                && self.paste_images_via_native_clipboard(attachments)
            {
                return Ok(());
            }
            if !already_revealed {
                if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                    eprintln!(
                        "[upload] trusted CDP upload unconfirmed offscreen; reveal-on-attach fallback"
                    );
                }
                if self.reveal_onscreen().is_ok() {
                    revealed_for_attach = true;
                    // In-process reveal (not HomBot show/hide): give the SPA a
                    // moment to layout onscreen before re-arming the chooser.
                    std::thread::sleep(Duration::from_millis(450));
                    self.wake_renderer();
                    std::thread::sleep(Duration::from_millis(150));
                    self.open_upload_surface_and_wait();
                    // Force a trusted attach click after reveal even if the
                    // earlier offscreen pass already "opened" something.
                    let _ = self.open_attachment_surface_trusted()
                        || self.click_visible_real("attach_button");
                    if !self.sel("file_upload_button").is_empty() {
                        std::thread::sleep(Duration::from_millis(200));
                        let _ = self.click_visible_real("file_upload_button")
                            || self.click_first("file_upload_button");
                    }
                    if self.confirm_native_cdp_upload(attachments, &native_files) {
                        if revealed_for_attach {
                            self.park_if_revealed();
                        }
                        return Ok(());
                    }
                    if self.strat_flag("attach_clipboard_paste")
                        && native_image_paste
                        && self.paste_images_via_native_clipboard(attachments)
                    {
                        if revealed_for_attach {
                            self.park_if_revealed();
                        }
                        return Ok(());
                    }
                }
            }
            if revealed_for_attach {
                self.park_if_revealed();
            }
            self.capture_attach_failure_trace();
            return Err(format!(
                "Browseroberflaeche stellt keinen nutzbaren Datei-Upload bereit (no_file_input_and_paste_not_confirmed; brain={}; inputs={}; files={}; signal={}; reveal={})",
                self.brain_id,
                self.file_input_count(),
                self.file_input_files_count(),
                self.attachment_signal_count(),
                revealed_for_attach || already_revealed
            ));
        }

        // Kimi dokumentiert Ctrl-V aus der Zwischenablage als primaeren
        // Bildpfad. Der synthetische DataTransfer-Event darunter wird von
        // Kimi zwar dispatcht, aber als untrusted verworfen; der native
        // Clipboard-Pfad schreibt deshalb zuerst ein echtes CF_DIB und loest
        // eine trusted CDP-Tastatursequenz aus.
        if self.strat_flag("attach_image_paste")
            && native_image_paste
            && self.paste_images_via_native_clipboard(attachments)
        {
            return Ok(());
        }
        // Kimi's transient file input is acknowledged by WebView2 but its
        // Vue uploader only enables Send after the editor's paste/drop handler
        // has seen the File objects. Prefer that browser-native path first.
        if self.strat_flag("attach_inject_file_objects")
            && !kimi_image_paste
            && self.inject_attachments_via_paste_or_drop(&serialized)
            && self.send_button_is_enabled()
        {
            return Ok(());
        }
        if self.file_input_count() == 0 {
            if self.inject_attachments_via_paste_or_drop(&serialized) {
                return Ok(());
            }
            return Err(
                "Browseroberflaeche stellt keinen nutzbaren Datei-Upload bereit \
                 (no_file_input_and_paste_not_confirmed)"
                    .into(),
            );
        }
        if self.confirm_native_cdp_upload(attachments, &native_files) {
            return Ok(());
        }
        if kimi_image_paste {
            // Kimi rejects synthetic File/DataTransfer events.  Do not fall
            // through after both trusted channels failed: a rejected synthetic
            // event creates a red tile and poisons the next composer state.
            return Err(
                "Kimi hat das Bild weder über den nativen Datei- noch den Zwischenablagepfad übernommen"
                    .into(),
            );
        }
        let expression = format!(
            r#"(function(files){{
                try {{
                    var inputs=Array.from(document.querySelectorAll('input[type=file]'));
                    if(!inputs.length) return {{ok:false,error:'no_file_input'}};
                    var input=inputs.find(function(candidate){{return candidate.multiple;}})||inputs[0];
                    if(typeof DataTransfer==='undefined') return {{ok:false,error:'no_data_transfer'}};
                    var transfer=new DataTransfer();
                    for(var i=0;i<files.length;i++){{
                        var binary=atob(files[i].data), bytes=new Uint8Array(binary.length);
                        for(var j=0;j<binary.length;j++) bytes[j]=binary.charCodeAt(j);
                        transfer.items.add(new File([bytes],files[i].name,{{type:files[i].mime}}));
                    }}
                    input.files=transfer.files;
                    input.dispatchEvent(new Event('input',{{bubbles:true}}));
                    input.dispatchEvent(new Event('change',{{bubbles:true}}));
                    return {{ok:true,count:transfer.files.length}};
                }} catch(error) {{ return {{ok:false,error:String(error)}}; }}
            }})({serialized})"#
        );
        let signal_before = self.attachment_signal_count();
        let result = self.eval(&expression)?;
        if result.get("ok").and_then(Value::as_bool) != Some(true) {
            let reason = result
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            return Err(format!(
                "Browseroberflaeche stellt keinen nutzbaren Datei-Upload bereit ({reason})"
            ));
        }
        let count = result.get("count").and_then(Value::as_u64).unwrap_or(0);
        if count != attachments.len() as u64 {
            // Some WebView/SPA combinations expose DataTransfer but silently
            // reject assigning its FileList to the hidden input. Give the
            // page's native paste/drop handler one chance before failing the
            // request; only a new visible preview is accepted as proof.
            if self.attachment_signal_count() > signal_before {
                return Ok(());
            }
            if self.inject_attachments_via_paste_or_drop(&serialized) {
                return Ok(());
            }
            return Err(format!(
                "Browseroberflaeche hat nur {count} von {} Dateien uebernommen",
                attachments.len()
            ));
        }
        Ok(())
    }

    /// Opens the attach control (and mistral's second-step upload menu), then
    /// waits briefly for a dynamic `input[type=file]`.
    pub(crate) fn open_upload_surface_and_wait(&self) {
        if self.file_input_count() > 0 {
            return;
        }
        let trusted_first = self.strat_flag("attach_trusted_cdp");
        // qwen/zai ignore untrusted toolbar clicks for the file chooser; prefer
        // a trusted pointer first, then fall back to the DOM click path.
        let opened = if trusted_first {
            let trusted =
                self.open_attachment_surface_trusted() || self.click_visible_real("attach_button");
            let untrusted = if trusted {
                false
            } else {
                self.open_attachment_surface()
            };
            // If an untrusted click "succeeded" but mounted nothing, retry trusted.
            if !trusted && untrusted && self.file_input_count() == 0 {
                let _ = self.open_attachment_surface_trusted()
                    || self.click_visible_real("attach_button");
            }
            trusted || untrusted
        } else {
            self.open_attachment_surface() || self.open_attachment_surface_trusted()
        };
        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
            eprintln!(
                "[upload] open attachment surface: opened={opened} inputs_before_wait={} attach_sels={} upload_menu_sels={} signal={}",
                self.file_input_count(),
                self.sel("attach_button").len(),
                self.sel("file_upload_button").len(),
                self.attachment_signal_count()
            );
        }
        // Mistral's plus button opens a toolkit menu. The actual file
        // input is mounted only after selecting "Upload files" from that
        // menu, so perform the provider-configured second step before
        // polling for the dynamic input.
        if !self.sel("file_upload_button").is_empty() {
            std::thread::sleep(Duration::from_millis(250));
            if trusted_first {
                let _ = self.click_visible_real("file_upload_button")
                    || self.click_first("file_upload_button");
            } else {
                let _ = self.click_first("file_upload_button");
            }
        }
        // Trusted-first brains may open an intercepted chooser without ever
        // mounting a durable input — keep the wait short so CDP can proceed.
        let wait_secs = if trusted_first { 2 } else { 5 };
        let deadline = Instant::now() + Duration::from_secs(wait_secs);
        while Instant::now() < deadline {
            if self.file_input_count() > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }

    /// Trusted CDP upload: `PageDriver::set_file_input_files` (FileChooser
    /// intercept + `DOM.setFileInputFiles`, with `Input.dispatchDragEvent`
    /// fallback inside the WebView runtime). Returns true only when a preview
    /// signal or input.files proof confirms takeover.
    pub(crate) fn confirm_native_cdp_upload(
        &self,
        attachments: &[BrowserAttachment],
        native_files: &[(String, Vec<u8>)],
    ) -> bool {
        // Even with zero visible inputs, attempt the native channel: the CDP
        // helper re-queries `input[type=file]` and can open an intercepted
        // chooser once the SPA mounts one after the surface click.
        self.wake_renderer();
        let signal_before_native = self.attachment_signal_count();
        let native_result = self.set_file_input_files_native(native_files);
        if let Err(error) = &native_result {
            if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                eprintln!("[upload] native file-input path unavailable: {error}");
            }
            return false;
        }
        let _ = self.dispatch_file_input_events();
        let deadline = Instant::now() + webagent_core::timeouts::send_response_deadline();
        let soft_ready = Instant::now() + webagent_core::timeouts::browser_settle();
        let mut native_files_observed = false;
        while Instant::now() < deadline {
            let signal_now = self.attachment_signal_count();
            let file_count_now = self.file_input_files_count();
            if file_count_now >= attachments.len() {
                native_files_observed = true;
            }
            if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                eprintln!(
                    "[upload] native proof: files={file_count_now}/{} signal={signal_now} (before={signal_before_native})",
                    attachments.len()
                );
            }
            // A trusted CDP drag/drop can produce a visible provider
            // preview even when WebView2 keeps `input.files` empty.
            if signal_now > signal_before_native {
                return true;
            }
            // Vue/React uploader copy the File into their own state and
            // immediately replace or clear the hidden input.
            if native_files_observed && file_count_now == 0 {
                return true;
            }
            if native_files_observed && Instant::now() >= soft_ready {
                return true;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        if self.file_input_files_count() >= attachments.len() {
            return true;
        }
        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
            eprintln!(
                "[upload] native path returned but input.files has {} of {} files",
                self.file_input_files_count(),
                attachments.len()
            );
        }
        // Mistral/qwen/zai recreate or clear the transient input after an
        // intercepted chooser / drag transaction. WebView2 can report no
        // durable input even though the native call was accepted. Let the
        // vision turn decide; callers still fail without a RED reply.
        // Only soft-accept when the control vanished (not when an empty
        // input is still sitting there after a failed FileList write).
        if self.strat_flag("attach_trusted_cdp") && self.file_input_count() == 0 {
            if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                eprintln!(
                    "[upload] {} replaced/cleared native chooser input; continue to provider proof",
                    self.brain_id
                );
            }
            return true;
        }
        false
    }

    pub(crate) fn remove_all_attachment_previews(&self) {
        // Die Kachelleiste ist ein Carousel: mehrere Delete-Container koennen
        // gleichzeitig sichtbar sein, waehrend ein einfacher Selektor-Klick
        // immer nur den ersten Treffer erreicht. Koordinaten deshalb in einem
        // Roundtrip sammeln und jeden sichtbaren Treffer trusted anklicken.
        for _ in 0..4 {
            let coords = self
                .eval(r#"(function(){var a=[];document.querySelectorAll('[class*="image-thumbnail" i],[class*="attachment" i],[class*="file-preview" i],[data-attachment]').forEach(function(c){var b=c.querySelector('[class*="delete-icon" i],[class*="remove-icon" i],[class*="delete" i],[class*="remove" i],[aria-label*="remove" i],[aria-label*="löschen" i]');if(!b)b=c;try{b.dispatchEvent(new MouseEvent('mouseenter',{bubbles:true}));b.dispatchEvent(new MouseEvent('mouseover',{bubbles:true}));}catch(e){}var r=b.getBoundingClientRect();if(r.width>0&&r.height>0)a.push({x:r.left+r.width/2,y:r.top+r.height/2});});return a;})()"#)
                .unwrap_or(Value::Null);
            let mut clicked = false;
            if let Some(items) = coords.as_array() {
                if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                    eprintln!(
                        "[upload] stale attachment controls visible: {}",
                        items.len()
                    );
                }
                let mut guard = self.driver.borrow_mut();
                if let Some(driver) = guard.as_mut() {
                    for item in items {
                        if let (Some(x), Some(y)) = (
                            item.get("x").and_then(Value::as_f64),
                            item.get("y").and_then(Value::as_f64),
                        ) {
                            let result = driver.click_at_trusted(x, y);
                            if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                                eprintln!(
                                    "[upload] stale control click ({x:.1},{y:.1}): {result:?}"
                                );
                            }
                            clicked |= result.is_ok();
                        }
                    }
                }
            }
            if !clicked {
                break;
            }
            std::thread::sleep(Duration::from_millis(180));
        }
        for _ in 0..32 {
            if !self.click_visible_real("attachment_delete")
                && !self.click_first("attachment_delete")
                // Kimi calls its failed upload tile an `image-thumbnail`,
                // and intentionally exposes its delete control only through
                // the provider-specific selector set.  Do not leave those
                // cards in the composer: they disable Send for the entire
                // next request.
                && !self.click_visible_real("failed_attachment_delete")
                && !self.click_first("failed_attachment_delete")
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        // Kimi's current Vue surface wires removal to the small
        // `.image-delete-icon` child rather than to the surrounding container.
        // The trusted CDP coordinates above are retained for providers that
        // require pointerdown, but WebView2 can reject those coordinates with
        // E_INVALIDARG while the off-screen window is inactive. A direct
        // bubbling click on the actual icon is the reliable cleanup fallback
        // and does not open a file dialog.
        let _ = self.eval(
            r#"(function(){var n=0;document.querySelectorAll('[class*="image-thumbnail" i],[class*="attachment" i],[class*="file-preview" i],[data-attachment]').forEach(function(card){var b=card.querySelector('[class*="delete-icon" i],[class*="remove-icon" i],[class*="delete" i],[class*="remove" i],[aria-label*="remove" i],[aria-label*="löschen" i]');try{if(b){['pointerdown','mousedown','pointerup','mouseup'].forEach(function(t){b.dispatchEvent(new MouseEvent(t,{bubbles:true,cancelable:true,view:window,button:0}));});b.click();n++;}}catch(e){}});return n;})()"#,
        );
    }

    pub(crate) fn send_button_is_enabled(&self) -> bool {
        self.eval_bool("(function(){var e=document.querySelector('.send-button-container,button[type=submit]');return !!e && !e.classList.contains('disabled') && e.getAttribute('aria-disabled')!=='true' && e.disabled!==true;})()")
    }

    pub(crate) fn set_file_input_files_native(
        &self,
        files: &[(String, Vec<u8>)],
    ) -> Result<(), String> {
        let mut guard = self.driver.borrow_mut();
        let driver = guard
            .as_mut()
            .ok_or_else(|| "Backend nicht gestartet".to_string())?;
        driver
            .set_file_input_files(files)
            .map_err(|error| error.to_string())
    }

    /// Fuegt Kimi-Bilder ueber die echte Zwischenablage ein. Der Aufruf ist
    /// absichtlich Kimi-spezifisch: andere Anbieter akzeptieren den
    /// vertrauenswuerdigen File-Input-Kanal und sollen weder die globale
    /// Nutzer-Zwischenablage ueberschreiben noch eine zweite Preview erzeugen.
    pub(crate) fn paste_images_via_native_clipboard(
        &self,
        attachments: &[BrowserAttachment],
    ) -> bool {
        let images: Vec<&BrowserAttachment> = attachments
            .iter()
            .filter(|attachment| attachment.kind == BrowserAttachmentKind::Image)
            .collect();
        if images.is_empty() {
            return false;
        }
        let before = self.attachment_signal_count();
        for attachment in images {
            if !self.focus_composer_for_clipboard_paste() {
                if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                    eprintln!("[upload] Kimi clipboard paste: composer nicht fokussierbar");
                }
                return false;
            }
            let result = {
                let mut guard = self.driver.borrow_mut();
                let Some(driver) = guard.as_mut() else {
                    return false;
                };
                driver.paste_image_from_clipboard(&attachment.mime_type, &attachment.data)
            };
            if let Err(error) = result {
                if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                    eprintln!("[upload] Kimi clipboard paste unavailable: {error}");
                }
                return false;
            }
            // Kimi rendert die Preview asynchron nach dem trusted key event.
            // Bei mehreren Bildern reicht ein kurzer Abstand, damit der
            // zweite Paste nicht in den noch laufenden Vue-Handler faellt.
            std::thread::sleep(Duration::from_millis(350));
        }
        let deadline = Instant::now() + webagent_core::timeouts::send_verify_deadline();
        while Instant::now() < deadline {
            // The prompt text is inserted only after this helper returns, so
            // Kimi correctly keeps its Send button disabled at this stage.
            // A new preview/attachment signal is the upload proof; `send()`
            // performs the separate post-text enabled-button check.
            if self.attachment_signal_count() > before {
                return true;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        false
    }

    /// Fokussiert den aktuellen Composer ohne den off-screen WebView als
    /// Windows-Fenster zu aktivieren. CDP uebernimmt danach die trusted
    /// Ctrl-V-Ereignisse; dadurch bleibt die TUI im Vordergrund.
    pub(crate) fn focus_composer_for_clipboard_paste(&self) -> bool {
        // Focus without fill_composer — still needs the renderer wake for
        // headed NOACTIVATE tiles, or Ctrl-V lands on a frozen document.
        self.wake_renderer();
        let composer = self.sel_js(
            "composer",
            &[
                "div[contenteditable='true']",
                "textarea",
                "[role='textbox']",
            ],
        );
        let expression = format!(
            r#"(function(selectors){{
                for(var i=0;i<selectors.length;i++){{
                    try{{
                        var els=document.querySelectorAll(selectors[i]);
                        for(var j=0;j<els.length;j++){{
                            var r=els[j].getBoundingClientRect(),s=getComputedStyle(els[j]);
                            if(r.width>0&&r.height>0&&s.display!=='none'&&s.visibility!=='hidden){{
                                // WebView2 can keep document.activeElement on
                                // the body for an off-screen, WS_EX_NOACTIVATE
                                // window even though the editor's own focus()
                                // path is accepted by Chromium. The trusted
                                // CDP key event below targets this focused
                                // editor; requiring strict activeElement
                                // equality here would incorrectly reject the
                                // working paste path before it is attempted.
                                els[j].focus();
                                return true;
                            }}
                        }}
                    }}catch(e){{}}
                }}
                return false;
            }})({composer})"#
        );
        let result = self.eval(&expression);
        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
            eprintln!("[upload] Kimi composer focus result: {result:?}");
        }
        result.is_ok()
    }

    pub(crate) fn dispatch_file_input_events(&self) -> bool {
        // Prefer the last-mounted input (SPA remounts) and bubble input+change
        // on every file input so Vue/React listeners still see the event even
        // when querySelector's first hit is a stale empty control.
        self.eval(
            r#"(function(){
                var inputs=document.querySelectorAll('input[type=file]');
                if(!inputs.length)return false;
                var ok=false;
                for(var i=0;i<inputs.length;i++){
                    try{
                        inputs[i].dispatchEvent(new Event('input',{bubbles:true,cancelable:true}));
                        inputs[i].dispatchEvent(new Event('change',{bubbles:true,cancelable:true}));
                        try{inputs[i].dispatchEvent(new InputEvent('input',{bubbles:true,cancelable:true}));}catch(e0){}
                        ok=true;
                    }catch(e){}
                }
                return ok;
            })()"#,
        )
        .ok()
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
    }

    pub(crate) fn file_input_files_count(&self) -> usize {
        self.eval(
            "(function(){var n=0;document.querySelectorAll('input[type=file]').forEach(function(i){n+=i.files?i.files.length:0;});return n;})()",
        )
        .ok()
        .and_then(|value| value.as_u64())
        .unwrap_or(0) as usize
    }

    /// Liefert die Anzahl der Datei-Inputs im aktuellen DOM. Das ist absichtlich
    /// kein Selektor-Proof: ein Input kann unsichtbar sein, aber trotzdem der
    /// korrekte React-Upload-Kanal der Seite.
    pub(crate) fn file_input_count(&self) -> usize {
        self.eval("document.querySelectorAll('input[type=file]').length")
            .ok()
            .and_then(|value| value.as_u64())
            .unwrap_or(0) as usize
    }

    /// Öffnet die Upload-Oberfläche über konfigurierte, provider-spezifische
    /// Attach-Selektoren. Der Aufruf bleibt bewusst untrusted, damit kein
    /// nativer Dateidialog geöffnet wird; anschließend übernimmt der
    /// `DataTransfer`- bzw. Paste-Pfad die eigentliche Dateiübergabe.
    ///
    /// Uses `Q`/`QA` (JS prelude) so Playwright `:has-text` / `text=` entries
    /// in `attach_button` actually resolve — raw `querySelectorAll` cannot.
    pub(crate) fn open_attachment_surface(&self) -> bool {
        let selectors = self.sel("attach_button");
        if selectors.is_empty() {
            return false;
        }
        let list_js = Self::js_selectors(&selectors);
        let composer_selectors = self.sel_js(
            "composer",
            &[
                "div[contenteditable='true']",
                "textarea",
                "[role='textbox']",
            ],
        );
        let expression = format!(
            r#"(function(composerSelectors){{
                {prelude}
                var S={list_js};
                function visible(el){{
                    if(!el)return false;
                    var r=el.getBoundingClientRect(),s=window.getComputedStyle(el);
                    return r.width>0&&r.height>0&&s.display!=='none'&&s.visibility!=='hidden';
                }}
                var composerRects=[];
                for(var c=0;c<composerSelectors.length;c++){{
                    try{{var cs=document.querySelectorAll(composerSelectors[c]);
                        for(var ci=0;ci<cs.length;ci++)if(visible(cs[ci]))composerRects.push(cs[ci].getBoundingClientRect());
                    }}catch(e){{}}
                }}
                function nearComposer(el){{
                    if(!composerRects.length)return true;
                    var r=el.getBoundingClientRect();
                    for(var i=0;i<composerRects.length;i++){{
                        var c=composerRects[i];
                        if(r.y>=c.y-120&&r.y<=c.bottom+120&&r.x>=c.x-180&&r.x<=c.right+180)return true;
                    }}
                    return false;
                }}
                for(var i=0;i<S.length;i++){{
                    try{{
                        var found=QA(S[i]);
                        for(var j=0;j<found.length;j++){{
                            var el=found[j];
                            if(!visible(el)||!nearComposer(el))continue;
                            var target=el.closest('button,[role=button],label')||el;
                            if(!visible(target)||!nearComposer(target))continue;
                            target.click();
                            return {{ok:true,selector:S[i]}};
                        }}
                    }}catch(e){{}}
                }}
                return {{ok:false,error:'no_attach_control'}};
            }})({composer_selectors})"#,
            prelude = Self::JS_SEL_PRELUDE,
            list_js = list_js,
            composer_selectors = composer_selectors
        );
        self.eval(&expression)
            .ok()
            .and_then(|value| value.get("ok").and_then(Value::as_bool))
            .unwrap_or(false)
    }

    /// Trusted pointer on the attach control. Needed when the SPA ignores
    /// untrusted DOM `click()` (Gemini menu; qwen/zai file chooser trigger).
    /// Uses `Q`/`QA` so `:has-text` attach selectors resolve, and prefers
    /// controls in the composer band (avoids sidebar false hits).
    pub(crate) fn open_attachment_surface_trusted(&self) -> bool {
        let selectors = self.sel("attach_button");
        if selectors.is_empty() {
            return false;
        }
        let list_js = Self::js_selectors(&selectors);
        let composer_selectors = self.sel_js(
            "composer",
            &[
                "div[contenteditable='true']",
                "textarea",
                "[role='textbox']",
            ],
        );
        let expression = format!(
            r#"(function(composerSelectors){{
                {prelude}
                var S={list_js};
                function visible(el){{
                    if(!el)return false;
                    var r=el.getBoundingClientRect(),s=window.getComputedStyle(el);
                    return r.width>0&&r.height>0&&s.display!=='none'&&s.visibility!=='hidden';
                }}
                var composerRects=[];
                for(var c=0;c<composerSelectors.length;c++){{
                    try{{var cs=document.querySelectorAll(composerSelectors[c]);
                        for(var ci=0;ci<cs.length;ci++)if(visible(cs[ci]))composerRects.push(cs[ci].getBoundingClientRect());
                    }}catch(e){{}}
                }}
                function nearComposer(el){{
                    if(!composerRects.length)return true;
                    var r=el.getBoundingClientRect();
                    for(var i=0;i<composerRects.length;i++){{
                        var c=composerRects[i];
                        if(r.y>=c.y-140&&r.y<=c.bottom+140&&r.x>=c.x-220&&r.x<=c.right+220)return true;
                    }}
                    return false;
                }}
                for(var i=0;i<S.length;i++){{
                    try{{
                        var found=QA(S[i]);
                        for(var j=0;j<found.length;j++){{
                            var e=(found[j].closest('button,[role=button],label')||found[j]);
                            if(!visible(e)||!nearComposer(e))continue;
                            var r=e.getBoundingClientRect();
                            return {{x:r.left+r.width/2,y:r.top+r.height/2,selector:S[i]}};
                        }}
                    }}catch(e){{}}
                }}
                return null;
            }})({composer_selectors})"#,
            prelude = Self::JS_SEL_PRELUDE,
            list_js = list_js,
            composer_selectors = composer_selectors
        );
        let target = match self.eval(&expression) {
            Ok(value) if !value.is_null() => value,
            _ => return false,
        };
        let Some((x, y)) = target
            .get("x")
            .and_then(Value::as_f64)
            .zip(target.get("y").and_then(Value::as_f64))
        else {
            return false;
        };
        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
            eprintln!(
                "[upload] attach button found: coords=({x:.1},{y:.1}) selector={:?}",
                target.get("selector").and_then(Value::as_str)
            );
        }
        self.wake_renderer();
        let clicked = self
            .driver
            .borrow_mut()
            .as_mut()
            .is_some_and(|driver| driver.click_at_trusted(x, y).is_ok());
        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
            eprintln!("[upload] attach click done={clicked}");
        }
        clicked
    }

    /// Fallback für Provider, die Uploads über `paste`/`drop` am Composer
    /// annehmen, aber kein dauerhaftes `input[type=file]` im DOM halten. Das
    /// Ergebnis wird nicht blind als Erfolg gewertet: erst ein sichtbares
    /// Attachment-Signal nach dem Dispatch darf den Turn fortsetzen.
    pub(crate) fn inject_attachments_via_paste_or_drop(&self, serialized: &str) -> bool {
        let composer = self.sel_js(
            "composer",
            &[
                "div[contenteditable='true']",
                "textarea",
                "[role='textbox']",
            ],
        );
        let before = self.attachment_signal_count();
        let expression = format!(
            r#"(function(files,composerSelectors){{
                try{{
                    if(typeof DataTransfer==='undefined')return {{ok:false,error:'no_data_transfer'}};
                    var transfer=new DataTransfer();
                    for(var i=0;i<files.length;i++){{
                        var raw=atob(files[i].data),bytes=new Uint8Array(raw.length);
                        for(var j=0;j<raw.length;j++)bytes[j]=raw.charCodeAt(j);
                        transfer.items.add(new File([bytes],files[i].name,{{type:files[i].mime}}));
                    }}
                    var target=null;
                    for(var s=0;s<composerSelectors.length&&!target;s++){{
                        try{{
                            var els=document.querySelectorAll(composerSelectors[s]);
                            for(var k=0;k<els.length;k++){{
                                var r=els[k].getBoundingClientRect();
                                if(r.width>0&&r.height>0){{target=els[k];break;}}
                            }}
                        }}catch(e){{}}
                    }}
                    if(!target)return {{ok:false,error:'no_composer'}};
                    try{{target.focus();}}catch(e){{}}
                    var pasted=false;
                    try{{pasted=target.dispatchEvent(new ClipboardEvent('paste',{{bubbles:true,cancelable:true,clipboardData:transfer}}))||pasted;}}catch(e){{
                        try{{var pe=new Event('paste',{{bubbles:true,cancelable:true}});Object.defineProperty(pe,'clipboardData',{{value:transfer}});pasted=target.dispatchEvent(pe)||pasted;}}catch(e2){{}}
                    }}
                    try{{pasted=target.dispatchEvent(new DragEvent('drop',{{bubbles:true,cancelable:true,dataTransfer:transfer}}))||pasted;}}catch(e){{
                        try{{var de=new Event('drop',{{bubbles:true,cancelable:true}});Object.defineProperty(de,'dataTransfer',{{value:transfer}});pasted=target.dispatchEvent(de)||pasted;}}catch(e2){{}}
                    }}
                    return {{ok:true,dispatched:pasted,count:transfer.files.length}};
                }}catch(error){{return {{ok:false,error:String(error)}};}}
            }})({serialized},{composer})"#
        );
        let dispatched = self
            .eval(&expression)
            .ok()
            .and_then(|value| value.get("ok").and_then(Value::as_bool))
            .unwrap_or(false);
        if !dispatched {
            return false;
        }
        let deadline = Instant::now() + webagent_core::timeouts::send_response_deadline();
        while Instant::now() < deadline {
            // Einige UIs bündeln mehrere Dateien in einem einzigen Preview-
            // Container. Ein neues sichtbares Signal belegt deshalb den
            // Paste/Drop-Kanal; die exakte Dateianzahl kann nur der native
            // `input.files`-Pfad sicher bestätigen.
            if self.attachment_signal_count() > before {
                return true;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        false
    }

    /// Konservatives, providerneutrales Signal für ein angehängtes Vorschau-
    /// Element. Bestehende History wird über den Vorher-Nachher-Vergleich
    /// herausgerechnet; reine Datei-Inputs zählen nicht als Vorschau.
    pub(crate) fn attachment_signal_count(&self) -> usize {
        let expression = r#"(function(){
            var sels=[
                '[data-attachment]','[data-testid*="attachment" i]',
                '[data-testid*="file" i]','[class*="attachment" i]',
                '[class*="file-preview" i]','[class*="image-thumbnail" i]','img[src^="blob:"]',
                '[aria-label*="attachment" i]','[aria-label*="angehängt" i]'
            ],n=0;
            for(var i=0;i<sels.length;i++)try{
                var els=document.querySelectorAll(sels[i]);
                for(var j=0;j<els.length;j++){
                    var e=els[j],r=e.getBoundingClientRect(),s=window.getComputedStyle(e);
                    if(r.width>0&&r.height>0&&s.display!=='none'&&s.visibility!=='hidden')n++;
                }
            }catch(e){}
            return n;
        })()"#;
        self.eval(expression)
            .ok()
            .and_then(|value| value.as_u64())
            .unwrap_or(0) as usize
    }
}

/// Kleine, dependency-freie Base64-Kodierung fuer den Transfer in den
/// JavaScript-Seitenkontext. Die API-Schicht validiert die Eingabegroesse vorab.
fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        out.push(ALPHABET[(first >> 2) as usize] as char);
        out.push(ALPHABET[((first & 0x03) << 4 | second >> 4) as usize] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[((second & 0x0f) << 2 | third >> 6) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[(third & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}
