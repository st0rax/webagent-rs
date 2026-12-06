//! Scope-Zuordnung je Aufgabe und reine Wiring-Tests.

use super::super::types::BenchmarkConfig;

pub(super) fn yes_no(b: bool) -> &'static str {
    if b {
        "ja"
    } else {
        "nein"
    }
}

pub(super) fn ok_x(b: bool) -> &'static str {
    if b {
        "ok"
    } else {
        "x"
    }
}
/// Der zugesagte Datei-Scope fuer GENAU diese Aufgabe, sofern einer vorliegt.
///
/// Ein `WorkPackage` beschreibt eine einzelne Aufgabe. Laeuft eine Runde mit
/// mehreren Aufgaben, darf der Scope des einen Pakets die anderen nicht
/// einschnueren — deshalb der Abgleich ueber `objective`. Passt er nicht,
/// bleibt es beim bisherigen Verhalten (nur generische Policy).
pub(super) fn scope_for_task<'a>(
    config: &'a BenchmarkConfig,
    derived: &'a std::collections::HashMap<String, crate::benchmark::work_package::WorkPackage>,
    task: &str,
) -> Option<&'a [String]> {
    // Ein vom Aufrufer vorgegebenes Paket hat Vorrang: es kommt von aussen
    // (CLI, Systemabnahme) und soll nicht von einer Brain-Ableitung
    // ueberstimmt werden.
    if let Some(package) = config.work_package.as_ref() {
        if package.objective.trim() == task.trim() {
            return Some(package.allowed_paths.as_slice());
        }
    }
    // Sonst der in Phase A.5 typisierte Auftrag dieser Aufgabe.
    derived
        .get(task.trim())
        .or_else(|| derived.get(task))
        .map(|p| p.allowed_paths.as_slice())
}

#[cfg(test)]
mod scope_wiring_tests {
    use super::*;
    use crate::benchmark::work_package::{AcceptanceCheck, WorkPackage};
    use std::path::PathBuf;

    fn config_with(package: Option<WorkPackage>) -> BenchmarkConfig {
        BenchmarkConfig {
            brains: vec![],
            rounds: 1,
            suggestions: 1,
            build_eval: String::new(),
            test_eval: String::new(),
            workdir: PathBuf::from("."),
            headless: true,
            max_iterations: 1,
            harvest: false,
            verbose: false,
            parallel: 1,
            stall_limit: 1,
            max_handoffs: 0,
            lint_eval: String::new(),
            vetoes: vec![],
            loop_forever: false,
            work_package: package,
        }
    }

    fn empty() -> std::collections::HashMap<String, WorkPackage> {
        std::collections::HashMap::new()
    }

    fn package(objective: &str) -> WorkPackage {
        WorkPackage {
            id: "wp1".into(),
            objective: objective.into(),
            allowed_paths: vec!["src/config.rs".into()],
            anchors: vec![],
            acceptance: vec![AcceptanceCheck {
                command: "cargo test --lib".into(),
                purpose: "Regressionen".into(),
            }],
        }
    }

    /// Ohne Auftrag bleibt es beim bisherigen Verhalten: kein Scope, das Tor
    /// prueft nur die generische Policy.
    #[test]
    fn kein_paket_kein_scope() {
        let cfg = config_with(None);
        assert!(scope_for_task(&cfg, &empty(), "irgendeine Aufgabe").is_none());
    }

    /// Der Scope greift fuer die Aufgabe, die das Paket beschreibt.
    #[test]
    fn passendes_paket_liefert_scope() {
        let cfg = config_with(Some(package("Baue X um")));
        let leer = empty();
        let scope = scope_for_task(&cfg, &leer, "Baue X um").expect("Scope erwartet");
        assert_eq!(scope, ["src/config.rs".to_string()]);
    }

    /// Umgebender Leerraum aus der Aufgabenaufbereitung darf den Abgleich nicht
    /// kippen — sonst faellt der Scope still weg statt zu greifen.
    #[test]
    fn leerraum_kippt_den_abgleich_nicht() {
        let cfg = config_with(Some(package(
            "  Baue X um
",
        )));
        assert!(scope_for_task(&cfg, &empty(), "Baue X um").is_some());
    }

    /// Der entscheidende Fall: laeuft eine ANDERE Aufgabe, gilt der Scope des
    /// Pakets nicht. Ohne diesen Abgleich wuerde der Scope einer Aufgabe alle
    /// uebrigen Aufgaben der Runde faelschlich einschnueren.
    #[test]
    fn fremde_aufgabe_erbt_den_scope_nicht() {
        let cfg = config_with(Some(package("Baue X um")));
        assert!(scope_for_task(&cfg, &empty(), "Baue Y um").is_none());
    }

    /// Ohne vorgegebenes Paket zieht der in Phase A.5 typisierte Auftrag.
    #[test]
    fn abgeleiteter_auftrag_liefert_scope() {
        let mut derived = empty();
        derived.insert("Baue X um".into(), package("Baue X um"));
        let cfg = config_with(None);
        let scope =
            scope_for_task(&cfg, &derived, "Baue X um").expect("abgeleiteter Scope erwartet");
        assert_eq!(scope, ["src/config.rs".to_string()]);
    }

    /// Ein von aussen gesetztes Paket schlaegt die Brain-Ableitung. Sonst
    /// koennte eine Runde den Scope aufweichen, den der Aufrufer vorgab.
    #[test]
    fn vorgegebenes_paket_schlaegt_die_ableitung() {
        let mut abweichend = package("Baue X um");
        abweichend.allowed_paths = vec!["src/ganz_woanders.rs".into()];
        let mut derived = empty();
        derived.insert("Baue X um".into(), abweichend);

        let cfg = config_with(Some(package("Baue X um")));
        let scope = scope_for_task(&cfg, &derived, "Baue X um").expect("Scope erwartet");
        assert_eq!(scope, ["src/config.rs".to_string()]);
    }
}
