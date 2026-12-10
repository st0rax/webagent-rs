//! Action-Ausführung, Observation-Kappen und Loop-Guard-Zähler.

use std::collections::HashMap;
use std::env;

use webagent_core::brain::BrainBackend;
use webagent_core::config::{
    max_observation_chars_for, LOOP_GUARD_ABORT_COUNT, LOOP_GUARD_WARN_COUNT,
};
use webagent_core::executor::ShellExecutor;
use webagent_core::loop_guard::{
    is_shell_read_action, loop_guard_message, read_budget_message, shell_read_fingerprint,
};
use webagent_core::protocol::{self, Action};
use webagent_core::transcript::Transcript;

use super::helpers::{MAX_NO_CHANGE_NUDGES, READ_BUDGET_ACTIONS};
use super::{action_engine, types, AgentController};

impl<B: BrainBackend, E: ShellExecutor> AgentController<B, E> {
    fn record_completed_action(&mut self, action_id: &str, result: &str) {
        self.completed_actions
            .insert(action_id.to_string(), result.to_string());
        if let Some(meta) = &mut self.meta {
            meta.completed_actions
                .insert(action_id.to_string(), result.to_string());
            let _ = self.run_store.save(meta);
        }
    }

    /// Trackt Observation-Bytes.
    fn track_observation_bytes(&mut self, observation: &str) -> usize {
        if let Some(meta) = &mut self.meta {
            let added = observation.len();
            let total: usize = meta
                .extra
                .get("observation_bytes")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse().ok())
                .unwrap_or(0)
                + added;
            meta.extra.insert(
                "observation_bytes".to_string(),
                serde_json::Value::String(total.to_string()),
            );
            let _ = self.run_store.save(meta);
            total
        } else {
            0
        }
    }

    /// Hakt nach, wenn das Brain „fertig" meldet, obwohl jeder Edit-Versuch
    /// gescheitert ist.
    ///
    /// Den Anstoss gab es bisher nur im Benchmark; `webagent run` — also genau
    /// der Delegationspfad — nahm die Falschmeldung ungeprueft an. Deckel bei
    /// [`MAX_NO_CHANGE_NUDGES`], damit ein Brain, das partout nicht editiert,
    /// den Run nicht endlos verlaengert.
    ///
    /// `None` = kein Anlass zum Nachhaken (oder Deckel erreicht), der Run darf
    /// enden.
    fn no_change_nudge(&mut self) -> Option<String> {
        if self.file_actions_tried == 0 || self.file_writes_ok > 0 {
            return None;
        }
        if self.no_change_nudges >= MAX_NO_CHANGE_NUDGES {
            return None;
        }
        self.no_change_nudges += 1;
        if !self.quiet {
            webagent_core::bench_events::print_line(&format!(
                "[warn] fertig gemeldet, aber kein Edit ist durchgelaufen — \
                 Anstoss {}/{MAX_NO_CHANGE_NUDGES}.",
                self.no_change_nudges
            ));
        }
        Some(
            "[Controller] KEIN EDIT ERKANNT — du meldest fertig, aber JEDER \
             deiner Edit-/Write-Versuche ist fehlgeschlagen (siehe die \
             exit_code-1-Observations oben). Die Datei ist unveraendert. Eine \
             Zusammenfassung oder ein behauptetes Testergebnis zaehlt NICHT. \
             Lies den Ist-Stand der Zieldatei neu ein und kopiere den \
             old_string EXAKT daraus (inkl. Einrueckung), dann gib die \
             Aenderung erneut aus. Behaupte keinen Erfolg, ohne editiert zu \
             haben."
                .to_string(),
        )
    }

    /// Begrenzt Observation auf `config::max_observation_chars()` und
    /// archiviert die vollständige Ausgabe.
    fn bounded_observation(&mut self, action_id: &str, observation: &str) -> String {
        // Kappung nach dem GEMESSENEN Limit dieses Brains, nicht nach einem
        // globalen Schaetzwert — siehe `config::max_observation_chars_for`.
        let cap = max_observation_chars_for(self.brain.brain_id());
        if observation.len() <= cap || self.meta.is_none() {
            return observation.to_string();
        }

        let meta = self.meta.as_ref().unwrap();
        let runs_dir = env::current_dir()
            .unwrap_or_else(|_| env::temp_dir())
            .join("data")
            .join("runs");
        let action_dir = runs_dir.join(&meta.run_id).join("action_output");
        std::fs::create_dir_all(&action_dir).ok();

        let safe_id: String = action_id
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || "._-".contains(c) {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let artifact = action_dir.join(format!("{}.txt", safe_id));

        std::fs::write(&artifact, observation).ok();

        let head_size = (cap as f64 * 0.65) as usize;
        let tail_size = cap - head_size;
        let omitted = observation.len() - head_size - tail_size;

        format!(
            "{}\n\n[Ausgabe gekürzt: {} Zeichen ausgelassen. Vollständig gespeichert: {}]\n\n{}",
            webagent_core::char_prefix(observation, head_size),
            omitted,
            artifact.display(),
            webagent_core::char_suffix(observation, tail_size)
        )
    }

    /// Führt Actions strikt seriell aus.
    pub(super) fn execute_actions_serial(
        &mut self,
        actions: &[Action],
        transcript: &mut Transcript,
    ) -> (bool, Vec<String>) {
        let mut observations = Vec::new();
        let mut finished = false;

        for action in actions {
            if self.completed_actions.contains_key(&action.id) {
                let stored = self.completed_actions[&action.id].clone();
                let count = self
                    .duplicate_action_counts
                    .entry(action.id.clone())
                    .and_modify(|n| *n += 1)
                    .or_insert(1);
                if *count >= 3 {
                    if let Some(meta) = self.meta.as_mut() {
                        meta.status = "action_loop".to_string();
                        meta.extra.insert(
                            "duplicate_action_id".to_string(),
                            serde_json::Value::String(action.id.clone()),
                        );
                        meta.extra.insert(
                            "duplicate_action_count".to_string(),
                            serde_json::Value::Number((*count as u64).into()),
                        );
                    }
                    let _ = transcript.append(
                        "system",
                        &format!(
                            "action_loop duplicate_action_id={} count={}",
                            action.id, count
                        ),
                        HashMap::new(),
                    );
                    finished = true;
                    break;
                }
                match action.action_type {
                    protocol::ActionType::Shell
                    | protocol::ActionType::Edit
                    | protocol::ActionType::EditBatch
                    | protocol::ActionType::Write => {
                        observations.push(format!(
                            "[Controller] action_id={} wurde bereits ausgefuehrt; \
                             gespeicherte Observation wird erneut geliefert. \
                             Fuer einen korrigierten oder erneut versuchten Befehl \
                             ist eine neue, runweit eindeutige Action-ID erforderlich.\n{}",
                            action.id,
                            stored
                                .lines()
                                .filter(|line| {
                                    !line
                                        .trim_start()
                                        .starts_with("[Terminal-Ausgabe action_id=")
                                })
                                .collect::<Vec<_>>()
                                .join("\n")
                        ));
                    }
                    protocol::ActionType::Finish => {
                        finished = true;
                    }
                    _ => {}
                }
                continue;
            }

            match action.action_type {
                protocol::ActionType::Finish => {
                    if std::env::var_os("WEBAGENT_READONLY_RUN").is_none() {
                        if let Some(nudge) = self.no_change_nudge() {
                            observations.push(nudge);
                            continue;
                        }
                    }
                    finished = true;
                    let mut extra = HashMap::new();
                    extra.insert(
                        "action_id".to_string(),
                        serde_json::Value::String(action.id.clone()),
                    );
                    let _ = transcript.append("system", "finish", extra);
                    self.record_completed_action(&action.id, "finish");
                    break;
                }
                protocol::ActionType::MessagePart => {
                    let mut extra = HashMap::new();
                    extra.insert(
                        "action_id".to_string(),
                        serde_json::Value::String(action.id.clone()),
                    );
                    let _ = transcript.append("message_part", &action.text, extra);
                    self.report_step("Ergebnis-Teil");
                    if !self.quiet {
                        webagent_core::bench_events::print_detailed(
                            &format!(
                                "[message-part:{}] {}",
                                action.id,
                                webagent_core::char_prefix(&action.text, 60)
                            ),
                            Some(&action.text),
                        );
                    }
                    self.record_completed_action(&action.id, &action.text);
                }
                protocol::ActionType::Message => {
                    let mut extra = HashMap::new();
                    extra.insert(
                        "action_id".to_string(),
                        serde_json::Value::String(action.id.clone()),
                    );
                    let _ = transcript.append("message", &action.text, extra);
                    self.report_step("Antwort");
                    if !self.quiet {
                        webagent_core::bench_events::print_detailed(
                            &format!(
                                "[msg:{}] {}",
                                action.id,
                                webagent_core::char_prefix(&action.text, 60)
                            ),
                            Some(&action.text),
                        );
                    }
                    self.record_completed_action(&action.id, &action.text);
                    self.notify_observation(
                        types::ObservationKind::Message,
                        &action.id,
                        true,
                        &action.text,
                        None,
                    );
                    if std::env::var_os("WEBAGENT_READONLY_RUN").is_none() {
                        if let Some(nudge) = self.no_change_nudge() {
                            observations.push(nudge);
                            continue;
                        }
                    }
                    finished = true;
                    break;
                }
                protocol::ActionType::Shell => {
                    self.report_step(&format!(
                        "shell: {}",
                        webagent_core::char_prefix(&action.command, 70)
                    ));
                    let is_read = is_shell_read_action(&action.command);
                    let result = match webagent_core::shell_policy::evaluate(&action.command) {
                        webagent_core::shell_policy::Decision::Deny(reason) => {
                            webagent_core::executor::ExecutionResult {
                                stdout: String::new(),
                                stderr: format!("[shell_policy] verweigert: {reason}"),
                                exit_code: None,
                                timed_out: false,
                                error: Some(format!("shell_policy_denied: {reason}")),
                            }
                        }
                        webagent_core::shell_policy::Decision::Allow => self
                            .executor
                            .execute(&action.command, action.timeout_seconds),
                    };
                    let observation = protocol::format_observation(
                        &action.id,
                        &result.stdout,
                        &result.stderr,
                        result.exit_code,
                        result.timed_out,
                    );
                    let observation = self.bounded_observation(&action.id, &observation);
                    if !self.quiet {
                        webagent_core::bench_events::print_detailed(
                            &format!("[shell:{}] {}", action.id, action.command),
                            Some(&observation),
                        );
                    }
                    observations.push(observation.clone());
                    self.record_completed_action(&action.id, &observation);
                    self.track_observation_bytes(&observation);
                    let ok = result.error.is_none() && result.exit_code == Some(0);
                    self.notify_observation(
                        types::ObservationKind::Shell,
                        &action.id,
                        ok,
                        &observation,
                        result.exit_code,
                    );
                    self.act_steps += 1;

                    if is_read {
                        self.shell_reads_since_write += 1;
                        if self.shell_reads_since_write >= READ_BUDGET_ACTIONS
                            && !self.read_budget_warned
                        {
                            observations.push(read_budget_message(self.shell_reads_since_write));
                            self.read_budget_warned = true;
                        }
                    }

                    // Loop-Guard
                    if let Some(meta) = &mut self.meta {
                        if let Some(fp) = shell_read_fingerprint(&action.command, &observation) {
                            let counts_key = "loop_fingerprints";
                            let mut counts: HashMap<String, usize> = meta
                                .extra
                                .get(counts_key)
                                .and_then(|v| v.as_str())
                                .and_then(|s| serde_json::from_str(s).ok())
                                .unwrap_or_default();

                            let n = counts.entry(fp.clone()).or_insert(0);
                            *n += 1;
                            let count = *n;

                            meta.extra.insert(
                                counts_key.to_string(),
                                serde_json::Value::String(
                                    serde_json::to_string(&counts).unwrap_or_default(),
                                ),
                            );
                            self.run_store.save(meta).ok();

                            if count >= LOOP_GUARD_WARN_COUNT {
                                observations.push(loop_guard_message(&fp, count));
                            }
                            if count >= LOOP_GUARD_ABORT_COUNT {
                                meta.status = "analysis_loop".to_string();
                                self.run_store.save(meta).ok();
                                let _ = transcript.append(
                                    "system",
                                    &format!("analysis_loop fingerprint={} count={}", fp, count),
                                    HashMap::new(),
                                );
                                finished = true;
                                break;
                            }
                        }
                    }
                }
                protocol::ActionType::Edit
                | protocol::ActionType::EditBatch
                | protocol::ActionType::Write => {
                    let action_engine::FileActionResult {
                        kind,
                        target,
                        result,
                    } = action_engine::execute_file_action(self.workspace_root.as_deref(), action);
                    self.report_step(&format!("{kind}: {target}"));
                    self.file_actions_tried += 1;
                    let (stdout, stderr, exit_code) = match result {
                        Ok(msg) => {
                            self.file_writes_ok += 1;
                            self.renew_progress_lease();
                            self.shell_reads_since_write = 0;
                            self.read_budget_warned = false;
                            (msg, String::new(), Some(0))
                        }
                        Err(msg) => (String::new(), msg, Some(1)),
                    };
                    let observation = protocol::format_observation(
                        &action.id, &stdout, &stderr, exit_code, false,
                    );
                    let observation = self.bounded_observation(&action.id, &observation);
                    if !self.quiet {
                        webagent_core::bench_events::print_detailed(
                            &format!("[{kind}:{}] {target}", action.id),
                            Some(&observation),
                        );
                    }
                    observations.push(observation.clone());
                    self.record_completed_action(&action.id, &observation);
                    self.track_observation_bytes(&observation);
                    self.notify_observation(
                        types::ObservationKind::File,
                        &action.id,
                        exit_code == Some(0),
                        &observation,
                        None,
                    );
                    self.act_steps += 1;
                }
            }
        }

        (finished, observations)
    }
}
