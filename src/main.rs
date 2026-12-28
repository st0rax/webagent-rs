//! WebAgent CLI-Einstiegspunkt mit clap-basierter Befehlsstruktur.

use clap::Parser;
use std::process;

mod cli;
mod commands;
use cli::{
    AskArgs, AutoresearchSelfArgs, BenchmarkArgs, BrainCommands, BrainsHealthArgs, CheckCommands,
    Cli, Commands, DesignVoteArgs, DevCommands, DiagnoseArgs, DoctorArgs, LoginAllArgs, LoginArgs,
    MaintenanceCheckArgs, MenuArgs, ModeArgs, ModelArgs, OobeArgs, ProbeArgs, RelayArgs, RunArgs,
    RunsReportArgs, SectionArgs, SelftestArgs, ShotArgs, ShowHideArgs, SurveyArgs, ToggleArgs,
    TuiArgs, VerifyArgs, WatchdogArgs,
};
use commands::ops::*;
use commands::research::*;
use commands::ui::*;

/// Stellt die Windows-Konsole auf UTF-8 (Codepage 65001).
///
/// Ohne das rendert die Konsole unsere Ausgabe in der ANSI-Codepage: der
/// Spinner, „—" und jeder Umlaut werden zu Zeichenmuell wie „ÖÇª"
/// (Beschwerde 2026-07-24). Fehler werden bewusst geschluckt — steht stdout
/// nicht an einer Konsole (Pipe, Datei, Dienst), gibt es nichts umzustellen
/// und der Start darf daran nicht scheitern.
#[cfg(all(windows, feature = "webview"))]
fn init_console_utf8() {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Console::{
        GetConsoleMode, SetConsoleCP, SetConsoleMode, SetConsoleOutputCP, CONSOLE_MODE,
        ENABLE_VIRTUAL_TERMINAL_PROCESSING,
    };
    const UTF8: u32 = 65001;
    unsafe {
        let _ = SetConsoleOutputCP(UTF8);
        let _ = SetConsoleCP(UTF8);
        // Ohne VT-Verarbeitung faellt crossterm auf die ALTE Konsolen-API
        // zurueck. Die kennt nur 16 Attribute — unsere Rgb-Palette (ACCENT,
        // MUTED und die Level-Farben) ist dort nicht darstellbar und landet
        // auf Default-Weiss: die TUI sah komplett monochrom aus, obwohl
        // tui_render 58 Farben setzt (beobachtet 2026-07-26).
        let handle = HANDLE(std::io::stdout().as_raw_handle());
        let mut mode = CONSOLE_MODE(0);
        if GetConsoleMode(handle, &mut mode).is_ok() {
            let _ = SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
        }
    }
}

#[cfg(not(all(windows, feature = "webview")))]
fn init_console_utf8() {}

fn run() -> i32 {
    // Muss vor der ersten Ausgabe laufen, sonst ist die erste Zeile Mojibake.
    init_console_utf8();
    // Die Anwendung liefert die Desktop-Fakten fuer die Transport-Schicht;
    // ohne Installation antwortet panel_sink mit dem leeren Fallback.
    let _ =
        webagent::panel_sink::install_panel_sink(Box::new(webagent::brain_grid::DesktopPanelSink));
    // T-1013: relay lives in the api crate and uses the core factory provider;
    // the concrete browser factory is installed once here for the process.
    let _ = webagent::backend_factory::install::<webagent::WebBackendFactory>();

    let cli = Cli::parse();
    // Local-only ist prozesslokal. Der Start-Guard muss deshalb vor jedem
    // Dispatch greifen, sonst wuerden `chat`, `repl`, `play` oder `api serve`
    // einen geerbten Remote-Container-Endpunkt ungeprueft uebernehmen.
    if let Err(error) = webagent::config::ensure_local_only_environment() {
        eprintln!("[local-only] {error}");
        return 2;
    }
    // Lokale Diagnose-/Registry-Befehle benÃ¶tigen weder persistierte
    // TUI-Einstellungen noch den Browser-Probe-Hook. Der frÃ¼he RÃ¼ckweg
    // hÃ¤lt ihre Zusage "kein Browser, kein Profil, kein Netz" ein.
    if matches!(
        &cli.command,
        Some(Commands::MaintenanceCheck(_) | Commands::Cloud { .. })
    ) {
        return dispatch(cli.command.expect("geprÃ¼fter lokaler Befehl fehlt"));
    }

    // Gespeicherte Einstellungen werden vor dem ersten regulÃ¤ren Ablauf
    // in die Umgebung gelegt; eine beim Start gesetzte Variable bleibt
    // unverÃ¤ndert. Ohne diesen Schritt wÃ¤re die Einstellungen-Ansicht
    // eine Attrappe.
    webagent::tui_config::apply_persisted();
    webagent::bin_hooks::set_probe_fn(cmd_probe);
    webagent::bin_hooks::set_phase_b_runner(|config, query| {
        webagent::bench_phase_b::run_benchmark(config, query)
    });
    // Kein Subcommand -> Launcher (Doppelklick). Web-UI bleibt `webagent ui`,
    // REPL `webagent repl`, Pool/Wand `webagent tui`.
    let command = cli.command.unwrap_or(Commands::Launcher { no_open: false });

    let exit_code = if matches!(
        command,
        Commands::MaintenanceCheck(_) | Commands::Cloud { .. }
    ) {
        dispatch(command)
    } else {
        webagent::config::ensure_stable_layout();
        let _ = webagent::config::ensure_data_dirs();
        let (session_kind, session_brain) = session_log_label(&command);
        let _ = webagent::session_log::ensure_started(session_kind, session_brain.as_deref());
        webagent::bench_events::install_panic_hook();
        let swept = webagent::config::sweep_stale_runtime_profiles();
        if swept > 0 {
            webagent::bench_events::eprint_line(&format!(
                "[cleanup] {} verwaiste Laufzeit-Profile entfernt",
                swept
            ));
        }
        // Wire comms.rs into CLI entry path (exercisable, not dead code)
        let comms = webagent::comms::CommsStore::default_store();
        let _ = comms.send(
            "webagent-rs",
            "self",
            "startup",
            "comms wired from main/CLI",
            None,
        );
        if cli.skip_startup_reconcile {
            println!("[runs] Startup-Reconcile übersprungen (--skip-startup-reconcile).");
        } else {
            let repaired = startup_reconcile_runs();
            if !repaired.is_empty() {
                eprintln!(
                    "[runs] {} verwaiste Run-Statuswerte repariert.",
                    repaired.len()
                );
            }
        }
        dispatch(command)
    };

    exit_code
}

/// Dateiname-Teile fürs Session-Log: Befehl + optionales Brain.
fn session_log_label(command: &Commands) -> (&'static str, Option<String>) {
    match command {
        Commands::Chat { brain, .. } => ("chat", Some(brain.clone())),
        Commands::Repl { brain, .. } => ("repl", Some(brain.clone())),
        Commands::Play { brain, .. } => ("play", Some(brain.clone())),
        Commands::Launcher { .. } => ("launcher", None),
        Commands::Login(a) => ("login", Some(a.brain.clone())),
        Commands::LoginAll(_) => ("login-all", None),
        Commands::LoginWorker { brain, .. } => ("login-worker", Some(brain.clone())),
        Commands::Diagnose(a) => ("diagnose", Some(a.brain.clone())),
        Commands::Ask(a) => ("ask", Some(a.session.brain.clone())),
        Commands::Run(a) => ("run", Some(a.session.brain.clone())),
        Commands::Relay(a) => ("relay", Some(a.session.brain.clone())),
        Commands::Serve(a) => ("api-serve", Some(a.brain.clone())),
        Commands::Api {
            command: cli::ApiCommands::Serve(a),
        } => ("api-serve", Some(a.brain.clone())),
        Commands::Ui { brain, .. } => ("ui", Some(brain.clone())),
        _ => ("cli", None),
    }
}

fn dispatch(command: Commands) -> i32 {
    match command {
        Commands::Run(RunArgs {
            session,
            task,
            auto,
            claim,
        }) => cmd_run(
            &session.brain,
            &task,
            auto.resume.as_deref(),
            session.headless,
            auto.max_cycles,
            auto.no_memory,
            claim.complete_task.as_deref(),
            claim.proof_path.as_deref(),
            claim.acquire_task.as_deref(),
            claim.completion_receipt.as_deref(),
        ),

        Commands::Ask(AskArgs {
            session,
            task,
            auto,
            chat,
            run,
            chat_turn,
        }) => cmd_ask(
            &task,
            &session.brain,
            auto,
            chat,
            run.resume.as_deref(),
            session.headless,
            run.max_cycles,
            run.no_memory,
            chat_turn.json,
            chat_turn.timeout,
            chat_turn.model.as_deref(),
            chat_turn.message_file.as_deref(),
        ),

        Commands::Login(args) => dispatch_login(args),
        Commands::LoginAll(args) => dispatch_login_all(args),

        Commands::LoginWorker {
            brain,
            timeout,
            force,
        } => {
            let dest = std::env::var("WEBAGENT_LOGIN_WORKER_RESULT")
                .map(std::path::PathBuf::from)
                .ok();
            webagent::login::run_login_worker(&brain, timeout, force, dest.as_deref())
        }

        Commands::Show(args) => dispatch_show(args),
        Commands::Hide(args) => dispatch_hide(args),

        Commands::Diagnose(args) => dispatch_diagnose(args),

        Commands::Chat {
            brain,
            headless,
            dry_run,
            no_tools,
        } => webagent::chat_tui::run_chat(&brain, headless, dry_run, !no_tools),

        Commands::Repl { brain, headless } => webagent::repl::run_repl(&brain, headless),

        Commands::Play { brain, headless } => webagent::repl::run_play(&brain, headless),

        Commands::Doctor(args) => dispatch_doctor(args),
        Commands::Verify(args) => dispatch_verify(args),

        Commands::Count {
            brain,
            count,
            headless,
        } => cmd_count(
            if brain.is_empty() { None } else { Some(brain) },
            count,
            headless,
        ),

        Commands::Watchdog(args) => dispatch_watchdog(args),
        Commands::BrainsHealth(args) => dispatch_brains_health(args),
        Commands::Canary => cmd_canary(),
        Commands::Selftest(args) => dispatch_selftest(args),

        Commands::Section(args) => dispatch_section(args),
        Commands::Mode(args) => dispatch_mode(args),
        Commands::Menu(args) => dispatch_menu(args),
        Commands::Toggle(args) => dispatch_toggle(args),

        Commands::Wall {
            interval,
            once,
            brain,
        } => cmd_wall(interval, once, &brain),

        Commands::Model(args) => dispatch_model(args),
        Commands::Shot(args) => dispatch_shot(args),
        Commands::Survey(args) => dispatch_survey(args),
        Commands::Probe(args) => dispatch_probe(args),

        Commands::Quests { json } => cmd_quests(json),

        Commands::MeasureLimits {
            brains,
            headless,
            force,
            start,
            ceiling,
            tolerance,
        } => cmd_measure_limits(&brains, headless, force, start, ceiling, tolerance),

        Commands::Relay(RelayArgs {
            session,
            message,
            chat_turn,
            conversation,
        }) => cmd_relay(RelayOptions {
            brain: &session.brain,
            message: &message,
            message_file: chat_turn.message_file.as_deref(),
            headless: session.headless,
            timeout: chat_turn.timeout,
            json: chat_turn.json,
            model: chat_turn.model.as_deref(),
            conversation_url: conversation.conversation_url.as_deref(),
            resume_last: conversation.resume_last,
            resume_lax: conversation.resume_lax,
        }),

        Commands::Swarm {
            message,
            headless,
            timeout,
            brains,
            json,
        } => cmd_swarm(&message, headless, timeout, &brains, json),

        Commands::Bot2BotWorker {
            brain,
            once,
            poll_secs,
            max_cycles,
            headless,
        } => webagent::bot2bot_worker::run_bot2bot_worker(
            &brain, poll_secs, once, max_cycles, headless,
        ),

        Commands::Workers {
            active,
            brains,
            poll_secs,
            headless,
        } => webagent::worker_pool::run_worker_pool(active, &brains, poll_secs, headless),

        Commands::Launcher { no_open } => cmd_launcher(no_open),

        Commands::Ui {
            bind,
            port,
            no_open,
            api,
            api_key_env,
            brain,
            timeout_secs,
            headless,
            auto_tool_choice_required,
        } => cmd_ui(UiLaunch {
            bind,
            port,
            no_open,
            api,
            api_key_env,
            brain,
            timeout_secs,
            headless,
            auto_tool_choice_required,
        }),

        Commands::Tui(args) => dispatch_tui(args),

        Commands::Oobe(args) => dispatch_oobe(args),

        Commands::Autoresearch(args) => cmd_autoresearch(args),

        Commands::AutoresearchSelf(args) => dispatch_autoresearch_self(args),

        Commands::Benchmark(args) => dispatch_benchmark(args),

        Commands::DesignVote(args) => dispatch_design_vote(args),

        Commands::RunsReport(args) => dispatch_runs_report(args),
        Commands::MaintenanceCheck(args) => dispatch_maintenance_check(args),

        Commands::Goal { command } => cmd_goal(command),
        Commands::Plan { command } => cmd_plan(command),
        Commands::Api { command } => cmd_api(command),
        Commands::Serve(args) => cmd_api(cli::ApiCommands::Serve(args)),
        Commands::Cloud { command } => cmd_cloud(command),
        Commands::SyncMaster => cmd_sync_master(),

        Commands::Check { command } => dispatch_check(command),
        Commands::Brain { command } => dispatch_brain(command),
        Commands::Dev { command } => dispatch_dev(command),
    }
}

fn dispatch_check(command: CheckCommands) -> i32 {
    match command {
        CheckCommands::Diagnose(args) => dispatch_diagnose(args),
        CheckCommands::Doctor(args) => dispatch_doctor(args),
        CheckCommands::Watchdog(args) => dispatch_watchdog(args),
        CheckCommands::BrainsHealth(args) => dispatch_brains_health(args),
        CheckCommands::Canary => cmd_canary(),
        CheckCommands::Selftest(args) => dispatch_selftest(args),
        CheckCommands::MaintenanceCheck(args) => dispatch_maintenance_check(args),
        CheckCommands::RunsReport(args) => dispatch_runs_report(args),
        CheckCommands::Verify(args) => dispatch_verify(args),
    }
}

fn dispatch_brain(command: BrainCommands) -> i32 {
    match command {
        BrainCommands::Login(args) => dispatch_login(args),
        BrainCommands::LoginAll(args) => dispatch_login_all(args),
        BrainCommands::Show(args) => dispatch_show(args),
        BrainCommands::Hide(args) => dispatch_hide(args),
        BrainCommands::Oobe(args) => dispatch_oobe(args),
        BrainCommands::SyncMaster => cmd_sync_master(),
        BrainCommands::Probe(args) => dispatch_probe(args),
        BrainCommands::Survey(args) => dispatch_survey(args),
        BrainCommands::Section(args) => dispatch_section(args),
        BrainCommands::Mode(args) => dispatch_mode(args),
        BrainCommands::Menu(args) => dispatch_menu(args),
        BrainCommands::Toggle(args) => dispatch_toggle(args),
        BrainCommands::Shot(args) => dispatch_shot(args),
        BrainCommands::Model(args) => dispatch_model(args),
    }
}

fn dispatch_tui(args: TuiArgs) -> i32 {
    webagent::tui::run_tui(
        args.active,
        &args.brains,
        args.poll_secs,
        args.headless,
        args.run_secs,
        args.benchmark.as_deref(),
        args.view.as_deref(),
        args.force_tui,
    )
}

fn dispatch_benchmark(args: BenchmarkArgs) -> i32 {
    cmd_benchmark(
        args.brains,
        args.rounds,
        args.suggestions,
        args.max_iterations,
        args.no_harvest,
        args.verbose,
        args.parallel,
        args.stall_limit,
        args.max_handoffs,
        args.lint_eval,
        args.build_eval,
        args.test_eval,
        args.workdir,
        args.headless,
        args.loop_forever,
    )
}

fn dispatch_dev(command: DevCommands) -> i32 {
    match command {
        DevCommands::Autoresearch(args) => cmd_autoresearch(args),
        DevCommands::AutoresearchSelf(args) => dispatch_autoresearch_self(args),
        DevCommands::DesignVote(args) => dispatch_design_vote(args),
        DevCommands::Tui(args) => dispatch_tui(args),
        DevCommands::Benchmark(args) => dispatch_benchmark(args),
        DevCommands::Goal { command } => cmd_goal(command),
        DevCommands::Plan { command } => cmd_plan(command),
        DevCommands::Cloud { command } => cmd_cloud(command),
    }
}

fn dispatch_diagnose(args: DiagnoseArgs) -> i32 {
    cmd_diagnose(
        &args.brain,
        args.headless,
        args.timeout_secs,
        args.send_probe,
        &args.probe_prompt,
        args.conversation_url.as_deref(),
        args.json,
    )
}

fn dispatch_doctor(args: DoctorArgs) -> i32 {
    cmd_doctor(
        if args.brain.is_empty() {
            None
        } else {
            Some(args.brain)
        },
        args.json,
    )
}

fn dispatch_verify(args: VerifyArgs) -> i32 {
    cmd_verify(
        if args.brain.is_empty() {
            None
        } else {
            Some(args.brain)
        },
        args.cap,
        args.headless,
    )
}

fn dispatch_watchdog(args: WatchdogArgs) -> i32 {
    cmd_watchdog(
        args.bot2bot_root,
        args.profile_dir,
        args.runs_dir,
        args.repair,
        args.json,
    )
}

fn dispatch_brains_health(args: BrainsHealthArgs) -> i32 {
    webagent::brains_health::run_brains_health(args.allow_empty_profile)
}

fn dispatch_selftest(args: SelftestArgs) -> i32 {
    cmd_selftest(args.live, args.json)
}

fn dispatch_runs_report(args: RunsReportArgs) -> i32 {
    let dir = webagent::config::data_dir().join("runs");
    let runs = webagent::runs_report::recent_runs(&dir, args.limit);
    if runs.is_empty() {
        println!("Keine Laeufe unter {}", dir.display());
        return 0;
    }
    print!("{}", webagent::runs_report::format_report(&runs));
    0
}

fn dispatch_maintenance_check(args: MaintenanceCheckArgs) -> i32 {
    cmd_maintenance_check(args.json, args.pytest, args.pytest_timeout)
}

fn dispatch_design_vote(args: DesignVoteArgs) -> i32 {
    cmd_design_vote(
        args.brains,
        args.topic,
        args.context,
        args.implement_brain,
        args.headless,
    )
}

fn dispatch_section(args: SectionArgs) -> i32 {
    cmd_section(&args.brain, &args.key, args.headless)
}

fn dispatch_mode(args: ModeArgs) -> i32 {
    cmd_mode(&args.brain, &args.set, &args.options, args.headless)
}

fn dispatch_menu(args: MenuArgs) -> i32 {
    cmd_menu(
        &args.brain,
        &args.key,
        &args.options,
        args.set.as_deref(),
        args.headless,
    )
}

fn dispatch_toggle(args: ToggleArgs) -> i32 {
    cmd_toggle(&args.brain, &args.option, args.headless)
}

fn dispatch_model(args: ModelArgs) -> i32 {
    cmd_model(&args.brain, args.set.as_deref(), args.headless)
}

fn dispatch_shot(args: ShotArgs) -> i32 {
    cmd_shot(
        args.brain.as_deref(),
        args.out.as_deref(),
        args.open.as_deref(),
        args.headless,
    )
}

fn dispatch_survey(args: SurveyArgs) -> i32 {
    cmd_survey(
        args.brain.as_deref(),
        args.write,
        args.headless,
        args.dump,
        args.open.as_deref(),
    )
}

fn dispatch_probe(args: ProbeArgs) -> i32 {
    cmd_probe(
        args.url.as_deref(),
        args.brain_id.as_deref(),
        args.brain.as_deref(),
        args.write,
        args.verify,
        args.open.as_deref(),
        args.dump,
        args.dump_text,
        args.generating,
        args.stop_diff,
        args.headless,
    )
}

fn dispatch_login(args: LoginArgs) -> i32 {
    cmd_login(
        &args.brain,
        args.timeout,
        args.force,
        args.auto,
        args.profile_dir.as_deref(),
        args.account.as_deref(),
    )
}

fn dispatch_login_all(args: LoginAllArgs) -> i32 {
    cmd_login_all(args.timeout, args.force, args.parallel)
}

fn dispatch_show(args: ShowHideArgs) -> i32 {
    cmd_show(&args.brain, args.port)
}

fn dispatch_hide(args: ShowHideArgs) -> i32 {
    cmd_hide(&args.brain, args.port)
}

fn dispatch_oobe(args: OobeArgs) -> i32 {
    cmd_oobe(&args.brains, args.skip_login, args.yes)
}

fn dispatch_autoresearch_self(args: AutoresearchSelfArgs) -> i32 {
    cmd_autoresearch_self(
        args.suggestions,
        args.top,
        args.consensus_rounds,
        args.implement,
        &args.eval,
        args.max_iterations,
        args.brain.as_deref(),
        args.headless,
        args.facts,
    )
}

fn print_goal_plan_result(result: Result<String, String>) -> i32 {
    match result {
        Ok(text) => {
            print!("{text}");
            0
        }
        Err(error) => {
            eprintln!("Plan-/Ziel-Fehler: {error}");
            2
        }
    }
}

fn cmd_cloud(command: cli::CloudCommands) -> i32 {
    use webagent::free_cloud_chat::{
        decide_route, default_registry, search_registry, stream_deterministic_mock,
        verification_basis, ModelProfile,
    };

    fn profile(value: &str) -> Result<ModelProfile, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(ModelProfile::Auto),
            "fast" | "schnell" => Ok(ModelProfile::Fast),
            "german" | "deutsch" => Ok(ModelProfile::German),
            "reasoning" | "code" | "reasoning-code" | "reasoning_code" => {
                Ok(ModelProfile::ReasoningCode)
            }
            "creative" | "kreativ" => Ok(ModelProfile::Creative),
            "privacy" | "datensparsam" => Ok(ModelProfile::Privacy),
            "custom" => Ok(ModelProfile::Custom),
            other => Err(format!(
                "Unbekanntes Profil '{other}'. Erlaubt: auto, schnell, deutsch, reasoning-code, kreativ, datensparsam, custom."
            )),
        }
    }

    let registry = default_registry();
    let result = match command {
        cli::CloudCommands::List => Ok(serde_json::json!({
            "schema_version": webagent::free_cloud_chat::REGISTRY_SCHEMA_VERSION,
            "free_only_default": true,
            "models": registry,
            // T-971: indexgleich zu `models`; VerifiedFree ist ein Registry-
            // Status mit datiertem Beleg, kein capability_proof-Eintrag.
            "verification": registry.iter().map(verification_basis).collect::<Vec<_>>(),
        })),
        cli::CloudCommands::Search {
            profile: requested_profile,
            query,
            allow_credits,
        } => profile(&requested_profile).map(|selected_profile| {
            serde_json::json!({
                "profile": selected_profile.label(),
                "query": query,
                "free_only": !allow_credits,
                "results": search_registry(&registry, selected_profile, &query, !allow_credits),
            })
        }),
        cli::CloudCommands::Decide {
            model_id,
            allow_credits,
        } => registry
            .iter()
            .find(|model| model.model_id == model_id)
            .map(|model| {
                Ok(serde_json::json!({
                    "free_only": !allow_credits,
                    "decision": decide_route(model, !allow_credits),
                    "verification": verification_basis(model),
                }))
            })
            .unwrap_or_else(|| Err(format!("Unbekannte Registry-ID '{model_id}'."))),
        cli::CloudCommands::MockStream { prompt } => stream_deterministic_mock(&prompt)
            .map(|events| {
                serde_json::json!({
                    "adapter": "deterministic_local_mock",
                    "network_access": false,
                    "events": events,
                })
            })
            .map_err(|error| error.to_string()),
        cli::CloudCommands::WebViewStream {
            brain,
            prompt,
            headless,
            net_trace,
        } => {
            use webagent::free_cloud_chat::{
                webview_oauth_model, BrowserInferenceWebViewTransport, TextStreamAdapter,
                TextStreamRequest, WEBVIEW_OAUTH_ADAPTER,
            };
            use webagent::network_observation as net;

            // Der Opt-in muss vor dem Start des WebView-Threads gesetzt werden.
            if net_trace {
                std::env::set_var(net::OBSERVE_ENV, "1");
                net::reset();
            }
            let adapter = webagent::free_cloud_chat::WebViewSessionAdapter::new(
                BrowserInferenceWebViewTransport::new(headless, None),
                &brain,
            );
            let outcome = adapter.stream(&TextStreamRequest {
                model: webview_oauth_model(),
                prompt,
                free_only: true,
            });

            // Netzwerkbeleg wird auch bei einem Fehlschlag ausgegeben: genau
            // dann trennt er Füllfehler (kein Request) von Antwortfehler
            // (Request ohne Antwort).
            let network_value = |log: net::NetworkLog| {
                serde_json::json!({
                    "verdict": log.verdict(),
                    "events": log,
                    "note": "Nur lesende CDP-Sensoren (Network.enable). URLs auf scheme://host redaktiert.",
                })
            };
            match outcome {
                Ok(events) => {
                    let mut value = serde_json::json!({
                        "adapter": WEBVIEW_OAUTH_ADAPTER,
                        "brain": brain,
                        "oauth_session": true,
                        "api_key": false,
                        "events": events,
                    });
                    if net_trace {
                        value["network"] = network_value(net::snapshot());
                    }
                    Ok(value)
                }
                Err(error) if net_trace => Ok(serde_json::json!({
                    "adapter": WEBVIEW_OAUTH_ADAPTER,
                    "brain": brain,
                    "ok": false,
                    "error": error.to_string(),
                    "network": network_value(net::snapshot()),
                })),
                Err(error) => Err(error.to_string()),
            }
        }
    };

    match result {
        Ok(value) => match serde_json::to_string_pretty(&value) {
            Ok(text) => {
                println!("{text}");
                0
            }
            Err(error) => {
                eprintln!("[cloud] JSON-Ausgabe fehlgeschlagen: {error}");
                2
            }
        },
        Err(error) => {
            eprintln!("[cloud] {error}");
            2
        }
    }
}
struct UiLaunch {
    bind: String,
    port: u16,
    no_open: bool,
    api: bool,
    api_key_env: String,
    brain: String,
    timeout_secs: Option<f64>,
    headless: bool,
    auto_tool_choice_required: bool,
}

fn warn_legacy_port(port: u16) {
    if port == 8787 {
        eprintln!(
            "[cli] Hinweis: Port 8787 ist historisch; Standard ist {} (ein Listener, zwei Rollen).",
            webagent::web_ui::DEFAULT_PORT
        );
    }
}

fn cmd_launcher(no_open: bool) -> i32 {
    // FreeConsole erst nach Browser-Open (in launcher::serve), sonst bleiben
    // Startfehler bei Doppelklick unsichtbar.
    match webagent::launcher::serve(!no_open) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("[launcher] {error}");
            1
        }
    }
}

fn cmd_ui(launch: UiLaunch) -> i32 {
    warn_legacy_port(launch.port);
    let ip: std::net::IpAddr = match launch.bind.parse::<std::net::IpAddr>() {
        Ok(ip) if ip.is_loopback() => ip,
        Ok(_) => {
            eprintln!("[ui] Sicherheitsgrenze: --bind muss eine Loopback-Adresse sein.");
            return 2;
        }
        Err(error) => {
            eprintln!("[ui] Ungueltige Bind-Adresse {}: {error}", launch.bind);
            return 2;
        }
    };
    let addr = std::net::SocketAddr::new(ip, launch.port);
    let api_bridge = if launch.api {
        let api_key = match std::env::var(&launch.api_key_env) {
            Ok(value) if !value.trim().is_empty() => value,
            _ => {
                eprintln!(
                    "[api] Token fehlt: setze die Umgebungsvariable {}.",
                    launch.api_key_env
                );
                return 2;
            }
        };
        if launch.timeout_secs.is_some_and(|timeout| timeout <= 0.0) {
            eprintln!("[api] --timeout-secs muss groesser als 0 sein.");
            return 2;
        }
        // T-961: expliziter Betreiber-Schalter (CLI oder Prozess-Umgebung).
        // Default aus: das Erzwingen von Werkzeugaufrufen nimmt dem Modell die
        // Moeglichkeit, einen Werkzeugloop mit einer Textantwort abzuschliessen.
        let auto_tool_choice_required = launch.auto_tool_choice_required
            || std::env::var("WEBAGENT_AUTO_TOOL_CHOICE_REQUIRED").is_ok_and(|v| v == "1");
        if auto_tool_choice_required {
            eprintln!(
                "[api] auto_tool_choice_required aktiv (T-961): auto wird zu required eskaliert."
            );
        }
        Some(webagent::api_bridge::BridgeConfig {
            bind: addr,
            brain: launch.brain,
            timeout_secs: launch.timeout_secs,
            headless: launch.headless,
            api_key,
            fake_reply: None,
            auto_tool_choice_required,
        })
    } else {
        None
    };
    let config = webagent::web_ui::UiConfig {
        bind: addr,
        open_browser: !launch.no_open,
        api_bridge,
    };
    match webagent::web_ui::serve(config) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("[ui] {error}");
            1
        }
    }
}

fn cmd_api(command: cli::ApiCommands) -> i32 {
    match command {
        cli::ApiCommands::Serve(cli::ApiServeArgs {
            bind,
            port,
            brain,
            timeout_secs,
            headless,
            debug,
            api_key_env,
            auto_tool_choice_required,
        }) => {
            // Ein Listener, zwei Rollen: `api serve` / `serve` = `ui --api --no-open`.
            if debug {
                eprintln!(
                    "[cli] Warnung: --debug ist veraltet; fuer sichtbare Fenster --headless weglassen."
                );
            }
            cmd_ui(UiLaunch {
                bind,
                port,
                no_open: true,
                api: true,
                api_key_env,
                brain,
                timeout_secs,
                headless: headless || !debug,
                auto_tool_choice_required,
            })
        }
    }
}

fn cmd_goal(command: cli::GoalCommands) -> i32 {
    let data_dir = webagent::config::data_dir();
    match command {
        cli::GoalCommands::Create {
            objective,
            acceptance,
            scope,
        } => print_goal_plan_result(
            webagent::goal_plan::create_goal(&data_dir, objective, acceptance, scope)
                .and_then(|goal| webagent::goal_plan::render_json(&goal)),
        ),
        cli::GoalCommands::Get { json: _ } => print_goal_plan_result(
            webagent::goal_plan::active_goal(&data_dir).and_then(|goal| {
                let value = goal.map_or(serde_json::Value::Null, |goal| {
                    serde_json::to_value(goal).unwrap_or(serde_json::Value::Null)
                });
                webagent::goal_plan::render_json(&value)
            }),
        ),
        cli::GoalCommands::Complete {
            evidence,
            reviewer,
            verdict,
        } => print_goal_plan_result(
            webagent::goal_plan::complete_goal(&data_dir, evidence, reviewer, verdict)
                .and_then(|goal| webagent::goal_plan::render_json(&goal)),
        ),
        cli::GoalCommands::Abandon { reason } => print_goal_plan_result(
            webagent::goal_plan::abandon_goal(&data_dir, reason)
                .and_then(|goal| webagent::goal_plan::render_json(&goal)),
        ),
    }
}

fn cmd_plan(command: cli::PlanCommands) -> i32 {
    let data_dir = webagent::config::data_dir();
    match command {
        cli::PlanCommands::Create { title, item } => print_goal_plan_result(
            webagent::goal_plan::create_plan(&data_dir, title, item)
                .and_then(|plan| webagent::goal_plan::render_json(&plan)),
        ),
        cli::PlanCommands::Get { json: _ } => print_goal_plan_result(
            webagent::goal_plan::active_plan(&data_dir).and_then(|plan| {
                let value = plan.map_or(serde_json::Value::Null, |plan| {
                    serde_json::to_value(plan).unwrap_or(serde_json::Value::Null)
                });
                webagent::goal_plan::render_json(&value)
            }),
        ),
        cli::PlanCommands::Done { id } => print_goal_plan_result(
            webagent::goal_plan::complete_plan_item(&data_dir, id)
                .and_then(|plan| webagent::goal_plan::render_json(&plan)),
        ),
    }
}

/// `process::exit` lässt Statics/Globals nicht fallen: den Browserpool vorher
/// explizit schließen, damit WebView2-Threads und Master-Write-back enden.
fn shutdown_browser_pool() {
    let mut pool = webagent_transport::browser_pool::BrowserPool::global()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    pool.shutdown();
}

#[cfg(all(windows, feature = "webview"))]
fn main() {
    let exit_code = run();
    shutdown_browser_pool();
    process::exit(exit_code);
}

#[cfg(not(all(windows, feature = "webview")))]
fn main() {
    let exit_code = match std::thread::Builder::new()
        .name("webagent-main".to_string())
        .stack_size(64 * 1024 * 1024)
        .spawn(run)
    {
        Ok(handle) => handle.join().unwrap_or_else(|_| {
            eprintln!("[startup] WebAgent-Hauptthread ist unerwartet abgebrochen.");
            70
        }),
        Err(error) => {
            eprintln!("[startup] GroÃŸer WebAgent-Hauptthread konnte nicht starten: {error}");
            70
        }
    };
    shutdown_browser_pool();
    process::exit(exit_code);
}
