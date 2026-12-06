//! Produktions-Adapter: Phase-B-Benchmark-Runs ueber den echten Controller.
//!
//! T-1047: bewusst **ausserhalb** von `benchmark/`, damit das Benchmark-Modul
//! nur den Trait [`crate::benchmark::pipeline::PhaseBRunner`] kennt und keine
//! Kante `benchmark → controller` mehr im Produktionsgraphen hat. Spaetere
//! Crate-Extraktion (T-1048) haengt den Adapter im Root-/Binary-Crate ein.

use crate::benchmark::pipeline::{BenchRunOutcome, BenchRunRequest, BenchRunStart, PhaseBRunner};
#[cfg(feature = "webview")]
use crate::benchmark::pipeline::{BENCH_MAX_CYCLES, BENCH_WALL_SECS};
use crate::benchmark::{BenchmarkConfig, BenchmarkReport};

/// Produktionsadapter: unveraenderte Semantik, reicht 1:1 an `bench_run` durch.
pub struct ControllerPhaseBRunner;

impl PhaseBRunner for ControllerPhaseBRunner {
    fn run(&self, request: BenchRunRequest<'_>) -> Result<BenchRunOutcome, String> {
        bench_run(
            request.brain_id,
            request.task,
            request.start,
            request.workdir,
            request.headless,
            request.note,
            request.verbose,
        )
    }
}

/// Oeffentlicher Benchmark-Einstieg (vorher `benchmark::run_benchmark`).
///
/// Koppelt den injizierbaren Pipeline-Kern an den Controller-Adapter.
pub fn run_benchmark<Q>(config: &BenchmarkConfig, query: Q) -> Result<BenchmarkReport, String>
where
    Q: Fn(&str, &str) -> Result<String, String> + Sync,
{
    crate::benchmark::pipeline::run_benchmark_with(config, query, &ControllerPhaseBRunner)
}

/// Ein Brain baut die Aufgabe ueber den normalen Controller-Pfad (mit Wall-Timeout
/// und grosszuegigem Cycle-Circuit-Breaker). Liefert
/// `(status, cycles, run_id, file_writes_ok)`.
#[cfg(feature = "webview")]
fn bench_run(
    brain_id: &str,
    task: &str,
    start: BenchRunStart<'_>,
    workdir: &std::path::Path,
    headless: bool,
    note: Option<crate::StageNote>,
    verbose: bool,
) -> Result<(String, u32, String, u32), String> {
    use crate::browser::WebBrainBackend;
    use crate::controller::{AgentController, RunOptions};
    use crate::executor::PlatformShellExecutor;

    let backend = WebBrainBackend::from_config(brain_id)?;
    let executor = PlatformShellExecutor::new_in(workdir);
    let mut controller = AgentController::with_data_dir(
        backend,
        executor,
        BENCH_MAX_CYCLES,
        crate::config::data_dir(),
    );
    controller.set_workspace_root(workdir.to_path_buf());
    controller.set_wall_timeout_secs(BENCH_WALL_SECS);
    // Ohne --verbose wandern die Schritt-Zeilen IN die Timer-Zeile, statt sie
    // zu zerschneiden; mit --verbose laeuft beides nebeneinander.
    if let Some(n) = note {
        controller.set_progress(n, !verbose);
    }
    let options = RunOptions {
        suppress_memory_context: true,
        ..RunOptions::default()
    };
    let meta = match start {
        BenchRunStart::Continuation(run_id) => {
            controller.continue_run(run_id, task, brain_id, headless, options)?
        }
        BenchRunStart::CrossBrain(handoff) => {
            controller.run_cross_brain_handoff(task, brain_id, handoff, headless, options)?
        }
        BenchRunStart::Fresh => {
            controller.run_with_options(task, brain_id, None, headless, options)?
        }
    };
    let writes_ok = meta
        .extra
        .get("file_writes_ok")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    Ok((meta.status, meta.cycles, meta.run_id, writes_ok))
}

#[cfg(not(feature = "webview"))]
fn bench_run(
    _brain_id: &str,
    _task: &str,
    _start: BenchRunStart<'_>,
    _workdir: &std::path::Path,
    _headless: bool,
    _note: Option<crate::StageNote>,
    _verbose: bool,
) -> Result<(String, u32, String, u32), String> {
    Err("webview-Feature nicht aktiv — kein Brain-Backend verfügbar".to_string())
}
