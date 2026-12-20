//! Recovery-Empfehlung basierend auf dem Check-Ergebnis.

use super::check::BrainCheck;

/// Recovery-Empfehlung basierend auf dem Check-Ergebnis.
pub fn build_recovery_hint(check: &BrainCheck) -> String {
    let mut hints = Vec::new();

    if !check.selectors_ok {
        hints.push(format!(
            "Selektor-Datei fehlt ({}). Führe 'webagent diagnose --brain {}' aus.",
            check.selectors_path, check.brain_id
        ));
    }
    if !check.profile_exists {
        hints.push(format!(
            "Profil-Verzeichnis fehlt ({}). Führe 'webagent login --brain {}' aus.",
            check.profile_dir, check.brain_id
        ));
    }
    if !check.profile_lock_files.is_empty() {
        let locks_str = check.profile_lock_files.join(", ");
        hints.push(format!(
            "Lock-Dateien vorhanden ({}). Chromium-Prozesse schliessen und Locks manuell entfernen, \
             oder WebAgent neu starten (cleanup geschieht automatisch).",
            locks_str
        ));
    }
    if check.login_state == "login_required" {
        hints.push(format!(
            "Login-Zustand: login_required. Führe 'webagent login --brain {}' aus.",
            check.brain_id
        ));
    } else if check.login_state == "stale" || check.login_state == "unknown (old)" {
        hints.push(format!(
            "Login-Zustand stale/alt ({:.0}h). Login prüfen: 'webagent login --brain {}' oder neuen Run starten.",
            check.last_done_run_age_hours, check.brain_id
        ));
    } else if check.login_state == "unknown" {
        hints.push(format!(
            "Login-Zustand unbekannt. Fuehre 'webagent diagnose --brain {}' aus (startet Browser, prueft Session).",
            check.brain_id
        ));
    }

    if check.last_done_run_age_hours < 0.0 && !check.profile_exists {
        // kein Run ist normal wenn Profil fehlt
    } else if check.last_done_run_age_hours < 0.0 {
        hints.push(format!(
            "Kein erfolgreicher Run gefunden. Fuehre einen Test-Run durch: 'webagent run --brain {} --task \"echo hello\"'",
            check.brain_id
        ));
    } else if check.last_done_run_age_hours > 48.0
        && check.login_state != "ready"
        && check.login_state != "likely_ready"
    {
        hints.push(format!(
            "Letzter erfolgreicher Run ist {:.0}h alt ({}). Login moeglicherweise abgelaufen.",
            check.last_done_run_age_hours, check.last_done_run
        ));
    }

    hints.join("; ")
}
