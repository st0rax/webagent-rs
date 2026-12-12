//! Befehle rund um Selbstverbesserung und Messung: autoresearch, Swarm-Vote,
//! Design-Vote, Benchmark.

use crate::cli::AutoresearchArgs;

fn prepare_profile_leases(
    run_id: &str,
    targets: &[String],
) -> Result<Vec<webagent::config::SwarmProfileLease>, String> {
    // Prefer-logged-in außerhalb von config (keine Kante config→account_slots).
    prepare_profile_leases_with(run_id, targets, |run_id, brain| {
        let (_reg, dir, _id) = webagent::account_slots::resolve_active_profile(brain);
        if dir.is_dir() {
            webagent::config::prepare_swarm_profile_from(run_id, brain, &dir)
        } else {
            webagent::config::prepare_swarm_profile(run_id, brain)
        }
    })
}

fn prepare_profile_leases_with<F>(
    run_id: &str,
    targets: &[String],
    mut prepare: F,
) -> Result<Vec<webagent::config::SwarmProfileLease>, String>
where
    F: FnMut(&str, &str) -> std::io::Result<webagent::config::SwarmProfileLease>,
{
    let mut leases = Vec::with_capacity(targets.len());
    for brain in targets {
        let lease = prepare(run_id, brain).map_err(|error| {
            format!("profile preparation failed for run={run_id} brain={brain}: {error}")
        })?;
        leases.push(lease);
    }
    Ok(leases)
}

fn release_profile_leases(
    leases: &mut [webagent::config::SwarmProfileLease],
) -> Result<(), String> {
    for lease in leases {
        lease.release().map_err(|error| {
            format!(
                "profile release failed for run={} brain={}: {error}",
                lease.run_id(),
                lease.brain_id()
            )
        })?;
    }
    Ok(())
}

pub fn cmd_autoresearch(args: AutoresearchArgs) -> i32 {
    use webagent::autoresearch::{self, AutoResearchConfig, Direction};

    let direction: Direction = match args.direction.parse() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("[autoresearch] {e}");
            return 2;
        }
    };
    let workdir = match args.workdir {
        Some(p) => std::path::PathBuf::from(p),
        None => match autoresearch::resolve_project_root() {
            Ok(root) => root,
            Err(e) => {
                eprintln!("[autoresearch] {e}");
                return 2;
            }
        },
    };

    let config = AutoResearchConfig {
        brain_id: args.brain,
        goal: args.goal,
        eval_cmd: args.eval,
        direction,
        max_iterations: args.max_iterations,
        no_improve_abort: args.no_improve_abort,
        headless: args.headless,
        workdir,
        eval_timeout_secs: args.eval_timeout,
    };

    match autoresearch::run(config) {
        Ok(report) => {
            let kept = report.iterations.iter().filter(|i| i.kept).count();
            println!(
                "[autoresearch] fertig: branch={} stop={} iterationen={} behalten={} final_metric={}",
                report.branch,
                report.stopped_reason,
                report.iterations.len(),
                kept,
                report.final_metric
            );
            println!(
                "[autoresearch] Ergebnis liegt auf dem Branch {} — Merge bleibt manuell.",
                report.branch
            );
            0
        }
        Err(e) => {
            eprintln!("[autoresearch] Fehler: {e}");
            1
        }
    }
}

fn git_head_sha(workdir: &std::path::Path) -> Option<String> {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(workdir)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if sha.is_empty() {
        None
    } else {
        Some(sha)
    }
}

fn format_implement_notes(
    start_sha: &str,
    report: &webagent::autoresearch::AutoResearchReport,
) -> String {
    let kept = report.iterations.iter().filter(|i| i.kept).count();
    let discarded = report.iterations.len().saturating_sub(kept);
    format!(
        "Start-SHA: `{start_sha}`\n\
         Branch: `{}`\n\
         Iterationen: {}\n\
         Keep: {kept}, Discard: {discarded}\n\
         End-Metrik: {}\n\
         Stop: {}\n",
        report.branch,
        report.iterations.len(),
        report.final_metric,
        report.stopped_reason,
    )
}

/// `webagent autoresearch-self` — dieselbe Kernfunktion wie die REPL, nur ohne
/// gehaltene Session: isolierte Profile vorbereiten, Fakten sammeln (oder aus
/// `--facts` laden), Konsens-Abstimmung, optional Top-1 via Autoresearch umsetzen.
#[allow(clippy::too_many_arguments)]
pub fn cmd_autoresearch_self(
    suggestions: usize,
    top: usize,
    consensus_rounds: usize,
    implement: bool,
    eval: &str,
    max_iterations: usize,
    brain: Option<&str>,
    headless: bool,
    facts_file: Option<String>,
) -> i32 {
    let targets = webagent::config::available_brain_ids();
    if targets.is_empty() {
        eprintln!("[self-research] keine Brains registriert.");
        return 2;
    }

    let run_id = webagent::now_run_stamp();
    let mut profiles = match prepare_profile_leases(&run_id, &targets) {
        Ok(profiles) => profiles,
        Err(error) => {
            eprintln!("[self-research] {error}");
            return 1;
        }
    };
    let profile_of = |brain: &str| -> Option<std::path::PathBuf> {
        profiles
            .iter()
            .find(|lease| lease.brain_id() == brain)
            .map(|lease| lease.profile_dir().to_path_buf())
    };

    let workdir = webagent::autoresearch::resolve_project_root()
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_else(|_| std::env::temp_dir()));

    // Fakten: --facts-Datei überschreibt, sonst aus dem Repo-Root sammeln.
    let facts = match facts_file {
        Some(path) => std::fs::read_to_string(&path).unwrap_or_else(|e| {
            eprintln!("[self-research] --facts {path} nicht lesbar ({e}) — nutze leere Fakten.");
            String::new()
        }),
        None => webagent::self_research::gather_facts(&workdir, 1200),
    };

    let mut report = webagent::self_research::run_self_research(
        &targets,
        &facts,
        suggestions,
        top,
        4,
        consensus_rounds,
        |b, p| webagent::repl::isolated_query(b, p, headless, profile_of(b)),
    );

    if let Err(error) = release_profile_leases(&mut profiles) {
        eprintln!("[self-research] {error}");
        return 1;
    }

    let wiki = webagent::wiki_memory::WikiMemory::new(
        webagent::config::data_dir().join("memory").join("wiki"),
    );
    let wiki_title = format!("self-research-{run_id}");
    let write_wiki = |report: &webagent::self_research::SelfResearchReport| {
        if report.catalog.is_empty() {
            return;
        }
        let body = webagent::self_research::format_report(report);
        match wiki.write_page(&wiki_title, &body) {
            Ok(slug) => println!("[self-research] Ergebnis abgelegt als [[{slug}]]."),
            Err(e) => eprintln!("[self-research] Wiki-Ablage fehlgeschlagen: {e}"),
        }
    };
    write_wiki(&report);

    let mut exit = if report.ranked.is_empty() { 1 } else { 0 };

    if implement {
        if report.ranked.is_empty() {
            eprintln!("[self-research] --implement: keine Rangliste — überspringe Autoresearch.");
        } else {
            let top1 = report.ranked[0].text.clone();
            let brain_id = brain
                .map(str::to_string)
                .or_else(|| report.consolidated_by.clone())
                .or_else(|| targets.first().cloned())
                .unwrap_or_else(|| "chatgpt".to_string());
            let start_sha = git_head_sha(&workdir).unwrap_or_else(|| "unknown".into());
            println!(
                "[self-research] --implement: Top-1 als Autoresearch-Ziel (brain={brain_id}, max_iterations={max_iterations})…"
            );
            let config = webagent::autoresearch::AutoResearchConfig {
                brain_id,
                goal: top1,
                eval_cmd: eval.to_string(),
                direction: webagent::autoresearch::Direction::HigherIsBetter,
                max_iterations: max_iterations.max(1),
                no_improve_abort: 3,
                headless,
                workdir: workdir.clone(),
                eval_timeout_secs: 300,
            };
            match webagent::autoresearch::run(config) {
                Ok(ar) => {
                    let notes = format_implement_notes(&start_sha, &ar);
                    println!(
                        "[self-research] Umsetzung fertig: branch={} stop={} final_metric={}",
                        ar.branch, ar.stopped_reason, ar.final_metric
                    );
                    report.implement_notes = Some(notes);
                    write_wiki(&report);
                }
                Err(e) => {
                    eprintln!("[self-research] Umsetzung fehlgeschlagen: {e}");
                    report.implement_notes =
                        Some(format!("Start-SHA: `{start_sha}`\nFehler: {e}\n"));
                    write_wiki(&report);
                    exit = 1;
                }
            }
        }
    }

    exit
}

/// `webagent design-vote` — Swarm entwirft ein TUI-Design, scheidet im
/// kick-vote aus, der Gewinner wird umgesetzt. Isolierte Profile wie beim
/// Benchmark; die Ausscheidungslogik steckt in `design_vote`/`knockout`.
pub fn cmd_design_vote(
    brains: String,
    topic: String,
    context: String,
    implement_brain: String,
    headless: bool,
) -> i32 {
    let targets: Vec<String> = if brains.trim().is_empty() {
        webagent::config::available_brain_ids()
    } else {
        brains
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    };
    if targets.len() < 2 {
        eprintln!(
            "[design-vote] mindestens 2 Brains noetig (haben {}).",
            targets.len()
        );
        return 2;
    }

    let run_id = webagent::now_run_stamp();
    let mut profiles = match prepare_profile_leases(&run_id, &targets) {
        Ok(profiles) => profiles,
        Err(error) => {
            eprintln!("[design-vote] {error}");
            return 1;
        }
    };
    let profile_of = |brain: &str| -> Option<std::path::PathBuf> {
        profiles
            .iter()
            .find(|lease| lease.brain_id() == brain)
            .map(|lease| lease.profile_dir().to_path_buf())
    };

    let config = webagent::design_vote::DesignVoteConfig {
        brains: targets,
        topic: topic.clone(),
        context,
        mode: webagent::design_vote::VoteMode::Design,
    };

    let report = webagent::design_vote::run_design_vote(
        &config,
        &|msg| println!("[design-vote] {msg}"),
        |b, p| webagent::repl::isolated_query(b, p, headless, profile_of(b)),
    );

    if let Err(error) = release_profile_leases(&mut profiles) {
        eprintln!("[design-vote] {error}");
        return 1;
    }

    println!("\n[design-vote] === Ergebnis ===");
    println!(
        "[design-vote] {} Entwuerfe gesammelt.",
        report.proposals.len()
    );
    let Some((author, design)) = report.winning_design() else {
        eprintln!("[design-vote] Kein Gewinner (zu wenige verwertbare Entwuerfe).");
        return 1;
    };
    println!("[design-vote] Gewinner: Entwurf von {author}\n");
    println!("{design}\n");

    let Some(approved) = report.approved_text() else {
        eprintln!("[design-vote] Kein einstimmig ratifizierter Endentwurf — keine automatische Umsetzung.");
        return 1;
    };

    if implement_brain.trim().is_empty() {
        println!("[design-vote] Kein --implement-brain gesetzt — nur abgestimmt.");
        return 0;
    }

    // Gewinner umsetzen — über denselben Controller-Pfad wie der Benchmark.
    println!("[design-vote] {implement_brain} setzt den Gewinner um …");
    let task = webagent::design_vote::build_implement_prompt(approved);
    let implement_run_id = format!("{run_id}_implement");
    let (_reg, dir, _id) = webagent::account_slots::resolve_active_profile(&implement_brain);
    let profile_result = if dir.is_dir() {
        webagent::config::prepare_swarm_profile_from(&implement_run_id, &implement_brain, &dir)
    } else {
        webagent::config::prepare_swarm_profile(&implement_run_id, &implement_brain)
    };
    let mut impl_lease = match profile_result {
        Ok(lease) => lease,
        Err(error) => {
            eprintln!(
                "[design-vote] profile preparation failed for run={implement_run_id} brain={implement_brain}: {error}"
            );
            return 1;
        }
    };
    let code = run_implement(
        &implement_brain,
        &task,
        headless,
        Some(impl_lease.profile_dir().to_path_buf()),
    );
    if let Err(error) = impl_lease.release() {
        eprintln!(
            "[design-vote] profile release failed for run={implement_run_id} brain={implement_brain}: {error}"
        );
        return 1;
    }
    code
}

/// Lässt EIN Brain eine Aufgabe über den Controller umsetzen (edit/write + Git).
#[cfg(feature = "webview")]
pub fn run_implement(
    brain_id: &str,
    task: &str,
    headless: bool,
    profile: Option<std::path::PathBuf>,
) -> i32 {
    use webagent::browser::WebBrainBackend;
    use webagent::controller::AgentController;
    use webagent::executor::PlatformShellExecutor;

    let backend = match WebBrainBackend::from_config(brain_id) {
        Ok(mut b) => {
            if let Some(p) = profile {
                b = b.with_profile_override(p);
            }
            b
        }
        Err(e) => {
            eprintln!("[design-vote] Backend {brain_id}: {e}");
            return 1;
        }
    };
    let mut controller = AgentController::with_data_dir(
        backend,
        PlatformShellExecutor::new(),
        30,
        webagent::config::data_dir(),
    );
    match controller.run(task, brain_id, None, headless) {
        Ok(meta) => {
            println!(
                "[design-vote] Umsetzung beendet: status={} cycles={}",
                meta.status, meta.cycles
            );
            if meta.status == "done" {
                0
            } else {
                1
            }
        }
        Err(e) => {
            eprintln!("[design-vote] Umsetzung fehlgeschlagen: {e}");
            1
        }
    }
}

#[cfg(not(feature = "webview"))]
pub fn run_implement(_b: &str, _t: &str, _h: bool, _p: Option<std::path::PathBuf>) -> i32 {
    eprintln!("[design-vote] webview-Feature nicht aktiv.");
    1
}

/// `webagent benchmark` — vote-driven Code-Kompetenz-Benchmark. Wie
/// `autoresearch-self` bereitet es isolierte Profile vor und speist Phase A mit
/// `repl::isolated_query`; Phase B baut/misst pro Brain über den Controller.
#[allow(clippy::too_many_arguments)]
pub fn cmd_benchmark(
    brains: Option<String>,
    rounds: usize,
    suggestions: usize,
    max_iterations: u32,
    no_harvest: bool,
    verbose: bool,
    parallel: usize,
    stall_limit: u32,
    max_handoffs: usize,
    lint_eval: String,
    build_eval: String,
    test_eval: String,
    workdir: Option<String>,
    headless: bool,
    loop_forever: bool,
) -> i32 {
    let targets: Vec<String> = match brains {
        Some(csv) => csv
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        None => webagent::config::available_brain_ids(),
    };
    if targets.is_empty() {
        eprintln!("[benchmark] keine Brains registriert.");
        return 2;
    }

    let workdir = match workdir {
        Some(p) => std::path::PathBuf::from(p),
        None => {
            webagent::autoresearch::resolve_project_root().unwrap_or_else(|_| std::env::temp_dir())
        }
    };

    let run_id = webagent::now_run_stamp();
    let mut profiles = match prepare_profile_leases(&run_id, &targets) {
        Ok(profiles) => profiles,
        Err(error) => {
            eprintln!("[benchmark] {error}");
            return 1;
        }
    };
    let profile_of = |brain: &str| -> Option<std::path::PathBuf> {
        profiles
            .iter()
            .find(|lease| lease.brain_id() == brain)
            .map(|lease| lease.profile_dir().to_path_buf())
    };

    let config = webagent::benchmark::BenchmarkConfig {
        brains: targets,
        rounds,
        suggestions,
        build_eval,
        test_eval,
        workdir,
        headless,
        max_iterations,
        harvest: !no_harvest,
        verbose,
        parallel,
        stall_limit,
        max_handoffs,
        lint_eval,
        vetoes: Vec::new(),
        loop_forever,
        work_package: None,
    };

    let result = webagent::bench_phase_b::run_benchmark(&config, |b, p| {
        webagent::repl::isolated_query(b, p, headless, profile_of(b))
    });

    if let Err(error) = release_profile_leases(&mut profiles) {
        eprintln!("[benchmark] {error}");
        return 1;
    }

    match result {
        Ok(report) => {
            if report.leaderboard.is_empty() {
                1
            } else {
                0
            }
        }
        Err(e) => {
            eprintln!("[benchmark] Fehler: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn research_preparation_error_is_surfaced_before_queries() {
        let targets = vec!["chatgpt".to_string()];
        let mut prepare_calls = 0;
        let result = prepare_profile_leases_with("research-run", &targets, |_, _| {
            prepare_calls += 1;
            Err(std::io::Error::other("injected preparation failure"))
        });

        let error = result.expect_err("preparation failure must abort research setup");
        assert_eq!(prepare_calls, 1);
        assert!(error.contains("run=research-run"));
        assert!(error.contains("brain=chatgpt"));
        assert!(error.contains("injected preparation failure"));
    }
}
