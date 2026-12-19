//! Lauf-Verzeichnisse lesen: `meta.json` parsen, Lauf-Alter bestimmen.

use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

use crate::run_store::RunMeta;
use crate::civil_utc;

/// Run-IDs eines runs-Verzeichnisses, neueste zuerst.
pub fn list_run_ids(runs_dir: &str) -> Vec<String> {
    if runs_dir.is_empty() || !Path::new(runs_dir).is_dir() {
        return Vec::new();
    }
    let mut runs: Vec<String> = match fs::read_dir(runs_dir) {
        Ok(entries) => entries
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
            .collect(),
        Err(_) => return Vec::new(),
    };
    runs.sort_by(|a, b| b.cmp(a)); // neueste zuerst
    runs
}

/// `meta.json` eines Runs lesen und parsen.
pub fn load_run_meta(runs_dir: &str, run_id: &str) -> Option<RunMeta> {
    let path = Path::new(runs_dir).join(run_id).join("meta.json");
    let content = fs::read_to_string(path).ok()?;
    serde_json::from_str::<RunMeta>(&content).ok()
}

/// Alter eines RFC3339-Zeitstempels in Stunden; -1.0 wenn nicht parsbar.
///
/// Hier standen ein handgeklöppelter Splitter (auf `+`, `T`, `.`, `-`, `:`) und eine
/// eigene Kopie von Howard Hinnants `days_from_civil`. Zusammen mit
/// `run_store::parse_rfc3339_to_unix` und `lib::civil_utc` gab es damit **drei**
/// Implementierungen derselben Kalenderrechnung — die sich obendrein uneinig waren,
/// welche Eingaben sie akzeptieren, sodass dasselbe `meta.json` je nach Aufrufer
/// unterschiedlich alt sein konnte. `time` ist mit `parsing` laengst Dependency und
/// `watchdog.rs` liest genau dieses Feld schon so.
pub fn calculate_age_hours(created_at: &str, now_secs: i64) -> f64 {
    match OffsetDateTime::parse(created_at, &Rfc3339) {
        Ok(dt) => (now_secs - dt.unix_timestamp()) as f64 / 3600.0,
        Err(_) => -1.0,
    }
}

/// Letzten abgeschlossenen Run für ein Brain finden.
/// Gibt (run_id, alter_in_stunden) zurück. (-1.0) wenn kein Run gefunden.
pub fn find_last_done_run(
    runs_dir: &str,
    brain_id: &str,
    list_runs_fn: Option<&dyn Fn() -> Vec<String>>,
    load_fn: Option<&dyn Fn(&str) -> Option<RunMeta>>,
) -> (String, f64) {
    let all_runs = if let Some(list_fn) = list_runs_fn {
        list_fn()
    } else {
        if runs_dir.is_empty() || !Path::new(runs_dir).is_dir() {
            return (String::new(), -1.0);
        }
        let mut runs = Vec::new();
        if let Ok(entries) = fs::read_dir(runs_dir) {
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    if let Some(name) = entry.file_name().to_str() {
                        runs.push(name.to_string());
                    }
                }
            }
        }
        runs.sort_by(|a, b| b.cmp(a)); // neueste zuerst
        runs
    };

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    for run_id in all_runs {
        if let Some(load_fn) = load_fn {
            if let Some(meta) = load_fn(&run_id) {
                if meta.brain_id == brain_id && run_meta_is_verified_done(&meta) {
                    let age_hours = calculate_age_hours(&meta.created_at, now);
                    return (run_id, age_hours);
                }
            }
        } else {
            // Fallback: meta.json direkt lesen
            let meta_path = Path::new(runs_dir).join(&run_id).join("meta.json");
            if let Ok(content) = fs::read_to_string(&meta_path) {
                if let Ok(meta) = serde_json::from_str::<RunMeta>(&content) {
                    if meta.brain_id == brain_id && run_meta_is_verified_done(&meta) {
                        let age_hours = calculate_age_hours(&meta.created_at, now);
                        return (run_id, age_hours);
                    }
                }
            }
        }
    }

    (String::new(), -1.0)
}

/// `done` ohne Act-Step ist kein bestandener Lauf — Doctor darf ihn nicht
/// als „ready" zählen.
fn run_meta_is_verified_done(meta: &RunMeta) -> bool {
    meta.status == "done"
        && !meta
            .extra
            .get("suspect_no_actions")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
}

/// Most recent run (any status) for the brain. Returns (run_id, meta_dict_or_None, age_hours).
pub fn find_recent_run_meta(
    runs_dir: &str,
    brain_id: &str,
    list_runs_fn: Option<&dyn Fn() -> Vec<String>>,
    load_fn: Option<&dyn Fn(&str) -> Option<RunMeta>>,
) -> (String, Option<HashMap<String, Value>>, f64) {
    let all_runs = if let Some(list_fn) = list_runs_fn {
        list_fn()
    } else {
        if runs_dir.is_empty() || !Path::new(runs_dir).is_dir() {
            return (String::new(), None, -1.0);
        }
        let mut runs = Vec::new();
        if let Ok(entries) = fs::read_dir(runs_dir) {
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    if let Some(name) = entry.file_name().to_str() {
                        runs.push(name.to_string());
                    }
                }
            }
        }
        runs.sort_by(|a, b| b.cmp(a));
        runs
    };

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    for run_id in all_runs {
        let meta_opt = if let Some(load_fn) = load_fn {
            load_fn(&run_id)
        } else {
            let meta_path = Path::new(runs_dir).join(&run_id).join("meta.json");
            fs::read_to_string(&meta_path)
                .ok()
                .and_then(|content| serde_json::from_str::<RunMeta>(&content).ok())
        };

        if let Some(meta) = meta_opt {
            if meta.brain_id == brain_id {
                let age_hours = calculate_age_hours(&meta.created_at, now);
                let mut map = HashMap::new();
                map.insert("run_id".to_string(), Value::String(meta.run_id.clone()));
                map.insert("brain_id".to_string(), Value::String(meta.brain_id.clone()));
                map.insert("status".to_string(), Value::String(meta.status.clone()));
                map.insert(
                    "created_at".to_string(),
                    Value::String(meta.created_at.clone()),
                );
                map.insert(
                    "extra".to_string(),
                    serde_json::to_value(&meta.extra).unwrap_or(Value::Null),
                );
                return (run_id, Some(map), age_hours);
            }
        }
    }

    (String::new(), None, -1.0)
}
