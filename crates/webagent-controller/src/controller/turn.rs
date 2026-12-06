//! Einzelner Brain-Turn und Response-Verarbeitung.

use std::collections::HashMap;

use webagent_core::brain::BrainBackend;
use webagent_core::executor::ShellExecutor;
use webagent_core::protocol;
use webagent_core::transcript::Transcript;

use super::helpers::{
    is_provider_limit_response, protocol_completes_unstable_response, FAST_EMPTY_RESPONSE_CHARS,
};
use super::stream::StreamTracker;
use super::{AgentController, BrainTurn};

impl<B: BrainBackend, E: ShellExecutor> AgentController<B, E> {
    pub fn run_once(
        &mut self,
        message: &str,
        mut transcript: Option<&mut Transcript>,
    ) -> BrainTurn {
        if let Some(t) = transcript.as_deref_mut() {
            let _ = t.append("user", message, HashMap::new());
        }

        // Pro-Turn-Streamtrajektorie: der Controller konsumiert denselben
        // Ereignisstrom wie Relay/Swarm/UI und schreibt ihn ins Transkript.
        let mut stream_tracker = StreamTracker::default();

        let brain_id = self.brain.brain_id().to_string();
        webagent_core::bench_events::emit(
            webagent_core::bench_events::Level::Progress,
            Some(&brain_id),
            "Browser: Auftrag wird gesendet",
        );
        let baseline = match self.brain.send(message) {
            Ok(baseline) => baseline,
            Err(error) => {
                if let Some(t) = transcript {
                    let mut extra = HashMap::new();
                    extra.insert("status".to_string(), "send_error".into());
                    extra.insert("error".to_string(), error.clone().into());
                    let _ = t.append("system", "brain_send_failed", extra);
                }
                webagent_core::bench_events::emit(
                    webagent_core::bench_events::Level::Warn,
                    Some(&brain_id),
                    &format!("Browser: Auftrag nicht gesendet: {error}"),
                );
                return BrainTurn {
                    text: serde_json::json!({ "error": error, "stage": "send" }).to_string(),
                    complete: false,
                };
            }
        };
        webagent_core::bench_events::emit(
            webagent_core::bench_events::Level::Progress,
            Some(&brain_id),
            "Browser: warte auf Modellantwort",
        );

        // Dynamisches Timeout je Brain-Geschwindigkeit und Nachrichtengröße,
        // statt eines pauschalen Werts (langsame Brains wie claude/gemini brauchen
        // mehr Zeit; hartkodierte 60s waren die Haupt-Timeout-Ursache).
        let wait_timeout = webagent_core::timeouts::resolve_timeout(
            "wait_response",
            self.brain.brain_id(),
            message,
            None,
        );
        // Nie laenger warten als bis zur Wall-Deadline: ein einzelner haengender
        // Turn darf die Gesamtfrist nicht ueberziehen (Fund 2026-07-21).
        let wait_timeout = self.cap_to_wall(wait_timeout);

        let mut response =
            match self
                .brain
                .wait_response_streaming(baseline, wait_timeout, &mut |snapshot| {
                    stream_tracker.record(snapshot)
                }) {
                Ok(r) => r,
                Err(e) => {
                    return BrainTurn {
                        text: format!("{{\"error\": \"{}\"}}", e),
                        complete: false,
                    };
                }
            };
        let mut rereads = 0;

        while response.generation_complete
            && protocol::is_possibly_truncated(&response.text)
            && rereads < 3
        {
            if let Some(t) = transcript.as_deref_mut() {
                let mut extra = HashMap::new();
                extra.insert(
                    "fragment".to_string(),
                    serde_json::Value::String(response.text.clone()),
                );
                let _ = t.append(
                    "system",
                    "brain_stream_fragment; rereading same assistant message",
                    extra,
                );
            }
            let reread_timeout = self.cap_to_wall(wait_timeout);
            response = match self.brain.wait_response_streaming(
                baseline,
                reread_timeout,
                &mut |snapshot| stream_tracker.record(snapshot),
            ) {
                Ok(r) => r,
                Err(_) => break,
            };
            rereads += 1;
        }

        // Web-UIs ohne belastbares Stop-Signal können bis zum Timeout als
        // `unstable` gelten, obwohl bereits ein syntaktisch vollständiges,
        // streng parsebares Protokolldokument vorliegt. In diesem Fall ist das
        // Protokoll selbst das stärkere Fertigsignal. Ein abgeschnittener Block
        // bleibt ausdrücklich incomplete.
        let protocol_complete = protocol_completes_unstable_response(
            response.generation_complete,
            &response.backend_status,
            &response.text,
        );
        let effective_complete = response.generation_complete || protocol_complete;

        // Der Controller konsumiert denselben Ereignisstrom wie Relay/Swarm/UI.
        // Der Streamverlauf wird als eigenes Ereignis ins Transkript gelegt —
        // getrennt von der Endantwort, damit Diagnose- und Reasoning-Fragmente
        // nie als Antwort gewertet werden.
        if let Some(t) = transcript.as_deref_mut() {
            let mut extra = HashMap::new();
            extra.insert(
                "snapshots".to_string(),
                serde_json::Value::Number(stream_tracker.snapshots.into()),
            );
            extra.insert(
                "revisions".to_string(),
                serde_json::Value::Number(stream_tracker.revisions.into()),
            );
            extra.insert(
                "saw_text".to_string(),
                serde_json::Value::Bool(stream_tracker.saw_text),
            );
            extra.insert(
                "streamed_incrementally".to_string(),
                serde_json::Value::Bool(
                    stream_tracker.snapshots > 1
                        && stream_tracker.revisions == 0
                        && stream_tracker.saw_text,
                ),
            );
            let _ = t.append("system", "brain_stream", extra);
        }

        if let Some(t) = transcript {
            let mut extra = HashMap::new();
            extra.insert(
                "complete".to_string(),
                serde_json::Value::String(response.generation_complete.to_string()),
            );
            extra.insert(
                "status".to_string(),
                serde_json::Value::String(response.backend_status.clone()),
            );
            if let Some(value) = response.first_text_ms {
                extra.insert("first_text_ms".to_string(), value.into());
            }
            if let Some(value) = response.stop_first_seen_ms {
                extra.insert("stop_first_seen_ms".to_string(), value.into());
            }
            if let Some(value) = response.stop_gone_ms {
                extra.insert("stop_gone_ms".to_string(), value.into());
            }
            if let Some(value) = response.completion_ms {
                extra.insert("completion_ms".to_string(), value.into());
            }
            if let Some(value) = response.completion_reason.as_deref() {
                extra.insert(
                    "completion_reason".to_string(),
                    serde_json::Value::String(value.to_string()),
                );
            }
            if let Some(value) = response.polls {
                extra.insert("polls".to_string(), value.into());
            }
            if protocol_complete {
                extra.insert("completion_salvaged_by_protocol".to_string(), true.into());
            }
            let _ = t.append("brain", &response.text, extra);
        }

        if effective_complete {
            self.persist_conversation_ref();
        }
        webagent_core::bench_events::emit(
            if effective_complete {
                webagent_core::bench_events::Level::Pass
            } else {
                webagent_core::bench_events::Level::Warn
            },
            Some(&brain_id),
            &format!("Browser: Antwort empfangen ({})", response.backend_status),
        );

        BrainTurn {
            text: response.text,
            complete: effective_complete,
        }
    }

    /// Verarbeitet Brain-Response: Parse, Execute, Feedback-Loop.
    pub(super) fn handle_response(
        &mut self,
        response_text: &str,
        transcript: &mut Transcript,
    ) -> (String, bool) {
        // Ausfall der Weboberflaeche VOR der Protokollpruefung abfangen: dann
        // hat das Brain nie geantwortet, und ein Repair-Prompt („antworte im
        // richtigen Format") laeuft ins Leere. Real 2026-07-21: zai lieferte
        // nur „No response, Please try again later." plus einen SyntaxError der
        // Seite; der Controller wertete das als Formatfehler und wartete
        // anschliessend 2,5 Minuten auf eine Korrektur, die nicht kommen konnte.
        if webagent_core::brain::is_retryable_empty_response(response_text) {
            let _ = transcript.append(
                "system",
                &format!(
                    "brain_unavailable: Oberflaeche lieferte keine Antwort — {}",
                    webagent_core::char_prefix(response_text.trim(), 120)
                ),
                HashMap::new(),
            );
            return ("brain_unavailable".to_string(), true);
        }

        if is_provider_limit_response(response_text) {
            let _ = transcript.append(
                "system",
                &format!(
                    "provider_rate_limited: {}",
                    webagent_core::char_prefix(response_text.trim(), 160)
                ),
                HashMap::new(),
            );
            return ("brain_unavailable".to_string(), true);
        }

        // #11: fast leere Antwort ohne jede Protokoll-Nutzlast (kein `{`, kein
        // WEBAGENT/1) — das Brain hat nie zu antworten begonnen. Vorher landete
        // das als `protocol_invalid` und kostete einen teuren Repair-Roundtrip.
        // Real gemessen (chatgpt, brain_incomplete): kurze, inhaltslose Texte.
        // Antworten MIT Protokoll-Marker fallen bewusst NICHT hierher, selbst
        // wenn sie kurz sind — eine begonnene Antwort ist reparaturwuerdig.
        if !webagent_core::protocol::has_protocol_payload(response_text)
            && response_text.trim().chars().count() < FAST_EMPTY_RESPONSE_CHARS
        {
            let _ = transcript.append(
                "system",
                &format!(
                    "brain_unavailable: fast leere Antwort ohne Protokoll-Nutzlast — {}",
                    webagent_core::char_prefix(response_text.trim(), 120)
                ),
                HashMap::new(),
            );
            return ("brain_unavailable".to_string(), true);
        }

        let parsed = protocol::parse(response_text);

        if !parsed.valid {
            let detail = parsed.error.clone();
            let _ = transcript.append(
                "system",
                &format!("protocol_invalid: {}", detail),
                HashMap::new(),
            );

            let failures: usize = self
                .meta
                .as_ref()
                .and_then(|m| m.extra.get("protocol_error_streak"))
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse().ok())
                .unwrap_or(0)
                + 1;

            if let Some(meta) = &mut self.meta {
                meta.extra.insert(
                    "protocol_error_streak".to_string(),
                    serde_json::Value::String(failures.to_string()),
                );
                self.run_store.save(meta).ok();
            }

            // B3: ein Repair, zweiter Fail → protocol_error (kein Endlos-Retry).
            if protocol::should_abort_protocol_repair(failures) {
                let _ = transcript.append(
                    "system",
                    &format!(
                        "protocol_repair_aborted after={} consecutive errors",
                        failures
                    ),
                    HashMap::new(),
                );
                if let Some(meta) = &mut self.meta {
                    meta.status = "protocol_error".to_string();
                    meta.extra.insert(
                        "protocol_error".to_string(),
                        serde_json::Value::String(detail),
                    );
                    self.run_store.save(meta).ok();
                }
                return (String::new(), false);
            }

            debug_assert!(protocol::should_attempt_protocol_repair(failures));
            let mut repair_prompt = protocol::format_protocol_error_for(&detail, response_text);
            // Lange Tool-Observations koennen die eigentliche Aufgabe im
            // Webchat aus dem wirksamen Kontext druecken. Ein Brain antwortet
            // dann auf den generischen Formatfehler mit „Wie kann ich weiter
            // helfen?" und der Repair-Loop repariert nur noch seine eigene
            // Reparatur. Verankere bei noch fehlendem Write deshalb erneut das
            // Ziel, ohne eine bestimmte Arbeitsfolge vorzuschreiben.
            if self.file_writes_ok == 0 {
                if let Some(task) = self.meta.as_ref().map(|meta| meta.task.trim()) {
                    repair_prompt.push_str(
                        "\n\n[Controller] Die ursprüngliche Aufgabe ist weiterhin offen; ",
                    );
                    repair_prompt.push_str(
                        "warte nicht auf eine neue Nutzeranweisung und liefere keine reine ",
                    );
                    repair_prompt.push_str(
                        "Zusammenfassung. Setze sie autonom mit der naechsten gueltigen ",
                    );
                    repair_prompt.push_str(&format!(
                        "WEBAGENT/1-Action fort.\n<ORIGINAL_TASK>{task}</ORIGINAL_TASK>"
                    ));
                }
            }
            let turn = self.run_once(&repair_prompt, Some(transcript));
            if !turn.complete {
                return (String::new(), false);
            }
            return (turn.text, false);
        }

        // Protocol valid → reset error streak und incomplete retries
        if let Some(meta) = &mut self.meta {
            meta.extra.remove("protocol_error_streak");
            self.run_store.save(meta).ok();
        }
        self.incomplete_retries = 0;

        let (finished, observations) = self.execute_actions_serial(&parsed.actions, transcript);

        if finished {
            return (response_text.to_string(), true);
        }

        // A read-only matrix probe is intentionally bounded by its requested
        // inspection actions. Do not send a follow-up observation round to a
        // provider that has already completed those actions but omits the
        // optional protocol finish marker; that round was the source of the
        // DeepSeek/Gemini diagnostic timeouts.
        let readonly_min_actions = std::env::var("WEBAGENT_READONLY_MIN_ACTIONS")
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(1);
        if std::env::var_os("WEBAGENT_READONLY_RUN").is_some()
            && !observations.is_empty()
            && self.act_steps >= readonly_min_actions
        {
            return (response_text.to_string(), true);
        }

        if !observations.is_empty() {
            let feedback = protocol::format_observations_bundle(&observations);
            let turn = self.run_once(&feedback, Some(transcript));
            if !turn.complete {
                return (String::new(), false);
            }
            return (turn.text, false);
        }

        // Keine Actions → Fehler
        let turn = self.run_once(
            &protocol::format_protocol_error(
                "Keine ausführbare Action in der letzten gültigen Antwort.",
            ),
            Some(transcript),
        );
        if !turn.complete {
            return (String::new(), false);
        }
        (turn.text, false)
    }
}
