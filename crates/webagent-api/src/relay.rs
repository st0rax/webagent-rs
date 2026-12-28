//! Single-turn relay (Python `relay_single_turn`) — send+wait, kein Controller/Shell.

use std::cell::RefCell;
use std::time::Instant;

use webagent_core::backend_factory;
#[cfg(test)]
use webagent_core::brain::BrainResponse;
use webagent_core::brain::{ImageGenerationBackend, RelayBackend, SessionState};
use webagent_core::inference_types::{BrowserAttachment, ClientPresence};
use webagent_core::timeouts::resolve_timeout;

// Launcher-Agent: optional Provider-Thread wiederherstellen und URL mitschneiden.
thread_local! {
    static AGENT_RESUME_URL: RefCell<Option<String>> = const { RefCell::new(None) };
    static AGENT_CAPTURED_URL: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Wenn gesetzt: ein fehlgeschlagenes Wiederherstellen ist ein Fehler.
    /// Ohne dieses Flag bleibt das bisherige Verhalten (neuer Chat als
    /// Rueckfall) fuer den Launcher-Agenten unveraendert.
    static AGENT_RESUME_STRICT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct AgentRelayGuard;

impl AgentRelayGuard {
    fn enter(resume: Option<&str>) -> Self {
        Self::enter_with(resume, false)
    }

    /// Wie [`AgentRelayGuard::enter`], aber das Wiederherstellen ist Pflicht:
    /// scheitert es, darf der Lauf nicht still in einen neuen Chat wechseln.
    fn enter_strict(resume: &str) -> Self {
        Self::enter_with(Some(resume), true)
    }

    fn enter_with(resume: Option<&str>, strict: bool) -> Self {
        AGENT_RESUME_URL.with(|c| *c.borrow_mut() = resume.map(str::to_string));
        AGENT_CAPTURED_URL.with(|c| *c.borrow_mut() = None);
        AGENT_RESUME_STRICT.with(|c| c.set(strict));
        webagent_core::session_log::pin_agent_conversation(None);
        Self
    }

    fn take_captured() -> Option<String> {
        AGENT_CAPTURED_URL.with(|c| c.borrow_mut().take())
    }
}

impl Drop for AgentRelayGuard {
    fn drop(&mut self) {
        AGENT_RESUME_URL.with(|c| *c.borrow_mut() = None);
        AGENT_RESUME_STRICT.with(|c| c.set(false));
        webagent_core::session_log::pin_agent_conversation(None);
    }
}

/// Bridge-Turns ohne aeusseren AgentRelayGuard muessen den strikten
/// Resume-Schalter wieder loeschen, sonst gilt er fuer den naechsten Turn.
struct ImpliedResumeClear(bool);

impl Drop for ImpliedResumeClear {
    fn drop(&mut self) {
        if self.0 {
            AGENT_RESUME_URL.with(|c| *c.borrow_mut() = None);
            AGENT_RESUME_STRICT.with(|c| c.set(false));
        }
    }
}

#[derive(Debug)]
pub struct RelayError(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedImage {
    pub mime_type: String,
    pub base64: String,
}

impl std::fmt::Display for RelayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Praefix einer Breaker-Sperre. Erzeuger (`circuit_open_message`) und Parser
/// (`open_circuit_remaining_secs`) teilen sich denselben Wortlaut, damit die
/// Uebersetzung in HTTP 503 nicht leise kaputtgeht, wenn der Text sich aendert.
const CIRCUIT_OPEN_PREFIX: &str = "circuit_open: ";

/// Einheitliche Meldung, wenn der Breaker ein Brain ueberspringt.
pub(crate) fn circuit_open_message(brain_id: &str, remaining_secs: i64) -> String {
    format!("{CIRCUIT_OPEN_PREFIX}{brain_id} uebersprungen, noch {remaining_secs}s Cooldown")
}

/// Einheitliche Meldung, wenn ein Prompt die gemessene Composer-Grenze des
/// Brains ueberschreitet. Der Client soll verkleinern/kompaktieren, nicht
/// minutenlang in einen WebView laufen, der die Eingabe doch nicht annimmt.
pub(crate) fn prompt_too_long_message(brain_id: &str, chars: usize, limit: usize) -> String {
    format!(
        "prompt_zu_lang: {brain_id} nimmt maximal {limit} Zeichen an (gemessen), erhalten {chars}; bitte Kontext verkleinern"
    )
}

/// Restliche Cooldown-Sekunden, falls `error` von einem offenen Circuit-Breaker
/// stammt. `None` heisst: kein offener Breaker, die Meldung kuendigt keine
/// Wartezeit an.
pub(crate) fn open_circuit_remaining_secs(error: &str) -> Option<i64> {
    let rest = error.strip_prefix(CIRCUIT_OPEN_PREFIX)?;
    let marker = "noch ";
    let idx = rest.rfind(marker)?;
    let digits: String = rest[idx + marker.len()..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse::<i64>().ok().filter(|seconds| *seconds > 0)
}

// T-1006: `RelayBackend` is now a public core trait in `webagent_core::brain`. The
// turn loop stays generic over it, so the T-947 mocks keep working unchanged.

/// Begruendung eines fehlgeschlagenen Turns, dessen Modellausgabe ungueltig
/// war. Stabiler brain_score-Grund, damit Fehler der Modellausgabe nicht als
/// Erfolg oder als Transportfehler erscheinen (T-953).
pub const MODEL_OUTPUT_FAILURE_REASON: &str = "model_output_envelope_invalid";

/// Stabiler Grund fuer einen Turn, der abgebrochen wurde, weil der Aufrufer
/// die Verbindung getrennt hat (T-946). Kein Brain-Fehler, kein Erfolg.
pub const CLIENT_GONE_REASON: &str = "client_disconnected";

/// Pruefung der Modellausgabe, bevor der Turn als Erfolg verbucht wird.
///
/// `validate` bewertet den Rohtext. Schlaegt sie fehl, sendet die Turn-Schleife
/// `correction_message` hoechstens einmal im selben Chat (kein `new_chat`) und
/// wertet die Antwort erneut. Ohne diese Grenze zaehlte relay.rs einen Turn mit
/// kaputtem Werkzeugumschlag als Erfolg, weil die Antwort vor der Parse-Pruefung
/// verbucht wurde (T-953).
pub struct OutputCheck<'a> {
    pub validate: &'a dyn Fn(&str) -> Result<(), String>,
    pub correction_message: &'a dyn Fn(&str) -> String,
}

/// Fuehrt einen Browserturn aus und wartet auf ein echtes Bildartefakt statt
/// auf Text. Das ist bewusst ein eigener Pfad: Bildgeneratoren koennen ein Bild
/// fertigstellen, ohne jemals eine auswertbare Assistenten-Textnachricht zu
/// erzeugen.
pub fn relay_image_generation(
    brain_id: &str,
    prompt: &str,
    headless: bool,
    timeout_override: Option<f64>,
) -> Result<GeneratedImage, RelayError> {
    // T-970: Bild-Turns schreiben Turn-Beobachtungen, buchen aber keinen Score-
    // Event. Der Scope verhindert, dass diese Reste in einen spaeteren Turn
    // desselben Threads wandern.
    let _scope = webagent_core::brain_score::PendingScope::new();
    let trace = std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some();
    if let Some(remaining) = webagent_core::circuit_breaker::check(brain_id) {
        return Err(RelayError(circuit_open_message(brain_id, remaining)));
    }
    let started = Instant::now();
    // T-1009/T-1013: api knows only the core trait; the concrete browser
    // factory is installed by the binary in `core::backend_factory`. This
    // removes the last `relay -> transport` crate edge.
    let mut backend = backend_factory::image_backend(brain_id).map_err(RelayError)?;
    relay_image_turn(
        backend.as_mut(),
        brain_id,
        prompt,
        headless,
        timeout_override,
        started,
        trace,
    )
}

/// Image turn against an abstract backend. Kept separate from construction so
/// the lifecycle can be tested without a browser (T-1009).
fn relay_image_turn(
    backend: &mut dyn ImageGenerationBackend,
    brain_id: &str,
    prompt: &str,
    headless: bool,
    timeout_override: Option<f64>,
    started: Instant,
    trace: bool,
) -> Result<GeneratedImage, RelayError> {
    let ready_timeout = resolve_timeout("ensure_ready", brain_id, "", timeout_override);
    let wait_timeout = resolve_timeout("wait_response", brain_id, prompt, timeout_override);
    backend.image_start(headless).map_err(RelayError)?;
    if trace {
        eprintln!(
            "[image] browser started after {:.1}s",
            started.elapsed().as_secs_f64()
        );
    }
    let state = backend
        .image_ensure_ready(ready_timeout)
        .unwrap_or(SessionState::Error);
    if state.is_hard_block() {
        let _ = backend.image_stop();
        return Err(RelayError(format!("session_state={state:?}")));
    }
    if state.is_soft_login_doubt() {
        // Weicher Zweifel darf kein hartes "geht nicht" sein: trotzdem versuchen.
        // Kommt ein Bild zurueck, war die Vorabpruefung ein False Positive.
        webagent_core::bench_events::eprint_line(&format!(
            "[image] {brain_id}: Login-Vorabpruefung={state:?} (weich) — erzeuge trotzdem; das Ergebnis entscheidet"
        ));
    }
    if trace {
        eprintln!(
            "[image] ready after {:.1}s",
            started.elapsed().as_secs_f64()
        );
    }
    if let Err(error) = backend.image_new_chat() {
        let _ = backend.image_stop();
        return Err(RelayError(error));
    }
    if let Err(error) = backend.image_enable_generation_mode() {
        let _ = backend.image_stop();
        return Err(RelayError(error));
    }
    // Das Aktivieren des Bildtools rendert selbst Icons/Previews. Erst danach
    // markieren, damit diese UI-Bilder nie als Generator-Ergebnis gelten.
    if let Err(error) = backend.image_mark_baseline() {
        let _ = backend.image_stop();
        return Err(RelayError(error));
    }
    if let Err(error) = backend.image_send(prompt) {
        let _ = backend.image_stop();
        return Err(RelayError(error));
    }
    if trace {
        eprintln!(
            "[image] submitted after {:.1}s",
            started.elapsed().as_secs_f64()
        );
    }
    let total_budget = std::time::Duration::from_secs_f64(wait_timeout.max(1.0));
    let remaining = total_budget.saturating_sub(started.elapsed());
    let deadline = Instant::now() + remaining;
    let result = loop {
        backend.image_wake_renderer();
        match backend.image_latest() {
            Ok(Some((mime_type, base64))) => {
                if trace {
                    eprintln!(
                        "[image] artifact after {:.1}s",
                        started.elapsed().as_secs_f64()
                    );
                }
                break Ok(GeneratedImage { mime_type, base64 });
            }
            Ok(None) => {}
            Err(error) => break Err(RelayError(error)),
        }
        if let Some(error) = backend.image_provider_error() {
            break Err(RelayError(format!(
                "provider_unavailable: {brain_id}: {error}"
            )));
        }
        if Instant::now() >= deadline {
            let report = backend.image_report();
            if trace {
                eprintln!("[image] timeout report: {report}");
            }
            break Err(RelayError(format!(
                "kein generiertes Bild innerhalb des absoluten Budgets von {:.1}s gefunden; {report}",
                wait_timeout,
            )));
        }
        std::thread::sleep(webagent_core::timeouts::relay_image_poll());
    };
    let _ = backend.image_stop();
    result
}

/// Ergebnis eines Agent-Relay-Turns inkl. Provider-Thread-URL (Kontext).
#[derive(Debug, Clone)]
pub struct AgentRelayOutcome {
    pub text: String,
    pub session_url: Option<String>,
}

/// Eine Send+Wait-Runde gegen ein Brain; kein Controller, keine Shell-Actions.
///
/// `model` wechselt das Zielmodell in DERSELBEN Sitzung, in der auch gefragt
/// wird. Ein Wechsel in einer separaten Sitzung waere wirkungslos: jeder neue
/// Browserstart faellt aufs Standardmodell zurueck. Der Wechsel passiert
/// deshalb genau einmal, vor der Turn-Schleife — `new_chat` in der Schleife
/// startet nur eine neue Konversation, das Modell der Sitzung bleibt.
pub fn relay_single_turn(
    brain_id: &str,
    message: &str,
    headless: bool,
    timeout_override: Option<f64>,
    model: Option<&str>,
) -> Result<String, RelayError> {
    relay_single_turn_streaming(
        brain_id,
        message,
        headless,
        timeout_override,
        model,
        &mut |_| {},
    )
}

/// Launcher-Agent-Turn: optional bestehende Provider-Session wiederherstellen
/// und die Thread-URL zurückgeben (Grok-Bot-Kontext).
pub fn relay_agent_turn(
    brain_id: &str,
    message: &str,
    headless: bool,
    resume_url: Option<&str>,
) -> Result<AgentRelayOutcome, RelayError> {
    // T-1062-Harness: derselbe Guard wie relay_single_turn_checked, damit ein
    // zu langer Prompt (Composer-Truncation) nicht stillschweigend als
    // Teilerfolg endet, sondern mit klarer Ursache abbricht.
    let prompt_chars = message.chars().count();
    let prompt_limit = webagent_core::config::max_prompt_chars_for(brain_id);
    if prompt_chars > prompt_limit {
        return Err(RelayError(prompt_too_long_message(
            brain_id,
            prompt_chars,
            prompt_limit,
        )));
    }
    let _guard = AgentRelayGuard::enter(resume_url);
    let text = relay_single_turn(brain_id, message, headless, None, None)?;
    Ok(AgentRelayOutcome {
        text,
        session_url: AgentRelayGuard::take_captured(),
    })
}

/// Relay in einer bestehenden Provider-Konversation.
///
/// Das Wiederherstellen der Konversation ist Pflicht: scheitert es, ist der
/// Lauf ein Fehler und es gibt keinen stillen Wechsel in einen neuen Chat.
/// Der Verlauf waere sonst verloren und die Nachricht laege woanders.
pub fn relay_agent_turn_required_conversation(
    brain_id: &str,
    message: &str,
    headless: bool,
    timeout_override: Option<f64>,
    model: Option<&str>,
    resume_url: &str,
) -> Result<AgentRelayOutcome, RelayError> {
    let _guard = AgentRelayGuard::enter_strict(resume_url);
    let text = relay_single_turn(brain_id, message, headless, timeout_override, model)?;
    Ok(AgentRelayOutcome {
        text,
        session_url: AgentRelayGuard::take_captured(),
    })
}

/// Relay im Normalpfad (neuer Chat je Relay) **mit** der wirksamen
/// Provider-Konversation.
///
/// Der normale Relay-Pfad liefert die tatsaechlich benutzte Konversation
/// mit, damit der Stand je Brain persistiert werden kann. Ohne diese
/// Rueckgabe bliebe der gespeicherte Stand auf einer alten Konversation
/// stehen und `--resume-last` zeigte wiederholt auf eine veraltete
/// Konversation.
pub fn relay_single_turn_with_session_url(
    brain_id: &str,
    message: &str,
    headless: bool,
    timeout_override: Option<f64>,
    model: Option<&str>,
) -> Result<AgentRelayOutcome, RelayError> {
    let _guard = AgentRelayGuard::enter_with(None, false);
    let text = relay_single_turn(brain_id, message, headless, timeout_override, model)?;
    Ok(AgentRelayOutcome {
        text,
        session_url: AgentRelayGuard::take_captured(),
    })
}

/// Relay in einer bestehenden Provider-Konversation, **ohne** strikte Pflicht.
///
/// Schlaegt das Wiederherstellen fehl, wird wie im bisherigen Launcher-Pfad
/// in einen neuen Chat gefallen — der Verlauf kann dabei verloren gehen.
/// Das ist der **ausdruecklich gewaehlte** laxe Resume (`--resume-lax`); der
/// Default bleibt strikt (Fehler statt stiller Fallback).
pub fn relay_agent_turn_optional_conversation(
    brain_id: &str,
    message: &str,
    headless: bool,
    timeout_override: Option<f64>,
    model: Option<&str>,
    resume_url: &str,
) -> Result<AgentRelayOutcome, RelayError> {
    let _guard = AgentRelayGuard::enter_with(Some(resume_url), false);
    let text = relay_single_turn(brain_id, message, headless, timeout_override, model)?;
    Ok(AgentRelayOutcome {
        text,
        session_url: AgentRelayGuard::take_captured(),
    })
}

/// Single-Turn-Relay mit wachsenden Text-Snapshots fuer Transport-Streaming.
pub fn relay_single_turn_streaming(
    brain_id: &str,
    message: &str,
    headless: bool,
    timeout_override: Option<f64>,
    model: Option<&str>,
    on_update: &mut dyn FnMut(&str),
) -> Result<String, RelayError> {
    relay_single_turn_with_attachments_streaming(
        brain_id,
        message,
        headless,
        timeout_override,
        model,
        &[],
        on_update,
    )
}

/// Single-Turn-Relay mit Dateien, die vor dem Senden an den Browser-Composer
/// angehaengt werden. Der leere Slice ist der identische Textpfad aus
/// [`relay_single_turn_streaming`].
pub fn relay_single_turn_with_attachments_streaming(
    brain_id: &str,
    message: &str,
    headless: bool,
    timeout_override: Option<f64>,
    model: Option<&str>,
    attachments: &[BrowserAttachment],
    on_update: &mut dyn FnMut(&str),
) -> Result<String, RelayError> {
    let always = webagent_core::inference_types::AlwaysConnected;
    relay_single_turn_checked(
        brain_id,
        message,
        headless,
        timeout_override,
        model,
        attachments,
        on_update,
        None,
        &always,
    )
}

/// Wie [`relay_single_turn_with_attachments_streaming`], aber die Modellausgabe
/// wird vor der Erfolgsverbuchung geprueft und bei einem Fehler genau einmal
/// in derselben Konversation zur Korrektur aufgefordert (T-953).
#[allow(clippy::too_many_arguments)]
pub fn relay_single_turn_with_attachments_streaming_checked(
    brain_id: &str,
    message: &str,
    headless: bool,
    timeout_override: Option<f64>,
    model: Option<&str>,
    attachments: &[BrowserAttachment],
    on_update: &mut dyn FnMut(&str),
    output_check: &OutputCheck<'_>,
    presence: &dyn ClientPresence,
) -> Result<String, RelayError> {
    relay_single_turn_checked(
        brain_id,
        message,
        headless,
        timeout_override,
        model,
        attachments,
        on_update,
        Some(output_check),
        presence,
    )
}

#[allow(clippy::too_many_arguments)]
fn relay_single_turn_checked(
    brain_id: &str,
    message: &str,
    headless: bool,
    timeout_override: Option<f64>,
    model: Option<&str>,
    attachments: &[BrowserAttachment],
    on_update: &mut dyn FnMut(&str),
    output_check: Option<&OutputCheck<'_>>,
    presence: &dyn ClientPresence,
) -> Result<String, RelayError> {
    // T-970: ein frischer Beobachtungsbereich pro Relay-Lauf. Alle Events und
    // set_pending_*-Aufrufe dieses Laufs liegen im selben Thread.
    let _scope = webagent_core::brain_score::PendingScope::new();
    let started = Instant::now();
    let prompt_chars = message.chars().count();
    // T-1014: Die gemessene Composer-Grenze gilt VOR dem Start des Brains und
    // VOR der Breaker-Pruefung. Ein 38k-150k-Zeichen-Prompt in den WebView zu
    // leiten kostete 69-356 s und hinterliess pasted_chars=0, sends=0. Ein
    // uebergrosser Prompt ist kein Brain-Fehler: er bekommt seinen eigenen
    // Grund, auch wenn das Brain gerade in einer Cooldown-Zeit liegt.
    // Direkte API-/CLI-Pfade dürfen keinen Management-Cap anwenden:
    // Opencode schickt bewusst große Prompts (25k+ Zeichen); der Managed-Loop
    // kuerzt separat in frame_within_budget/safe_limit.
    let prompt_limit = webagent_core::config::max_direct_prompt_chars_for(brain_id);
    if prompt_chars > prompt_limit {
        let reason = prompt_too_long_message(brain_id, prompt_chars, prompt_limit);
        webagent_core::brain_score::record_event(
            brain_id,
            false,
            Some(&reason),
            started.elapsed().as_millis() as u64,
            prompt_chars,
        );
        return Err(RelayError(reason));
    }
    // Ein Brain, das gerade wiederholt blockiert/rate-limitiert war, wird fuer eine
    // Cooldown-Zeit uebersprungen statt erneut in den vollen Timeout zu laufen —
    // sofern kein Alternativ-Account-Slot mehr frei ist.
    let (_reg, active_dir, active_slot) =
        webagent_core::account_slots::resolve_active_profile(brain_id);
    let slot_key = webagent_core::account_slots::slot_breaker_key(brain_id, &active_slot);
    if let Some(remaining) = webagent_core::circuit_breaker::check(&slot_key) {
        // Slot cool — Failover versuchen bevor Brain-Breaker greift.
        if let Ok((to_id, to_dir)) = webagent_core::account_slots::failover_candidate(brain_id) {
            let note = webagent_core::account_slots::apply_failover(
                brain_id,
                &active_slot,
                &to_id,
                "circuit_open_slot",
            );
            webagent_core::bench_events::eprint_line(&format!("[relay] {note}"));
            return relay_single_turn_on_profile(
                brain_id,
                message,
                headless,
                timeout_override,
                model,
                attachments,
                on_update,
                output_check,
                presence,
                started,
                prompt_chars,
                to_dir,
                &to_id,
                Some(note),
                false, // kein zweiter Failover
            );
        }
        return Err(RelayError(circuit_open_message(brain_id, remaining)));
    }
    if let Some(remaining) = webagent_core::circuit_breaker::check(brain_id) {
        // Brain cool, aber ggf. anderer Slot noch nutzbar.
        if let Ok((to_id, to_dir)) = webagent_core::account_slots::failover_candidate(brain_id) {
            let note = webagent_core::account_slots::apply_failover(
                brain_id,
                &active_slot,
                &to_id,
                "circuit_open_brain",
            );
            webagent_core::bench_events::eprint_line(&format!("[relay] {note}"));
            return relay_single_turn_on_profile(
                brain_id,
                message,
                headless,
                timeout_override,
                model,
                attachments,
                on_update,
                output_check,
                presence,
                started,
                prompt_chars,
                to_dir,
                &to_id,
                Some(note),
                false,
            );
        }
        return Err(RelayError(circuit_open_message(brain_id, remaining)));
    }

    relay_single_turn_on_profile(
        brain_id,
        message,
        headless,
        timeout_override,
        model,
        attachments,
        on_update,
        output_check,
        presence,
        started,
        prompt_chars,
        active_dir,
        &active_slot,
        None,
        true, // bei Limit einmal Failover
    )
}

fn is_quota_or_block_error(msg: &str) -> bool {
    let low = msg.to_ascii_lowercase();
    low.contains("rate_limited")
        || low.contains("rate_limit")
        || low.starts_with("blocked:")
        || low.contains("blocked:")
}

/// D-2: Attach des Brains mit **genau einem** Retry, wenn der Renderer haengt.
///
/// Hintergrund (gemessen 2026-12-17, Spielewiese-SSE-Probe): 1 von 5 Laeufen
/// endete mit `auto_attach_timeout` — die harte Navigation lief in einen
/// eingefrorenen Renderer und verbrauchte das volle Budget (30 s). Das neue
/// Liveness-Gate im Transport erkennt den Stall in Sekunden; dieser Pfad
/// baut den Browser einmal mit frischer Runtime neu auf, statt den Turn zu
/// beenden.
///
/// Andere Fehler (Login, Cloudflare, Timeout ohne Stall-Marker) werden
/// **nicht** wiederholt — genau ein Versuch, keine Schleife.
fn start_backend_with_stall_retry(
    backend: &mut dyn webagent_core::brain::RelayBackend,
    brain_id: &str,
    headless: bool,
) -> Result<(), String> {
    match backend.relay_start(headless) {
        Ok(()) => Ok(()),
        Err(error) if webagent_core::brain::is_renderer_stall(&error) => {
            webagent_core::bench_events::eprint_line(&format!(
                "[relay] {brain_id}: Renderer-Stall beim Attach ({error}) — genau ein Retry mit frischer Runtime"
            ));
            let _ = backend.relay_stop();
            backend.relay_start(headless)
        }
        Err(error) => Err(error),
    }
}

#[allow(clippy::too_many_arguments)]
fn relay_single_turn_on_profile(
    brain_id: &str,
    message: &str,
    headless: bool,
    timeout_override: Option<f64>,
    model: Option<&str>,
    attachments: &[BrowserAttachment],
    on_update: &mut dyn FnMut(&str),
    output_check: Option<&OutputCheck<'_>>,
    presence: &dyn ClientPresence,
    started: Instant,
    prompt_chars: usize,
    profile_dir: std::path::PathBuf,
    slot_id: &str,
    stoerung_prefix: Option<String>,
    allow_failover: bool,
) -> Result<String, RelayError> {
    let (ready_timeout, wait_timeout) =
        resolve_attach_aware_timeouts(brain_id, message, timeout_override, !attachments.is_empty());

    let result = webagent_core::account_slots::with_thread_profile(profile_dir, || {
        let mut backend = backend_factory::relay_backend(brain_id).map_err(RelayError)?;
        // D-2: ein eingefrorener Renderer beendet den Turn nicht ungeprueft —
        // genau ein Retry mit frischer Runtime (relay_stop loescht Runtime und
        // Driver, relay_start baut sie neu auf).
        start_backend_with_stall_retry(&mut *backend, brain_id, headless).map_err(RelayError)?;
        // T-976: ein geparktes WebView antwortet per CDP nicht zuverlaessig.
        if let Err(e) = backend.relay_reveal_for_turn() {
            webagent_core::bench_events::eprint_line(&format!(
                "[relay] {brain_id}: Turn-Reveal fehlgeschlagen ({e}); fahre ohne Aufdecken fort"
            ));
        }
        let state = backend
            .relay_ensure_ready(ready_timeout)
            .unwrap_or(SessionState::Error);
        if state.is_hard_block() {
            let _ = backend.relay_stop();
            let reason = format!("session_state={state:?}");
            webagent_core::circuit_breaker::record_failure(
                &webagent_core::account_slots::slot_breaker_key(brain_id, slot_id),
                &reason,
            );
            webagent_core::brain_score::record_event(
                brain_id,
                false,
                Some(&reason),
                started.elapsed().as_millis() as u64,
                prompt_chars,
            );
            return Err(RelayError(reason));
        }
        let soft_login_doubt = if state.is_soft_login_doubt() {
            webagent_core::bench_events::eprint_line(&format!(
                "[relay] {brain_id}: Login-Vorabpruefung={state:?} (weich) — prompt trotzdem; die echte Antwort entscheidet"
            ));
            Some(state)
        } else {
            None
        };
        if let Some(want) = model {
            match backend.relay_switch_model(want) {
                Ok(now) => {
                    if !now.contains("bereits aktiv") {
                        webagent_core::capability_proof::record_route_proof(
                            brain_id,
                            "model_switch",
                            &format!("relay --model '{want}' (Beschriftung nachgeprueft)"),
                            started.elapsed().as_millis() as u64,
                        );
                    }
                }
                Err(e) => {
                    let reason = format!("model_switch({want}): {e}");
                    webagent_core::circuit_breaker::record_failure(brain_id, &reason);
                    webagent_core::brain_score::record_event(
                        brain_id,
                        false,
                        Some(&reason),
                        started.elapsed().as_millis() as u64,
                        prompt_chars,
                    );
                    return Err(RelayError(reason));
                }
            }
        }
        run_turn_loop(
            &mut *backend,
            brain_id,
            message,
            attachments,
            wait_timeout,
            started,
            prompt_chars,
            soft_login_doubt,
            on_update,
            output_check,
            presence,
        )
    });

    match result {
        Ok(text) => {
            if let Some(note) = stoerung_prefix {
                Ok(format!("{note}\n\n{text}"))
            } else {
                Ok(text)
            }
        }
        Err(err) if allow_failover && is_quota_or_block_error(&err.0) => {
            match webagent_core::account_slots::failover_candidate(brain_id) {
                Ok((to_id, to_dir)) => {
                    let note = webagent_core::account_slots::apply_failover(
                        brain_id, slot_id, &to_id, &err.0,
                    );
                    webagent_core::bench_events::eprint_line(&format!("[relay] {note}"));
                    relay_single_turn_on_profile(
                        brain_id,
                        message,
                        headless,
                        timeout_override,
                        model,
                        attachments,
                        on_update,
                        output_check,
                        presence,
                        started,
                        prompt_chars,
                        to_dir,
                        &to_id,
                        Some(note),
                        false,
                    )
                }
                Err(no_alt) => {
                    let log_path = webagent_core::session_log::current_log_path()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "(kein Session-Log)".into());
                    Err(RelayError(format!(
                        "{}; keine Alternativ-Accounts ({no_alt}). Session-Log: {log_path}",
                        err.0
                    )))
                }
            }
        }
        Err(err) => {
            if let Some(note) = stoerung_prefix {
                Err(RelayError(format!("{note} | {}", err.0)))
            } else {
                Err(err)
            }
        }
    }
}

/// Kern der Turn-Schleife: bis zu drei volle Turns (new_chat + send +
/// wait_response), Zeitbudget ueber die ganze Anfrage, Sendungen gezaehlt.
///
/// Generic ueber [`RelayBackend`], damit die DoD (T-947) "ein stummer Anbieter
/// erhaelt genau eine Sendung" mit einem Mock-Backend testbar ist.
const MAX_RELAY_TURNS: usize = 3;

/// T-1019: Reine Decision-Tabelle fuer die Versuchszahl. Separat, damit der
/// Modus ohne globale Umgebungsvariablen im Test geprueft werden kann.
fn max_relay_turns(continue_chat: bool, has_attachments: bool) -> usize {
    if continue_chat || has_attachments {
        1
    } else {
        MAX_RELAY_TURNS
    }
}

/// T-1019: Ein frischer Shared-Tab hat noch keine Konversation. `new_chat`
/// muss ihn erst auf eine Seite mit Composer bringen; nur eine bereits
/// geoeffnete Konversationsseite (`/c/...`) beweist einen fortsetzbaren
/// Provider-Chat.
/// Gespeicherte Muse-Thread-URL lesen, ohne `provider_sessions` zu importieren.
/// `session_log` darf dieses Modul nicht aufrufen: sonst entsteht der Zyklus
/// bench_events, config, pool_state, provider_sessions, session_log.
fn stored_muse_conversation_url(brain_id: &str) -> Option<String> {
    if !brain_id.eq_ignore_ascii_case("muse") {
        return None;
    }
    let path = webagent_core::config::data_dir()
        .join("sessions")
        .join("muse.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    value
        .get("url")
        .and_then(|url| url.as_str())
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
}

fn skip_provider_new_chat(continue_chat: bool, conversation_active: bool) -> bool {
    continue_chat && conversation_active
}

/// Wartezeit, in der eine Provider-SPA die angeforderte Konversation zeigen darf.
///
/// Die Navigation gilt erst als erfolgreich, wenn die Seite tatsaechlich in
/// der Konversation steht — die SPA kann kurzzeitig auf der Landingpage
/// landen und von dort einen neuen Chat eroeffnen.
const CONVERSATION_VERIFY_SECS: f64 = 15.0;

// Testuebersteuerung der Verifikationswartezeit (Produktion: nie gesetzt).
thread_local! {
    static CONVERSATION_VERIFY_OVERRIDE: std::cell::Cell<Option<f64>> =
        const { std::cell::Cell::new(None) };
}

/// Wartezeit fuer die Konversationsverifikation.
fn conversation_verify_secs() -> f64 {
    CONVERSATION_VERIFY_OVERRIDE
        .with(|c| c.get())
        .unwrap_or(CONVERSATION_VERIFY_SECS)
}

/// Sind zwei URLs dieselbe Provider-Konversation?
///
/// Verglichen werden Origin und Pfad (ohne Query/Fragment und ohne
/// abschliessenden Slash). Damit bleibt `.../c/<id>` unabhaengig davon gleich,
/// ob der Browser die URL mit oder ohne Trailing-Slash meldet.
fn same_conversation(current: Option<&str>, want: &str) -> bool {
    let Some(current) = current else {
        return false;
    };
    match (conversation_identity(current), conversation_identity(want)) {
        (Some(left), Some(right)) => left == right,
        _ => false,
    }
}

/// Origin und Pfad einer URL (ohne Query/Fragment, ohne Trailing-Slash).
///
/// Leerer Pfad = Landingpage. Die Aufteilung erlaubt sowohl den
/// Identitaetsvergleich (`same_conversation`) als auch den Formvergleich
/// (`same_conversation_shape`).
fn conversation_identity(url: &str) -> Option<(String, String)> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    if authority.is_empty() {
        return None;
    }
    let path = path.split(['?', '#']).next().unwrap_or("");
    let path = path.trim_end_matches('/');
    Some((
        format!(
            "{}://{}",
            scheme.to_ascii_lowercase(),
            authority.to_ascii_lowercase()
        ),
        path.to_string(),
    ))
}

/// Ist `candidate` dieselbe **Art** von Provider-Konversation wie `pinned`?
///
/// Gleicher Origin und gleicher Pfad-Praefix (alle Segmente ausser dem
/// letzten) plus eine plausible Conversation-ID als letztes Segment.
/// Damit gilt `https://chatgpt.com/c/<neu>` als Fortsetzung von
/// `https://chatgpt.com/c/<alt>`, ein Platzhalter (`local-chatgpt:...`), eine
/// Landingpage oder eine fremde Origin dagegen nicht.
///
/// Der Vergleich ist **relativ zum Pin** und braucht deshalb keine
/// Provider-Konfiguration: massgeblich ist, dass die neue URL dieselbe
/// Konversationsart desselben Providers traegt.
fn same_conversation_shape(pinned: &str, candidate: &str) -> bool {
    let (Some((pin_origin, pin_path)), Some((now_origin, now_path))) = (
        conversation_identity(pinned),
        conversation_identity(candidate),
    ) else {
        return false;
    };
    if pin_origin != now_origin {
        return false;
    }
    let pin_segments: Vec<&str> = pin_path.split('/').filter(|s| !s.is_empty()).collect();
    let now_segments: Vec<&str> = now_path.split('/').filter(|s| !s.is_empty()).collect();
    // Mindestens Prefix + ID, und exakt dieselbe Segmentzahl.
    if pin_segments.len() < 2 || now_segments.len() != pin_segments.len() {
        return false;
    }
    if pin_segments[..pin_segments.len() - 1] != now_segments[..now_segments.len() - 1] {
        return false;
    }
    is_plausible_conversation_id(now_segments[now_segments.len() - 1])
}

/// Plausible Conversation-ID: 8..=128 Zeichen aus `[A-Za-z0-9_-]`.
fn is_plausible_conversation_id(id: &str) -> bool {
    (8..=128).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Wartet, bis der Browser die erwartete Konversation anzeigt.
///
/// `true` heisst: die Konversation ist sichtbar. `false` heisst: der Browser
/// steht woanders (z. B. auf der Landingpage) — im strikten Pfad ist das ein
/// Fehler und kein Grund fuer einen neuen Chat.
fn conversation_reached<B: RelayBackend + ?Sized>(
    backend: &mut B,
    want: &str,
    timeout_secs: f64,
) -> bool {
    let deadline = Instant::now() + std::time::Duration::from_secs_f64(timeout_secs.max(0.0));
    loop {
        let now = backend.relay_conversation_ref();
        if same_conversation(now.as_deref(), want) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

/// Die wirksame Konversation **nach** dem Senden bestimmen.
///
/// Der Provider darf die Konversation nach dem Senden **legitim** auf eine
/// neue Conversation-ID verschieben (ChatGPT forkt haeufig erst unmittelbar
/// vor dem Klick). Die Nachricht liegt dann in der neuen Konversation.
/// Pin und Persistenz muessen dieser Verschiebung folgen — sonst zeigt
/// `--resume-last` dauerhaft auf eine veraltete Konversation, in der die
/// zuletzt gesendete Nachricht fehlt (B1).
///
/// Ist die gemeldete URL **keine** Provider-Konversation (Platzhalter wie
/// `local-chatgpt:...`, Landingpage, fremde Origin, unplausible ID), bleibt
/// der Pin massgeblich und die gepinnte Konversation wird wieder geladen.
fn resolve_post_send_conversation<B: RelayBackend + ?Sized>(
    backend: &mut B,
    brain_id: &str,
    pin: &str,
) -> String {
    let Some(now) = backend.relay_conversation_ref() else {
        webagent_core::bench_events::eprint_line(&format!(
            "[relay] {brain_id}: keine URL nach dem Senden — behalte Pin {pin}"
        ));
        return pin.to_string();
    };
    if same_conversation(Some(&now), pin) {
        return pin.to_string();
    }
    if same_conversation_shape(pin, &now) {
        // Legitime Provider-Fortsetzung: der Pin folgt der neuen URL.
        webagent_core::session_log::pin_agent_conversation(Some(&now));
        webagent_core::bench_events::eprint_line(&format!(
            "[relay] {brain_id}: Provider hat die Konversation verschoben — Pin {pin} -> {now}"
        ));
        return now;
    }
    webagent_core::bench_events::eprint_line(&format!(
        "[relay] {brain_id}: URL {now} ist keine Provider-Konversation — behalte Pin {pin}"
    ));
    let _ = backend.relay_restore_conversation(pin);
    pin.to_string()
}

#[allow(clippy::too_many_arguments)]
fn run_turn_loop<B: RelayBackend + ?Sized>(
    backend: &mut B,
    brain_id: &str,
    message: &str,
    attachments: &[BrowserAttachment],
    wait_timeout: f64,
    started: Instant,
    prompt_chars: usize,
    soft_login_doubt: Option<SessionState>,
    on_update: &mut dyn FnMut(&str),
    output_check: Option<&OutputCheck<'_>>,
    presence: &dyn ClientPresence,
) -> Result<String, RelayError> {
    // T-970: verschachtelter Scope fuer den direkten Testaufruf dieses Loops;
    // ein aeusserer Relay-Scope wird beim Verlassen wiederhergestellt.
    let _scope = webagent_core::brain_score::PendingScope::new();
    // Bis zu drei volle Turns (new_chat + send + wait_response). Web-UIs ohne API
    // sind unvermeidlich flakig: Submit oder Antworterkennung koennen scheitern.
    // Jeder Turn startet mit einem frischen `new_chat`, also entsteht kein
    // Doppel-Post im selben Thread.
    //
    // Rate-Limit wird NICHT wiederholt: das ist ein echtes "spaeter wieder", kein
    // transienter Fehler. Retries gehen sichtbar nach stderr.
    //
    // T-947: Das Warte-Budget gilt fuer die GANZE Anfrage, nicht je Turn — sonst
    // wartet der Client bis zu dreimal so lange wie zugesagt (856 s statt 270 s).
    // Und ein Turn, dessen Senden bereits erfolgreich war, wird bei leerer
    // Antwort (timeout_no_message) NICHT wiederholt: ob der Anbieter die
    // Nachricht verarbeitet hat, ist dann unbekannt, ein erneutes Senden
    // dupliziert den Prompt (massenhaftes identisches Senden = Kontorisiko).
    // Attachment-Turns: ein Versuch (Upload-Fehler sind deterministisch).
    // T-1019: Im Fortsetzungs-Modus bleibt der Provider-Chat ueber Turns hinweg
    // bestehen. Ein `new_chat` wuerde genau diesen Verlauf verwerfen, und ein
    // Wiederholungsturn wuerde denselben Prompt in derselben Konversation
    // duplizieren. Deshalb genau ein Versuch ohne Chat-Reset.
    //
    // Launcher-Agenten: gespeicherte Provider-URL vor dem ersten Turn laden.
    // Erfolg erzwingt continue_chat fuer diesen Lauf (ohne globale Env).
    let mut agent_restored = false;
    let mut agent_pin: Option<String> = None;
    // Bridge-Turns setzen oft keinen Resume-Wert. Fuer Muse stellt eine
    // Pflicht-Thread-Vorgabe oder der Fortsetzungsmodus die gespeicherte
    // Thread-URL strikt wieder her, bevor gefuellt oder gesendet wird.
    let implied_resume =
        AGENT_RESUME_URL.with(|c| c.borrow().is_none()) && brain_id.eq_ignore_ascii_case("muse");
    let _implied_resume_clear = ImpliedResumeClear(implied_resume);
    if implied_resume {
        let env_thread = std::env::var(webagent_core::conversation_url::REQUIRED_THREAD_ENV).ok();
        let last = stored_muse_conversation_url(brain_id);
        if let Some(url) = webagent_core::conversation_url::implied_muse_resume_url(
            brain_id,
            env_thread.as_deref(),
            webagent_core::config::continue_provider_chat(),
            last.as_deref(),
        ) {
            webagent_core::bench_events::eprint_line(&format!(
                "[relay] {brain_id}: Pflicht-Thread wird vor dem Senden wiederhergestellt"
            ));
            AGENT_RESUME_URL.with(|c| *c.borrow_mut() = Some(url));
            AGENT_RESUME_STRICT.with(|c| c.set(true));
        } else if env_thread
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
        {
            let reason = format!(
                "thread_url_guard: {brain_id}: WEBAGENT_REQUIRED_THREAD_ID ist keine Muse-Thread-ID; send aborted"
            );
            webagent_core::brain_score::record_event(
                brain_id,
                false,
                Some(&reason),
                started.elapsed().as_millis() as u64,
                prompt_chars,
            );
            return Err(RelayError(reason));
        }
    }
    let strict_resume = AGENT_RESUME_STRICT.with(|c| c.get());
    if let Some(url) = AGENT_RESUME_URL.with(|c| c.borrow_mut().take()) {
        let strict = strict_resume;
        // Im strikten Pfad wird von Anfang an erzwungen neu geladen: ein blosser
        // Navigationsaufruf kann von der SPA uebergangen werden, wenn die
        // Origin bereits offen ist.
        let restore_result = if strict {
            backend.relay_restore_conversation_forced(&url)
        } else {
            backend.relay_restore_conversation(&url)
        };
        match restore_result {
            Ok(true) => {
                if strict {
                    // Ein Restore, der nur die Navigation meldet, ist nicht genug:
                    // die SPA kann auf die Landingpage zurueckfallen. Dann landet
                    // die Nachricht in einem neuen Chat. Deshalb die Konversation
                    // verifizieren und einmal nachnavigieren, bevor gesendet wird.
                    if !conversation_reached(backend, &url, conversation_verify_secs()) {
                        webagent_core::bench_events::eprint_line(&format!(
                            "[relay] {brain_id}: Konversation {url} nicht erreicht — erneut laden"
                        ));
                        let _ = backend.relay_restore_conversation_forced(&url);
                        if !conversation_reached(backend, &url, conversation_verify_secs()) {
                            let now = backend.relay_conversation_ref();
                            let reason = format!(
                                "conversation_not_resumable: {brain_id}: {url} nicht erreichbar (aktuell: {})",
                                now.as_deref().unwrap_or("(none)")
                            );
                            webagent_core::brain_score::record_event(
                                brain_id,
                                false,
                                Some(&reason),
                                started.elapsed().as_millis() as u64,
                                prompt_chars,
                            );
                            return Err(RelayError(reason));
                        }
                    }
                }
                agent_restored = true;
                agent_pin = Some(url.clone());
                webagent_core::session_log::pin_agent_conversation(Some(&url));
                webagent_core::bench_events::eprint_line(&format!(
                    "[relay] {brain_id}: Agent-Session wiederhergestellt ({url})"
                ));
            }
            Ok(false) => {
                if strict {
                    // Kein stiller Wechsel in einen neuen Chat: die Konversation
                    // ist Pflicht, sonst landet die Nachricht im falschen Verlauf.
                    let reason = format!(
                        "conversation_not_resumable: {brain_id}: {url} ist nicht fortsetzbar"
                    );
                    webagent_core::brain_score::record_event(
                        brain_id,
                        false,
                        Some(&reason),
                        started.elapsed().as_millis() as u64,
                        prompt_chars,
                    );
                    return Err(RelayError(reason));
                }
                webagent_core::bench_events::eprint_line(&format!(
                    "[relay] {brain_id}: Agent-Session-URL nicht fortsetzbar — neuer Chat ({url})"
                ));
            }
            Err(e) => {
                if strict {
                    let reason = format!("conversation_restore_failed: {brain_id}: {e} ({url})");
                    webagent_core::brain_score::record_event(
                        brain_id,
                        false,
                        Some(&reason),
                        started.elapsed().as_millis() as u64,
                        prompt_chars,
                    );
                    return Err(RelayError(reason));
                }
                webagent_core::bench_events::eprint_line(&format!(
                    "[relay] {brain_id}: Agent-Session-Restore fehlgeschlagen ({e}) — neuer Chat"
                ));
            }
        }
    }
    let continue_chat = webagent_core::config::continue_provider_chat() || agent_restored;
    let max_turns = max_relay_turns(continue_chat, !attachments.is_empty());
    let deadline = started + std::time::Duration::from_secs_f64(wait_timeout.max(1.0));
    let mut last_err = format!("kein Versuch ausgefuehrt fuer {brain_id}");
    let mut sends: u32 = 0;
    let mut answer: Option<String> = None;
    for turn in 0..max_turns {
        // T-950: der Quellenhinweis-Puffer ist prozessglobal. Mit jedem Turn
        // neu leeren, damit ein abgelehnter Versuch seine Hinweise nicht in
        // den naechsten, verbuchten Turn schleppt.
        webagent_core::brain_score::set_pending_source_hints(Vec::new());
        // T-946: kein Browser-Turn fuer einen Aufrufer, der schon in der
        // Warteschlange vor der Brain-Sperre verschwunden ist. Der Turn wird
        // als verwaist markiert (brain_score) und die Sperre wird nicht
        // gehalten. Ein Client, der mitten im Turn verschwindet, wird unten
        // ueber `cancelled` im Wait-Poll erkannt.
        if !presence.connected() {
            let _ = backend.relay_stop();
            webagent_core::brain_score::record_event_with_sends(
                brain_id,
                false,
                Some(CLIENT_GONE_REASON),
                started.elapsed().as_millis() as u64,
                prompt_chars,
                sends,
            );
            return Err(RelayError(format!(
                "{CLIENT_GONE_REASON}: Aufrufer von {brain_id} ist weg; Turn nicht gestartet"
            )));
        }
        if turn > 0 {
            webagent_core::bench_events::eprint_line(&format!(
                "[relay] {brain_id}: Wiederholung {turn}/{}  (vorher: {last_err})",
                max_turns.saturating_sub(1)
            ));
            std::thread::sleep(webagent_core::timeouts::relay_response_poll());
        }
        if agent_restored && turn == 0 {
            webagent_core::bench_events::eprint_line(&format!(
                "[relay] {brain_id}: Agent-Session aktiv — kein new_chat"
            ));
        } else if skip_provider_new_chat(continue_chat, backend.relay_conversation_active()) {
            webagent_core::bench_events::eprint_line(&format!(
                "[relay] {brain_id}: bestehende Provider-Konversation (/c/) wird fortgesetzt (kein new_chat)"
            ));
        } else if let Err(e) = backend.relay_new_chat() {
            last_err = e;
            continue;
        }
        // T-950: die Websuche ist eine Eigenschaft der jeweiligen Konversation
        // und kann nach `new_chat` wieder aktiv sein. Deshalb genau hier,
        // unmittelbar vor dem Senden, messen und ausschalten. Ohne brauchbaren
        // Umschalter bleibt das Brain im Event als nicht isolierbar markiert.
        if let Some(web_search) = backend.relay_web_search_state() {
            if !web_search.is_off() {
                webagent_core::bench_events::eprint_line(&format!(
                    "[relay] {brain_id}: Websuche nicht isolierbar ({})",
                    web_search.status
                ));
            }
            webagent_core::brain_score::set_pending_web_search(web_search);
        }
        // Gesamtbudget erschoepft (nur moeglich, wenn ein frueherer Turn bereits
        // Wartezeit verbraucht hat): kein weiterer Versuch.
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            last_err = format!(
                "keine Antwort innerhalb des Gesamtbudgets ({wait_timeout:.0}s, {sends} Sendungen)"
            );
            break;
        }
        let turn_wait = remaining.as_secs_f64().min(wait_timeout);
        // Strikter Resume-Pfad: unmittelbar vor dem Senden muss die Seite
        // tatsaechlich in der gepinnten Konversation stehen. Sonst landet die
        // Nachricht in einem neuen Chat und der Verlauf geht verloren.
        if strict_resume && agent_restored {
            if let Some(pin) = agent_pin.as_deref() {
                let now = backend.relay_conversation_ref();
                if !same_conversation(now.as_deref(), pin) {
                    let reason = format!(
                        "conversation_drift_before_send: {brain_id}: erwartet {pin}, aktuell {}",
                        now.as_deref().unwrap_or("(none)")
                    );
                    webagent_core::brain_score::record_event(
                        brain_id,
                        false,
                        Some(&reason),
                        started.elapsed().as_millis() as u64,
                        prompt_chars,
                    );
                    return Err(RelayError(reason));
                }
            }
        }
        let baseline = match backend.relay_send_with_attachments(message, attachments) {
            Ok(b) => {
                sends += 1;
                b
            }
            Err(e) => {
                last_err = e;
                if is_deterministic_send_failure(&last_err) {
                    webagent_core::bench_events::eprint_line(&format!(
                        "[relay] {brain_id}: kein Retry fuer deterministischen Sendefehler"
                    ));
                    break;
                }
                continue;
            }
        };
        let cancelled = || !presence.connected();
        let response = match backend
            .relay_wait_response_streaming(baseline, turn_wait, on_update, &cancelled)
        {
            Ok(r) => r,
            Err(e) => {
                last_err = e;
                continue;
            }
        };
        if response.backend_status == CLIENT_GONE_REASON {
            let _ = backend.relay_stop();
            webagent_core::brain_score::record_event_with_sends(
                brain_id,
                false,
                Some(CLIENT_GONE_REASON),
                started.elapsed().as_millis() as u64,
                prompt_chars,
                sends,
            );
            return Err(RelayError(format!(
                "{CLIENT_GONE_REASON}: Aufrufer von {brain_id} hat die Verbindung getrennt; Turn als verwaist beendet"
            )));
        }
        if response.backend_status == "rate_limit" {
            let _ = backend.relay_stop();
            webagent_core::circuit_breaker::record_failure(brain_id, "rate_limit");
            webagent_core::brain_score::record_event_with_sends(
                brain_id,
                false,
                Some("rate_limit"),
                started.elapsed().as_millis() as u64,
                prompt_chars,
                sends,
            );
            return Err(RelayError(
                "rate_limited: Brain ist aktuell limitiert/nicht verfuegbar".into(),
            ));
        }
        // Externe Blockierung (Rate-/Nachrichtenlimit, Login, Cloudflare) auf der
        // Seite erkannt. Terminal — ein Retry hilft nicht. Distinkt mit "blocked:"-
        // Praefix, damit Messungen es flaggen statt als Tool-Defekt zu werten.
        if response.backend_status == "blocked" {
            let _ = backend.relay_stop();
            webagent_core::circuit_breaker::record_failure(brain_id, "blocked");
            webagent_core::brain_score::record_event_with_sends(
                brain_id,
                false,
                Some("blocked"),
                started.elapsed().as_millis() as u64,
                prompt_chars,
                sends,
            );
            return Err(RelayError(format!(
                "blocked: {brain_id}: {}",
                response.text.trim()
            )));
        }
        // Leerer Text = Timeout ohne erkannte Antwort. wait_response gibt das als
        // Ok mit leerem Text zurueck; ohne diese Pruefung zaehlte ein Timeout als
        // Erfolg. UI-Chrome / CoT-Echo zaehlen ebenfalls als leer.
        let raw = response.text.trim().to_string();
        let text = webagent_core::observer::chat_answer_text(&raw);
        if text.is_empty() {
            let total = started.elapsed().as_secs_f64();
            last_err = format!(
                "keine Antwort erhalten (timeout_budget={wait_timeout:.0}s, gesamt={total:.0}s, sendungen={sends}, backend_status={}, generation_complete={}, raw_chars={})",
                response.backend_status,
                response.generation_complete,
                raw.chars().count()
            );
            // Senden war erfolgreich: ob der Anbieter die Nachricht verarbeitet
            // hat, ist unbekannt. Nicht erneut senden (T-947).
            break;
        }
        // T-950: ein Quellenhinweis der Oberflaeche belegt einen Provider-Abruf,
        // der im Client-Transkript unsichtbar bleibt. Er wird protokolliert,
        // nicht aus dem Antworttext entfernt (keine inhaltliche Filterung).
        let source_hints = webagent_core::observer::source_hints(&text);
        if !source_hints.is_empty() {
            webagent_core::bench_events::eprint_line(&format!(
                "[relay] {brain_id}: {} Quellenhinweis(e) in der Antwort erkannt",
                source_hints.len()
            ));
            webagent_core::brain_score::set_pending_source_hints(source_hints);
        }
        if is_provider_error_page(&text) {
            last_err = format!(
                "Anbieter-Fehlerseite statt Antwort: {}",
                text.chars().take(160).collect::<String>()
            );
            continue;
        }
        // T-953: die Modellausgabe pruefen, BEVOR der Turn verbucht wird. Vorher
        // zaehlte ein kaputter Werkzeugumschlag als Erfolg, weil parse_response
        // erst NACH der Erfolgsverbuchung in browser_inference.rs lief. Bei einem
        // Fehler geht genau EINE Korrektur in derselben Konversation raus (kein
        // new_chat), mit der Parserfehlermeldung als Inhalt. Scheitert sie, ist
        // der Turn ein Fehlschlag mit eigenem Grund — kein Retry, kein Erfolg.
        //
        // Der Circuit-Breaker wird bewusst NICHT geoeffnet: das Brain ist
        // erreichbar und antwortet, nur die Ausgabe war ungueltig. Der eigene
        // brain_score-Grund macht den Unterschied zur Nichtverfuegbarkeit sichtbar.
        let mut final_text = text;
        if let Some(check) = output_check {
            let fail = |detail: String, current_sends: u32| -> RelayError {
                webagent_core::brain_score::record_event_with_sends(
                    brain_id,
                    false,
                    Some(MODEL_OUTPUT_FAILURE_REASON),
                    started.elapsed().as_millis() as u64,
                    prompt_chars,
                    current_sends,
                );
                RelayError(format!("{MODEL_OUTPUT_FAILURE_REASON}: {detail}"))
            };
            if let Err(parse_error) = (check.validate)(&final_text) {
                webagent_core::bench_events::eprint_line(&format!(
                    "[relay] {brain_id}: ungueltige Modellausgabe, Korrektur in derselben Konversation: {parse_error}"
                ));
                let correction = (check.correction_message)(&parse_error);
                let correction_baseline =
                    match backend.relay_send_with_attachments(&correction, &[]) {
                        Ok(baseline) => {
                            sends += 1;
                            baseline
                        }
                        Err(error) => {
                            return Err(fail(
                                format!("{parse_error}; Korrektur nicht gesendet: {error}"),
                                sends,
                            ));
                        }
                    };
                let correction_wait = deadline
                    .saturating_duration_since(Instant::now())
                    .as_secs_f64();
                if correction_wait <= 0.0 {
                    return Err(fail(
                        format!("{parse_error}; kein Zeitbudget fuer Korrektur"),
                        sends,
                    ));
                }
                let correction_response = match backend.relay_wait_response_streaming(
                    correction_baseline,
                    correction_wait,
                    on_update,
                    &cancelled,
                ) {
                    Ok(response) => response,
                    Err(error) => {
                        return Err(fail(
                            format!("{parse_error}; Korrektur-Antwort fehlgeschlagen: {error}"),
                            sends,
                        ));
                    }
                };
                let correction_raw = correction_response.text.trim().to_string();
                let correction_text = webagent_core::observer::chat_answer_text(&correction_raw);
                if correction_text.is_empty() {
                    return Err(fail(
                        format!("{parse_error}; Korrektur lieferte keine Antwort"),
                        sends,
                    ));
                }
                match (check.validate)(&correction_text) {
                    Ok(()) => final_text = correction_text,
                    Err(second_error) => {
                        return Err(fail(
                            format!("{parse_error}; auch nach Korrektur ungueltig: {second_error}"),
                            sends,
                        ));
                    }
                }
            }
        }
        answer = Some(final_text);
        break;
    }
    // Vor dem Stop: Thread-URL sichern (Gemini `/app/<id>`, ChatGPT `/c/<id>`, …).
    // Bei Agent-Pin: hat der Provider die Konversation nach dem Senden legitim
    // verschoben, folgt Pin und Persistenz der neuen URL (B1). Ist die
    // gemeldete URL keine Provider-Konversation, bleibt der Pin massgeblich.
    if answer.is_some() {
        let conv = match webagent_core::session_log::pinned_agent_conversation() {
            Some(pin) => Some(resolve_post_send_conversation(backend, brain_id, &pin)),
            None => backend
                .relay_conversation_ref()
                // Ohne Pin zaehlt nur eine URL, die den Verlauf traegt: eine
                // Landingpage oder ein Platzhalter ist als Session-Stand wertlos.
                .filter(|url| webagent_core::session_log::is_durable_conversation_url(url)),
        };
        if let Some(ref url) = conv {
            AGENT_CAPTURED_URL.with(|c| *c.borrow_mut() = Some(url.clone()));
        }
        webagent_core::session_log::log_provider_session_url(brain_id, conv);
    }
    // Shared-Pool: `stop` respektiert `persist_browser_tabs()` (Tab bleibt offen).
    let _ = backend.relay_stop();
    let latency_ms = started.elapsed().as_millis() as u64;
    match answer {
        Some(text) => {
            if let Some(state) = soft_login_doubt {
                // Die echte Antwort ist der Beleg: die Vorabpruefung war falsch.
                // Sichtbar protokollieren, damit ein solcher Fall nicht erneut
                // als "Login noetig" fehlinterpretiert wird.
                webagent_core::bench_events::eprint_line(&format!(
                    "[relay] {brain_id}: Login-False-Positive bestaetigt (Vorabpruefung={state:?}, echte Antwort {}-Zeichen)",
                    text.chars().count()
                ));
            }
            webagent_core::circuit_breaker::record_success(brain_id);
            webagent_core::brain_score::record_event_with_sends(
                brain_id,
                true,
                None,
                latency_ms,
                prompt_chars,
                sends,
            );
            // Send+Wait gegen den echten Browser = das Brain kann Text
            // senden und eine Antwort lesen. Das ist der Beleg fuer "chat".
            webagent_core::capability_proof::record_route_proof(
                brain_id,
                "chat",
                "relay_single_turn ok (send+wait gegen echten Browser)",
                latency_ms,
            );
            Ok(text)
        }
        None => {
            // Fehlender Datei-Upload ist eine bekannte Faehigkeitsgrenze fuer
            // multimodale Requests, kein Ausfall des Text-Brains. Er darf
            // deshalb weder den Circuit Breaker oeffnen noch den allgemeinen
            // Brain-Score verschlechtern: Ein spaeterer text-only Turn kann
            // mit demselben Brain problemlos funktionieren.
            if !is_attachment_capability_failure(&last_err) {
                webagent_core::circuit_breaker::record_failure(brain_id, &last_err);
                webagent_core::brain_score::record_event_with_sends(
                    brain_id,
                    false,
                    Some(&last_err),
                    latency_ms,
                    prompt_chars,
                    sends,
                );
            }
            Err(RelayError(last_err))
        }
    }
}

/// Timeout-Aufloesung fuer Relay-Turns.
///
/// Ohne Attachments bleibt `--timeout-secs` / `timeout_override` ein Minimum
/// (bisheriges Verhalten). Mit Attachments und gesetztem Override ist der Wert
/// ein **absolutes** Budget (AutoRouter-Attach fail-closed vor Client-240s).
fn resolve_attach_aware_timeouts(
    brain_id: &str,
    message: &str,
    timeout_override: Option<f64>,
    has_attachments: bool,
) -> (f64, f64) {
    if has_attachments {
        if let Some(cap) = timeout_override.filter(|v| *v > 0.0) {
            let ready = resolve_timeout("ensure_ready", brain_id, "", None).min(cap);
            let wait = resolve_timeout("wait_response", brain_id, message, None).min(cap);
            return (ready.max(1.0), wait.max(1.0));
        }
    }
    (
        resolve_timeout("ensure_ready", brain_id, "", timeout_override),
        resolve_timeout("wait_response", brain_id, message, timeout_override),
    )
}

/// Manche Sendefehler beschreiben einen stabilen UI-Zustand, bei dem ein
/// weiterer kompletter Browserturn nur Zeit verbraucht: sichtbare Blockade,
/// deaktivierter Sendeknopf oder fehlender Absende-Beweis. Transiente CDP- und
/// Navigationsfehler bleiben dagegen retry-faehig.
/// Fehlerseite oder UI-Glitch des Anbieters statt einer Modellantwort (T-960).
///
/// Die Erkennung existiert in `brain::is_retryable_empty_response`, war aber nur
/// im Agenten-Harness verdrahtet; am 2026-09-14 lieferte die API-Bridge
/// ChatGPTs „Something went wrong. If this issue persists …" mit HTTP 200 aus.
/// Nur kurze Texte ohne Werkzeug-Umschlag: Anbieter-Banner sind kurz, und eine
/// echte Antwort oder ein Werkzeugargument darf Phrasen wie „usage limit"
/// enthalten, ohne verworfen zu werden.
fn is_provider_error_page(text: &str) -> bool {
    const MAX_BANNER_CHARS: usize = 400;
    !text.contains("WEBAGENT_INFERENCE/1")
        && text.chars().count() <= MAX_BANNER_CHARS
        && webagent_core::brain::is_retryable_empty_response(text)
}

fn is_deterministic_send_failure(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    is_attachment_capability_failure(error)
        || [
            "kein absende-beweis",
            "absendeknopf ist deaktiviert",
            "blockiert:",
            "usage limit",
            "nachrichtenlimit",
            "rate limit",
            "cloudflare",
            "login required",
            "composer-feld nicht gefunden",
        ]
        .iter()
        .any(|marker| lower.contains(marker))
}

/// Der Brain-Score und der allgemeine Breaker beschreiben Textverfügbarkeit.
/// Ein Brain ohne Datei-Input ist für eine Anfrage mit Bild/Audio nicht
/// fehlerhaft; die Capability-Grenze muss als lokaler, nicht wiederholbarer
/// Requestfehler zurückkommen.
fn is_attachment_capability_failure(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    [
        "no_file_input",
        "no_file_input_and_paste_not_confirmed",
        "keinen nutzbaren datei-upload",
        "kein nutzbarer datei-upload",
        "dateien uebernommen",
        "dateien übernommen",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continue_chat_erlaubt_nur_einen_versuch() {
        assert_eq!(max_relay_turns(false, false), 3);
        assert_eq!(max_relay_turns(false, true), 1);
        assert_eq!(max_relay_turns(true, false), 1);
        assert_eq!(max_relay_turns(true, true), 1);
    }

    #[test]
    fn continue_chat_skippt_new_chat_nur_in_bestehender_konversation() {
        assert!(!skip_provider_new_chat(false, false));
        assert!(!skip_provider_new_chat(false, true));
        assert!(!skip_provider_new_chat(true, false));
        assert!(skip_provider_new_chat(true, true));
    }

    struct AgentSessionMock {
        new_chats: u32,
        restores: Vec<String>,
        conv_url: Option<String>,
    }

    impl RelayBackend for AgentSessionMock {
        fn relay_new_chat(&mut self) -> Result<(), String> {
            self.new_chats += 1;
            self.conv_url = None;
            Ok(())
        }
        fn relay_restore_conversation(&mut self, reference: &str) -> Result<bool, String> {
            self.restores.push(reference.to_string());
            self.conv_url = Some(reference.to_string());
            Ok(true)
        }
        fn relay_conversation_ref(&self) -> Option<String> {
            self.conv_url.clone()
        }
        fn relay_conversation_active(&self) -> bool {
            self.conv_url.is_some()
        }
        fn relay_send_with_attachments(
            &mut self,
            _text: &str,
            _attachments: &[BrowserAttachment],
        ) -> Result<i32, String> {
            Ok(1)
        }
        fn relay_wait_response_streaming(
            &mut self,
            _baseline: i32,
            _timeout: f64,
            _on_update: &mut dyn FnMut(&str),
            _cancelled: &dyn Fn() -> bool,
        ) -> Result<BrainResponse, String> {
            Ok(BrainResponse {
                text: "mit Kontext".into(),
                backend_status: "ok".into(),
                ..Default::default()
            })
        }
        fn relay_stop(&mut self) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn agent_resume_url_skips_new_chat_and_captures_url() {
        let url = "https://grok.x.ai/chat/abcdef12-3456-7890-abcd-ef1234567890";
        let _guard = AgentRelayGuard::enter(Some(url));
        let mut backend = AgentSessionMock {
            new_chats: 0,
            restores: Vec::new(),
            conv_url: None,
        };
        let presence = crate::api_bridge::TestPresence::connected(true);
        let text = run_turn_loop(
            &mut backend,
            "mock_agent_session",
            "was war Montag?",
            &[],
            5.0,
            Instant::now(),
            14,
            None,
            &mut |_| {},
            None,
            &presence,
        )
        .expect("turn ok");
        assert_eq!(text, "mit Kontext");
        assert_eq!(backend.new_chats, 0, "Resume darf keinen new_chat starten");
        assert_eq!(backend.restores, vec![url.to_string()]);
        assert_eq!(AgentRelayGuard::take_captured().as_deref(), Some(url));
    }

    /// D-2-Mock: `relay_start` scheitert die ersten `fail_starts` Male mit
    /// `error` (oder mit dem Stall-Marker, wenn `error` leer ist) und danach
    /// erfolgreich. `stops` zaehlt die `relay_stop`-Aufrufe.
    struct StallStartMock {
        fail_starts: u32,
        starts: u32,
        stops: u32,
        error: String,
    }

    impl StallStartMock {
        fn new(fail_starts: u32, error: &str) -> Self {
            Self {
                fail_starts,
                starts: 0,
                stops: 0,
                error: error.to_string(),
            }
        }
    }

    impl RelayBackend for StallStartMock {
        fn relay_start(&mut self, _headless: bool) -> Result<(), String> {
            self.starts += 1;
            if self.starts <= self.fail_starts {
                return Err(self.error.clone());
            }
            Ok(())
        }
        fn relay_new_chat(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn relay_send_with_attachments(
            &mut self,
            _text: &str,
            _attachments: &[BrowserAttachment],
        ) -> Result<i32, String> {
            Ok(1)
        }
        fn relay_wait_response_streaming(
            &mut self,
            _baseline: i32,
            _timeout: f64,
            _on_update: &mut dyn FnMut(&str),
            _cancelled: &dyn Fn() -> bool,
        ) -> Result<BrainResponse, String> {
            Ok(BrainResponse {
                text: "ok".into(),
                backend_status: "ok".into(),
                ..Default::default()
            })
        }
        fn relay_stop(&mut self) -> Result<(), String> {
            self.stops += 1;
            Ok(())
        }
    }

    #[test]
    fn d2_renderer_stall_beim_attach_wird_einmal_wiederholt() {
        let stall = format!(
            "{}: start: WebView antwortete nicht",
            webagent_core::brain::RENDERER_STALL_MARKER
        );
        let mut backend = StallStartMock::new(1, &stall);
        let result = start_backend_with_stall_retry(&mut backend, "mock_stall", true);
        assert!(
            result.is_ok(),
            "Attach muss nach einem Stall gelingen: {result:?}"
        );
        assert_eq!(backend.starts, 2, "genau ein Retry");
        assert_eq!(backend.stops, 1, "vor dem Retry wird der Browser beendet");
    }

    #[test]
    fn d2_attach_fehler_ohne_stall_marker_wird_nicht_wiederholt() {
        let mut backend = StallStartMock::new(1, "Login erforderlich");
        let result = start_backend_with_stall_retry(&mut backend, "mock_login", true);
        assert!(result.is_err(), "Login-Fehler muss durchschlagen");
        assert_eq!(backend.starts, 1, "kein Retry ohne Stall-Marker");
        assert_eq!(backend.stops, 0, "kein Stop ohne Retry");
    }

    #[test]
    fn d2_dauerhafter_stall_wird_nicht_endlos_wiederholt() {
        let stall = format!(
            "{}: start: WebView antwortete nicht",
            webagent_core::brain::RENDERER_STALL_MARKER
        );
        let mut backend = StallStartMock::new(5, &stall);
        let result = start_backend_with_stall_retry(&mut backend, "mock_stall", true);
        assert!(result.is_err(), "der zweite Versuch muss den Fehler melden");
        assert_eq!(backend.starts, 2, "hoechstens zwei Starts");
        assert_eq!(backend.stops, 1);
    }

    /// Mock, dessen Restore fehlschlaegt (URL nicht fortsetzbar).
    struct RestoreFehlschlagMock {
        new_chats: u32,
        restores: Vec<String>,
    }

    impl RelayBackend for RestoreFehlschlagMock {
        fn relay_new_chat(&mut self) -> Result<(), String> {
            self.new_chats += 1;
            Ok(())
        }
        fn relay_restore_conversation(&mut self, reference: &str) -> Result<bool, String> {
            self.restores.push(reference.to_string());
            Ok(false)
        }
        fn relay_conversation_ref(&self) -> Option<String> {
            None
        }
        fn relay_conversation_active(&self) -> bool {
            false
        }
        fn relay_send_with_attachments(
            &mut self,
            _text: &str,
            _attachments: &[BrowserAttachment],
        ) -> Result<i32, String> {
            Ok(1)
        }
        fn relay_wait_response_streaming(
            &mut self,
            _baseline: i32,
            _timeout: f64,
            _on_update: &mut dyn FnMut(&str),
            _cancelled: &dyn Fn() -> bool,
        ) -> Result<BrainResponse, String> {
            Ok(BrainResponse {
                text: "mit Kontext".into(),
                backend_status: "ok".into(),
                ..Default::default()
            })
        }
        fn relay_stop(&mut self) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn strikter_resume_fehlschlag_ist_ein_fehler_kein_neuer_chat() {
        let url = "https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df";
        let _guard = AgentRelayGuard::enter_strict(url);
        let mut backend = RestoreFehlschlagMock {
            new_chats: 0,
            restores: Vec::new(),
        };
        let presence = crate::api_bridge::TestPresence::connected(true);
        let error = run_turn_loop(
            &mut backend,
            "mock_strict_resume",
            "weiter im Verlauf",
            &[],
            5.0,
            Instant::now(),
            17,
            None,
            &mut |_| {},
            None,
            &presence,
        )
        .expect_err("strikter Restore muss scheitern");
        assert!(
            error.0.contains("conversation_not_resumable"),
            "unerwartete Fehlermeldung: {error}"
        );
        assert_eq!(
            backend.new_chats, 0,
            "nach fehlgeschlagenem Restore darf kein new_chat laufen"
        );
        assert_eq!(backend.restores, vec![url.to_string()]);
    }

    #[test]
    fn laxer_resume_fehlschlag_behaelt_den_alten_fallback() {
        // Der Launcher-Agent-Pfad (nicht strikt) darf weiterhin in einen neuen
        // Chat fallen — diese Semantik bleibt unveraendert.
        let url = "https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df";
        let _guard = AgentRelayGuard::enter(Some(url));
        let mut backend = RestoreFehlschlagMock {
            new_chats: 0,
            restores: Vec::new(),
        };
        let presence = crate::api_bridge::TestPresence::connected(true);
        let text = run_turn_loop(
            &mut backend,
            "mock_lax_resume",
            "weiter im Verlauf",
            &[],
            5.0,
            Instant::now(),
            17,
            None,
            &mut |_| {},
            None,
            &presence,
        )
        .expect("laxer Restore faellt auf neuen Chat zurueck");
        assert_eq!(text, "mit Kontext");
        assert_eq!(backend.new_chats, 1, "laxer Pfad startet einen new_chat");
    }

    /// Mock, dessen Restore erfolgreich meldet, die Seite aber auf der
    /// Landingpage stehen bleibt (die SPA faellt nach der Navigation zurueck).
    struct DriftNachRestoreMock {
        new_chats: u32,
        sends: u32,
        restores: Vec<String>,
        forced_restores: Vec<String>,
        current_url: Option<String>,
    }

    impl RelayBackend for DriftNachRestoreMock {
        fn relay_new_chat(&mut self) -> Result<(), String> {
            self.new_chats += 1;
            Ok(())
        }
        fn relay_restore_conversation(&mut self, reference: &str) -> Result<bool, String> {
            self.restores.push(reference.to_string());
            // Die Navigation "klappt", die Seite bleibt aber auf der Landingpage.
            self.current_url = Some("https://chatgpt.com/".to_string());
            Ok(true)
        }
        fn relay_restore_conversation_forced(&mut self, reference: &str) -> Result<bool, String> {
            self.forced_restores.push(reference.to_string());
            self.current_url = Some("https://chatgpt.com/".to_string());
            Ok(true)
        }
        fn relay_conversation_ref(&self) -> Option<String> {
            self.current_url.clone()
        }
        fn relay_conversation_active(&self) -> bool {
            false
        }
        fn relay_send_with_attachments(
            &mut self,
            _text: &str,
            _attachments: &[BrowserAttachment],
        ) -> Result<i32, String> {
            self.sends += 1;
            Ok(1)
        }
        fn relay_wait_response_streaming(
            &mut self,
            _baseline: i32,
            _timeout: f64,
            _on_update: &mut dyn FnMut(&str),
            _cancelled: &dyn Fn() -> bool,
        ) -> Result<BrainResponse, String> {
            Ok(BrainResponse {
                text: "antwort".into(),
                backend_status: "ok".into(),
                ..Default::default()
            })
        }
        fn relay_stop(&mut self) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn strikter_resume_drift_bremst_vor_dem_senden() {
        let url = "https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df";
        let _guard = AgentRelayGuard::enter_strict(url);
        CONVERSATION_VERIFY_OVERRIDE.with(|c| c.set(Some(0.2)));
        let mut backend = DriftNachRestoreMock {
            new_chats: 0,
            sends: 0,
            restores: Vec::new(),
            forced_restores: Vec::new(),
            current_url: Some("https://chatgpt.com/".to_string()),
        };
        let presence = crate::api_bridge::TestPresence::connected(true);
        let error = run_turn_loop(
            &mut backend,
            "mock_strict_drift",
            "weiter im Verlauf",
            &[],
            5.0,
            Instant::now(),
            17,
            None,
            &mut |_| {},
            None,
            &presence,
        )
        .expect_err("strikter Restore mit Drift muss scheitern");
        assert!(
            error.0.contains("conversation_not_resumable"),
            "unerwartete Fehlermeldung: {error}"
        );
        assert_eq!(
            backend.sends, 0,
            "bei Drift darf keine Nachricht gesendet werden"
        );
        assert_eq!(backend.new_chats, 0, "bei Drift darf kein new_chat laufen");
        // Der strikte Pfad nutzt ausschliesslich den erzwungenen Reload:
        // einmal Restore, dann die Verifikation, dann ein zweiter Restore.
        assert!(
            backend.restores.is_empty(),
            "der strikte Pfad darf den Soft-Reuse-Restore nicht benutzen"
        );
        assert_eq!(
            backend.forced_restores.len(),
            2,
            "erwartet: Restore, Verify, Restore"
        );
        CONVERSATION_VERIFY_OVERRIDE.with(|c| c.set(None));
    }

    #[test]
    fn same_conversation_vergleicht_origin_und_pfad() {
        assert!(same_conversation(
            Some("https://chatgpt.com/c/abcdef12-3456"),
            "https://chatgpt.com/c/abcdef12-3456"
        ));
        assert!(same_conversation(
            Some("https://chatgpt.com/c/abcdef12-3456/"),
            "https://chatgpt.com/c/abcdef12-3456"
        ));
        assert!(same_conversation(
            Some("https://chatgpt.com/c/abcdef12-3456?x=1"),
            "https://chatgpt.com/c/abcdef12-3456"
        ));
        assert!(!same_conversation(
            Some("https://chatgpt.com/"),
            "https://chatgpt.com/c/abcdef12-3456"
        ));
        assert!(!same_conversation(
            Some("https://chatgpt.com/c/99999999-9999"),
            "https://chatgpt.com/c/abcdef12-3456"
        ));
        assert!(!same_conversation(
            None,
            "https://chatgpt.com/c/abcdef12-3456"
        ));
    }

    #[test]
    fn same_conversation_shape_erkennt_nur_die_gleiche_konversationsart() {
        let pin = "https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df";
        // Legitime Fortsetzung: gleiche Origin, gleicher Praefix, neue ID.
        assert!(same_conversation_shape(
            pin,
            "https://chatgpt.com/c/6b239f1d-6cb0-83eb-8f78-1a5230149025"
        ));
        // Trailing-Slash und Query stoeren nicht.
        assert!(same_conversation_shape(
            pin,
            "https://chatgpt.com/c/6b239f1d-6cb0-83eb-8f78-1a5230149025/?x=1"
        ));
        // Fremde Origin, andere Konversationsart, Landingpage, Platzhalter
        // und unplausible ID sind keine Fortsetzung.
        assert!(!same_conversation_shape(
            pin,
            "https://evil.example/c/6b239f1d-6cb0-83eb-8f78-1a5230149025"
        ));
        assert!(!same_conversation_shape(
            pin,
            "https://chatgpt.com/g/6b239f1d-6cb0-83eb-8f78-1a5230149025"
        ));
        assert!(!same_conversation_shape(pin, "https://chatgpt.com/"));
        assert!(!same_conversation_shape(
            pin,
            "local-chatgpt:%3A6b239f1d-6cb0-83eb-8f78-1a5230149025"
        ));
        assert!(!same_conversation_shape(pin, "https://chatgpt.com/c/kurz"));
        assert!(!same_conversation_shape(
            pin,
            "https://chatgpt.com/c/mit%20Leerzeichen"
        ));
        // Ein Pin ohne Konversationspfad ist keine brauchbare Basis.
        assert!(!same_conversation_shape(
            "https://chatgpt.com/",
            "https://chatgpt.com/c/6b239f1d-6cb0-83eb-8f78-1a5230149025"
        ));
    }

    /// Mock, dessen Provider die Konversation **nach** dem Senden auf eine
    /// andere URL setzt (ChatGPT forkt haeufig erst unmittelbar vor dem
    /// Klick). `url_nach_send` bestimmt, was der Provider meldet.
    struct ProviderVerschiebtMock {
        restores: Vec<String>,
        forced_restores: Vec<String>,
        current_url: Option<String>,
        url_nach_send: String,
    }

    impl RelayBackend for ProviderVerschiebtMock {
        fn relay_new_chat(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn relay_restore_conversation(&mut self, reference: &str) -> Result<bool, String> {
            self.restores.push(reference.to_string());
            self.current_url = Some(reference.to_string());
            Ok(true)
        }
        fn relay_restore_conversation_forced(&mut self, reference: &str) -> Result<bool, String> {
            self.forced_restores.push(reference.to_string());
            self.current_url = Some(reference.to_string());
            Ok(true)
        }
        fn relay_conversation_ref(&self) -> Option<String> {
            self.current_url.clone()
        }
        fn relay_conversation_active(&self) -> bool {
            self.current_url.is_some()
        }
        fn relay_send_with_attachments(
            &mut self,
            _text: &str,
            _attachments: &[BrowserAttachment],
        ) -> Result<i32, String> {
            // Der Provider meldet nach dem Senden eine andere Konversation.
            self.current_url = Some(self.url_nach_send.clone());
            Ok(1)
        }
        fn relay_wait_response_streaming(
            &mut self,
            _baseline: i32,
            _timeout: f64,
            _on_update: &mut dyn FnMut(&str),
            _cancelled: &dyn Fn() -> bool,
        ) -> Result<BrainResponse, String> {
            Ok(BrainResponse {
                text: "antwort".into(),
                backend_status: "ok".into(),
                ..Default::default()
            })
        }
        fn relay_stop(&mut self) -> Result<(), String> {
            Ok(())
        }
    }

    /// Der Provider verschiebt die Konversation nach dem Senden legitim auf
    /// eine neue Conversation-ID: Pin und Rueckgabe folgen der neuen URL
    /// (sonst zeigte `--resume-last` dauerhaft auf die alte Konversation).
    #[test]
    fn provider_verschiebung_nach_dem_senden_folgt_der_neuen_url() {
        let pin = "https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df";
        let neu = "https://chatgpt.com/c/6b239f1d-6cb0-83eb-8f78-1a5230149025";
        let _guard = AgentRelayGuard::enter_strict(pin);
        let mut backend = ProviderVerschiebtMock {
            restores: Vec::new(),
            forced_restores: Vec::new(),
            current_url: None,
            url_nach_send: neu.to_string(),
        };
        let presence = crate::api_bridge::TestPresence::connected(true);
        let text = run_turn_loop(
            &mut backend,
            "mock_provider_move",
            "weiter im Verlauf",
            &[],
            5.0,
            Instant::now(),
            17,
            None,
            &mut |_| {},
            None,
            &presence,
        )
        .expect("turn ok");
        assert_eq!(text, "antwort");
        assert_eq!(
            AgentRelayGuard::take_captured().as_deref(),
            Some(neu),
            "die wirksame Konversation ist die neue, nicht die gepinnte"
        );
        assert_eq!(
            webagent_core::session_log::pinned_agent_conversation().as_deref(),
            Some(neu),
            "der Pin muss der Provider-Verschiebung folgen"
        );
        assert!(
            backend.restores.is_empty(),
            "eine Provider-Fortsetzung darf den Pin nicht ueberladen"
        );
    }

    /// Keine Provider-Konversation (fremde Origin, Landingpage, Platzhalter):
    /// der Pin bleibt massgeblich und die gepinnte Konversation wird wieder
    /// geladen.
    #[test]
    fn fremde_url_nach_dem_senden_behaelt_den_pin() {
        let pin = "https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df";
        for fremd in [
            "https://evil.example/c/6b239f1d-6cb0-83eb-8f78-1a5230149025",
            "https://chatgpt.com/",
            "local-chatgpt:%3A6b239f1d-6cb0-83eb-8f78-1a5230149025",
            "https://chatgpt.com/c/kurz",
        ] {
            let _guard = AgentRelayGuard::enter_strict(pin);
            let mut backend = ProviderVerschiebtMock {
                restores: Vec::new(),
                forced_restores: Vec::new(),
                current_url: None,
                url_nach_send: fremd.to_string(),
            };
            let presence = crate::api_bridge::TestPresence::connected(true);
            run_turn_loop(
                &mut backend,
                "mock_provider_foreign",
                "weiter im Verlauf",
                &[],
                5.0,
                Instant::now(),
                17,
                None,
                &mut |_| {},
                None,
                &presence,
            )
            .expect("turn ok");
            assert_eq!(
                AgentRelayGuard::take_captured().as_deref(),
                Some(pin),
                "der Pin muss bleiben: {fremd}"
            );
            assert_eq!(
                webagent_core::session_log::pinned_agent_conversation().as_deref(),
                Some(pin),
                "der Pin muss bleiben: {fremd}"
            );
            assert_eq!(
                backend.restores,
                vec![pin.to_string()],
                "die gepinnte Konversation wird wieder geladen: {fremd}"
            );
        }
    }

    #[test]
    fn provider_error_page_is_not_an_answer() {
        // Real 2026-09-14 18:54, chatgpt ueber webagent/auto.
        assert!(is_provider_error_page(
            "Something went wrong. If this issue persists please contact us through our help center at help.openai.com. Erneut versuchen"
        ));
        assert!(!is_provider_error_page("Hallo, wie kann ich helfen?"));
    }

    #[test]
    fn circuit_open_meldung_und_parser_passen_zusammen() {
        // DoD T-945: die restliche Cooldown-Zeit muss aus der Meldung
        // zurueckgelesen werden koennen -- sonst kann die Bridge kein
        // `Retry-After` setzen.
        let msg = circuit_open_message("qwen", 812);
        assert_eq!(msg, "circuit_open: qwen uebersprungen, noch 812s Cooldown");
        assert_eq!(open_circuit_remaining_secs(&msg), Some(812));
    }

    #[test]
    fn prompt_zu_lang_meldung_nennt_brain_und_beide_zaehlen() {
        let msg = prompt_too_long_message("gemini", 43_609, 24_000);
        assert!(msg.starts_with("prompt_zu_lang: gemini "));
        assert!(msg.contains("24000"));
        assert!(msg.contains("43609"));
    }

    #[test]
    fn parser_ignoriert_fremde_und_kaputte_meldungen() {
        assert_eq!(open_circuit_remaining_secs("timeout_no_text"), None);
        assert_eq!(open_circuit_remaining_secs(""), None);
        // Praefix fehlt: keine Wartezeit, auch wenn "noch Ns Cooldown" vorkommt.
        assert_eq!(
            open_circuit_remaining_secs("qwen uebersprungen, noch 5s Cooldown"),
            None
        );
        // Praefix da, aber keine Zahl.
        assert_eq!(
            open_circuit_remaining_secs("circuit_open: qwen uebersprungen, noch s Cooldown"),
            None
        );
        // 0 Sekunden ist kein sinnvolles Retry-After.
        assert_eq!(
            open_circuit_remaining_secs("circuit_open: qwen uebersprungen, noch 0s Cooldown"),
            None
        );
    }

    /// Bild-Backend ohne Browser: liefert sofort ein Artefakt und protokolliert
    /// die Reihenfolge der Lebenszyklus-Aufrufe (T-1009).
    struct BildMock {
        calls: Vec<&'static str>,
    }

    impl ImageGenerationBackend for BildMock {
        fn image_start(&mut self, _headless: bool) -> Result<(), String> {
            self.calls.push("start");
            Ok(())
        }
        fn image_ensure_ready(&mut self, _timeout: f64) -> Result<SessionState, String> {
            self.calls.push("ensure_ready");
            Ok(SessionState::Ready)
        }
        fn image_new_chat(&mut self) -> Result<(), String> {
            self.calls.push("new_chat");
            Ok(())
        }
        fn image_enable_generation_mode(&mut self) -> Result<(), String> {
            self.calls.push("enable_generation_mode");
            Ok(())
        }
        fn image_mark_baseline(&mut self) -> Result<(), String> {
            self.calls.push("mark_baseline");
            Ok(())
        }
        fn image_send(&mut self, _prompt: &str) -> Result<(), String> {
            self.calls.push("send");
            Ok(())
        }
        fn image_wake_renderer(&mut self) {
            self.calls.push("wake_renderer");
        }
        fn image_latest(&self) -> Result<Option<(String, String)>, String> {
            Ok(Some(("image/png".into(), "YWJj".into())))
        }
        fn image_provider_error(&self) -> Option<String> {
            None
        }
        fn image_report(&self) -> String {
            "mock".into()
        }
        fn image_stop(&mut self) -> Result<(), String> {
            self.calls.push("stop");
            Ok(())
        }
    }

    #[test]
    fn image_turn_uses_the_core_trait_lifecycle() {
        let mut backend = BildMock { calls: Vec::new() };
        let image = relay_image_turn(
            &mut backend,
            "mock-image",
            "ein Bild",
            false,
            Some(1.0),
            Instant::now(),
            false,
        )
        .expect("mock image");
        assert_eq!(image.mime_type, "image/png");
        assert_eq!(image.base64, "YWJj");
        assert_eq!(
            backend.calls,
            vec![
                "start",
                "ensure_ready",
                "new_chat",
                "enable_generation_mode",
                "mark_baseline",
                "send",
                "wake_renderer",
                "stop",
            ]
        );
    }

    /// Mock-Backend, das jedes Senden zaehlt und nie eine Antwort liefert.
    struct StummerAnbieter {
        sends: u32,
    }

    impl RelayBackend for StummerAnbieter {
        fn relay_new_chat(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn relay_send_with_attachments(
            &mut self,
            _text: &str,
            _attachments: &[BrowserAttachment],
        ) -> Result<i32, String> {
            self.sends += 1;
            Ok(1)
        }
        fn relay_wait_response_streaming(
            &mut self,
            _baseline: i32,
            _timeout: f64,
            _on_update: &mut dyn FnMut(&str),
            _cancelled: &dyn Fn() -> bool,
        ) -> Result<BrainResponse, String> {
            Ok(BrainResponse {
                text: String::new(),
                backend_status: "timeout_no_message".to_string(),
                ..Default::default()
            })
        }
        fn relay_stop(&mut self) -> Result<(), String> {
            Ok(())
        }
    }

    /// DoD T-947: ein Anbieter, dessen Senden erfolgreich war und der dann
    /// stumm bleibt (timeout_no_message), darf den Prompt nicht erneut
    /// erhalten. Vorher lief die Schleife bis zu dreimal mit je einer neuen
    /// Konversation.
    #[test]
    fn stummer_anbieter_erhaelt_genau_eine_sendung() {
        let mut backend = StummerAnbieter { sends: 0 };
        let result = run_turn_loop(
            &mut backend,
            "mock",
            "hallo",
            &[],
            1.0,
            Instant::now(),
            5,
            None,
            &mut |_| {},
            None,
            &webagent_core::inference_types::AlwaysConnected,
        );
        assert!(
            result.is_err(),
            "stummer Anbieter darf keinen Erfolg melden"
        );
        assert_eq!(
            backend.sends, 1,
            "der Prompt darf nur einmal gesendet werden"
        );
        let msg = result.unwrap_err().0;
        assert!(
            msg.contains("sendungen=1"),
            "Fehlermeldung nennt Sendungen: {msg}"
        );
    }

    /// Gegenprobe: scheitert das Senden selbst, wird weiter versucht — hier
    /// erreicht genau KEINE Sendung den Anbieter, also darf der Retry laufen
    /// (3 Versuche), ohne dass sich die Sperre als Erfolg tarnt.
    #[test]
    fn sendefehler_ohne_absenden_wird_weiter_versucht() {
        struct Sendefehler {
            attempts: u32,
        }
        impl RelayBackend for Sendefehler {
            fn relay_new_chat(&mut self) -> Result<(), String> {
                Ok(())
            }
            fn relay_send_with_attachments(
                &mut self,
                _text: &str,
                _attachments: &[BrowserAttachment],
            ) -> Result<i32, String> {
                self.attempts += 1;
                Err("transient: CDP-Ausfall".to_string())
            }
            fn relay_wait_response_streaming(
                &mut self,
                _baseline: i32,
                _timeout: f64,
                _on_update: &mut dyn FnMut(&str),
                _cancelled: &dyn Fn() -> bool,
            ) -> Result<BrainResponse, String> {
                unreachable!("ohne erfolgreichen Send darf nicht gewartet werden")
            }
            fn relay_stop(&mut self) -> Result<(), String> {
                Ok(())
            }
        }
        let mut backend = Sendefehler { attempts: 0 };
        let result = run_turn_loop(
            &mut backend,
            "mock",
            "hallo",
            &[],
            1.0,
            Instant::now(),
            5,
            None,
            &mut |_| {},
            None,
            &webagent_core::inference_types::AlwaysConnected,
        );
        assert!(result.is_err());
        assert!(backend.attempts > 0, "Retry-Send muss versucht werden");
    }

    #[test]
    fn tool_envelope_and_long_answers_with_banner_phrases_stay_answers() {
        let envelope = "WEBAGENT_INFERENCE/1\n{\"tool_calls\":[{\"id\":\"call_1\",\"name\":\"bash\",\"arguments\":{\"command\":\"grep -rn 'something went wrong' src\"}}]}";
        assert!(!is_provider_error_page(envelope));
        let long = format!(
            "{} Ihr usage limit laesst sich im Konto nachsehen.",
            "Ausfuehrliche Erklaerung. ".repeat(30)
        );
        assert!(!is_provider_error_page(&long));
    }

    #[test]
    fn relay_error_on_bad_brain_id() {
        let err = relay_single_turn("nonexistent_brain_xyz", "hi", true, None, None);
        assert!(err.is_err());
    }

    #[test]
    fn deterministic_send_failures_are_not_retried() {
        assert!(is_deterministic_send_failure(
            "Absenden fehlgeschlagen: kein Absende-Beweis nach 5 Versuchen"
        ));
        assert!(is_deterministic_send_failure(
            "blockiert: kein Absende-Beweis -- Seite zeigt: Login required"
        ));
        assert!(is_deterministic_send_failure(
            "Absendeknopf ist deaktiviert, obwohl der Text vollstaendig im Composer steht"
        ));
        assert!(!is_deterministic_send_failure("CDP connection reset"));
    }

    #[test]
    fn missing_file_input_is_a_capability_error_not_a_brain_failure() {
        let error =
            "Browseroberflaeche stellt keinen nutzbaren Datei-Upload bereit (no_file_input)";
        assert!(is_attachment_capability_failure(error));
        assert!(is_deterministic_send_failure(error));
        assert!(is_attachment_capability_failure(
            "Browseroberflaeche stellt keinen nutzbaren Datei-Upload \
             (no_file_input_and_paste_not_confirmed)"
        ));
        assert!(!is_attachment_capability_failure("CDP connection reset"));
    }

    #[test]
    fn attach_override_is_absolute_budget_not_minimum() {
        let (ready, wait) = resolve_attach_aware_timeouts("chatgpt", "hi", Some(40.0), true);
        assert!(wait <= 40.0, "attach override must cap wait, got {wait}");
        assert!(ready <= 40.0, "attach override must cap ready, got {ready}");
        let (_r, wait_text) = resolve_attach_aware_timeouts("chatgpt", "hi", Some(40.0), false);
        // text path keeps minimum semantics: computed.max(40)
        assert!(
            wait_text >= 40.0,
            "text override remains minimum, got {wait_text}"
        );
    }

    #[test]
    fn partial_upload_counts_as_attachment_capability_failure() {
        assert!(is_attachment_capability_failure(
            "Browseroberflaeche hat nur 0 von 1 Dateien uebernommen"
        ));
    }

    /// Mock-Backend mit Antwortfolge: protokolliert Senden und `new_chat`, damit
    /// die Grenze "hoechstens eine Korrektur in derselben Konversation" pruefbar
    /// ist (T-953).
    struct Antwortfolge {
        antworten: Vec<String>,
        index: usize,
        sends: u32,
        new_chats: u32,
        gesendet: Vec<String>,
    }

    impl Antwortfolge {
        fn new(antworten: &[&str]) -> Self {
            Self {
                antworten: antworten.iter().map(|s| s.to_string()).collect(),
                index: 0,
                sends: 0,
                new_chats: 0,
                gesendet: Vec::new(),
            }
        }
    }

    impl RelayBackend for Antwortfolge {
        fn relay_new_chat(&mut self) -> Result<(), String> {
            self.new_chats += 1;
            Ok(())
        }
        fn relay_send_with_attachments(
            &mut self,
            text: &str,
            _attachments: &[BrowserAttachment],
        ) -> Result<i32, String> {
            self.sends += 1;
            self.gesendet.push(text.to_string());
            Ok(1)
        }
        fn relay_wait_response_streaming(
            &mut self,
            _baseline: i32,
            _timeout: f64,
            _on_update: &mut dyn FnMut(&str),
            _cancelled: &dyn Fn() -> bool,
        ) -> Result<BrainResponse, String> {
            let fallback = self.antworten.last().cloned().unwrap_or_default();
            let text = self.antworten.get(self.index).cloned().unwrap_or(fallback);
            self.index += 1;
            Ok(BrainResponse {
                text,
                backend_status: "ok".to_string(),
                ..Default::default()
            })
        }
        fn relay_stop(&mut self) -> Result<(), String> {
            Ok(())
        }
    }

    fn letztes_score_ereignis(brain_id: &str) -> serde_json::Value {
        let path = webagent_core::config::data_dir()
            .join("brain_score")
            .join("events.jsonl");
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        content
            .lines()
            .rev()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .find(|event| event.get("brain_id").and_then(|v| v.as_str()) == Some(brain_id))
            .unwrap_or_else(|| panic!("kein brain_score-Ereignis fuer {brain_id}"))
    }

    fn validate_mock(text: &str) -> Result<(), String> {
        if text.contains("WEBAGENT_INFERENCE/1") {
            Ok(())
        } else {
            Err("MODEL_OUTPUT_ERROR: Ungueltiger Browser-Tool-Call-Umschlag".to_string())
        }
    }

    fn correction_mock(parse_error: &str) -> String {
        format!("Korrigiere deine Ausgabe: {parse_error}")
    }

    fn ungueltiger_umschlag() -> OutputCheck<'static> {
        static VALIDATE: fn(&str) -> Result<(), String> = validate_mock;
        static CORRECTION: fn(&str) -> String = correction_mock;
        OutputCheck {
            validate: &VALIDATE,
            correction_message: &CORRECTION,
        }
    }

    /// DoD T-953 (1+2): ein ungueltiger Umschlag ist ein Fehlschlag mit dem
    /// eigenen Grund `model_output_envelope_invalid` und keiner Korrektur als
    /// Erfolg getarnt.
    #[test]
    fn ungueltiger_umschlag_ist_fehlschlag_mit_eigenem_grund() {
        let brain_id = "mock_modellausgabe_fehler";
        let mut backend = Antwortfolge::new(&["kaputter umschlag", "immer noch kaputt"]);
        let check = ungueltiger_umschlag();
        let result = run_turn_loop(
            &mut backend,
            brain_id,
            "hallo",
            &[],
            5.0,
            Instant::now(),
            5,
            None,
            &mut |_| {},
            Some(&check),
            &webagent_core::inference_types::AlwaysConnected,
        );
        assert!(
            result.is_err(),
            "ungueltiger Umschlag darf kein Erfolg sein"
        );
        let msg = result.unwrap_err().0;
        assert!(msg.contains("MODEL_OUTPUT_ERROR"), "{msg}");
        assert_eq!(
            backend.new_chats, 1,
            "Korrektur im selben Chat, kein neues new_chat"
        );
        assert_eq!(backend.sends, 2, "ein Original + genau eine Korrektur");
        assert!(
            backend.gesendet[1].contains("Korrigiere deine Ausgabe"),
            "Korrektur enthaelt die Parserfehlermeldung: {:?}",
            backend.gesendet
        );
        let event = letztes_score_ereignis(brain_id);
        assert_eq!(
            event.get("success").and_then(|v| v.as_bool()),
            Some(false),
            "brain_score muss Fehlschlag verbuchen: {event}"
        );
        assert_eq!(
            event.get("reason").and_then(|v| v.as_str()),
            Some(MODEL_OUTPUT_FAILURE_REASON),
            "eigener Grund fehlt: {event}"
        );
    }

    /// DoD T-953 (3): hoechstens eine Korrektur, kein Retry mit neuem Chat —
    /// auch wenn der Anbieter beliebig oft antwortet.
    #[test]
    fn korrektur_nur_einmal_in_derselben_konversation() {
        let mut backend = Antwortfolge::new(&["kaputt", "kaputt", "kaputt", "kaputt"]);
        let check = ungueltiger_umschlag();
        let result = run_turn_loop(
            &mut backend,
            "mock_nur_einmal",
            "hallo",
            &[],
            5.0,
            Instant::now(),
            5,
            None,
            &mut |_| {},
            Some(&check),
            &webagent_core::inference_types::AlwaysConnected,
        );
        assert!(result.is_err());
        assert_eq!(backend.new_chats, 1);
        assert_eq!(backend.sends, 2, "hoechstens eine Korrektur, kein Retry");
    }

    /// Gegenprobe: die Korrektur fuehrt zum gueltigen Umschlag, dann erst wird
    /// Erfolg verbucht — und genau einmal.
    #[test]
    fn erfolgreiche_korrektur_wird_als_erfolg_verbucht() {
        let brain_id = "mock_korrektur_erfolg";
        let mut backend =
            Antwortfolge::new(&["kaputt", "WEBAGENT_INFERENCE/1\n{\"tool_calls\":[]}"]);
        let check = ungueltiger_umschlag();
        let result = run_turn_loop(
            &mut backend,
            brain_id,
            "hallo",
            &[],
            5.0,
            Instant::now(),
            5,
            None,
            &mut |_| {},
            Some(&check),
            &webagent_core::inference_types::AlwaysConnected,
        );
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(backend.new_chats, 1);
        assert_eq!(backend.sends, 2);
        let event = letztes_score_ereignis(brain_id);
        assert_eq!(event.get("success").and_then(|v| v.as_bool()), Some(true));
    }

    // ---- T-946: verwaisste Anfragen -------------------------------------

    /// Mock-Backend, das einen laufenden Turn nachbildet: `wait` pollt den
    /// `cancelled`-Closure und beendet den Turn mit `client_disconnected`,
    /// sobald der Aufrufer verschwunden ist. Zaehlt new_chat/send/stop, damit
    /// der Beleg "kein Turn gestartet" und "relay_stop gerufen" pruefbar ist.
    struct AbbruchAnbieter {
        new_chats: u32,
        sends: u32,
        stops: u32,
    }

    impl AbbruchAnbieter {
        fn new() -> Self {
            Self {
                new_chats: 0,
                sends: 0,
                stops: 0,
            }
        }
    }

    impl RelayBackend for AbbruchAnbieter {
        fn relay_new_chat(&mut self) -> Result<(), String> {
            self.new_chats += 1;
            Ok(())
        }
        fn relay_send_with_attachments(
            &mut self,
            _text: &str,
            _attachments: &[BrowserAttachment],
        ) -> Result<i32, String> {
            self.sends += 1;
            Ok(1)
        }
        fn relay_wait_response_streaming(
            &mut self,
            _baseline: i32,
            _timeout: f64,
            _on_update: &mut dyn FnMut(&str),
            cancelled: &dyn Fn() -> bool,
        ) -> Result<BrainResponse, String> {
            // Wie WebBrainBackend::wait_response_streaming_with_cancel: der
            // Wait-Poll beobachtet den Aufrufer und bricht terminal ab.
            for _ in 0..400 {
                if cancelled() {
                    return Ok(BrainResponse {
                        text: String::new(),
                        backend_status: CLIENT_GONE_REASON.to_string(),
                        ..Default::default()
                    });
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            Ok(BrainResponse {
                text: "zu spaet".to_string(),
                backend_status: "ok".to_string(),
                ..Default::default()
            })
        }
        fn relay_stop(&mut self) -> Result<(), String> {
            self.stops += 1;
            Ok(())
        }
    }

    /// DoD T-946: ein Aufrufer, der schon verschwunden ist, bevor der Turn
    /// beginnt, startet keinen Browser-Turn. Es gibt kein new_chat, kein send,
    /// aber ein relay_stop und ein brain_score-Event mit dem stabilen Grund.
    #[test]
    fn verwaiste_anfrage_startet_keinen_turn() {
        let brain_id = "mock_verwaist_start";
        let mut backend = AbbruchAnbieter::new();
        let presence = crate::api_bridge::TestPresence::connected(false);
        let result = run_turn_loop(
            &mut backend,
            brain_id,
            "hallo",
            &[],
            5.0,
            Instant::now(),
            5,
            None,
            &mut |_| {},
            None,
            &presence,
        );
        assert!(result.is_err(), "{result:?}");
        assert!(
            result.unwrap_err().0.contains(CLIENT_GONE_REASON),
            "stabiler Grund fehlt"
        );
        assert_eq!(backend.new_chats, 0, "kein Browser-Turn starten");
        assert_eq!(backend.sends, 0, "kein Prompt senden");
        assert_eq!(backend.stops, 1, "relay_stop muss gerufen werden");
        let event = letztes_score_ereignis(brain_id);
        assert_eq!(
            event.get("success").and_then(|v| v.as_bool()),
            Some(false),
            "verwaiste Anfrage ist kein Erfolg: {event}"
        );
        assert_eq!(
            event.get("reason").and_then(|v| v.as_str()),
            Some(CLIENT_GONE_REASON),
            "Grund fehlt: {event}"
        );
    }

    /// DoD T-946: verschwindet der Aufrufer waehrend des Turns, beendet der
    /// `cancelled`-Closure den Turn terminal. Der Follow-up muss nicht auf das
    /// volle Wartebudget warten — hier bricht der Turn nach wenigen ms ab,
    /// nicht nach den konfigurierten 5 s. relay_stop und brain_score folgen.
    #[test]
    fn abbruch_im_warteloop_beendet_turn_frueh() {
        let brain_id = "mock_verwaist_mitten";
        let mut backend = AbbruchAnbieter::new();
        let presence = crate::api_bridge::TestPresence::connected(true);
        let flip = presence.clone();
        let flipper = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            flip.set(false);
        });
        let started = Instant::now();
        let result = run_turn_loop(
            &mut backend,
            brain_id,
            "hallo",
            &[],
            5.0,
            started,
            5,
            None,
            &mut |_| {},
            None,
            &presence,
        );
        flipper.join().expect("flipper");
        assert!(result.is_err(), "{result:?}");
        assert!(
            result.unwrap_err().0.contains(CLIENT_GONE_REASON),
            "stabiler Grund fehlt"
        );
        assert_eq!(backend.new_chats, 1, "der Turn wurde gestartet");
        assert_eq!(backend.sends, 1, "genau ein Prompt gesendet");
        assert_eq!(backend.stops, 1, "relay_stop muss gerufen werden");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "Turn muss frueh enden, nicht das volle Budget verbrauchen"
        );
        let event = letztes_score_ereignis(brain_id);
        assert_eq!(
            event.get("reason").and_then(|v| v.as_str()),
            Some(CLIENT_GONE_REASON),
            "Grund fehlt: {event}"
        );
    }
}
