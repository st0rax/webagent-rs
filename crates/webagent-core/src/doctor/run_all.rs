//! Alle read-only Doctor-Checks für ein einzelnes oder alle Gehirne.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

use crate::config::embedded_selector;
use crate::run_store::RunMeta;
use crate::civil_utc;

use super::check::{BrainCheck, DoctorReport};
use super::infer::infer_login_state;
use super::locks::{find_lock_files, stat_mtime};
use super::recovery::build_recovery_hint;
use super::runs::{find_last_done_run, find_recent_run_meta};

type RunMetaLoader<'a> = dyn Fn(&str) -> Option<RunMeta> + 'a;

/// Führt alle read-only Checks für ein einzelnes Gehirn durch.
pub fn check_brain(
    brain_id: &str,
    brains_config: Option<&HashMap<String, HashMap<String, String>>>,
    runs_dir: &str,
    profile_dir: &str,
    list_runs_fn: Option<&dyn Fn() -> Vec<String>>,
    load_fn: Option<&RunMetaLoader<'_>>,
) -> BrainCheck {
    let config = if let Some(cfg) = brains_config {
        cfg
    } else {
        // Fallback: würde normalerweise crate::config::BRAINS nutzen
        // Für Tests übergeben wir explizit
        return BrainCheck {
            brain_id: brain_id.to_string(),
            recovery_hint: format!("Unbekanntes Brain: {}", brain_id),
            ..Default::default()
        };
    };

    let spec = match config.get(brain_id) {
        Some(s) => s,
        None => {
            return BrainCheck {
                brain_id: brain_id.to_string(),
                recovery_hint: format!("Unbekanntes Brain: {}", brain_id),
                ..Default::default()
            };
        }
    };

    let sel_path = spec.get("selectors").map(|s| s.as_str()).unwrap_or("");
    let p_dir = if !profile_dir.is_empty() {
        profile_dir
    } else {
        spec.get("profile_dir")
            .or_else(|| spec.get("profile"))
            .map(|s| s.as_str())
            .unwrap_or("")
    };

    let mut check = BrainCheck {
        brain_id: brain_id.to_string(),
        // on-disk ODER in die Binary eingebettet (self-contained exe).
        selectors_ok: (!sel_path.is_empty() && Path::new(sel_path).is_file())
            || crate::config::embedded_selector(brain_id).is_some(),
        selectors_path: sel_path.to_string(),
        selectors_mtime: if !sel_path.is_empty() {
            stat_mtime(sel_path)
        } else {
            String::new()
        },
        profile_dir: p_dir.to_string(),
        profile_exists: !p_dir.is_empty() && Path::new(p_dir).is_dir(),
        profile_lock_files: find_lock_files(p_dir),
        ..Default::default()
    };

    let (last_run, last_age) = find_last_done_run(runs_dir, brain_id, list_runs_fn, load_fn);
    check.last_done_run = last_run.clone();
    check.last_done_run_age_hours = last_age;
    check.login_state = infer_login_state(
        &last_run,
        last_age,
        runs_dir,
        brain_id,
        list_runs_fn,
        load_fn,
    );
    check.recovery_hint = build_recovery_hint(&check);

    check
}

/// Führt Doctor-Checks für alle (oder ausgewählte) Gehirne durch.
pub fn run_doctor(
    brain_ids: Option<Vec<String>>,
    brains_config: Option<&HashMap<String, HashMap<String, String>>>,
    runs_dir: &str,
    list_runs_fn: Option<&dyn Fn() -> Vec<String>>,
    load_fn: Option<&RunMetaLoader<'_>>,
) -> DoctorReport {
    let config = brains_config.unwrap_or_else(|| {
        // Fallback: würde normalerweise crate::config::BRAINS nutzen
        panic!("brains_config required");
    });

    let brain_list = if let Some(ids) = brain_ids {
        ids
    } else {
        let mut ids: Vec<String> = config.keys().cloned().collect();
        ids.sort();
        ids
    };

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let (y, mo, d, h, mi, s) = crate::civil_utc(now);
    let timestamp = format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", y, mo, d, h, mi, s);

    let mut report = DoctorReport {
        timestamp,
        brains: HashMap::new(),
    };

    // Ohne das hier las jedes Brain die komplette runs-Dir zweimal neu ein
    // (find_last_done_run + infer_login_state), jedes Mal inklusive Parsen jeder
    // meta.json — bei 8 Brains und 250 Runs ~4.000 Reads statt 250. Die
    // Injektionspunkte gab es bereits; main.rs übergab nur `None` und erzwang so
    // den Fallback. Also einmal listen, jede meta.json höchstens einmal laden,
    // und beides durchreichen. Injiziert der Aufrufer selbst etwas (Tests), hat
    // das Vorrang und der Cache wird nicht angelegt.
    let scanned: Vec<String> = if list_runs_fn.is_none() {
        super::runs::list_run_ids(runs_dir)
    } else {
        Vec::new()
    };
    let cache: std::cell::RefCell<HashMap<String, Option<RunMeta>>> =
        std::cell::RefCell::new(HashMap::new());

    let cached_list = || scanned.clone();
    let cached_load = |run_id: &str| -> Option<RunMeta> {
        if let Some(hit) = cache.borrow().get(run_id) {
            return hit.clone();
        }
        let loaded = super::runs::load_run_meta(runs_dir, run_id);
        cache
            .borrow_mut()
            .insert(run_id.to_string(), loaded.clone());
        loaded
    };

    let list_ref: &dyn Fn() -> Vec<String> = list_runs_fn.unwrap_or(&cached_list);
    let load_ref: &RunMetaLoader<'_> = load_fn.unwrap_or(&cached_load);

    for bid in brain_list {
        let check = check_brain(
            &bid,
            Some(config),
            runs_dir,
            "",
            Some(list_ref),
            Some(load_ref),
        );
        report.brains.insert(bid, check);
    }

    report
}
