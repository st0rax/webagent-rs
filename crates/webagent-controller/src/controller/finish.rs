//! Terminale Finish-Pfade und Run-Cleanup.

use std::collections::HashMap;
use std::time::Duration;

use webagent_core::brain::BrainBackend;
use webagent_core::executor::ShellExecutor;
use webagent_core::run_store::RunMeta;
use webagent_core::transcript::Transcript;

use super::{AgentController, RunOptions};

impl<B: BrainBackend, E: ShellExecutor> AgentController<B, E> {
    pub(super) fn finish_brain_incomplete(
        &mut self,
        meta: &mut RunMeta,
        transcript: &mut Transcript,
    ) -> RunMeta {
        meta.status = "brain_incomplete".to_string();
        let _ = self.run_store.save(meta);
        let _ = transcript.append(
            "system",
            &format!(
                "run_finished status={} incomplete_retries={}",
                meta.status, self.incomplete_retries
            ),
            HashMap::new(),
        );
        meta.clone()
    }

    /// Beendet den Run als `brain_unavailable` — das Brain ist extern blockiert
    /// (Anbieter-Limit) oder die Oberfläche liefert keinen Inhalt. Kein
    /// Kompetenz-Fehlschlag, deshalb ein eigener Status, den der Benchmark aus
    /// der Wertung nimmt.
    ///
    /// Fängt qwens Tageslimit ab: ohne diesen Zweig wiederholte der Controller
    /// sechsmal gegen ein Brain, das für zwei Stunden gesperrt war
    /// (Lauf 20260721_225309).
    pub(super) fn finish_brain_unavailable(
        &mut self,
        meta: &mut RunMeta,
        transcript: &mut Transcript,
        reason: &str,
    ) -> RunMeta {
        meta.status = "brain_unavailable".to_string();
        let _ = self.run_store.save(meta);
        let _ = transcript.append(
            "system",
            &format!(
                "run_finished status=brain_unavailable reason={}",
                webagent_core::char_prefix(reason.trim(), 100)
            ),
            HashMap::new(),
        );
        meta.clone()
    }

    /// Beendet Run mit wall_timeout Status (Gesamt-Deadline überschritten).
    /// Spiegelt die im Loop akkumulierten Felder aus self.meta ins finale meta,
    /// damit der Abbruch keine Fortschrittsdaten (completed_actions, extra) verliert.
    pub(super) fn finish_wall_timeout(
        &mut self,
        meta: &mut RunMeta,
        transcript: &mut Transcript,
        elapsed: Duration,
        deadline: Duration,
    ) -> RunMeta {
        if let Some(sm) = self.meta.take() {
            meta.conversation_ref = sm.conversation_ref;
            meta.completed_actions = sm.completed_actions;
            for (k, v) in sm.extra {
                meta.extra.insert(k, v);
            }
        }
        meta.status = "wall_timeout".to_string();
        meta.extra.insert(
            "wall_elapsed_s".to_string(),
            serde_json::Value::String(format!("{:.1}", elapsed.as_secs_f64())),
        );
        meta.extra.insert(
            "wall_deadline_s".to_string(),
            serde_json::Value::Number(deadline.as_secs().into()),
        );
        meta.extra.insert(
            "act_steps".to_string(),
            serde_json::Value::Number(self.act_steps.into()),
        );
        let _ = self.run_store.save(meta);
        let _ = transcript.append(
            "system",
            &format!(
                "run_finished status={} wall_elapsed_s={:.1} deadline_s={}",
                meta.status,
                elapsed.as_secs_f64(),
                deadline.as_secs()
            ),
            HashMap::new(),
        );
        meta.clone()
    }
    pub(super) fn finish_run_cleanup(&mut self, opts: RunOptions) {
        self.wall_deadline_at = None;
        self.wall_hard_deadline_at = None;
        self.wall_lease_secs = 0;
        self.executor.stop();
        if !opts.skip_brain_stop {
            self.brain.stop().ok();
        }
    }
}
