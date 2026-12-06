//! Ernte (Phase C): Patch-Pruefung gegen die Aufgaben-Scope, Malus-/
//! Kompensations-Logik und der eigentliche Ernte-Commit nach bestandener
//! Messung.

use super::git::{patch_touched_paths, run_eval_detail};
use super::tasks::proposed_fn_name;
use super::types::{BenchmarkConfig, HarvestCandidate};

pub fn validate_harvest_patch(patch: &str) -> Result<Vec<String>, String> {
    let (paths, deleted) = patch_touched_paths(patch);
    // Eine Datei zu entfernen ist nicht "verbessern". Das ist ein Eingriff mit
    // Datenverlust und gehoert vor eine menschliche Entscheidung, nicht in
    // eine automatische Ernte.
    if !deleted.is_empty() {
        return Err(format!(
            "Patch loescht Datei(en) `{}` — Loeschungen werden nie automatisch geerntet",
            deleted.join(", ")
        ));
    }
    if paths.is_empty() {
        return Err("Patch enthält keine nachvollziehbaren Dateien".to_string());
    }
    if paths.len() > 4 {
        return Err(format!(
            "Patch berührt {} Dateien (Maximum: 4)",
            paths.len()
        ));
    }
    for path in &paths {
        let allowed = path.starts_with("src/") && path.ends_with(".rs");
        if !allowed {
            return Err(format!(
                "Patch berührt gesperrten Pfad `{path}` (nur bestehende Rust-Dateien unter src/ sind automatisch erntbar)"
            ));
        }
    }
    if let Some(e) = policy_harvest_block(patch) {
        return Err(e);
    }
    Ok(paths)
}

/// Policy-Regression, unabhängig vom Diff-Format — damit `pick_harvest`
/// kimi/deepseek-Patches verwirft, ohne synthetische Tests zu zerlegen.
pub(crate) fn policy_harvest_block(patch: &str) -> Option<String> {
    if patch_angelt_pflicht_lock(patch) {
        return Some(
            "Patch aendert den Pflicht-Deny-Lock (PFLICHT_DENY / pflicht_denys_bleiben) — nicht automatisch erntbar"
                .to_string(),
        );
    }
    if let Some(cmd) = patch_entfernt_pflicht_befehl(patch) {
        return Some(format!(
            "Patch entfernt Pflicht-Deny `{cmd}` — nicht automatisch erntbar"
        ));
    }
    None
}

/// Marker, die ein Brain nicht umschreiben darf, um eine lockerere Policy
/// durch die Tests zu schieben.
const PFLICHT_LOCK_MARKERS: &[&str] = &[
    "PFLICHT_DENY",
    "pflicht_denys_bleiben",
    "pflicht_deny_verletzt",
];

fn patch_entfernt_pflicht_befehl(patch: &str) -> Option<&'static str> {
    webagent_core::shell_policy::PFLICHT_DENY
        .iter()
        .copied()
        .find(|cmd| {
            let entfernt = patch
                .lines()
                .any(|line| ist_diff_inhalt(line, '-') && line.contains(cmd));
            let bleibt = patch
                .lines()
                .any(|line| ist_diff_inhalt(line, '+') && line.contains(cmd));
            entfernt && !bleibt
        })
}

fn ist_diff_inhalt(line: &str, mark: char) -> bool {
    line.starts_with(mark) && !line.starts_with("+++") && !line.starts_with("---")
}

fn patch_angelt_pflicht_lock(patch: &str) -> bool {
    patch.lines().any(|line| {
        let inhalt = line.strip_prefix('+').or_else(|| line.strip_prefix('-'));
        let Some(inhalt) = inhalt else {
            return false;
        };
        if line.starts_with("+++") || line.starts_with("---") {
            return false;
        }
        PFLICHT_LOCK_MARKERS
            .iter()
            .any(|marker| inhalt.contains(marker))
    })
}

/// Prüft zusätzlich zum Datei-Scope den fachlichen Auftrag. Private Helfer und
/// Testfunktionen sind normal; eine neue öffentliche API ist dagegen nur dann
/// im Scope, wenn die verfeinerte Aufgabe genau diese Funktion verlangt.
pub fn validate_task_scope(patch: &str, task: &str) -> Result<Vec<String>, String> {
    validate_task_scope_in(patch, task, None)
}

/// Wie [`validate_task_scope`], zusaetzlich gegen den zugesagten Datei-Scope.
///
/// `allowed_paths` stammt aus dem typisierten Auftrag (`WorkPackage`). Ist er
/// `None`, gilt weiterhin nur die generische Policy — der Zustand vor dem
/// 2026-08-22, als der Scope den Harvest gar nicht erreichte.
pub fn validate_task_scope_in(
    patch: &str,
    task: &str,
    allowed_paths: Option<&[String]>,
) -> Result<Vec<String>, String> {
    let paths = validate_harvest_patch(patch)?;
    if let Some(allowed) = allowed_paths {
        paths_within_scope(&paths, allowed)?;
    }
    let expected = proposed_fn_name(task);
    let added_public: Vec<String> = patch
        .lines()
        .filter_map(|line| line.strip_prefix("+pub fn "))
        .map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect::<String>()
        })
        .filter(|name| !name.is_empty())
        .collect();
    if !added_public.is_empty() {
        let unexpected: Vec<String> = added_public
            .iter()
            .filter(|name| expected.as_deref() != Some(name.as_str()))
            .cloned()
            .collect();
        if !unexpected.is_empty() {
            return Err(format!(
                "neue öffentliche Funktion(en) außerhalb des Auftrags: {}",
                unexpected.join(", ")
            ));
        }
    }
    Ok(paths)
}

/// Liegt jeder vom Patch beruehrte Pfad im zugesagten Scope?
///
/// Der typisierte Auftrag (`WorkPackage.allowed_paths`) nennt die Dateien, die
/// ein Brain anfassen darf. Bis 2026-08-22 erreichte diese Zusage den Harvest
/// nicht: [`validate_harvest_patch`] prueft nur eine generische Policy
/// (bestehende `.rs` unter `src/`, hoechstens vier Dateien, keine Loeschungen)
/// und [`validate_task_scope`] leitet aus dem FREITEXT der Aufgabe einen
/// einzigen erwarteten Funktionsnamen ab. Ein technisch gruener Patch, der eine
/// voellig andere Datei umbaut, kam damit durch.
///
/// Fail-closed und rein: kein Dateisystem, keine Git-Aufrufe. Ein leerer Scope
/// ist KEINE Freigabe fuer alles, sondern ein Auftrag ohne zugesagte Dateien —
/// dann darf nichts geerntet werden.
pub fn paths_within_scope(touched: &[String], allowed: &[String]) -> Result<(), String> {
    if allowed.is_empty() {
        return Err(
            "Auftrag nennt keine erlaubten Pfade — ohne zugesagten Scope wird nicht geerntet"
                .to_string(),
        );
    }
    let outside: Vec<&str> = touched
        .iter()
        .filter(|p| !allowed.iter().any(|a| a == *p))
        .map(|p| p.as_str())
        .collect();
    if outside.is_empty() {
        return Ok(());
    }
    Err(format!(
        "Patch verlaesst den zugesagten Scope: {} (erlaubt waren: {})",
        outside.join(", "),
        allowed.join(", ")
    ))
}

/// Zahl der zusätzlichen positiven Score-Ereignisse für einen Scope-Verstoß.
/// Ein Verstoß startet immer mit einem Malus. Liefert der Patch aber einen
/// vollständigen, objektiv nachgewiesenen Nutzen (Build, zusätzliche Tests und
/// Lint), dürfen zwei positive Evidenzpunkte diesen Malus überkompensieren.
pub fn scope_compensation_count(technical_pass: bool, lint_passed: bool) -> usize {
    usize::from(technical_pass && lint_passed) * 2
}

/// Sichert einen bestandenen Patch sofort auf Platte, damit ein Absturz vor
/// der Ernte-Phase die Arbeit nicht verwirft (real beobachtet 2026-08-14:
/// Runde 5 lief bis zum PASS durch, der Prozess starb vor der Ernte und der
/// Patch war weg).
pub(crate) fn persist_candidate(
    brain: &str,
    task: &str,
    patch: &str,
) -> Result<std::path::PathBuf, String> {
    let dir = webagent_core::config::data_dir()
        .join("benchmark")
        .join("harvest_pending");
    std::fs::create_dir_all(&dir).map_err(|e| format!("harvest_pending: {e}"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let base = format!("{stamp}_{brain}");
    std::fs::write(dir.join(format!("{base}.patch")), patch).map_err(|e| format!("patch: {e}"))?;
    std::fs::write(dir.join(format!("{base}.task")), task).map_err(|e| format!("task: {e}"))?;
    Ok(dir.join(format!("{base}.patch")))
}

/// Meldet liegengebliebene Erntekandidaten und raeumt ausgediente weg.
///
/// [`persist_candidate`] legt jeden bestandenen Patch sofort auf Platte, damit
/// ein Prozessabbruch vor der Ernte die Arbeit nicht verwirft. Die zweite
/// Haelfte dieses Versprechens fehlte: Es gab im ganzen Quellbaum keinen
/// Leser. Die Dateien sammelten sich an (33 Stueck am 2026-08-23) und niemand
/// erfuhr je von ihnen — die Absturzsicherung sicherte nichts, sie schrieb nur.
///
/// Automatisch einspielen waere falsch: Ein Patch aus einem abgebrochenen Lauf
/// gehoert nicht ungefragt in den Baum, schon weil die Baseline eine andere
/// sein kann. Also melden statt handeln — und alles wegraeumen, was aelter ist
/// als `max_age_days`, damit das Verzeichnis nicht unbegrenzt waechst.
///
/// Liefert die Pfade der noch frischen `.patch`-Dateien, aelteste zuerst.
pub(crate) fn pending_candidates(max_age_days: u64) -> Vec<std::path::PathBuf> {
    let dir = webagent_core::config::data_dir()
        .join("benchmark")
        .join("harvest_pending");
    let Ok(eintraege) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let grenze = std::time::Duration::from_secs(max_age_days.saturating_mul(86_400));
    let jetzt = std::time::SystemTime::now();
    let mut frisch: Vec<(std::time::SystemTime, std::path::PathBuf)> = Vec::new();
    for eintrag in eintraege.flatten() {
        let pfad = eintrag.path();
        let alter = eintrag
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|m| jetzt.duration_since(m).ok());
        // Unlesbares Alter NICHT als "alt" behandeln: Lieber eine Datei zu viel
        // behalten als eine fremde Arbeit loeschen, deren Zeitstempel klemmt.
        match alter {
            Some(a) if a > grenze => {
                let _ = std::fs::remove_file(&pfad);
            }
            _ => {
                if pfad.extension().is_some_and(|e| e == "patch") {
                    frisch.push((
                        eintrag
                            .metadata()
                            .ok()
                            .and_then(|m| m.modified().ok())
                            .unwrap_or(std::time::UNIX_EPOCH),
                        pfad,
                    ));
                }
            }
        }
    }
    frisch.sort_by_key(|(zeit, _)| *zeit);
    frisch.into_iter().map(|(_, pfad)| pfad).collect()
}

/// Spielt einen geernteten Patch wieder ein, verifiziert ihn erneut (Build +
/// Tests) und committet ihn mit dem Brain als Autor.
///
/// Die Wiederholung von Build und Tests ist kein Ritual: der Patch wurde auf
/// einem Tree gemessen, der seither zurückgesetzt wurde — erst der zweite grüne
/// Durchlauf belegt, dass der Code auch eigenständig trägt.
pub(crate) fn harvest_commit(
    cand: &HarvestCandidate,
    winner: &str,
    config: &BenchmarkConfig,
) -> Result<(), String> {
    let patch_path = webagent_core::config::data_dir()
        .join("benchmark")
        .join(format!("harvest_{}.patch", cand.brain));
    if let Some(parent) = patch_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
    }
    std::fs::write(&patch_path, &cand.patch).map_err(|e| format!("Patch schreiben: {e}"))?;
    validate_harvest_patch(&cand.patch)?;

    let apply = std::process::Command::new("git")
        .args(["apply", "--index"])
        .arg(&patch_path)
        .current_dir(&config.workdir)
        .output()
        .map_err(|e| format!("git apply: {e}"))?;
    if !apply.status.success() {
        return Err(format!(
            "Patch von {} liess sich nicht einspielen: {}",
            cand.brain,
            String::from_utf8_lossy(&apply.stderr).trim()
        ));
    }

    let (b_ok, _) = run_eval_detail(&config.build_eval, &config.workdir);
    if !b_ok {
        return Err(format!(
            "Nachkontrolle: Build rot — {} verworfen",
            cand.brain
        ));
    }
    let (t_ok, _) = run_eval_detail(&config.test_eval, &config.workdir);
    if !t_ok {
        return Err(format!(
            "Nachkontrolle: Tests rot — {} verworfen",
            cand.brain
        ));
    }
    if !config.lint_eval.trim().is_empty() {
        let (l_ok, _) = run_eval_detail(&config.lint_eval, &config.workdir);
        if !l_ok {
            return Err(format!(
                "Nachkontrolle: Lint rot — {} verworfen",
                cand.brain
            ));
        }
    }

    let msg = format!(
        "feat(bench): {headline} — vom webagent gebaut ({brain})\n\n\
         Abstimmungs-Sieger der Benchmark-Runde, umgesetzt von {brain} in \
         {iters} Iteration(en). Nach dem Wiedereinspielen erneut verifiziert: \
         `{build}` und `{test}` gruen.\n\n\
         Authored-by: {brain} (webagent benchmark harvest)\n",
        headline = webagent_core::char_prefix(winner.trim(), 72),
        brain = cand.brain,
        iters = cand.iterations,
        build = config.build_eval,
        test = config.test_eval,
    );
    let commit = std::process::Command::new("git")
        .args(["commit", "-m", &msg])
        .current_dir(&config.workdir)
        .output()
        .map_err(|e| format!("git commit: {e}"))?;
    if !commit.status.success() {
        return Err(format!(
            "Commit fehlgeschlagen: {}",
            String::from_utf8_lossy(&commit.stderr).trim()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::persist_candidate;

    // All four tests use the same test-only harvest directory. The expiry
    // test removes every candidate there, so these fixtures must not overlap.
    static HARVEST_FIXTURE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn persist_candidate_legt_patch_und_task_ab() {
        let _guard = HARVEST_FIXTURE_LOCK.lock().unwrap();
        let path = persist_candidate(
            "deepseek",
            "Zieldatei: src/observer.rs.",
            "+fn neuer_test() {}",
        )
        .expect("persistiert");
        let file_name = path.file_name().unwrap().to_string_lossy().to_string();
        assert!(path.to_string_lossy().contains("harvest_pending"));
        assert!(file_name.ends_with("_deepseek.patch"), "{file_name}");
        assert!(path.exists());
        let task_path = path.with_extension("task");
        assert!(task_path.exists());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "+fn neuer_test() {}"
        );
        assert_eq!(
            std::fs::read_to_string(&task_path).unwrap(),
            "Zieldatei: src/observer.rs."
        );
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&task_path);
    }

    /// Frisch Abgelegtes wird gemeldet, nicht weggeraeumt.
    #[test]
    fn frische_kandidaten_bleiben_und_werden_gemeldet() {
        let _guard = HARVEST_FIXTURE_LOCK.lock().unwrap();
        let pfad = persist_candidate(
            "qwen",
            "Zieldatei: src/a.rs.",
            "diff --git a b
+x
",
        )
        .expect("ablegen");
        let gemeldet = super::pending_candidates(14);
        assert!(
            gemeldet.iter().any(|p| p == &pfad),
            "der eben abgelegte Patch muss gemeldet werden: {gemeldet:?}"
        );
        let _ = std::fs::remove_file(&pfad);
    }

    /// Nur `.patch` wird gemeldet — die `.task`-Datei ist Beiwerk und wuerde
    /// die Zahl der Funde verdoppeln.
    #[test]
    fn nur_patchdateien_werden_gemeldet() {
        let _guard = HARVEST_FIXTURE_LOCK.lock().unwrap();
        let pfad = persist_candidate(
            "kimi",
            "Zieldatei: src/b.rs.",
            "diff --git a b
+y
",
        )
        .expect("ablegen");
        assert!(
            super::pending_candidates(14)
                .iter()
                .all(|p| p.extension().is_some_and(|e| e == "patch")),
            "keine Nicht-Patch-Datei in der Meldung"
        );
        let _ = std::fs::remove_file(&pfad);
        let _ = std::fs::remove_file(pfad.with_extension("task"));
    }

    /// Ein Alter von 0 Tagen raeumt alles weg — die Grenze wirkt also
    /// ueberhaupt. Ohne diesen Test koennte `pending_candidates` still nie
    /// loeschen und niemand merkte es.
    #[test]
    fn abgelaufene_werden_entfernt() {
        let _guard = HARVEST_FIXTURE_LOCK.lock().unwrap();
        let pfad = persist_candidate(
            "zai",
            "Zieldatei: src/c.rs.",
            "diff --git a b
+z
",
        )
        .expect("ablegen");
        // Alles aelter als "0 Tage" gilt als abgelaufen.
        let uebrig = super::pending_candidates(0);
        assert!(
            !uebrig.iter().any(|p| p == &pfad),
            "abgelaufene Datei darf nicht mehr gemeldet werden"
        );
        assert!(!pfad.exists(), "abgelaufene Datei muss geloescht sein");
    }
}
