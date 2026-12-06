//! Benchmark-Fertigungsstrasse (Phase B + Runden-Loop): Bench-Runs ueber den
//! Controller, Refinement der Aufgabe, die Handoff-Schleife und die
//! Auswertung samt Erntepool. Hier steht `run_benchmark`, der Einstieg des
//! Moduls.
//!
//! Die Zwischenkonsole `bench_say!` ist hier definiert und wird ueber die
//! Modulwurzel fuer die Schwesternmodule re-exportiert.

use webagent_core::run_store::CrossBrainHandoffEnvelope;

mod gates;
mod run;
mod scope;

// run_benchmark (Controller-gekoppelt) liegt im Root-Modul bench_phase_b.
#[allow(unused_imports)]
pub(crate) use run::run_benchmark_with;

/// Meldet eine Zeile gleichzeitig an Konsole und Ereignisstrom.
///
/// EIN Aufrufpunkt fuer beides, damit die TUI und die Konsole nicht
/// auseinanderlaufen — frueher war die Benchmark-Ausgabe reines `println!`
/// und fuer die Pool-TUI unsichtbar.
macro_rules! bench_say {
    ($level:expr, $brain:expr, $($arg:tt)*) => {{
        let text = format!($($arg)*);
        webagent_core::bench_events::print_line(&format!("[benchmark] {text}"));
        webagent_core::bench_events::emit($level, $brain, &text);
    }};
}
pub(crate) use bench_say;

/// Wall-Timeout je Brain-Run in Sekunden (ein Benchmark-Run darf nicht ewig
/// laufen — via `AgentController::set_wall_timeout_secs`).
///
/// 300 s reichten nicht: kimi (Ein-Brain-Lauf, 2026-08-01) brauchte allein fürs
/// gezielte Erkunden der Zieldatei (Gliederung, Select-String, 5 Shell-Steps)
/// über die Deadline und kam nie zum Editieren. 900 s lassen ein komplettes
/// Brain-Zyklus (Erkunden + Edit + cargo build + cargo test) zu.
#[cfg_attr(not(feature = "webview"), allow(dead_code))]
pub(crate) const BENCH_WALL_SECS: u64 = 900;
/// Grosszuegiger Circuit-Breaker je Brain-Run. Die eigentliche Zeitgrenze ist
/// die Wall-Deadline; unterschiedliche sinnvolle Arbeitszyklen sollen nicht an
/// einer starren 15-Turn-Choreografie scheitern.
#[cfg_attr(not(feature = "webview"), allow(dead_code))]
pub(crate) const BENCH_MAX_CYCLES: usize = 40;

/// Größe der gerankten Top-Liste in Phase A (nur Platz 1 wird zur Aufgabe).
pub(super) const VOTE_TOP_K: usize = 10;
/// Zeichen-Cap der Projektfakten im Sammel-Prompt (wie autoresearch-self).
pub(super) const FACTS_MAX_CHARS: usize = 1200;
/// Zwei komplette Runden ohne einen bestandenen Kandidaten sind ein
/// Fehlermuster, kein Erkenntnisgewinn. Der Supervisor beendet dann den
/// Benchmark statt Kontingent mit derselben Sackgasse zu verbrennen.
pub(super) const MAX_CONSECUTIVE_UNPRODUCTIVE_ROUNDS: usize = 2;
/// Wartezeit, wenn in einer ganzen Runde kein einziges Brain erreichbar war.
/// Etwas kuerzer als das Circuit-Breaker-Fenster (900s), damit der Dauerlauf
/// zuegig weitermacht, sobald ein Anbieter wieder aufmacht — aber lang genug,
/// dass er nicht heiss gegen die Sperre laeuft.
pub(super) const OUTAGE_COOLDOWN_SECS: u64 = 300;
#[cfg_attr(not(feature = "webview"), allow(dead_code))]
pub(crate) enum BenchRunStart<'a> {
    Fresh,
    Continuation(&'a str),
    CrossBrain(&'a CrossBrainHandoffEnvelope),
}

/// Ergebnis eines Phase-B-Brain-Laufs: `(status, cycles, run_id, file_writes_ok)`.
pub(crate) type BenchRunOutcome = (String, u32, String, u32);

/// Ausfuehrungsvertrag der Phase B.
///
/// Phase A war ueber `query` schon injizierbar, Phase B nicht: Der Lauf ging
/// fest an `bench_run` und damit an WebView2. Genau deshalb konnte der
/// vollstaendige Auftrag-Repair-Handoff-Harvest-Ablauf nie ohne Browser
/// belegt werden — die vielen gruenen Einzeltests decken jeweils nur ein
/// Teilstueck ab. Der Vertrag hebt nur die Brain-Ausfuehrung heraus; Gates,
/// Git-Capture und Harvest bleiben real.
pub(crate) struct BenchRunRequest<'a> {
    pub(crate) brain_id: &'a str,
    pub(crate) task: &'a str,
    pub(crate) start: BenchRunStart<'a>,
    pub(crate) workdir: &'a std::path::Path,
    pub(crate) headless: bool,
    pub(crate) note: Option<webagent_core::StageNote>,
    pub(crate) verbose: bool,
}

pub(crate) trait PhaseBRunner: Sync {
    fn run(&self, request: BenchRunRequest<'_>) -> Result<BenchRunOutcome, String>;
}

// ControllerPhaseBRunner + bench_run leben in bench_phase_b (T-1047),
// damit `benchmark` keine Produktionskante zum Controller hat.
