//! Die `BrainBackend`-Umsetzung des WebView-Backends: Sitzungssteuerung,
//! Senden, Antwort abwarten, Login- und Konversationszustand.
//!
//! Ein vollstaendiger Trait-Block ist die natuerlichste Schnittkante, die es in
//! `browser` gibt — er ist per Definition in sich geschlossen. Als Kindmodul
//! erreicht er die privaten Interna des Backends ohne jede
//! Sichtbarkeitsaenderung.

use super::{
    block_phrase_in_text, classify_completion, next_phase, stable_norm, Completion,
    GenerationPhase, PhaseObservation, SessionState, WebBrainBackend,
};
use webagent_core::brain::{
    BackendFactory, BrainBackend, BrainResponse, ImageGenerationBackend, PageProbe, RelayBackend,
};
use webagent_core::inference_types::{BrowserAttachment, WebSearchObservation};
// Beide nur mit `webview`: ohne das Feature gibt es weder das Modul noch einen
// Aufrufer, und die CI baut mit `--no-default-features`.
#[cfg(feature = "webview")]
use crate::page_driver::PageDriver;
#[cfg(feature = "webview")]
use crate::webview_runtime::WebViewRuntime;
#[cfg(feature = "webview")]
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Lebende Dedicated-Runtime zwischen Relay-Turns (Tool-Loop).
///
/// Ohne das: jeder `message_agent`-Roundtrip macht launch→stop→flush→launch
/// und WebView2 stirbt mit `0xc0000409` (Live 2026-12-12).
#[cfg(feature = "webview")]
struct DedicatedLive {
    profile: PathBuf,
    brain_id: String,
    runtime: WebViewRuntime,
    view_id: u64,
    driver: Box<dyn PageDriver>,
}

#[cfg(feature = "webview")]
thread_local! {
    static DEDICATED_LIVE: std::cell::RefCell<Option<DedicatedLive>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(feature = "webview")]
fn take_matching_live(profile: &PathBuf, brain_id: &str) -> Option<DedicatedLive> {
    DEDICATED_LIVE.with(|cell| {
        let mut slot = cell.borrow_mut();
        match slot.as_ref() {
            Some(live) if &live.profile == profile && live.brain_id == brain_id => slot.take(),
            _ => None,
        }
    })
}

#[cfg(feature = "webview")]
fn park_live(live: DedicatedLive) {
    DEDICATED_LIVE.with(|cell| {
        if let Some(old) = cell.borrow_mut().replace(live) {
            webagent_core::bench_events::eprint_line(&format!(
                "[browser] {}: verdrängte Dedicated-Runtime wird geflusht ({})",
                old.brain_id,
                old.profile.display()
            ));
            old.runtime.shutdown_flush();
        }
    });
}

#[cfg(feature = "webview")]
fn flush_live_if_any() {
    DEDICATED_LIVE.with(|cell| {
        if let Some(old) = cell.borrow_mut().take() {
            old.runtime.shutdown_flush();
        }
    });
}

fn draft_is_dirty(backend: &WebBrainBackend) -> bool {
    let composers = backend.sel_js(
        "composer",
        &[
            "div[contenteditable='true']",
            "textarea",
            "[role='textbox']",
        ],
    );
    let expression = format!(
        "(function(){{{prelude}var S={composers};var chars=0;for(var i=0;i<S.length;i++)try{{\
         var els=QA(S[i]);for(var j=0;j<els.length;j++){{var e=els[j],r=e.getBoundingClientRect();\
         if(r.width>0&&r.height>0){{var v=('value' in e)?(e.value||''):(e.innerText||e.textContent||'');chars=Math.max(chars,v.trim().length);}}}}}}catch(error){{}}\
         var previews=document.querySelectorAll('[data-attachment],[class*=\"attachment\" i],[class*=\"image-thumbnail\" i],img[src^=\"blob:\"]');\
         return chars>0||previews.length>0;}})()",
        prelude = WebBrainBackend::JS_SEL_PRELUDE,
        composers = composers,
    );
    backend.eval_bool(&expression)
}

impl WebBrainBackend {
    /// Agent-Resume: wenn die SPA beim Composer-Fokus eine neue Thread-URL
    /// aufmacht, zurueck zur gepinnten URL navigieren.
    pub(crate) fn reanchor_pinned_conversation(&mut self) -> Result<(), String> {
        let Some(want) = webagent_core::session_log::pinned_agent_conversation() else {
            return Ok(());
        };
        let now = self.get_conversation_ref();
        if now
            .as_deref()
            .is_some_and(|u| webagent_core::session_log::same_conversation(u, &want))
        {
            return Ok(());
        }
        webagent_core::bench_events::eprint_line(&format!(
            "[relay] {}: Session-Drift {} -> pin {}, re-navigate",
            self.brain_id,
            now.as_deref().unwrap_or("(none)"),
            want
        ));
        let ok = BrainBackend::restore_conversation(self, &want)?;
        if !ok {
            return Err(format!("Agent-Session-Pin nicht wiederherstellbar: {want}"));
        }
        Ok(())
    }

    /// Wie [`BrainBackend::wait_response_streaming`], aber `cancelled` wird
    /// in beiden Poll-Phasen geprueft. Ein verwaisster Aufrufer (T-946)
    /// beendet den Turn mit `backend_status=client_disconnected`, statt den
    /// Browser bis zum vollen Timeout weiterlaufen zu lassen.
    pub(crate) fn wait_response_streaming_with_cancel(
        &mut self,
        baseline_count: i32,
        timeout: f64,
        on_update: &mut dyn FnMut(&str),
        cancelled: &dyn Fn() -> bool,
    ) -> Result<BrainResponse, String> {
        let start = Instant::now();
        // Headed NOACTIVATE tiles often need a pointer nudge *before* the first
        // poll, not only every ~2s — otherwise send already landed on a frozen
        // document and we burn the full timeout waiting for mouseover.
        self.wake_renderer();
        let _ = self.ensure_renderer_responsive();
        // Selektor-Literale einmal bauen (ändern sich zur Laufzeit nie), dann pro
        // Poll-Iteration nur einen einzigen CDP-Roundtrip fahren.
        let assistant_js = self.sel_js("assistant_message", &["div.prose"]);
        let stop_sel = self.sel("stop_button");
        let has_stop = !stop_sel.is_empty();
        let stop_js = Self::js_selectors(&stop_sel);

        let mk = |text: String, idx: i32, done: bool, status: &str| BrainResponse {
            text,
            message_index: idx,
            generation_complete: done,
            backend_status: status.to_string(),
            ..Default::default()
        };

        // Phase 1: warten auf (a) neue Nachricht, (b) sichtbaren Stop-Button ODER
        // (c) geänderten Text der letzten Nachricht — Trigger (c) fängt Brains ab,
        // deren Zähler nicht inkrementiert (Container-Selektor / bestehende Konversation).
        let baseline_text = self.baseline_text.borrow().clone();
        let mut block_polls = 0u32;
        loop {
            // T-946: ein verwaisster Aufrufer beendet den Turn sofort.
            if cancelled() {
                return Ok(mk(String::new(), -1, false, "client_disconnected"));
            }
            let (count, text, stop) = self.probe_generation(&assistant_js, &stop_js, -1);
            let text_changed = !text.trim().is_empty() && text != baseline_text;
            if count > baseline_count || (has_stop && stop) || text_changed {
                break;
            }
            // Frueh (statt erst beim Timeout) auf ein Block-Banner pruefen, damit ein
            // Rate-/Nachrichtenlimit nicht ~timeout Sekunden je Turn kostet. ~alle 2 s.
            // Same cadence: nudge the renderer so headed NOACTIVATE tiles do not
            // stay frozen for the full timeout, and fail loudly if CDP is dead.
            block_polls += 1;
            // ~0.9s cadence (was ~2.1s): User still sees mouseover hangs when
            // the tile freezes mid-wait; wake earlier and fail loud on dead CDP.
            if block_polls.is_multiple_of(3) {
                self.wake_renderer();
                self.ensure_renderer_responsive()?;
            }
            // mistral/qwen: Vibe-Announcement / Age-Gate kann mitten im Warten
            // aufpoppen und Composer/Antwort verdecken — periodisch wegraeumen.
            if block_polls.is_multiple_of(5) {
                self.dismiss_consent();
            }
            if block_polls.is_multiple_of(7) {
                if let Some(banner) = self.detect_block_banner() {
                    return Ok(mk(banner, -1, false, "blocked"));
                }
            }
            if start.elapsed().as_secs_f64() >= timeout {
                if let Some(banner) = self.detect_block_banner() {
                    return Ok(mk(banner, -1, false, "blocked"));
                }
                // CDP lebte (ensure_renderer_responsive ok) — dennoch keine
                // Nachricht: oft Modal/Submit-Miss statt toter Renderer.
                return Ok(mk(
                    String::new(),
                    -1,
                    false,
                    "timeout_no_message: no assistant text after wake — check modal/submit or restart brain",
                ));
            }
            std::thread::sleep(Duration::from_millis(300));
        }

        // Phase 2: Generierung überwachen. Autoritatives Fertigsignal ist das
        // Verschwinden des Stop-Buttons (bzw. ein vollständiges Protokoll-Dokument);
        // reine Textstabilität ist nur der Fallback für UIs ohne Stop-Button.
        //
        // Wichtig: `last_text` mit der Vorantwort seeden. Sonst feuert der erste
        // Phase-2-Poll (Stop/Count weckt Phase 1, neuer Bubble fehlt noch) die
        // alte Assistant-Antwort als erstes Streaming-Partial — Gemini/Claude
        // Continue zeigte dann die komplette Vorantwort als `assistant_partial`.
        let mut last_text = baseline_text.clone();
        let mut last_norm = stable_norm(&baseline_text);
        let mut stable_since = Instant::now();
        let mut stop_seen_ever = false;
        let mut stop_inventory_done = false;
        // `baseline_count` ist eine ANZAHL, kein nullbasierter Index. Einige UIs
        // (real: ChatGPT nach DOM-Rehydration) ersetzen den letzten Assistant-
        // Container, ohne die Anzahl zu erhoehen. Das fruehere
        // `(count - 1).max(baseline_count)` las dann Index `count` und damit
        // dauerhaft hinter das Array: sichtbare fertige Antwort, aber
        // `timeout_no_text`. Immer den aktuell letzten existierenden Container
        // verfolgen; separat sicherstellen, dass dessen Inhalt wirklich neu ist.
        let mut target =
            latest_response_target(self.probe_generation(&assistant_js, &stop_js, -1).0);
        let mut response_started = false;
        // Zustandsautomat des Generierungsverlaufs: Submitted → Waiting →
        // Streaming → Completed. Er traegt das autoritative Fertigsignal
        // (Stop-Knopf sichtbar und danach weg) und verhindert, dass eine
        // bereits vorhandene Antwort nach der DOM-Rehydration als „fertig"
        // geerntet wird.
        let mut phase = GenerationPhase::Submitted;

        let mut p2_polls = 0u32;
        loop {
            // T-946: ein verwaisster Aufrufer beendet den Turn sofort.
            if cancelled() {
                return Ok(mk(String::new(), -1, false, "client_disconnected"));
            }
            // Provider-Unterbrechungen (z.B. Geminis Antwort-Vergleich) wegklicken,
            // sonst bleibt der Antwort-Container leer und die Erkennung timeoutet.
            self.handle_interruptions();
            let (count, current, stop_raw) = self.probe_generation(&assistant_js, &stop_js, target);
            target = latest_response_target(count);
            let stop_visible = has_stop && stop_raw;
            stop_seen_ever |= stop_visible;
            response_started |=
                response_has_started(count, baseline_count, &current, &baseline_text);

            // Waechst der Text gerade? Nur echte Token zaehlen — reiner
            // Whitespace-Churn startet die Stabilitaets-Uhr nicht neu.
            let mut text_grew = false;
            if current != last_text {
                // Der Text waechst gerade, also generiert die Oberflaeche
                // gerade — und trotzdem kennt kein Selektor den Stop-Button.
                // JETZT ist der einzige Moment, in dem er im DOM steht: die
                // Warnung nach Antwortende kommt zu spaet, da ist er weg.
                //
                // Also einmal je Prozess und Brain aufschreiben, welche
                // Bedienelemente stattdessen sichtbar sind. Damit liefert der
                // Dauerlauf die Beweise fuer korrekte Selektoren selbst, statt
                // dass ich sie in einer Extra-Sitzung von Hand suchen muesste.
                if has_stop && !stop_seen_ever && !stop_inventory_done {
                    stop_inventory_done = true;
                    // Nur auf Anforderung protokollieren (WEBAGENT_STOP_INVENTORY=1):
                    // das Inventar ist ein Suchwerkzeug, kein Dauerlauf-Log.
                    if std::env::var("WEBAGENT_STOP_INVENTORY").ok().as_deref() == Some("1") {
                        let inventar = self.visible_button_inventory();
                        if !inventar.is_empty() {
                            webagent_core::bench_events::eprint_line(&format!(
                                "[browser] {}: kein Stop-Button erkannt, sichtbare Bedienelemente waehrend der Generierung: {inventar}",
                                self.brain_id
                            ));
                        }
                    }
                }
                last_text = current.clone();
                // Kein Partial für die noch unveränderte Vorantwort.
                if should_emit_stream_update(&current, &baseline_text) {
                    on_update(&current);
                }
                // Nur inhaltliche Aenderung startet die Stabilitaets-Uhr neu;
                // Whitespace-Churn ist kein neues Token (siehe stable_norm).
                let norm = stable_norm(&current);
                if norm != last_norm {
                    last_norm = norm;
                    stable_since = Instant::now();
                    text_grew = true;
                }
            }
            let stable_secs = stable_since.elapsed().as_secs_f64();
            // Der Zustandsautomat traegt das autoritative Fertigsignal: nur ein
            // sichtbarer Stop-Knopf und sein spaeteres Verschwinden zaehlen.
            phase = next_phase(
                phase,
                PhaseObservation {
                    response_started,
                    text_grew,
                    stop_visible,
                },
            );

            // Auch in Phase 2 frueh auf ein Block-Banner pruefen (~alle 2 s), solange
            // noch kein echter Text steht — sonst kostet ein Limit den vollen Timeout.
            // mistrals „Nachrichtenlimit erreicht" erscheint erst NACH dem Senden,
            // also bricht Phase 1 vorher ab und nur hier wird es rechtzeitig erkannt.
            // Wake on the same cadence so a frozen NOACTIVATE tile does not sit
            // silent until timeout_no_text.
            p2_polls += 1;
            // Wake even when some text already arrived — a NOACTIVATE tile can
            // freeze mid-stream and then only resume after a real mouse move.
            if p2_polls.is_multiple_of(3) {
                self.wake_renderer();
                self.ensure_renderer_responsive()?;
            }
            // Diagnose (nur mit WEBAGENT_GENERATION_TRACE=1): Zustand der
            // Fertig-Erkennung protokollieren. Ein vorzeitiger Abbruch (Text
            // stabil, Provider arbeitet weiter) ist sonst nicht nachvollziehbar.
            if std::env::var_os("WEBAGENT_GENERATION_TRACE").is_some()
                && p2_polls.is_multiple_of(10)
            {
                let inventar = self.visible_button_inventory();
                let dom = self.generation_dom_signature();
                webagent_core::bench_events::eprint_line(&format!(
                    "[browser] {}: trace phase={:?} stop_seen={} stop_visible={} stable={:.1}s chars={} baseline_chars={} same_as_baseline={} buttons={}",
                    self.brain_id,
                    phase,
                    stop_seen_ever,
                    stop_visible,
                    stable_secs,
                    current.chars().count(),
                    baseline_text.chars().count(),
                    current == baseline_text,
                    inventar
                ));
                webagent_core::bench_events::eprint_line(&format!(
                    "[browser] {}: dom {}",
                    self.brain_id, dom
                ));
            }
            if last_text.trim().is_empty() && p2_polls.is_multiple_of(7) {
                if let Some(banner) = self.detect_block_banner() {
                    return Ok(mk(banner, target, false, "blocked"));
                }
            }

            // Ein Stop-Signal kann vor dem ersten Textchunk auftauchen. In
            // diesem Fenster steht im letzten Container noch die alte Antwort;
            // sie darf keinesfalls als neue, bereits valide Antwort geerntet
            // werden.
            let completion = if response_started {
                classify_completion(
                    &current,
                    has_stop,
                    phase,
                    stop_visible,
                    stable_secs,
                    !self.sel("rate_limit_banner").is_empty(),
                )
            } else {
                Completion::Continue
            };
            match completion {
                Completion::RateLimited => return Ok(mk(current, target, false, "rate_limit")),
                Completion::Complete => {
                    // Kurzes Settle: der letzte Chunk committet oft erst, nachdem
                    // der Stop-Button verschwunden ist. Danach final nachlesen.
                    std::thread::sleep(Duration::from_millis(500));
                    let finalized = self.assistant_text(target);
                    let text = if finalized.len() >= current.len() {
                        finalized
                    } else {
                        current
                    };
                    // Manche Provider (qwen) rendern ihr Limit-/Fehler-Banner NICHT
                    // separat auf der Seite, sondern als Text IM Antwort-Container --
                    // das ist dann eine "vollstaendige, stabile" Antwort im Sinne von
                    // classify_completion, obwohl es keine echte ist. Ohne diese
                    // Pruefung landet der Limit-Text als vermeintlich echte Antwort
                    // (siehe swarm-Test: qwens "daily usage limit" wurde als Antwort
                    // gezaehlt statt als "blocked").
                    // Ein Stop-Selektor, der eine ganze Antwort lang nie
                    // gegriffen hat, ist Dekoration: das autoritative
                    // Fertigsignal fehlt und die Erkennung haengt am
                    // Stabilitaetsfenster. Genau daran wurde bei kimi mitten im
                    // Stream Reasoning-Prosa geerntet. „Selektor vorhanden" ist
                    // nicht „Selektor funktioniert" — also sagen wir es laut,
                    // statt es still zu kompensieren.
                    //
                    // Die Meldung sagt bewusst NICHT mehr „Selektoren pruefen".
                    // Am 30.07.2026 hat die Bestandsaufnahme fuer deepseek und
                    // zai gezeigt, dass ihr Stop-Knopf DASSELBE Element ist wie
                    // der Senden-Knopf (`ds-button--primary ds-button--filled
                    // ds-button--circle` bzw. `p-2 bg-black rounded-full`), nur
                    // mit anderem Icon — kein Attribut unterscheidet die beiden.
                    // Ein Selektor darauf waere aktiv schaedlich: der Stop-Knopf
                    // gaelte dauerhaft als sichtbar, und weil auf „war da, ist
                    // jetzt weg" gewartet wird, liefe JEDER Lauf ins Timeout.
                    // Fuer diese Brains ist das Stabilitaetsfenster nicht die
                    // Kruecke, sondern der einzige korrekte Mechanismus.
                    // Auch diese Bestandsaufnahme ist ein Suchwerkzeug: nur auf
                    // Anforderung (WEBAGENT_STOP_INVENTORY=1) statt bei jeder
                    // Generation, sonst spamt der Dauerlauf.
                    if has_stop
                        && !stop_seen_ever
                        && std::env::var("WEBAGENT_STOP_INVENTORY").ok().as_deref() == Some("1")
                    {
                        webagent_core::bench_events::eprint_line(&format!(
                            "[browser] {}: kein Stop-Knopf erkannt — Fertigsignal kommt aus \
                             Textstabilitaet. Bestandsaufnahme im Log zeigt, ob ein \
                             unterscheidbarer Knopf ueberhaupt existiert",
                            self.brain_id
                        ));
                    }
                    if let Some(hit) = block_phrase_in_text(&text) {
                        webagent_core::bench_events::eprint_line(&format!(
                            "[browser] {}: Block-Phrase '{hit}' im Antworttext erkannt",
                            self.brain_id
                        ));
                        return Ok(mk(text, target, false, "blocked"));
                    }
                    return Ok(mk(text, target, true, "ok"));
                }
                Completion::Continue => {}
            }

            if start.elapsed().as_secs_f64() >= timeout {
                // Kam keine (stabile) Antwort, aber ein Limit-/Block-Banner steht auf
                // der Seite (mistral: „Nachrichtenlimit erreicht") -> als Block melden.
                if last_text.trim().is_empty() {
                    if let Some(banner) = self.detect_block_banner() {
                        return Ok(mk(banner, target, false, "blocked"));
                    }
                }
                let status = if stop_visible {
                    "timeout_still_generating"
                } else if last_text.trim().is_empty() {
                    "timeout_no_text: no assistant text after wake — check modal/submit or restart brain"
                } else {
                    "timeout_unstable"
                };
                return Ok(mk(last_text, target, false, status));
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }
}

impl BrainBackend for WebBrainBackend {
    fn brain_id(&self) -> &str {
        &self.brain_id
    }

    fn start(&mut self, headless: bool) -> Result<(), String> {
        #[cfg(not(feature = "webview"))]
        {
            let _ = headless;
            Err(crate::page_driver::webview_unavailable().to_string())
        }
        #[cfg(feature = "webview")]
        {
            // Shared-Pool nur ohne Override. Mit profile_override (Swarm-Kopie)
            // nie den Pool-Tab recyclen — sonst landet man wieder im Shared-
            // Profil (SingletonLock / Session-Mix). Eigener Runtime-Pfad.
            if webagent_core::config::use_shared_browser() && self.profile_override.is_none() {
                return crate::browser_pool::BrowserPool::global()
                    .lock()
                    .map_err(|_| "BrowserPool-Sperre verloren".to_string())?
                    .start_brain_resilient(self, headless, None);
            }
            let profile = self.effective_profile_dir().clone();
            {
                let cookies = profile
                    .join("EBWebView")
                    .join("Default")
                    .join("Network")
                    .join("Cookies");
                let cookie_note = match std::fs::metadata(&cookies) {
                    Ok(m) => format!("{} bytes", m.len()),
                    Err(_) => "fehlen".to_string(),
                };
                webagent_core::bench_events::eprint_line(&format!(
                    "[browser] {}: Profil {} (Cookies {cookie_note})",
                    self.brain_id,
                    profile.display()
                ));
            }
            // Tool-Loop: gleiche Dedicated-Runtime wiederverwenden statt
            // WebView2 jedes Mal neu zu starten (Crash 0xc0000409).
            if let Some(live) = take_matching_live(&profile, &self.brain_id) {
                let alive = live.runtime.page_exists(live.view_id).unwrap_or(false);
                if alive {
                    webagent_core::bench_events::eprint_line(&format!(
                        "[browser] {}: Dedicated-Runtime wiederverwendet ({})",
                        self.brain_id,
                        profile.display()
                    ));
                    *self.runtime.borrow_mut() = Some(live.runtime);
                    *self.view_id.borrow_mut() = Some(live.view_id);
                    *self.driver.borrow_mut() = Some(live.driver);
                    self.revealed.set(false);
                    return Ok(());
                }
                webagent_core::bench_events::eprint_line(&format!(
                    "[browser] {}: geparkte Runtime tot — neu ({})",
                    self.brain_id,
                    profile.display()
                ));
                live.runtime.shutdown_flush();
            } else {
                // Anderes Profil/Brain in TLS → vorher flushen.
                flush_live_if_any();
            }
            let runtime = WebViewRuntime::launch(&profile, headless).map_err(|e| e.to_string())?;
            // D-2 (Runde 2): der Tab wird **ohne** URL geoeffnet. `with_url`
            // wuerde sofort navigieren — die harte Navigation faende damit
            // **vor** dem Liveness-Gate statt (das war der zentrale Befund des
            // Reviews in Runde 1). Ohne URL startet der Tab auf about:blank;
            // die Navigation zur Brain-URL laeuft danach durch das Gate.
            let mut driver = runtime
                .open_page(&profile, "", headless, &self.brain_id)
                .map_err(|e| e.to_string())?;
            // D-2: Runtime/View **vor** der Navigation registrieren. Das Fenster
            // existiert ab hier; nur so kann der Renderer bei einem Stall
            // onscreen geholt werden (ein geparktes WebView bei -32000 ist per
            // CDP nicht zuverlaessig aufzuwecken).
            let view_id = driver.view_id();
            *self.runtime.borrow_mut() = Some(runtime);
            *self.view_id.borrow_mut() = Some(view_id);
            // Der frische Tab ist noch nicht geholt — `reveal_onscreen` setzt das
            // Flag, wenn der Stall-Pfad das Fenster holen muss.
            self.revealed.set(false);
            // D-2: Liveness-Gate vor der harten Navigation. Ein eingefrorener
            // Renderer laesst die Navigation das volle Budget (30 s) verbrauchen
            // und beendet den Turn (gemessen 2026-12-17: `auto_attach_timeout`
            // in 1 von 5 SSE-Laeufen). Das Gate benennt die Ursache und spart
            // das Budget.
            let nav_timeout = webagent_core::timeouts::browser_nav_timeout();
            let limits = crate::browser::stall_guard::GateLimits::from_config();
            let nav_start = Instant::now();
            let outcome = {
                // Der Reveal (Fenster onscreen) braucht die Runtime — die ist
                // registriert. Sein Budget ist die Restzeit der Gate-Deadline.
                let mut reveal = |path: &crate::browser::stall_guard::StallPath| {
                    let budget = path
                        .remaining()
                        .min(webagent_core::timeouts::webview_gate_reveal_budget());
                    if budget.is_zero() {
                        return Err("keine Restzeit fuer den Reveal".to_string());
                    }
                    self.reveal_onscreen_within(budget)
                };
                crate::browser::stall_guard::gated_navigation(
                    &mut driver,
                    &limits,
                    "start",
                    Some(&mut reveal),
                    |driver| {
                        driver.navigate(&self.url, nav_timeout).map_err(|e| {
                            let elapsed = nav_start.elapsed();
                            // T-804: bekannter Navigationstimeout wird mit Herkunft im
                            // Lease-Marker des (isolierten) Profils erfasst. Ist dort keine
                            // Lease-Marke (Shared-Master/Legacy), bleibt der Reset bewusst
                            // unbekannt — record_reset_in no-op't dann.
                            if self.profile_override.is_some() {
                                let _ = webagent_core::config::record_reset_in(
                                    self.effective_profile_dir(),
                                    "navigation_timeout",
                                );
                            }
                            format!(
                                "Navigation timeout after {:.2}s to {} (limit {}s): {}",
                                elapsed.as_secs_f64(),
                                self.url,
                                webagent_core::timeouts::browser_nav_timeout().as_secs_f64(),
                                e
                            )
                        })
                    },
                )
            };
            if let Err(error) = outcome {
                // D-2 (Runde 2): bei **jedem** Fehler (Stall oder Navigation)
                // wird der Browser sauber beendet. Vorher blieb die Runtime
                // registriert und der WebView-Prozess lebte weiter.
                let _ = self.stop();
                return Err(error);
            }
            *self.driver.borrow_mut() = Some(Box::new(driver));
            Ok(())
        }
    }

    fn stop(&mut self) -> Result<(), String> {
        #[cfg(not(feature = "webview"))]
        {
            *self.driver.borrow_mut() = None;
            Ok(())
        }
        #[cfg(feature = "webview")]
        {
            // Mirror start(): Shared-Pool nur ohne Override. Mit profile_override
            // (Swarm-Kopie) haben wir eine eigene Runtime — die muss hier fallen,
            // sonst bleibt der WebView-Prozess hängen und Isolation bricht.
            if webagent_core::config::use_shared_browser() && self.profile_override.is_none() {
                *self.driver.borrow_mut() = None;
                *self.view_id.borrow_mut() = None;
                self.revealed.set(false);
                return crate::browser_pool::BrowserPool::global()
                    .lock()
                    .map_err(|_| "BrowserPool-Sperre verloren".to_string())?
                    .stop_brain(&self.brain_id, None);
            }
            self.revealed.set(false);
            let runtime = self.runtime.borrow_mut().take();
            let driver = self.driver.borrow_mut().take();
            let view_id = self.view_id.borrow_mut().take();
            // Sichtbar halten / Tool-Loop: Runtime parken statt killen.
            match (
                webagent_core::config::keep_windows_visible(),
                runtime,
                driver,
                view_id,
            ) {
                (true, Some(runtime), Some(driver), Some(view_id)) => {
                    park_live(DedicatedLive {
                        profile: self.effective_profile_dir().clone(),
                        brain_id: self.brain_id.clone(),
                        runtime,
                        view_id,
                        driver,
                    });
                }
                (_, Some(rt), _, _) => {
                    // Join + Cookie-Flush: sonst leeres Temp-Profil / Login-Wand.
                    rt.shutdown_flush();
                }
                _ => {}
            }
            Ok(())
        }
    }

    fn ensure_ready(&mut self, timeout: f64) -> Result<SessionState, String> {
        let start = Instant::now();
        let mut cf_count = 0;
        // Nach Login-/Captcha-Wand kein Sofort-Park bei einem einzelnen Ready-
        // Poll: sonst verschwindet das Fenster mitten in 2FA/Passwort, sobald
        // ein Indikator kurz falsch-positiv ist.
        let mut saw_login_wall = false;
        let mut ready_streak = 0u32;
        while start.elapsed().as_secs_f64() < timeout {
            // Kaltstart: Chromium kann Zeichnen und Eingaben einfrieren, bis es
            // eine Zeigerbewegung sieht (siehe `wake_renderer`). Ohne Nudge hier
            // blieb ein frisch geoeffnetes Fenster bis zur ersten Mausbewegung
            // stehen (Dogfood 2026-12-09, tagebuch Eintrag 12, Fehlerbild 33).
            self.wake_renderer();
            self.dismiss_consent();
            let state = self.session_state();
            match state {
                SessionState::Cloudflare | SessionState::LoginRequired => {
                    // Nutzer muss Captcha/Login loesen — Fenster kurz onscreen.
                    saw_login_wall = true;
                    ready_streak = 0;
                    let _ = self.reveal_onscreen();
                    cf_count += 1;
                    std::thread::sleep(Duration::from_secs_f64(
                        3.0 + (cf_count as f64 * 0.5).min(5.0),
                    ));
                    continue;
                }
                SessionState::Ready => {
                    ready_streak = ready_streak.saturating_add(1);
                    let need = if saw_login_wall { 3 } else { 1 };
                    if ready_streak < need {
                        std::thread::sleep(Duration::from_millis(1500));
                        continue;
                    }
                    // T-976: waehrend eines API-Turns darf `ensure_ready` das
                    // bewusst hereingeholte Fenster nicht sofort wieder parken.
                    if self.park_on_ready() {
                        self.park_if_revealed();
                    }
                    let ready_secs = start.elapsed().as_secs_f64();
                    if ready_secs >= 3.0 {
                        webagent_core::bench_events::emit(
                            webagent_core::bench_events::Level::Progress,
                            Some(&self.brain_id),
                            &format!("Seite bereit nach {ready_secs:.1}s (ensure_ready)"),
                        );
                    }
                    return Ok(SessionState::Ready);
                }
                SessionState::Unbestimmt => {
                    // Soft-doubt: nicht das volle Ready-Budget (~60–90s) verbrennen.
                    // Nach Runtime-Reuse pollt der Composer oft kurz Unbestimmt;
                    // Relay fährt ohnehin weich weiter (Live 2026-12-12: 70s Lücke).
                    ready_streak = 0;
                    if start.elapsed().as_secs_f64() >= 8.0 {
                        return Ok(SessionState::Unbestimmt);
                    }
                    std::thread::sleep(Duration::from_millis(1500));
                }
                _ => {
                    ready_streak = 0;
                    std::thread::sleep(Duration::from_millis(1500));
                }
            }
        }
        let final_state = self.session_state();
        if final_state == SessionState::Ready && self.park_on_ready() {
            self.park_if_revealed();
        }
        Ok(final_state)
    }

    fn reveal_onscreen(&mut self) -> Result<(), String> {
        WebBrainBackend::reveal_onscreen(self)
    }

    fn park_offscreen(&mut self) -> Result<(), String> {
        WebBrainBackend::park_offscreen(self)
    }

    fn session_state(&self) -> SessionState {
        if self.driver.borrow().is_none() {
            return SessionState::Error;
        }
        // Verbindungs-Liveness: schlägt ein triviales Eval fehl, ist die
        // Seite/WebView-Verbindung tot — das ist ein Fehler, kein fehlender Login.
        if self.eval("1").is_err() {
            return SessionState::Error;
        }
        if self.is_cloudflare_blocked() {
            return SessionState::Cloudflare;
        }
        // Zwei verschiedene Aussagen, zwei verschiedene Zustaende. Ein
        // sichtbarer Anmelden-Knopf ist ein BELEG fuer eine Anmelde-Wand; ein
        // fehlender Indikator ist nur ein fehlender Nachweis und trifft auch
        // eine Seite, die noch laedt, oder einen Selektor, der nach einem
        // Website-Umbau nicht mehr passt. Beides in einen Topf zu werfen hat am
        // 07.08.2026 alle acht Brains fuer sechs Stunden gesperrt, obwohl jedes
        // angemeldet war.
        if self.any_visible("login_button") {
            return SessionState::LoginRequired;
        }
        if !self.is_logged_in() {
            return SessionState::Unbestimmt;
        }
        SessionState::Ready
    }

    fn new_chat(&mut self) -> Result<(), String> {
        // Bevorzugt einen New-Chat-Button, sonst Navigation zur Start-URL.
        if self.click_first("new_chat_button") {
            std::thread::sleep(Duration::from_millis(800));
            // Einige SPAs (aktuell Kimi) lassen auf der Startseite einen
            // fehlgeschlagenen Entwurf samt Uploads trotz New-Chat-Klick
            // stehen. Ein neuer Turn darf diesen Zustand nicht erben.
            if !draft_is_dirty(self) {
                return Ok(());
            }
        }
        let url = self.url.clone();
        #[cfg(feature = "webview")]
        {
            let current = {
                let mut guard = self.driver.borrow_mut();
                let driver = guard.as_mut().ok_or("Backend nicht gestartet")?;
                driver.current_url().ok()
            };
            // Shared-WebView: hard load_url auf dieselbe Origin (mistral /work→/chat)
            // friert oft ein. Nur ueberspringen, wenn der Composer wirklich da ist —
            // "nur eingeloggt" reicht nicht (Live 2026-12-11: /work ohne gemounteten
            // Editor → diagnose composer_found=false, send dann flaky).
            let mut page_usable = self.any_visible("composer");
            let same_origin = match current.as_deref() {
                Some(cur) => crate::browser_pool::same_browser_origin(cur, &url),
                // URL-Lookup tot: lieber wecken als hard load_url (Freeze-Risiko).
                None => true,
            };
            if !page_usable && self.is_logged_in() && same_origin {
                // Programmatischer Wake: Composer mountet oft erst nach Pointer-Nudge.
                for _ in 0..20 {
                    self.wake_renderer();
                    if self.any_visible("composer") {
                        page_usable = true;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
            if crate::browser_pool::skip_hard_navigate_for_same_origin_new_chat(
                current.as_deref(),
                &url,
                page_usable,
            ) {
                webagent_core::bench_events::eprint_line(&format!(
                    "[new_chat] gleiche Origin — harte Navigation uebersprungen ({})",
                    current.as_deref().unwrap_or("?")
                ));
                return Ok(());
            }
        }
        {
            // D-2: Liveness-Gate vor der harten Navigation. Ohne dieses Gate
            // verbraucht ein eingefrorener Renderer das volle
            // Navigationsbudget (30 s) und der Turn endet mit einem Timeout,
            // dessen Ursache nicht benannt ist. Gate **und** Navigation liegen
            // in einem Entscheidungsschritt: bei einem Stall wird nicht
            // navigiert.
            let limits = crate::browser::stall_guard::GateLimits::from_config();
            let nav_timeout = webagent_core::timeouts::browser_navigate_timeout();
            let mut guard = self.driver.borrow_mut();
            let driver = guard.as_mut().ok_or("Backend nicht gestartet")?;
            crate::browser::stall_guard::gated_navigation(
                driver.as_mut(),
                &limits,
                "new_chat",
                None,
                |driver| {
                    driver
                        .navigate(&url, nav_timeout)
                        .map_err(|e| e.to_string())
                },
            )?;
        }
        Ok(())
    }

    fn send(&mut self, text: &str) -> Result<i32, String> {
        *self.last_sent.borrow_mut() = text.to_string();
        // T-1034: eine Pipeline; gemini/qwen-Verhalten kommt aus Selektordaten
        // (`submit_mode`, `submit_max_attempts`, …), nicht aus Funktionsnamen.
        self.send_generic(text)
    }

    fn wait_response(
        &mut self,
        baseline_count: i32,
        timeout: f64,
    ) -> Result<BrainResponse, String> {
        self.wait_response_streaming(baseline_count, timeout, &mut |_| {})
    }

    fn wait_response_streaming(
        &mut self,
        baseline_count: i32,
        timeout: f64,
        on_update: &mut dyn FnMut(&str),
    ) -> Result<BrainResponse, String> {
        self.wait_response_streaming_with_cancel(baseline_count, timeout, on_update, &|| false)
    }

    fn is_logged_in(&self) -> bool {
        // Wenn ein Brain `login_indicator` konfiguriert, ist das die Antwort — sonst
        // nichts. Frueher wurde `composer`/`new_chat_button` dazu-ODER-t, was die
        // sorgfaeltig authorten Indikatoren aushebelte: kimi zeigt seinen Composer
        // auch anonym, also galt jeder Besucher als eingeloggt. Der Composer ist ein
        // Beweis fuer "Seite geladen", nicht fuer "angemeldet".
        // Ein sichtbarer Anmelden-Knopf schlaegt JEDEN positiven Indikator.
        // Ohne diese Sperre haengt die Erkennung daran, dass der Indikator
        // sorgfaeltig gewaehlt wurde — und genau das ging schief: geminis
        // `login_indicator` war `div[contenteditable='true']`, also der
        // Composer. Geminis ausgeloggte Startseite hat aber ebenfalls einen
        // ("Frag Gemini"), weshalb `diagnose` am 2026-07-28 `logged_in: true`
        // meldete, waehrend der Screenshot klar "Anmelden" zeigte. Ein
        // ausgeloggtes Brain, das als gesund gilt, bekommt Auftraege und
        // liefert nie. Der Anmelden-Knopf ist das verlaesslichere Signal:
        // eingeloggt zeigt ihn keine Oberflaeche.
        let mut guard = self.driver.borrow_mut();
        match guard.as_mut() {
            Some(driver) => super::operations::is_logged_in(driver.as_mut(), &self.selectors),
            None => false,
        }
    }

    fn click_login(&mut self) -> Result<(), String> {
        if self.click_first("login_button") {
            Ok(())
        } else {
            Err("Anmelden-Button nicht gefunden".into())
        }
    }

    fn wait_for_login(&mut self, poll_interval: f64) -> Result<(), String> {
        while !self.is_logged_in() {
            std::thread::sleep(Duration::from_secs_f64(poll_interval.max(0.5)));
        }
        Ok(())
    }

    fn get_conversation_ref(&self) -> Option<String> {
        let mut guard = self.driver.borrow_mut();
        match guard.as_mut() {
            Some(driver) => super::operations::get_conversation_ref(driver.as_mut()),
            None => None,
        }
    }

    fn restore_conversation(&mut self, reference: &str) -> Result<bool, String> {
        if reference.is_empty() {
            return Ok(false);
        }
        let target = webagent_core::session_log::canonical_conversation_url(reference);
        if target.is_empty() {
            return Ok(false);
        }
        // D-2 (Runde 2): auch das Wiederherstellen einer Konversation ist eine
        // harte Navigation — sie laeuft durch dasselbe Gate.
        let limits = crate::browser::stall_guard::GateLimits::from_config();
        let nav_timeout = webagent_core::timeouts::browser_navigate_timeout();
        {
            let mut guard = self.driver.borrow_mut();
            let driver = match guard.as_mut() {
                Some(c) => c,
                None => return Err("Browser-Driver nicht gestartet".into()),
            };
            crate::browser::stall_guard::gated_navigation(
                driver.as_mut(),
                &limits,
                "restore_conversation",
                None,
                |driver| {
                    driver
                        .navigate(&target, nav_timeout)
                        .map_err(|e| e.to_string())
                },
            )?;
        }
        // readyState allein reicht nicht: ChatGPT leitet ohne Session von
        // `/c/<id>` auf `/` um — Navigate war Ok, Profil aber nicht geladen.
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            let now = {
                let mut guard = self.driver.borrow_mut();
                let driver = match guard.as_mut() {
                    Some(c) => c,
                    None => return Err("Browser-Driver nicht gestartet".into()),
                };
                driver.current_url().unwrap_or_default()
            };
            if webagent_core::session_log::same_conversation(&now, &target) {
                // Kurze Stabilitaet gegen spaete Auth-Redirects.
                std::thread::sleep(Duration::from_millis(250));
                let now2 = {
                    let mut guard = self.driver.borrow_mut();
                    let driver = match guard.as_mut() {
                        Some(c) => c,
                        None => return Err("Browser-Driver nicht gestartet".into()),
                    };
                    driver.current_url().unwrap_or_default()
                };
                if webagent_core::session_log::same_conversation(&now2, &target) {
                    return Ok(true);
                }
            }
            if Instant::now() >= deadline {
                webagent_core::bench_events::eprint_line(&format!(
                    "[browser] {}: Pin-Restore landete auf {now} (wollte {target}) — Profil/Session nicht greifbar",
                    self.brain_id
                ));
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// Restore mit erzwungenem Reload.
    ///
    /// Der Soft-Reuse im normalen Navigate ueberspringt das Laden, wenn die
    /// Origin schon offen ist. Dann laedt die SPA die angeforderte Konversation
    /// nicht nach — der Tab bleibt auf der Landingpage und eine Nachricht
    /// landet in einem neuen Chat. Fuer das Wiederherstellen einer konkreten
    /// Konversation muss die Seite deshalb wirklich neu geladen werden.
    fn restore_conversation_forced(&mut self, reference: &str) -> Result<bool, String> {
        if reference.is_empty() {
            return Ok(false);
        }
        let limits = crate::browser::stall_guard::GateLimits::from_config();
        let nav_timeout = webagent_core::timeouts::browser_navigate_timeout();
        let mut guard = self.driver.borrow_mut();
        let driver = match guard.as_mut() {
            Some(c) => c,
            None => return Err("Browser-Driver nicht gestartet".into()),
        };
        crate::browser::stall_guard::gated_navigation(
            driver.as_mut(),
            &limits,
            "restore_conversation_forced",
            None,
            |driver| {
                driver
                    .navigate_force(reference, nav_timeout)
                    .map_err(|e| e.to_string())
            },
        )
        .map(|_| true)
    }

    fn disable_toggle(&self, key: &str) -> bool {
        WebBrainBackend::disable_toggle(self, key)
    }

    fn diagnostic_state(&self) -> String {
        WebBrainBackend::diagnostic_state(self)
    }
}

// T-1006: the core traits are implemented here, where the concrete WebView
// backend lives. Core/api callers see only the traits and the marker type.
impl PageProbe for WebBrainBackend {
    fn page_label(&self) -> &str {
        &self.brain_id
    }

    fn has_page(&self) -> bool {
        self.driver.borrow().is_some()
    }

    fn page_snapshot(&self, max_chars: usize) -> Option<String> {
        let mut guard = self.driver.borrow_mut();
        let driver = guard.as_mut()?;
        let text = crate::page_driver::PageDriver::eval_string(
            driver.as_mut(),
            "document.body ? document.body.innerText : ''",
        )
        .ok()?;
        Some(text.chars().take(max_chars).collect())
    }
}

impl RelayBackend for WebBrainBackend {
    fn relay_start(&mut self, headless: bool) -> Result<(), String> {
        WebBrainBackend::start(self, headless)
    }

    fn relay_reveal_for_turn(&mut self) -> Result<(), String> {
        WebBrainBackend::reveal_for_turn(self)
    }

    fn relay_ensure_ready(&mut self, timeout: f64) -> Result<SessionState, String> {
        WebBrainBackend::ensure_ready(self, timeout)
    }

    fn relay_switch_model(&mut self, want: &str) -> Result<String, String> {
        WebBrainBackend::switch_model(self, want)
    }

    fn relay_new_chat(&mut self) -> Result<(), String> {
        WebBrainBackend::new_chat(self)
    }

    fn relay_conversation_active(&self) -> bool {
        WebBrainBackend::get_conversation_ref(self)
            .map(|url| webagent_core::session_log::is_durable_conversation_url(&url))
            .unwrap_or(false)
    }

    fn relay_conversation_ref(&self) -> Option<String> {
        WebBrainBackend::get_conversation_ref(self)
    }

    fn relay_restore_conversation(&mut self, reference: &str) -> Result<bool, String> {
        WebBrainBackend::restore_conversation(self, reference)
    }

    fn relay_restore_conversation_forced(&mut self, reference: &str) -> Result<bool, String> {
        WebBrainBackend::restore_conversation_forced(self, reference)
    }

    fn relay_send_with_attachments(
        &mut self,
        text: &str,
        attachments: &[BrowserAttachment],
    ) -> Result<i32, String> {
        WebBrainBackend::send_with_attachments(self, text, attachments)
    }

    fn relay_wait_response_streaming(
        &mut self,
        baseline_count: i32,
        timeout: f64,
        on_update: &mut dyn FnMut(&str),
        cancelled: &dyn Fn() -> bool,
    ) -> Result<BrainResponse, String> {
        WebBrainBackend::wait_response_streaming_with_cancel(
            self,
            baseline_count,
            timeout,
            on_update,
            cancelled,
        )
    }

    fn relay_stop(&mut self) -> Result<(), String> {
        WebBrainBackend::stop(self)
    }

    fn relay_web_search_state(&mut self) -> Option<WebSearchObservation> {
        Some(self.ensure_web_search_off())
    }
}

impl ImageGenerationBackend for WebBrainBackend {
    fn image_start(&mut self, headless: bool) -> Result<(), String> {
        WebBrainBackend::start(self, headless)
    }

    fn image_ensure_ready(&mut self, timeout: f64) -> Result<SessionState, String> {
        WebBrainBackend::ensure_ready(self, timeout)
    }

    fn image_new_chat(&mut self) -> Result<(), String> {
        WebBrainBackend::new_chat(self)
    }

    fn image_enable_generation_mode(&mut self) -> Result<(), String> {
        WebBrainBackend::enable_image_generation_mode(self)
    }

    fn image_mark_baseline(&mut self) -> Result<(), String> {
        WebBrainBackend::mark_image_generation_baseline(self)
    }

    fn image_send(&mut self, prompt: &str) -> Result<(), String> {
        WebBrainBackend::send(self, prompt).map(|_| ())
    }

    fn image_wake_renderer(&mut self) {
        WebBrainBackend::wake_renderer(self);
    }

    fn image_latest(&self) -> Result<Option<(String, String)>, String> {
        WebBrainBackend::latest_generated_image(self)
    }

    fn image_provider_error(&self) -> Option<String> {
        WebBrainBackend::image_generation_provider_error(self)
    }

    fn image_report(&self) -> String {
        WebBrainBackend::image_generation_report(self)
    }

    fn image_stop(&mut self) -> Result<(), String> {
        WebBrainBackend::stop(self)
    }
}

/// Concrete [`BackendFactory`] marker for the browser backend.
///
/// The trait stays in `webagent-core`; the marker lives here so this local
/// crate can implement the foreign trait for a local type (orphan rule).
pub struct WebBackendFactory;

impl BackendFactory for WebBackendFactory {
    fn create_brain_backend(brain_id: &str) -> Result<Box<dyn BrainBackend>, String> {
        Ok(Box::new(WebBrainBackend::from_config(brain_id)?))
    }

    fn create_relay_backend(brain_id: &str) -> Result<Box<dyn RelayBackend>, String> {
        Ok(Box::new(WebBrainBackend::from_config(brain_id)?))
    }

    fn create_image_backend(brain_id: &str) -> Result<Box<dyn ImageGenerationBackend>, String> {
        Ok(Box::new(WebBrainBackend::from_config(brain_id)?))
    }
}

fn latest_response_target(count: i32) -> i32 {
    (count - 1).max(0)
}

fn response_has_started(
    count: i32,
    baseline_count: i32,
    current: &str,
    baseline_text: &str,
) -> bool {
    count > baseline_count || (!current.trim().is_empty() && current != baseline_text)
}

/// Streaming-Partial nur bei neuem Inhalt — nicht bei der noch stehenden Vorantwort.
fn should_emit_stream_update(current: &str, baseline_text: &str) -> bool {
    let current = current.trim();
    !current.is_empty() && current != baseline_text.trim()
}

#[cfg(test)]
mod stall_guard_tests {
    use super::*;
    use crate::mock_page::{MockPageDriver, MockPageState};
    use serde_json::json;

    fn backend_with(state: MockPageState) -> WebBrainBackend {
        let backend = WebBrainBackend::from_config("chatgpt").expect("chatgpt config");
        backend.attach_page_driver(Box::new(MockPageDriver::new(state)));
        backend
    }

    /// D-2 (Entscheidung): ein **lebender** Renderer wird navigiert.
    #[test]
    fn new_chat_navigiert_wenn_der_renderer_lebt() {
        let state = MockPageState::new()
            .with_url("about:blank")
            .on_eval("1+1", json!(2));
        let mut backend = backend_with(state.clone());
        backend
            .new_chat()
            .expect("ein lebender Renderer muss die Navigation erlauben");
        assert_eq!(
            state.current_url(),
            "https://chatgpt.com/",
            "nach bestandenem Gate muss die Navigation wirklich gelaufen sein"
        );
    }

    /// D-2 (Entscheidung): ein **eingefrorener** Renderer wird **vor** der
    /// Navigation erkannt — die Navigation findet nicht statt, der Fehler nennt
    /// die Ursache statt eines Timeouts.
    #[test]
    fn new_chat_navigiert_nicht_in_einen_eingefrorenen_renderer() {
        let state = MockPageState::new().with_url("about:blank"); // kein "1+1"-Skript
        let mut backend = backend_with(state.clone());
        let err = backend
            .new_chat()
            .expect_err("ein eingefrorener Renderer muss die Navigation stoppen");
        assert!(
            err.contains(webagent_core::brain::RENDERER_STALL_MARKER),
            "Fehler muss den Stall-Marker nennen, war: {err}"
        );
        assert_eq!(
            state.current_url(),
            "about:blank",
            "der Aufrufer darf bei einem Stall nicht navigieren"
        );
    }

    /// D-2 (Runde 2): **Verdrahtungstest** des Startpfads.
    ///
    /// `WebBrainBackend::start()` laesst sich ohne echten WebView2-Renderer
    /// nicht als Laufzeittest ausfuehren (der Start braucht eine reale
    /// Runtime). Dieser Test pinnt deshalb die Reihenfolge im **Produktivcode**
    /// von `start()`:
    ///
    /// 1. Der Tab wird **ohne** URL geoeffnet — keine Navigation vor dem Gate
    ///    (Befund 1 des Reviews in Runde 1).
    /// 2. Die Navigation laeuft durch `gated_navigation` — Gate und Navigation
    ///    sind ein Entscheidungsschritt.
    /// 3. Ein Fehler raeumt auf (`self.stop()`) — kein WebView-Prozess bleibt
    ///    haengen (Befund 3 des Reviews in Runde 1).
    ///
    /// Die inhaltliche Entscheidung (navigieren / nicht navigieren) pruefen die
    /// Tests in `browser::stall_guard::tests` — sie gehen durch dieselbe
    /// `gated_navigation`, die `start()` benutzt.
    #[test]
    fn start_oeffnet_ohne_url_navigiert_durch_das_gate_und_raeumt_auf() {
        let src = include_str!("backend.rs");
        let start = src
            .split("fn start(&mut self, headless: bool)")
            .nth(1)
            .expect("start() gefunden")
            .split("fn stop(&mut self)")
            .next()
            .expect("Ende von start() gefunden");
        assert!(
            start.contains("open_page(&profile, \"\""),
            "start() muss den Tab ohne URL oeffnen (keine Navigation vor dem Gate)"
        );
        assert!(
            !start.contains("open_page(&profile, &self.url"),
            "start() darf die Ziel-URL nicht an open_page durchreichen"
        );
        assert!(
            start.contains("gated_navigation("),
            "start() muss die Navigation durch das Gate schicken"
        );
        assert!(
            start.contains("self.stop()"),
            "start() muss bei einem Fehler den Browser beenden"
        );
    }

    /// D-2 (Runde 2b): **echter Laufzeittest** des vollstaendigen Startpfads.
    ///
    /// Der bisherige `start_oeffnet_ohne_url_...` ist ein Verdrahtungstest
    /// (`include_str!`) und prueft nur die Reihenfolge im Code. Dieser Test
    /// startet eine **echte WebView2-Runtime** mit isoliertem Temp-Profil,
    /// oeffnet den Tab ohne URL, laesst die Navigation durch `gated_navigation`
    /// zur Ziel-URL laufen, prueft den Erfolg und raeumt per `stop()` auf.
    ///
    /// Er ersetzt den Verdrahtungstest fuer den Laufzeitanteil; die
    /// Reihenfolge-Pinung bleibt als Guard gegen Refactoring erhalten.
    #[test]
    #[cfg(all(windows, feature = "webview"))]
    fn start_laeuft_mit_echter_webview2_runtime_und_raeumt_auf() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let profile = std::env::temp_dir().join(format!(
            "webagent-d2-start-{}-{}",
            std::process::id(),
            unique
        ));
        let _ = std::fs::remove_dir_all(&profile);
        std::fs::create_dir_all(&profile).expect("Temp-Profil anlegen");

        let mut backend = WebBrainBackend::from_url(
            "d2_runtime_start",
            "data:text/html,<title>d2</title><h1>ok</h1>",
        )
        .expect("Backend aus Daten-URL")
        .with_profile_override(profile.clone());

        let outcome = match backend.start(true) {
            Ok(()) => {
                assert!(
                    backend.driver.borrow().is_some(),
                    "nach start() muss der Page-Driver registriert sein"
                );
                backend.stop().expect("stop() nach start()");
                Ok(())
            }
            Err(error) => Err(error),
        };

        let _ = std::fs::remove_dir_all(&profile);
        outcome.expect("Start/Stop mit echter WebView2-Runtime");
    }
}

#[cfg(test)]
mod response_tracking_tests {
    use super::{latest_response_target, response_has_started, should_emit_stream_update};

    #[test]
    fn reused_last_container_uses_existing_index_and_detects_changed_text() {
        assert_eq!(latest_response_target(3), 2);
        assert!(response_has_started(
            3,
            3,
            "WEBAGENT/1 MESSAGE\ntext: fertig",
            "alte Antwort"
        ));
    }

    #[test]
    fn stop_before_first_text_change_does_not_reuse_old_answer() {
        assert_eq!(latest_response_target(3), 2);
        assert!(!response_has_started(3, 3, "alte Antwort", "alte Antwort"));
    }

    #[test]
    fn continue_does_not_emit_stale_baseline_as_partial() {
        assert!(!should_emit_stream_update("alte Antwort", "alte Antwort"));
        assert!(!should_emit_stream_update(
            "  alte Antwort  ",
            "alte Antwort"
        ));
        assert!(!should_emit_stream_update("", "alte Antwort"));
        assert!(should_emit_stream_update("neue Antwort", "alte Antwort"));
        assert!(should_emit_stream_update(
            "alte Antwort und mehr",
            "alte Antwort"
        ));
    }
}
