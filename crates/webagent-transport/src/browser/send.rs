//! Senden einer Nachricht in den Composer plus Absende-Beweis
//! (`verify_submitted`) und Block-Banner-Erkennung waehrend des Sendens.
//!
//! Extrahiert aus `mod.rs` am 2026-08-09 (browser-Split). Sibling-Zugriff:
//! `send_generic` und `detect_block_banner` sind `pub(crate)`, weil `backend`
//! (Driver-Dispatch) und `verify` sie aufrufen. Die Banner-Pruefungen kommen
//! per `use super::blocking`.

use std::time::{Duration, Instant};

use serde_json::{json, Value};
use webagent_core::brain::BrainBackend;
use webagent_core::inference_types::{BrowserAttachment, BrowserAttachmentKind};

use super::blocking::{banner_is_prompt_echo, block_banner_expr, is_technical_block_phrase_list};
use super::WebBrainBackend;

/// Wie viele 250-ms-Runden auf den Absende-Beweis gewartet wird.
///
/// Bis zum 05.08.2026 waren es fest 12 Runden = 3 Sekunden, unabhaengig von der
/// Nachrichtenlaenge. Bei grossen Eingaben reicht das nicht: der Browser muss
/// erst eine riesige Eingabe verarbeiten und rendern, bevor ein Beweis (neue
/// Antwort, Stop-Knopf, URL-Wechsel) ueberhaupt entstehen kann.
///
/// Gemessen: eine 200.000-Zeichen-Nachricht an claude ging um 17:41 durch und
/// scheiterte um 18:58 an derselben Stelle — dazwischen lag nur Last auf der
/// Maschine. Ein zeitabhaengiger Fehlschlag sieht wie eine Ablehnung aus und
/// hat die Laengenmessung stundenlang in die Irre gefuehrt: gemeldet wurde
/// „Absenden fehlgeschlagen", gemeint war „zu frueh aufgegeben".
///
/// Eine Runde je 10.000 Zeichen obendrauf, gedeckelt bei 30 Sekunden — lieber
/// einmal laenger warten als eine Grenze erfinden, die es nicht gibt.
pub fn submit_verify_rounds(prompt_chars: usize) -> u32 {
    const BASE: u32 = 32;
    const MAX: u32 = 120;
    let extra = (prompt_chars / 10_000) as u32;
    BASE.saturating_add(extra).min(MAX)
}

/// Marker im Fehlertext, an dem Aufrufer eine Ablehnung per DEAKTIVIERTEM
/// Absendeknopf erkennen — im Unterschied zu einem echten Harness-Fehler.
///
/// Ein Marker im String ist die haessliche Loesung; richtig waere eine
/// Fehlervariante. Die kommt mit der thiserror-Umstellung, bis dahin ist ein
/// EINE Stelle definierender Marker besser als der Textvergleich, den sich
/// sonst jeder Aufrufer selbst zusammenbaut.
pub const SEND_DISABLED_MARKER: &str = "ABSENDEKNOPF_DEAKTIVIERT";

/// `true`, wenn der Fehler eine Ablehnung per deaktiviertem Absendeknopf ist.
pub fn is_send_disabled_error(message: &str) -> bool {
    message.contains(SEND_DISABLED_MARKER)
}

/// Nur kurze Prompts duerfen als letzter Ausweg einzeln nachgetippt werden.
///
/// T-1014: `type_text_char_by_char` ist ein PageDriver-Aufruf PRO ZEICHEN.
/// Bei 43.609 Zeichen war der Composer nach >5 min noch leer; der Client
/// trennte die Verbindung, `sends=0`. Bis 256 Zeichen bleibt der Weg als
/// ProseMirror-Registerierung erhalten, darueber wird nur noch chunk-basiert
/// `insert_text` (2.000 Zeichen je Block) verwendet.
pub const SHORT_PROMPT_TYPE_CHARS: usize = 256;

/// Entscheidungshilfe fuer den Nachtipp-Fallback (rein, testbar).
pub fn char_by_char_fallback_for(text: &str) -> bool {
    text.chars().count() <= SHORT_PROMPT_TYPE_CHARS
}

fn submission_is_proven(
    chatgpt_user_baseline_known: bool,
    user_echo: bool,
    composer_consumed: bool,
    stop_visible: bool,
    assistant_grew: bool,
    url_changed: bool,
) -> bool {
    if chatgpt_user_baseline_known {
        stop_visible || (composer_consumed && (user_echo || url_changed))
    } else {
        stop_visible || assistant_grew || (url_changed && composer_consumed)
    }
}

impl WebBrainBackend {
    /// T-939: Brains waehlen Sende-/Attach-Strategien ueber deklarative Daten
    /// in ihrer Selektordatei statt ueber brain_id-Verzweigungen im Code.
    /// Ein Wahrheits-Key (Markierwert) ist gesetzt wenn er Eintraege hat.
    fn strat_flag(&self, key: &str) -> bool {
        !self.sel(key).is_empty()
    }

    /// Erster Eintrag eines Strategie-Keys als Zeichenkette (z.B.
    /// `attach_image_mode_segment: ["Vision"]`), sonst `None`.
    fn strat_first(&self, key: &str) -> Option<String> {
        self.sel(key).first().cloned()
    }

    /// Erster Miller-Eintrag eines Strategie-Keys als ganze Zahl (z.B.
    /// `attach_settle_ms: ["1500"]`), sonst `default`.
    fn strat_ms(&self, key: &str, default: u64) -> u64 {
        self.sel(key)
            .first()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    }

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

    /// Haengt optionale Dateien an den Composer und sendet danach die
    /// Nachricht ueber den provider-spezifischen Pfad. Die Dateiuebergabe
    /// erfolgt bewusst ueber ein vorhandenes `input[type=file]`: dadurch wird
    /// kein nativer Dateidialog geoeffnet, der den WebView blockieren wuerde.
    pub(crate) fn send_with_attachments(
        &mut self,
        text: &str,
        attachments: &[BrowserAttachment],
    ) -> Result<i32, String> {
        // T-936: jeder Sendevorgang startet mit einer frischen Turn-Beobachtung;
        // send_generic füllt dann Phase/Metriken, record_event konsumiert sie.
        webagent_core::brain_score::set_pending_turn(
            webagent_core::brain_score::TurnObservation::default(),
        );
        if !attachments.is_empty() {
            self.prepare_attachment_mode(attachments)?;
            self.attach_files(attachments)?;
        }
        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
            eprintln!("[upload] attachment phase complete; entering send path");
        }
        self.send(text)
    }

    /// Bringt Oberflaechen, die Uploads nur in einem eigenen Modus annehmen,
    /// vor der Dateiuebergabe in diesen Zustand. DeepSeek zeigt den
    /// Datei-Chooser zwar auch in anderen Segmenten, aktiviert den Sendeknopf
    /// mit einem Bild aber nur in `Vision`.
    fn prepare_attachment_mode(&mut self, attachments: &[BrowserAttachment]) -> Result<(), String> {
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

    fn attach_files(&mut self, attachments: &[BrowserAttachment]) -> Result<(), String> {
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
    fn open_upload_surface_and_wait(&self) {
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
    fn confirm_native_cdp_upload(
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

    fn remove_all_attachment_previews(&self) {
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

    fn send_button_is_enabled(&self) -> bool {
        self.eval_bool("(function(){var e=document.querySelector('.send-button-container,button[type=submit]');return !!e && !e.classList.contains('disabled') && e.getAttribute('aria-disabled')!=='true' && e.disabled!==true;})()")
    }

    fn set_file_input_files_native(&self, files: &[(String, Vec<u8>)]) -> Result<(), String> {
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
    fn paste_images_via_native_clipboard(&self, attachments: &[BrowserAttachment]) -> bool {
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
    fn focus_composer_for_clipboard_paste(&self) -> bool {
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

    fn dispatch_file_input_events(&self) -> bool {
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

    fn file_input_files_count(&self) -> usize {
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
    fn file_input_count(&self) -> usize {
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
    fn open_attachment_surface(&self) -> bool {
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
    fn open_attachment_surface_trusted(&self) -> bool {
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
    fn inject_attachments_via_paste_or_drop(&self, serialized: &str) -> bool {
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
    fn attachment_signal_count(&self) -> usize {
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
                if let Some(reason) =
                    super::operations::pre_send_block_reason(driver.as_mut(), &self.selectors)
                {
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
        // Werbe-/Consent-Modals wegklicken, bevor gefuellt wird — sonst blockiert
        // z.B. mistrals "Vibe CLI"-Announcement den Composer und jeder Versuch scheitert.
        self.dismiss_consent();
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
        let filled = if self.strat_flag("composer_fill") {
            self.wait_fill_composer(&composer_js, text, |s, js, t| {
                s.dismiss_consent();
                s.fill_composer_rich_multiline(js, t) && s.composer_holds_text(js, t)
            })
        } else {
            self.wait_fill_composer(&composer_js, text, |s, js, t| {
                s.dismiss_consent();
                s.fill_composer(js, t);
                s.composer_holds_text(js, t)
            }) || self.wait_fill_composer(&composer_js, text, |s, js, t| {
                // Fallback: DOM-set after viewport-clamped focus — hilft wenn
                // der erste trusted-Insert bei riesigem Prompt (Brain-Session/
                // Pi-Tools) den Editor aufblaeht und der Center-Klick daneben lag.
                s.dismiss_consent();
                s.fill_composer_dom_set(js, t) && s.composer_holds_text(js, t)
            })
        };
        if !filled {
            self.capture_submit_failure_trace();
            return Err(self.composer_fill_failure_error(text));
        }
        self.ensure_composer_full(text)?;
        if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
            eprintln!("[submit] composer fill confirmed; dispatch begins");
        }
        std::thread::sleep(Duration::from_millis(150));
        let url_before = self.get_conversation_ref();
        // zai (und a priori andere Svelte-Oberflaechen) rendern den Send-Button
        // mit `pointer-events:none` auf Button UND Parent: er sieht enabled aus,
        // aber ein vertrauenswuerdiger Echtklick wird vom OS-Hit-Testing DURCH
        // ihn hindurchgeschickt und loest nie den Handler aus. Ein synthetisches
        // `el.click()` ignoriert das und trifft den Handler. Wird hier EINMAL vor
        // der Schleife ermittelt, damit die 5 Versuche konsistent denselben
        // Absendeweg nehmen statt zwischen Echt- und Synthetik-Klick zu flippen.
        let pointer_transparent = self.send_button_pointer_transparent();
        // T-936: Submit-Phase erreicht; die Beweiswartezeit ist die Settle-Phase.
        webagent_core::brain_score::update_pending_turn(|obs| {
            obs.phase = webagent_core::brain_score::SendPhase::Submit;
        });
        // Fuenf Versuche statt drei: das Absenden in Lexical-/contenteditable-Editoren
        // (kimi) greift pro Versuch nur ~zur Haelfte; jeder weitere Versuch, der bei
        // Erfolg gar nicht erst laeuft, hebt die Zuverlaessigkeit deutlich. Bei einem
        // wirklich blockierten Composer (mistral-Dialog) scheitern trotzdem alle.
        for attempt in 0..5 {
            // Absendung ist im Gange, wenn der Composer die Eingabe schon
            // konsumiert hat (leer): dann NUR den Beweis abwarten, nicht neu
            // fuellen/senden — sonst ensteht ein Doppel-Send bei Brains, deren
            // Send-Registrierung (perplexity/deepseek ~20s) laenger dauert als
            // das Beweisfenster des ersten Versuchs.
            let consumed = !self.composer_holds_text(&composer_js, text);
            if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                eprintln!("[submit] attempt {} consumed={consumed}", attempt + 1);
            }
            if !consumed {
                // Kimi's Lexical editor treats Enter as a line break. Its
                // actual send affordance is the arrow button inside the
                // send-button container, so do not spend the first attempt
                // on a keystroke which can never submit this provider.
                if self.strat_flag("composer_submit_button") && has_send_button {
                    if !self.click_visible_real("send_button") {
                        self.click_first("send_button");
                    }
                } else if pointer_transparent && has_send_button {
                    // zai-Sende-Button ist `disabled:false` (sieht enabled aus)
                    // aber `pointer-events:none` — ein vertrauenswuerdiger
                    // Echtklick wird vom OS-Hit-Testing durch ihn hindurch
                    // geschickt und feuert den `on:click`-Handler nie. Der
                    // synthetische Klick ignoriert das und trifft zuverlaessig.
                    self.click_first("send_button");
                } else if attempt == 0 || !has_send_button {
                    self.press_enter().ok();
                } else if !self.click_visible_real("send_button") {
                    self.click_first("send_button");
                }
            }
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
        Err(self.submit_failed_error(5))
    }

    /// Einheitlicher Fehler, wenn kein Absende-Beweis (URL-Wechsel / Stop-Button /
    /// neue Antwort) zustande kam. WICHTIG: alle send_*-Funktionen MÜSSEN diesen
    /// Fehler zurückgeben statt `Ok(baseline)`, sonst hält `wait_response` den
    /// stehengebliebenen (oft STALE) Bildschirmtext für die Antwort — genau die
    /// Konversations-Vergiftung, die gemini/deepseek im Swarm zeigten
    /// ("gemini lebt um 11:19:06" aus einem alten Chat).
    fn submit_failed_error(&self, attempts: u32) -> String {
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
            return format!(
                "send_phase=submit: {SEND_DISABLED_MARKER}: Absendeknopf ist deaktiviert, obwohl der Text \
                 vollstaendig im Composer steht ({attempts} Versuche) — die Oberflaeche \
                 verweigert das Absenden ohne Meldung"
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
    fn capture_attach_failure_trace(&self) {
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

    fn capture_submit_failure_trace(&self) {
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
    fn send_button_pointer_transparent(&self) -> bool {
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
    fn send_button_disabled(&self) -> Option<bool> {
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

    /// Wie viele Zeichen stehen tatsaechlich im Composer?
    ///
    /// Der billigste Weg, „Eingabe kam gar nicht an" von „Absenden blockiert"
    /// zu unterscheiden — und genau diese Unterscheidung fehlte.
    fn composer_char_count(&self) -> usize {
        let list = Self::js_selectors(&self.sel("composer"));
        let js = Self::js_scan(
            &list,
            "var el=Q(S[i]);if(el){return (el.value!==undefined?el.value:(el.innerText||'')).length;}",
            "0",
        );
        self.eval(&js).ok().and_then(|v| v.as_u64()).unwrap_or(0) as usize
    }

    /// T-1029 / T-936: Fill-Timeout-Fehlertext nach Lage. Elementmasse oder
    /// Partial-Paste (`pasted_chars>0`) → ContentCheck mit
    /// `Composer-Inhalt unvollstaendig (… pasted=… expected=…)`. Keine Masse und
    /// leerer Composer → Insert mit dem alten „Composer-Feld nicht gefunden",
    /// damit Selektor-Misses von Partial-Fills unterscheidbar bleiben.
    fn composer_fill_failure_error(&self, text: &str) -> String {
        let pasted = self.composer_char_count();
        let expected = text.chars().count();
        let has_metrics = webagent_core::brain_score::pending_turn_snapshot()
            .and_then(|obs| obs.element_w)
            .is_some();
        let partial_or_visible = has_metrics || pasted > 0;
        let phase = if partial_or_visible {
            webagent_core::brain_score::SendPhase::ContentCheck
        } else {
            webagent_core::brain_score::SendPhase::Insert
        };
        webagent_core::brain_score::update_pending_turn(|obs| {
            obs.phase = phase;
            obs.pasted_chars = Some(pasted);
            obs.expected_chars = Some(expected);
        });
        let detail = if partial_or_visible {
            format!(
                "Composer-Inhalt unvollstaendig (ContentCheck; pasted={pasted} expected={expected})"
            )
        } else {
            "Composer-Feld nicht gefunden (Timeout)".to_string()
        };
        webagent_core::brain_score::phase_error(phase, &detail)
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
    fn ensure_composer_full(&self, text: &str) -> Result<(), String> {
        let intended = text.chars().count();
        let reserve = WebBrainBackend::composer_length_reserve(text);
        let actual = self.composer_char_count();
        webagent_core::brain_score::update_pending_turn(|obs| {
            obs.phase = webagent_core::brain_score::SendPhase::ContentCheck;
            obs.pasted_chars = Some(actual);
            obs.expected_chars = Some(intended);
        });
        if intended > 0 && actual.saturating_add(reserve) < intended {
            // T-1029: gleicher Marker wie composer_fill_failure_error, damit
            // Relay den Partial-Fill fail-closed als deterministic erkennt.
            return Err(webagent_core::brain_score::phase_error(
                webagent_core::brain_score::SendPhase::ContentCheck,
                &format!(
                    "Composer-Inhalt unvollstaendig (ContentCheck; pasted={actual} expected={intended})"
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
    fn blocking_dialog_text(&self) -> Option<String> {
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

    pub(crate) fn send_gemini(&mut self, text: &str) -> Result<i32, String> {
        let baseline = self.prepare_send_baseline();
        self.handle_interruptions();
        let composer_js = self.sel_js("composer", &[]);
        // ProseMirror (geminis Editor) registriert ein reines DOM-Set (textContent
        // + InputEvent) NICHT — der Absendeknopf bleibt dann deaktiviert und der
        // ehrliche Fehler "kein Absende-Beweis" war die Folge. Darum zuerst echt
        // tippen (`fill_composer`: Klick + trusted `Input.insertText`) und den
        // Inhalt bestaetigen; DOM-Set nur als Fallback, kein Zeichen-Nachtippen.
        if !self.wait_fill_composer(&composer_js, text, |s, js, t| {
            s.fill_composer(js, t) && s.composer_holds_text(js, t)
        }) && !self.wait_fill_composer(&composer_js, text, |s, js, t| {
            s.fill_composer_dom_set(js, t) && s.composer_holds_text(js, t)
        }) {
            return Err(self.composer_fill_failure_error(text));
        }
        std::thread::sleep(Duration::from_millis(200));
        // Gibt die Oberflaeche den Text nicht an ProseMirror weiter, bleibt der
        // Absendeknopf grau. Frueher folgte ein Zeichen-fuer-Zeichen-Nachtippen —
        // bei 43k Zeichen ein >5-min-Leerlauf ohne Absendung (T-1014). Jetzt:
        // ein zweiter chunk-basierter insertText-Versuch; echte Tasten nur bei
        // kurzen Prompts, wo ProseMirror sie noch registriert.
        if self.send_button_disabled() == Some(true) {
            if char_by_char_fallback_for(text) {
                let _ = self.type_text_char_by_char(text);
            } else {
                let _ = self.fill_composer(&composer_js, text);
            }
        }
        self.ensure_composer_full(text)?;
        let url_before = self.get_conversation_ref();
        for attempt in 0..3 {
            // Wenn der Composer den Text schon konsumiert hat (geleert), ist das
            // Senden bereits im Gange: dann NUR den Beweis abwarten, nicht neu
            // fuellen/senden — sonst Doppel-Send (registers long nach DeepSeek/
            // perplexity). Gleiche Garantie wie in send_generic.
            let consumed = !self.composer_holds_text(&composer_js, text);
            if !consumed {
                // Abwechselnd echten Klick und Enter: Geminis "Nachricht senden"-Button
                // ignoriert gelegentlich den trusted Klick (Anti-Automation), Enter
                // sendet zuverlaessig, wenn der Text im Composer steht. Nach dem
                // ersten Senden einer Konversation wechselt die UI teils den Knopf.
                if attempt % 2 == 0 {
                    if self.click_visible_real("send_button") || self.click_first("send_button") {
                        std::thread::sleep(Duration::from_millis(400));
                    }
                } else {
                    let _ = self.press_enter();
                }
            }
            if self.verify_submitted(baseline, None, url_before.as_deref()) {
                return Ok(baseline);
            }
        }
        // Kein Ok(baseline) bei ausbleibendem Absende-Beweis (Vergiftungsquelle) —
        // ehrlicher Fehler wie in send_generic.
        Err(self.submit_failed_error(3))
    }

    pub(crate) fn send_qwen(&mut self, text: &str) -> Result<i32, String> {
        let baseline = self.prepare_send_baseline();
        self.dismiss_consent();
        let composer_js = self.sel_js("composer", &[]);
        // Fuellen und bestaetigen, dass der Text wirklich im Editor steht —
        // gleiche Forderung wie in send_generic (nur Fill-Erfolg zaehlt nicht).
        if !self.wait_fill_composer(&composer_js, text, |s, js, t| {
            s.fill_composer(js, t) && s.composer_holds_text(js, t)
        }) && !self.wait_fill_composer(&composer_js, text, |s, js, t| {
            s.fill_composer_dom_set(js, t) && s.composer_holds_text(js, t)
        }) {
            return Err(self.composer_fill_failure_error(text));
        }
        self.ensure_composer_full(text)?;
        std::thread::sleep(Duration::from_millis(300));
        let url_before = self.get_conversation_ref();
        for attempt in 0..4 {
            // Consumed bedeutet: das Senden ist bereits registriert (qwen braucht
            // fuer die Send-Registrierung teils mehrere Sekunden) — dann nur den
            // Beweis abwarten, nie neu fuellen (Doppel-Send-Gegenprobe).
            let consumed = !self.composer_holds_text(&composer_js, text);
            if !consumed {
                if attempt % 2 == 0 {
                    if !self.click_visible_real("send_button") {
                        self.click_first("send_button");
                    }
                } else {
                    self.press_enter().ok();
                }
            }
            if self.verify_submitted(baseline, None, url_before.as_deref()) {
                return Ok(baseline);
            }
        }
        // Kein Ok(baseline) bei ausbleibendem Absende-Beweis (Vergiftungsquelle) —
        // ehrlicher Fehler wie in send_generic.
        Err(self.submit_failed_error(4))
    }

    fn prepare_send_baseline(&mut self) -> i32 {
        let baseline = self.assistant_count();
        let bt = if baseline > 0 {
            self.assistant_text(baseline - 1)
        } else {
            String::new()
        };
        *self.baseline_text.borrow_mut() = bt;
        baseline
    }

    fn wait_fill_composer<F>(&self, composer_js: &str, text: &str, fill: F) -> bool
    where
        F: Fn(&Self, &str, &str) -> bool,
    {
        // Ein fehlender Composer ist ein lokaler UI-/Controller-Fehler. Zwölf
        // Sekunden pro Repair-Runde machten daraus die beobachteten Minuten-
        // langen Leerlaufphasen. Basis bleibt 4s; grosse Pi-/Tool-Prompts
        // (20k+ Zeichen) brauchen laenger, weil CDP Input.insertText in
        // ProseMirror sonst mitten im Fuellen den 4s-Deadline reisst und der
        // Retry dann in die Mitte eines 13k-px-hohen Editors klickt.
        // T-1029: Budget nach Unicode-Zeichenzahl, nicht Bytes — 80k-Prompts
        // brauchen ~20s Boost (plus Basis), damit eine Fill-Runde reicht.
        let boost = (text.chars().count() as u64 / 4000).min(26);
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
    fn detect_block_banner_excluding(&self, sent: &str) -> Option<String> {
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

    fn verify_submitted(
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
    fn user_message_count(&self) -> Option<i32> {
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

#[cfg(test)]
mod tests {
    use super::{char_by_char_fallback_for, submission_is_proven, SHORT_PROMPT_TYPE_CHARS};
    use crate::browser::WebBrainBackend;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;
    use webagent_core::inference_types::{BrowserAttachment, BrowserAttachmentKind};

    #[test]
    fn t1014_zeichenweises_nachtippen_nur_fuer_kurze_prompts() {
        assert!(char_by_char_fallback_for("hi"));
        assert!(char_by_char_fallback_for(
            &"x".repeat(SHORT_PROMPT_TYPE_CHARS)
        ));
        assert!(!char_by_char_fallback_for(
            &"x".repeat(SHORT_PROMPT_TYPE_CHARS + 1)
        ));
        // Gemessene Live-Promts aus 2026-11-26T17:57 (43.609 Zeichen).
        assert!(!char_by_char_fallback_for(&"x".repeat(43_609)));
    }

    #[test]
    fn chatgpt_dom_rehydration_is_not_a_send_proof_without_user_echo() {
        assert!(!submission_is_proven(true, false, true, false, true, false));
        assert!(submission_is_proven(true, true, true, false, false, false));
        assert!(submission_is_proven(true, false, false, true, false, false));
    }

    /// T-939: Die Wahl des trusted-CDP-Uploads ist keine brain_id-Verzweigung
    /// mehr, sondern deklarierte Selektordaten. qwen/zai/mistral tragen den
    /// Marker, kimi/chatgpt/gemini nicht.
    #[test]
    fn qwen_zai_mistral_waehlen_trusted_cdp_aus_selektordaten() {
        for id in ["qwen", "zai", "mistral"] {
            let backend = WebBrainBackend::from_config(id).expect(id);
            assert!(!backend.sel("attach_trusted_cdp").is_empty(), "{id}");
        }
        for id in ["kimi", "chatgpt", "gemini"] {
            let backend = WebBrainBackend::from_config(id).expect(id);
            assert!(backend.sel("attach_trusted_cdp").is_empty(), "{id}");
        }
    }

    fn png_attachment() -> BrowserAttachment {
        BrowserAttachment {
            kind: BrowserAttachmentKind::Image,
            file_name: "red.png".into(),
            mime_type: "image/png".into(),
            data: vec![0x89, 0x50, 0x4e, 0x47],
        }
    }

    /// T-943: Der `composer_char_count`-Ausdruck, den `ensure_composer_full`
    /// gegen die gewuenschte Textlaenge prueft.
    fn char_count_expr(backend: &WebBrainBackend) -> String {
        let list = WebBrainBackend::js_selectors(&backend.sel("composer"));
        WebBrainBackend::js_scan(
            &list,
            "var el=Q(S[i]);if(el){return (el.value!==undefined?el.value:(el.innerText||'')).length;}",
            "0",
        )
    }

    /// T-943: Eine still gekuerzte Eingabe (Composer enthaelt deutlich weniger
    /// Zeichen als der gewuenschte Text — z.B. gemini bei ~32k) wird als
    /// benannter ContentCheck-Fehler gemeldet, nicht als Erfolg.
    #[test]
    fn gekuerzte_eingabe_ist_contentcheck_fehler() {
        let text = "x".repeat(1000);
        let probe = WebBrainBackend::from_config("gemini").expect("gemini");
        let expr = char_count_expr(&probe);
        let state = MockPageState::new().on_eval(&expr, json!(200));
        let backend = WebBrainBackend::from_config("gemini").expect("gemini");
        backend.attach_page_driver(Box::new(MockPageDriver::new(state)));
        let err = backend
            .ensure_composer_full(&text)
            .expect_err("gekuerzte Eingabe muss scheitern");
        assert!(err.contains("Composer-Inhalt unvollstaendig"), "{err}");
        assert!(err.contains("pasted=200"), "{err}");
        assert!(err.contains("expected=1000"), "{err}");
    }

    /// T-943: Eine vollstaendige Eingabe passiert die Pruefung (kein falscher
    /// Alarm fuer den Normalfall).
    #[test]
    fn vollstaendige_eingabe_passiert_contentcheck() {
        let text = "x".repeat(1000);
        let probe = WebBrainBackend::from_config("gemini").expect("gemini");
        let expr = char_count_expr(&probe);
        let state = MockPageState::new().on_eval(&expr, json!(1000));
        let backend = WebBrainBackend::from_config("gemini").expect("gemini");
        backend.attach_page_driver(Box::new(MockPageDriver::new(state)));
        assert!(backend.ensure_composer_full(&text).is_ok());
    }

    fn backend_with_char_count(count: u64) -> WebBrainBackend {
        let probe = WebBrainBackend::from_config("gemini").expect("gemini");
        let expr = char_count_expr(&probe);
        let state = MockPageState::new().on_eval(&expr, json!(count));
        let backend = WebBrainBackend::from_config("gemini").expect("gemini");
        backend.attach_page_driver(Box::new(MockPageDriver::new(state)));
        backend
    }

    /// Der ContentCheck darf nur den gemessenen Puffer akzeptieren. Bei 1000
    /// Zeichen sind das 16 und nicht mehr 100 oder 90 — eine Luecke knapp
    /// jenseits der Grenze muss benannt scheitern.
    #[test]
    fn contentcheck_akzeptiert_nur_den_gemessenen_puffer() {
        let text = "x".repeat(1000);
        let reserve = WebBrainBackend::composer_length_reserve(&text);
        assert_eq!(reserve, 16);
        assert!(backend_with_char_count((1000 - reserve) as u64)
            .ensure_composer_full(&text)
            .is_ok());
        let err = backend_with_char_count((1000 - reserve - 1) as u64)
            .ensure_composer_full(&text)
            .expect_err("Luecke jenseits des Puffers muss scheitern");
        assert!(err.contains("Composer-Inhalt unvollstaendig"), "{err}");
        assert!(
            err.contains(&format!("pasted={}", 1000 - reserve - 1)),
            "{err}"
        );
    }

    /// Minimal eval map so attach_files can reach the native CDP call without a
    /// live DOM. Unmatched probes fall back via MockPageState::default_eval.
    fn attach_eval_state(signal_after_native: u64) -> MockPageState {
        let signal_expr = r#"(function(){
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
        let dispatch_expr = r#"(function(){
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
            })()"#;
        MockPageState::new()
            .with_default_eval(json!(0))
            .on_eval(
                "document.querySelectorAll('input[type=file]').length",
                json!(1),
            )
            .on_eval_seq(signal_expr, vec![json!(0), json!(signal_after_native)])
            .on_eval(
                "(function(){var n=0;document.querySelectorAll('input[type=file]').forEach(function(i){n+=i.files?i.files.length:0;});return n;})()",
                json!(1),
            )
            .on_eval(dispatch_expr, json!(true))
    }

    #[test]
    fn qwen_attach_calls_native_set_file_input_files() {
        let state = attach_eval_state(1).with_file_upload_ok(true);
        let mut backend = WebBrainBackend::from_config("qwen").expect("qwen");
        backend.attach_page_driver(Box::new(MockPageDriver::new(state.clone())));
        backend
            .attach_files(&[png_attachment()])
            .expect("trusted upload should confirm via mock signal");
        assert!(
            state.set_file_input_files_calls() >= 1,
            "qwen must use PageDriver::set_file_input_files (CDP FileChooser/drag)"
        );
    }

    #[test]
    fn zai_attach_calls_native_set_file_input_files() {
        let state = attach_eval_state(1).with_file_upload_ok(true);
        let mut backend = WebBrainBackend::from_config("zai").expect("zai");
        backend.attach_page_driver(Box::new(MockPageDriver::new(state.clone())));
        backend
            .attach_files(&[png_attachment()])
            .expect("zai trusted upload");
        assert!(state.set_file_input_files_calls() >= 1);
    }

    #[test]
    fn mistral_attach_prefers_native_cdp_before_failing() {
        let state = attach_eval_state(1).with_file_upload_ok(true);
        let mut backend = WebBrainBackend::from_config("mistral").expect("mistral");
        backend.attach_page_driver(Box::new(MockPageDriver::new(state.clone())));
        backend
            .attach_files(&[png_attachment()])
            .expect("mistral trusted upload");
        assert!(
            state.set_file_input_files_calls() >= 1,
            "mistral must attempt native CDP upload (not only clipboard paste)"
        );
    }

    /// After a successful native CDP call, qwen/zai/mistral may clear the
    /// transient input. Soft-accept that vanishing control so the vision turn
    /// can still prove the upload (matches live mistral behaviour).
    #[test]
    fn qwen_soft_accepts_native_ok_when_input_vanishes() {
        let signal_expr = r#"(function(){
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
        let dispatch_expr = r#"(function(){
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
            })()"#;
        let state = MockPageState::new()
            .with_default_eval(json!(0))
            .with_file_upload_ok(true)
            // No durable input after the native call (chooser/drag consumed it).
            .on_eval(
                "document.querySelectorAll('input[type=file]').length",
                json!(0),
            )
            .on_eval(signal_expr, json!(0))
            .on_eval(
                "(function(){var n=0;document.querySelectorAll('input[type=file]').forEach(function(i){n+=i.files?i.files.length:0;});return n;})()",
                json!(0),
            )
            .on_eval(dispatch_expr, json!(false));
        let mut backend = WebBrainBackend::from_config("qwen").expect("qwen");
        backend.attach_page_driver(Box::new(MockPageDriver::new(state.clone())));
        backend
            .attach_files(&[png_attachment()])
            .expect("qwen should soft-accept vanished input after native Ok");
        assert!(state.set_file_input_files_calls() >= 1);
    }

    /// T-1029: ContentCheck-Fehler nennt pasted/expected und den Marker
    /// `Composer-Inhalt unvollstaendig`, wenn Elementmasse vorliegt.
    #[test]
    fn contentcheck_fehlertext_nennt_pasted_und_expected() {
        let _scope = webagent_core::brain_score::PendingScope::new();
        let text = "x".repeat(5000);
        let probe = WebBrainBackend::from_config("chatgpt").expect("chatgpt");
        let expr = char_count_expr(&probe);
        let state = MockPageState::new()
            .on_eval(&expr, json!(4692))
            .with_default_eval(json!({"x": 5.0, "y": 5.0, "w": 400.0, "h": 20000.0}));
        let backend = WebBrainBackend::from_config("chatgpt").expect("chatgpt");
        backend.attach_page_driver(Box::new(MockPageDriver::new(state)));
        webagent_core::brain_score::update_pending_turn(|obs| {
            obs.element_w = Some(400.0);
            obs.element_h = Some(20000.0);
        });
        let err = backend.composer_fill_failure_error(&text);
        assert!(err.contains("Composer-Inhalt unvollstaendig"), "{err}");
        assert!(err.contains("pasted=4692"), "{err}");
        assert!(err.contains("expected=5000"), "{err}");
        assert!(err.contains("send_phase=content_check"), "{err}");
    }

    /// T-1029: Ohne Elementmasse und ohne Paste bleibt der Insert-Wortlaut
    /// (Selektor-Miss), damit Partial-Fill und fehlendes Feld unterscheidbar sind.
    #[test]
    fn insert_fehlertext_bleibt_bei_fehlendem_selektor() {
        let _scope = webagent_core::brain_score::PendingScope::new();
        let text = "kurz";
        let probe = WebBrainBackend::from_config("chatgpt").expect("chatgpt");
        let expr = char_count_expr(&probe);
        let state = MockPageState::new().on_eval(&expr, json!(0));
        let backend = WebBrainBackend::from_config("chatgpt").expect("chatgpt");
        backend.attach_page_driver(Box::new(MockPageDriver::new(state)));
        webagent_core::brain_score::set_pending_turn(
            webagent_core::brain_score::TurnObservation::default(),
        );
        let err = backend.composer_fill_failure_error(text);
        assert!(err.contains("Composer-Feld nicht gefunden"), "{err}");
        assert!(err.contains("send_phase=insert"), "{err}");
        assert!(!err.contains("unvollstaendig"), "{err}");
    }

    /// Grosse Prompts duerfen den WebView-Loop nicht in einem Stueck
    /// blockieren (8s-Page-Befehl-Timeout bei lebendiger Seite, blinkender
    /// Cursor): fill_composer stueckelt insert_text in Bloecke, kleine Texte
    /// bleiben ein einziger Aufruf.
    #[test]
    fn fill_composer_chunks_large_prompts() {
        let state = MockPageState::new().with_default_eval(json!({"x": 5.0, "y": 5.0}));
        let backend = WebBrainBackend::from_config("deepseek").expect("deepseek");
        backend.attach_page_driver(Box::new(MockPageDriver::new(state.clone())));
        let composer_js = backend.sel_js("composer", &[]);
        let big = "x".repeat(5000);
        backend.fill_composer(&composer_js, &big);
        let payloads = state.insert_text_payloads();
        assert_eq!(
            payloads.len(),
            3,
            "5000 Zeichen muessen in 3 Bloecken a 2000 landen"
        );
        assert_eq!(
            payloads.concat(),
            big,
            "Bloecke muessen Reihenfolge und Inhalt erhalten"
        );

        let state2 = MockPageState::new().with_default_eval(json!({"x": 5.0, "y": 5.0}));
        let backend2 = WebBrainBackend::from_config("deepseek").expect("deepseek");
        backend2.attach_page_driver(Box::new(MockPageDriver::new(state2.clone())));
        let composer_js2 = backend2.sel_js("composer", &[]);
        backend2.fill_composer(&composer_js2, "klein");
        assert_eq!(
            state2.insert_text_calls(),
            1,
            "kleine Texte bleiben ein einziger Aufruf"
        );
    }
}
