//! Login-Zustand aus dem jüngsten Lauf, dessen Meta und Transkript-Zeilen ableiten.

use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::run_store::RunMeta;
use crate::civil_utc;
use super::runs::{calculate_age_hours, find_recent_run_meta};

/// `suspect_no_actions`-Flag aus dem Extra-Block eines Laufs.
fn extra_suspect_no_actions(extra: &HashMap<String, Value>) -> bool {
    extra
        .get("suspect_no_actions")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// `done` ohne Act-Step ist kein bestandener Lauf — Doctor darf ihn nicht
/// als „ready" zählen.
fn json_is_verified_done(meta: &HashMap<String, Value>) -> bool {
    let status = meta.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if status != "done" {
        return false;
    }
    !meta
        .get("extra")
        .and_then(|e| e.get("suspect_no_actions"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Infer better login_state read-only from last_done + recent meta + transcript session_state lines.
pub fn infer_login_state(
    last_done_run: &str,
    last_done_run_age_hours: f64,
    runs_dir: &str,
    brain_id: &str,
    list_runs_fn: Option<&dyn Fn() -> Vec<String>>,
    load_fn: Option<&dyn Fn(&str) -> Option<RunMeta>>,
) -> String {
    // Der jüngste beobachtete Lauf ist maßgeblich: Ein frischer `login_required`
    // darf niemals hinter einem älteren erfolgreichen Lauf verborgen bleiben.
    let (run_id, meta_opt, age) = find_recent_run_meta(runs_dir, brain_id, list_runs_fn, load_fn);

    if let Some(meta) = meta_opt {
        let status = meta.get("status").and_then(|v| v.as_str()).unwrap_or("");

        if status == "login_required" {
            return "login_required".to_string();
        }
        if json_is_verified_done(&meta) && (0.0..48.0).contains(&age) {
            return "ready".to_string();
        }
        if json_is_verified_done(&meta) && age >= 48.0 {
            return "stale".to_string();
        }

        // scan recent transcript lines for session_state
        if !run_id.is_empty() {
            let trans_path = Path::new(runs_dir).join(&run_id).join("transcript.jsonl");
            if let Ok(content) = fs::read_to_string(&trans_path) {
                let lines: Vec<&str> = content.lines().collect();
                let tail: Vec<&str> = lines.iter().rev().take(30).copied().collect();

                for line in tail {
                    if line.contains("session_state=ready") {
                        return if age < 0.0 || age < 48.0 {
                            "ready".to_string()
                        } else {
                            "stale".to_string()
                        };
                    }
                    if line.contains("session_state=login_required") {
                        return "login_required".to_string();
                    }
                    if line.contains("session_state=cloudflare") {
                        return "cloudflare".to_string();
                    }
                    if line.contains("session_state=error") {
                        return "error".to_string();
                    }
                }
            }
        }

        if age > 72.0 {
            return "unknown (old)".to_string();
        }
        if (status == "brain_incomplete"
            || status == "interrupted"
            || status == "never_started"
            || status == "max_cycles")
            && (0.0..48.0).contains(&age)
        {
            return "likely_ready".to_string();
        }
    }

    if !last_done_run.is_empty() && (0.0..48.0).contains(&last_done_run_age_hours) {
        return "ready".to_string();
    }
    if !last_done_run.is_empty() && last_done_run_age_hours >= 48.0 {
        return "stale".to_string();
    }
    if !last_done_run.is_empty() && last_done_run_age_hours > 0.0 {
        return "likely_ready".to_string();
    }
    "unknown".to_string()
}
