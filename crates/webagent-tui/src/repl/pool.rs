//! Langlebige Abfrage-Pools und isolierte Einzel-Abfragen gegen Brain-Backends
//! für Benchmark, Swarm und Self-Research.
//!
//! Aus `repl::mod` extrahiert (Schritt 7) — reine Moves, keine Logikänderung.
//! Slice 2 (T-1025): optionale Streaming-Partials + Cancel-Flag am Query.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use webagent_core::brain::{BrainBackend, RelayBackend, SessionState};
use webagent_core::observer::{chat_answer_text, classify_stream_delta, StreamDelta};
use webagent_core::timeouts::resolve_timeout;
use webagent_transport::browser::WebBrainBackend;

use super::ReplSession;

/// Erkennbarer Abbruch eines Streaming-Turns (ESC / Cancel-Flag).
pub const TURN_CANCELLED: &str = "abgebrochen";

/// Ein voller Frage-Zyklus gegen ein frisches, isoliertes Brain-Backend:
/// start → ensure_ready → new_chat → send → wait_response → stop. Für Swarm und
/// Self-Research, wo jedes Brain der Reihe nach in einem eigenen Laufzeit-Profil
/// (`profile_override`, Swarm-Teilkopie) befragt wird. Bucht Circuit-Breaker- und
/// Reliability-Ereignisse; blockierte Antworten (Tageslimit/Login/Cloudflare)
/// zählen als Fehler statt als Beitrag (siehe [[external-blocks-flag-not-fail]]).
pub fn isolated_query(
    brain_id: &str,
    prompt: &str,
    headless: bool,
    profile_override: Option<std::path::PathBuf>,
) -> Result<String, String> {
    // T-970: Swarm/Self-Research rufen dies in parallelen Threads auf. Der
    // thread-lokale Scope haelt die Turn-Beobachtungen dieses Laufs getrennt.
    let _scope = webagent_core::brain_score::PendingScope::new();
    // Wiederholt blockierte/fehlgeschlagene Brains werden fuer eine Cooldown-
    // Zeit uebersprungen statt bei jedem Aufruf erneut den vollen Timeout zu
    // kosten (siehe circuit_breaker.rs).
    if let Some(remaining) = webagent_core::circuit_breaker::check(brain_id) {
        return Err(format!(
            "circuit_open: uebersprungen, noch {remaining}s Cooldown"
        ));
    }
    let started = std::time::Instant::now();
    let prompt_chars = prompt.chars().count();
    webagent_core::bench_events::emit(
        webagent_core::bench_events::Level::Progress,
        Some(brain_id),
        "Browser wird gestartet und Sitzung geprüft…",
    );
    let mut backend = WebBrainBackend::from_config(brain_id)?;
    if let Some(p) = profile_override {
        backend = backend.with_profile_override(p);
    }
    backend.start(headless)?;
    let ready_to = resolve_timeout("ensure_ready", brain_id, "", None);
    let state = backend
        .ensure_ready(ready_to)
        .unwrap_or(SessionState::Error);
    if state != SessionState::Ready {
        let label = ReplSession::state_label(state).to_string();
        let out = result_after_stop(Err(label), backend.stop());
        let error = out
            .as_ref()
            .expect_err("a not-ready session must remain an error after stop");
        webagent_core::circuit_breaker::record_failure(brain_id, error);
        webagent_core::brain_score::record_event(
            brain_id,
            false,
            Some(error),
            started.elapsed().as_millis() as u64,
            prompt_chars,
        );
        return out;
    }
    webagent_core::bench_events::emit(
        webagent_core::bench_events::Level::Progress,
        Some(brain_id),
        "Sitzung bereit; Eingabe wird gesendet…",
    );
    let _ = backend.new_chat();
    let baseline = match backend.send(prompt) {
        Ok(baseline) => baseline,
        Err(error) => return result_after_stop(Err(error), backend.stop()),
    };
    let wait_to = resolve_timeout("wait_response", brain_id, prompt, None);
    webagent_core::bench_events::emit(
        webagent_core::bench_events::Level::Progress,
        Some(brain_id),
        "Antwort wird abgewartet…",
    );
    let out = match backend.wait_response(baseline, wait_to) {
        // Externe Blockierung (Tageslimit/Login/Cloudflare) ist kein Beitrag zur
        // Zusammenführung -- sonst landet die Limit-Seite als vermeintliche
        // "Antwort" im Ergebnis (siehe [[external-blocks-flag-not-fail]]).
        Ok(resp) if resp.backend_status == "blocked" || resp.backend_status == "rate_limit" => {
            Err(format!("blockiert: {}", resp.text.trim()))
        }
        Ok(resp) if !resp.text.trim().is_empty() => Ok(resp.text.trim().to_string()),
        Ok(resp) => Err(format!("keine Antwort (status={})", resp.backend_status)),
        Err(e) => Err(e),
    };
    let out = result_after_stop(out, backend.stop());
    let latency_ms = started.elapsed().as_millis() as u64;
    match &out {
        Ok(_) => {
            webagent_core::circuit_breaker::record_success(brain_id);
            webagent_core::brain_score::record_event(
                brain_id,
                true,
                None,
                latency_ms,
                prompt_chars,
            );
        }
        Err(e) => {
            webagent_core::circuit_breaker::record_failure(brain_id, e);
            webagent_core::brain_score::record_event(
                brain_id,
                false,
                Some(e),
                latency_ms,
                prompt_chars,
            );
        }
    }
    out
}

fn result_after_stop<T>(primary: Result<T, String>, stop: Result<(), String>) -> Result<T, String> {
    match (primary, stop) {
        (result, Ok(())) => result,
        (Ok(_), Err(stop_error)) => Err(format!("Stop fehlgeschlagen: {stop_error}")),
        (Err(primary_error), Err(stop_error)) => Err(format!(
            "{primary_error}; Stop fehlgeschlagen: {stop_error}"
        )),
    }
}

/// Langlebiger Abfrage-Pool für einen Benchmark-Run. Jeder Brain besitzt genau
/// einen eigenen Thread; damit bleibt die WebView-Thread-Affinität gewahrt und
/// dieselbe Browser-Sitzung wird zwischen Sammeln, Rangwahl und Ratifikation
/// wiederverwendet.
pub struct PersistentQueryPool {
    workers: std::collections::HashMap<String, mpsc::Sender<PersistentCommand>>,
    joins: Mutex<Vec<std::thread::JoinHandle<()>>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChatMode {
    Fresh,
    Continue,
}

enum PersistentCommand {
    Query {
        prompt: String,
        mode: ChatMode,
        reply: mpsc::Sender<Result<String, String>>,
        /// Volle bereinigte Antwort-Snapshots während der Generierung (optional).
        partials: Option<mpsc::Sender<String>>,
        /// Soft-Cancel: Turn endet mit [`TURN_CANCELLED`], Browser bleibt stehen.
        cancel: Option<Arc<AtomicBool>>,
    },
    Shutdown,
}

impl PersistentQueryPool {
    pub fn new(brains: &[String], headless: bool) -> Self {
        let mut workers = std::collections::HashMap::new();
        let mut joins = Vec::new();
        for brain in brains {
            if workers.contains_key(brain) {
                continue;
            }
            let (tx, rx) = mpsc::channel();
            let brain_id = brain.clone();
            let join = std::thread::spawn(move || {
                let mut session = PersistentBrain::new(&brain_id, headless);
                while let Ok(command) = rx.recv() {
                    match command {
                        PersistentCommand::Query {
                            prompt,
                            mode,
                            reply,
                            partials,
                            cancel,
                        } => {
                            let _ = reply.send(session.query(&prompt, mode, partials, cancel));
                        }
                        PersistentCommand::Shutdown => break,
                    }
                }
                if let Err(error) = session.shutdown() {
                    webagent_core::bench_events::eprint_line(&format!(
                        "[pool] Persistentes Brain {brain_id} konnte nicht gestoppt werden: {error}"
                    ));
                }
            });
            workers.insert(brain.clone(), tx);
            joins.push(join);
        }
        Self {
            workers,
            joins: Mutex::new(joins),
        }
    }

    pub fn query(&self, brain_id: &str, prompt: &str) -> Result<String, String> {
        self.query_fresh(brain_id, prompt)
    }

    /// Sendet eine unabhängige Frage in einen frischen Chat, behält aber den
    /// Browser-Prozess und das Profil des Brains bei.
    pub fn query_fresh(&self, brain_id: &str, prompt: &str) -> Result<String, String> {
        self.send_query(brain_id, prompt, ChatMode::Fresh, None, None)
    }

    /// Setzt die aktuelle Unterhaltung desselben Brains fort. Das ist für
    /// Refinement- und Repair-Schritte gedacht, die auf vorherigem Kontext
    /// aufbauen; insbesondere wird dabei kein `new_chat` ausgelöst.
    pub fn query_continue(&self, brain_id: &str, prompt: &str) -> Result<String, String> {
        self.send_query(brain_id, prompt, ChatMode::Continue, None, None)
    }

    /// Wie [`query_fresh`], meldet aber bereinigte Antwort-Snapshots über
    /// `partials` und bricht bei `cancel` soft ab (kein Browser-Stop).
    pub fn query_fresh_streaming(
        &self,
        brain_id: &str,
        prompt: &str,
        partials: mpsc::Sender<String>,
        cancel: Arc<AtomicBool>,
    ) -> Result<String, String> {
        self.send_query(
            brain_id,
            prompt,
            ChatMode::Fresh,
            Some(partials),
            Some(cancel),
        )
    }

    /// Wie [`query_continue`] mit Streaming-Partials und Soft-Cancel.
    pub fn query_continue_streaming(
        &self,
        brain_id: &str,
        prompt: &str,
        partials: mpsc::Sender<String>,
        cancel: Arc<AtomicBool>,
    ) -> Result<String, String> {
        self.send_query(
            brain_id,
            prompt,
            ChatMode::Continue,
            Some(partials),
            Some(cancel),
        )
    }

    fn send_query(
        &self,
        brain_id: &str,
        prompt: &str,
        mode: ChatMode,
        partials: Option<mpsc::Sender<String>>,
        cancel: Option<Arc<AtomicBool>>,
    ) -> Result<String, String> {
        let sender = self
            .workers
            .get(brain_id)
            .ok_or_else(|| format!("kein persistenter Worker für {brain_id}"))?;
        let (reply_tx, reply_rx) = mpsc::channel();
        sender
            .send(PersistentCommand::Query {
                prompt: prompt.to_string(),
                mode,
                reply: reply_tx,
                partials,
                cancel,
            })
            .map_err(|_| format!("persistente Sitzung {brain_id} beendet"))?;
        reply_rx
            .recv()
            .map_err(|_| format!("persistente Sitzung {brain_id} antwortet nicht"))?
    }
}

impl Drop for PersistentQueryPool {
    fn drop(&mut self) {
        for worker in self.workers.values() {
            let _ = worker.send(PersistentCommand::Shutdown);
        }
        if let Ok(mut joins) = self.joins.lock() {
            for join in joins.drain(..) {
                let _ = join.join();
            }
        }
    }
}

struct PersistentBrain {
    brain_id: String,
    backend: Option<WebBrainBackend>,
    headless: bool,
    started: bool,
}

impl PersistentBrain {
    fn new(brain_id: &str, headless: bool) -> Self {
        Self {
            brain_id: brain_id.to_string(),
            backend: None,
            headless,
            started: false,
        }
    }

    fn backend(&mut self) -> Result<&mut WebBrainBackend, String> {
        if self.backend.is_none() {
            self.backend = Some(WebBrainBackend::from_config(&self.brain_id)?);
        }
        self.backend
            .as_mut()
            .ok_or_else(|| "Backend fehlt".to_string())
    }

    fn query(
        &mut self,
        prompt: &str,
        mode: ChatMode,
        partials: Option<mpsc::Sender<String>>,
        cancel: Option<Arc<AtomicBool>>,
    ) -> Result<String, String> {
        // T-970: jeder Pool-Thread laeuft seinen eigenen Turn; ohne Scope koennte
        // ein abgebrochener Lauf Beobachtungen im naechsten hinterlassen.
        let _scope = webagent_core::brain_score::PendingScope::new();
        if cancel_requested(cancel.as_deref()) {
            return Err(TURN_CANCELLED.to_string());
        }
        if let Some(remaining) = webagent_core::circuit_breaker::check(&self.brain_id) {
            return Err(format!(
                "circuit_open: uebersprungen, noch {remaining}s Cooldown"
            ));
        }
        let started_at = std::time::Instant::now();
        let prompt_chars = prompt.chars().count();
        webagent_core::bench_events::emit(
            webagent_core::bench_events::Level::Progress,
            Some(&self.brain_id),
            if self.started {
                "Bestehende Browser-Sitzung wird wiederverwendet…"
            } else {
                "Browser-Sitzung wird einmalig gestartet…"
            },
        );
        if !self.started {
            let headless = self.headless;
            self.backend()?.start(headless)?;
            self.started = true;
        }
        if cancel_requested(cancel.as_deref()) {
            return Err(TURN_CANCELLED.to_string());
        }
        let ready_to = resolve_timeout("ensure_ready", &self.brain_id, "", None);
        let state = self
            .backend()?
            .ensure_ready(ready_to)
            .unwrap_or(SessionState::Error);
        if state != SessionState::Ready {
            let label = ReplSession::state_label(state).to_string();
            let error = match self.shutdown() {
                Ok(()) => label,
                Err(stop_error) => format!("{label}; Stop fehlgeschlagen: {stop_error}"),
            };
            webagent_core::circuit_breaker::record_failure(&self.brain_id, &error);
            webagent_core::brain_score::record_event(
                &self.brain_id,
                false,
                Some(&error),
                started_at.elapsed().as_millis() as u64,
                prompt_chars,
            );
            return Err(error);
        }
        webagent_core::bench_events::emit(
            webagent_core::bench_events::Level::Progress,
            Some(&self.brain_id),
            "Sitzung bereit; Eingabe wird gesendet…",
        );
        if should_trigger_new_chat(mode) {
            self.backend()?.new_chat()?;
        }
        if cancel_requested(cancel.as_deref()) {
            return Err(TURN_CANCELLED.to_string());
        }
        let baseline = self.backend()?.send(prompt)?;
        let wait_to = resolve_timeout("wait_response", &self.brain_id, prompt, None);
        webagent_core::bench_events::emit(
            webagent_core::bench_events::Level::Progress,
            Some(&self.brain_id),
            "Antwort wird abgewartet…",
        );
        let out = self.wait_answer(baseline, wait_to, partials, cancel.as_deref());
        let latency_ms = started_at.elapsed().as_millis() as u64;
        match &out {
            Ok(_) => webagent_core::circuit_breaker::record_success(&self.brain_id),
            // Soft-Cancel ist kein Circuit-Failure.
            Err(error) if error == TURN_CANCELLED => {}
            Err(error) => webagent_core::circuit_breaker::record_failure(&self.brain_id, error),
        }
        webagent_core::brain_score::record_event(
            &self.brain_id,
            out.is_ok(),
            out.as_ref().err().map(String::as_str),
            latency_ms,
            prompt_chars,
        );
        out
    }

    fn wait_answer(
        &mut self,
        baseline: i32,
        wait_to: f64,
        partials: Option<mpsc::Sender<String>>,
        cancel: Option<&AtomicBool>,
    ) -> Result<String, String> {
        let use_streaming = partials.is_some() || cancel.is_some();
        let mut last_clean = String::new();
        let mut on_update = |snapshot: &str| {
            if cancel_requested(cancel) {
                return;
            }
            let cleaned = chat_answer_text(snapshot);
            if cleaned.is_empty() {
                return;
            }
            match classify_stream_delta(&last_clean, &cleaned) {
                StreamDelta::Identical => {}
                StreamDelta::AppendDelta { .. } | StreamDelta::Replace { .. } => {
                    last_clean = cleaned.clone();
                    if let Some(tx) = partials.as_ref() {
                        let _ = tx.send(cleaned);
                    }
                }
            }
        };
        let resp = if use_streaming {
            let backend = self.backend()?;
            // RelayBackend: Cancel wird in beiden Poll-Phasen geprüft.
            backend.relay_wait_response_streaming(baseline, wait_to, &mut on_update, &|| {
                cancel_requested(cancel)
            })
        } else {
            self.backend()?.wait_response(baseline, wait_to)
        };
        if cancel_requested(cancel) {
            return Err(TURN_CANCELLED.to_string());
        }
        match resp {
            Ok(resp) if resp.backend_status == "client_disconnected" => {
                Err(TURN_CANCELLED.to_string())
            }
            Ok(resp) if resp.backend_status == "blocked" || resp.backend_status == "rate_limit" => {
                Err(format!("blockiert: {}", resp.text.trim()))
            }
            Ok(resp) if !resp.text.trim().is_empty() => {
                let text = resp.text.trim().to_string();
                let cleaned = chat_answer_text(&text);
                let final_text = if cleaned.is_empty() { text } else { cleaned };
                if let Some(tx) = partials.as_ref() {
                    if final_text != last_clean {
                        let _ = tx.send(final_text.clone());
                    }
                }
                Ok(final_text)
            }
            Ok(resp) => Err(format!("keine Antwort (status={})", resp.backend_status)),
            Err(error) => Err(error),
        }
    }

    fn shutdown(&mut self) -> Result<(), String> {
        if self.started {
            if let Some(backend) = self.backend.as_mut() {
                backend.stop()?;
            }
            self.started = false;
        }
        Ok(())
    }
}

fn should_trigger_new_chat(mode: ChatMode) -> bool {
    matches!(mode, ChatMode::Fresh)
}

fn cancel_requested(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::SeqCst))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_after_stop_propagates_stop_failure_after_success() {
        let result = result_after_stop(Ok("answer"), Err("write-back failed".to_string()));

        assert_eq!(
            result,
            Err("Stop fehlgeschlagen: write-back failed".to_string())
        );
    }

    #[test]
    fn result_after_stop_preserves_primary_and_stop_failures() {
        let result = result_after_stop::<String>(
            Err("send failed".to_string()),
            Err("write-back failed".to_string()),
        );

        assert_eq!(
            result,
            Err("send failed; Stop fehlgeschlagen: write-back failed".to_string())
        );
    }

    #[test]
    fn test_should_trigger_new_chat_routing() {
        assert!(
            should_trigger_new_chat(ChatMode::Fresh),
            "Fresh mode must trigger a new chat reset"
        );
        assert!(
            !should_trigger_new_chat(ChatMode::Continue),
            "Continue mode must not trigger a new chat reset"
        );
    }

    #[test]
    fn cancel_flag_is_soft_abort_marker() {
        let flag = AtomicBool::new(false);
        assert!(!cancel_requested(Some(&flag)));
        flag.store(true, Ordering::SeqCst);
        assert!(cancel_requested(Some(&flag)));
        assert!(!cancel_requested(None));
        assert_eq!(TURN_CANCELLED, "abgebrochen");
    }
}
