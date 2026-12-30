//! Betrieb und Diagnose: Canary, Relay, Swarm, OOBE, Runs, Login, Doctor,
//! Watchdog, Wartungspruefung.

use std::collections::HashMap;
use webagent::run_store::{RunMeta, RunStore};
use webagent::transcript::Transcript;

/// Startup-Helfer: stale Runs reparieren (Python `main()` vor jedem Command
/// ausser maintenance-check).
pub fn startup_reconcile_runs() -> Vec<String> {
    let runs_dir = webagent::config::runs_dir();
    let store = RunStore::new(runs_dir.clone(), runs_dir.join("logs"));
    store.reconcile_stale_runs(600.0)
}

/// Manueller Rettungsweg `webagent sync-master`: spielt die neueste
/// Laufzeit-Kopie (`profiles/encapsulated/pool_*`) ins Master-Profil zurueck.
///
/// `write_back_session_to_master` haengt an `RUNTIME_POOL_PROFILE`, einem
/// prozess-lokalen OnceLock — in einem frischen CLI-Prozess ist der leer und
/// die Funktion tut nichts. Dieser Befehl findet die Kopie stattdessen auf der
/// Platte, waehlt die juengste mit Login-Artefakten und kopiert sparsam ins
/// Master (gleiche Schutzbedingung wie der Automatismus).
pub fn cmd_sync_master() -> i32 {
    use webagent::config::write_back_dir_to_master;
    let base = webagent::config::profiles_dir().join("encapsulated");
    let mut pools: Vec<std::path::PathBuf> = match std::fs::read_dir(&base) {
        Ok(entries) => entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && p.file_name()
                        .map(|n| n.to_string_lossy().starts_with("pool_"))
                        .unwrap_or(false)
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    if pools.is_empty() {
        println!(
            "[sync-master] keine Laufzeit-Kopien unter {}",
            base.display()
        );
        return 2;
    }
    // Juengste zuerst: die mtime der Kopie ist der letzte Browser-Schreibzugriff.
    pools.sort_by_key(|p| {
        std::fs::metadata(p)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
    });
    pools.reverse();
    for dir in pools {
        match write_back_dir_to_master(&dir) {
            Ok(()) => {
                println!(
                    "[sync-master] {} -> Master kopiert",
                    dir.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| dir.display().to_string())
                );
                return 0;
            }
            Err(e) => eprintln!("[sync-master] {}: {e}", dir.display()),
        }
    }
    println!("[sync-master] keine Laufzeit-Kopie mit Login-Artefakten gefunden");
    1
}

pub fn cmd_canary() -> i32 {
    let results = webagent::canary::run_canary();
    if results.is_empty() {
        println!("[canary] keine Brains registriert");
        return 2;
    }
    println!("[canary] {} Brains:", results.len());
    let mut fail = 0u32;
    for r in &results {
        let status = if r.ok { "ok" } else { "FAIL" };
        if !r.ok {
            fail += 1;
        }
        println!(
            "  {:<10} {status:<4}  latency_ms={}  reason={}",
            r.brain_id, r.latency_ms, r.reason
        );
    }
    if fail > 0 {
        println!("[canary] {fail}/{} failed", results.len());
        1
    } else {
        println!("[canary] all ok");
        0
    }
}

/// Kombinierter Selftest aus bestehenden commands – kein zweiter Beleg-Gate.
///
/// Im JSON-Modus gibt es genau EIN Dokument auf stdout: die stillen Kerne
/// liefern die Werte, `cmd_doctor`/`cmd_canary`/`cmd_verify` bleiben als
/// druckende Wrapper fuer den Menschenmodus erhalten.
pub fn cmd_selftest(live: bool, json: bool) -> i32 {
    if json {
        let brains_config = webagent::config::brains();
        let runs_dir = webagent::config::runs_dir().to_string_lossy().to_string();
        let report =
            webagent::doctor::run_doctor(None, Some(&brains_config), &runs_dir, None, None);
        let doctor_exit = if report.ok() { 0 } else { 2 };
        let doctor_value = serde_json::json!({
            "ok": report.ok(),
            "timestamp": report.timestamp,
            "healthy": report.healthy_brain_ids(),
            "unhealthy": report.unhealthy_brain_ids(),
            "brains": report.brains.iter().map(|(id, check)| {
                (id, serde_json::json!({
                    "healthy": check.healthy(),
                    "selectors_ok": check.selectors_ok,
                    "selectors_path": check.selectors_path,
                    "selectors_mtime": check.selectors_mtime,
                    "profile_exists": check.profile_exists,
                    "profile_dir": check.profile_dir,
                    "profile_lock_files": check.profile_lock_files,
                    "last_done_run": check.last_done_run,
                    "last_done_run_age_hours": check.last_done_run_age_hours,
                    "login_state": check.login_state,
                    "recovery_hint": check.recovery_hint,
                }))
            }).collect::<HashMap<_, _>>(),
        });

        let canary_results = webagent::canary::run_canary();
        let canary_failed = canary_results.iter().filter(|r| !r.ok).count();
        let canary_exit = if canary_results.is_empty() {
            2
        } else if canary_failed > 0 {
            1
        } else {
            0
        };
        let canary_value = serde_json::json!({
            "brains": canary_results.iter().map(|r| serde_json::json!({
                "brain_id": r.brain_id,
                "ok": r.ok,
                "latency_ms": r.latency_ms,
                "reason": r.reason,
            })).collect::<Vec<_>>(),
            "failed": canary_failed,
        });

        let mut verify_value = serde_json::json!({
            "skipped": true, "measured": 0, "unreachable": 0
        });
        let mut verify_exit = 0;
        if live {
            let (exit, measured, unreachable) = cmd_verify_inner(None, Vec::new(), true, true);
            verify_exit = exit;
            verify_value = serde_json::json!({
                "skipped": false, "measured": measured, "unreachable": unreachable
            });
        }

        let failures = doctor_exit + canary_exit + verify_exit;
        let obj = serde_json::json!({
            "ok": failures == 0,
            "doctor": doctor_value,
            "canary": canary_value,
            "verify": verify_value,
            "failures": failures,
        });
        println!("{}", serde_json::to_string(&obj).unwrap());
        return if failures == 0 { 0 } else { 1 };
    }

    let mut failures = 0;
    failures += cmd_doctor(None, false);
    failures += cmd_canary();
    if live {
        failures += cmd_verify(None, Vec::new(), true);
    }
    if failures == 0 {
        println!("SELFTEST_OK");
        0
    } else {
        eprintln!("[selftest] {failures} Fehler");
        1
    }
}

/// Zaehl-Spiel: Brains zaehlen abwechselnd bis `count`, Traces als JSON.
pub fn cmd_count(brains: Option<Vec<String>>, count: u32, headless: bool) -> i32 {
    let ids: Vec<String> = match brains {
        Some(b) => b,
        None => webagent::config::available_brain_ids(),
    };
    webagent::counting::counting_game(&ids, headless, count)
}

/// Ein Brain-Ergebnis fuer `--json` (relay + swarm).
#[derive(Debug, Clone, serde::Serialize)]
pub struct BrainIoResult {
    brain: String,
    ok: bool,
    answer: String,
    latency_ms: u64,
    reason: String,
}

pub fn brain_io_json(r: &BrainIoResult) -> String {
    serde_json::to_string(r).unwrap_or_else(|_| {
        format!(
            r#"{{"brain":"{}","ok":false,"answer":"","latency_ms":0,"reason":"json_serialize_failed"}}"#,
            r.brain
        )
    })
}

/// Misst je Brain, wie lange eine Eingabe sein darf, und schreibt das Ergebnis
/// nach `<data>/brain_limits.json`.
///
/// Erst verdoppeln bis zur ersten Ablehnung, dann zwischen letztem
/// angenommenen und erstem abgelehnten Wert schachteln. Die frueher genutzte
/// feste Leiter endete bei 100.000 und meldete deren Annahme als „Grenze" —
/// tatsaechlich war das nur die Obergrenze des Tests. Brains mit bereits
/// gemessenem Wert werden uebersprungen (ausser mit `--force`).
pub fn cmd_measure_limits(
    brains: &str,
    headless: bool,
    force: bool,
    start: usize,
    ceiling: usize,
    tolerance: usize,
) -> i32 {
    let liste: Vec<String> = if brains.trim().is_empty() {
        webagent::config::available_brain_ids()
    } else {
        brains
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    };
    let offen = if force {
        liste.clone()
    } else {
        webagent::brain_limits::unmeasured(&liste)
    };
    if offen.is_empty() {
        println!("[limits] alle {} Brains bereits gemessen", liste.len());
        for b in &liste {
            if let Some(n) = webagent::brain_limits::accepted_chars(b) {
                println!("  {b:<10} {n} Zeichen");
            }
        }
        return 0;
    }
    println!("[limits] zu messen: {}", offen.join(", "));

    let cfg = webagent::brain_limits::SearchConfig {
        start,
        ceiling,
        tolerance,
        ..Default::default()
    };

    let mut fehler = 0;
    for brain in &offen {
        let mut notiz = String::new();
        let ergebnis = webagent::brain_limits::search_limit(&cfg, |groesse| {
            let fuellung = "x".repeat(groesse.saturating_sub(200));
            let probe = format!(
                "Antworte AUSSCHLIESSLICH mit dem Wort OK. Ignoriere den Fuelltext.\n\n{fuellung}"
            );
            print!("  {brain:<10} {groesse:>8} Zeichen … ");
            let _ = std::io::Write::flush(&mut std::io::stdout());
            match webagent::relay::relay_single_turn(brain, &probe, headless, Some(180.0), None) {
                Ok(antwort) => {
                    if webagent::brain_limits::looks_like_length_rejection(&antwort) {
                        println!("abgelehnt");
                        notiz = webagent::char_prefix(antwort.trim(), 120).to_string();
                        webagent::brain_limits::ProbeOutcome::Rejected
                    } else {
                        println!("angenommen");
                        webagent::brain_limits::ProbeOutcome::Accepted
                    }
                }
                Err(e) => {
                    let text = e.to_string();
                    println!("Fehler: {}", webagent::char_prefix(&text, 80));
                    // Eine Laengenablehnung muss kein Text sein: gemessen am
                    // 05.08.2026 stand bei claude und mistral ab 400.000
                    // Zeichen die Eingabe VOLLSTAENDIG im Composer, es gab
                    // keinen Dialog und keine Meldung — die Oberflaeche
                    // deaktivierte nur den Absendeknopf. Wer bloss auf Texte
                    // schaut, verbucht das als Harness-Fehler und sucht ewig
                    // weiter nach einer Grenze, die er gerade beruehrt hat.
                    if webagent::browser::is_send_disabled_error(&text) {
                        notiz = "Absendeknopf deaktiviert (Ablehnung ohne Meldung)".to_string();
                        webagent::brain_limits::ProbeOutcome::Rejected
                    } else if webagent::brain_limits::looks_like_length_rejection(&text) {
                        notiz = webagent::char_prefix(&text, 120).to_string();
                        webagent::brain_limits::ProbeOutcome::Rejected
                    } else {
                        // Kein Laengenproblem (Login, Kontingent, Netz).
                        webagent::brain_limits::ProbeOutcome::Aborted(text)
                    }
                }
            }
        });

        if let Some(grund) = &ergebnis.aborted {
            eprintln!(
                "  {brain}: abgebrochen, kein Laengenproblem: {}",
                webagent::char_prefix(grund, 100)
            );
        }

        match ergebnis.accepted {
            Some(n) => {
                if ergebnis.rejected.is_none() {
                    notiz = format!(
                        "nie abgelehnt bis {n} — untere Schranke, keine Grenze (Decke {ceiling})"
                    );
                    println!("  {brain:<10} bis {n} angenommen, NIE abgelehnt (untere Schranke)");
                } else {
                    println!(
                        "  {brain:<10} Grenze zwischen {n} und {}",
                        ergebnis.rejected.unwrap_or(0)
                    );
                }
                let eintrag = webagent::brain_limits::BrainLimit {
                    accepted_chars: n,
                    rejected_chars: ergebnis.rejected,
                    measured_at: webagent::now_rfc3339(),
                    note: notiz,
                };
                if let Err(e) = webagent::brain_limits::record(brain, eintrag) {
                    eprintln!("  {brain}: nicht speicherbar: {e}");
                    fehler += 1;
                }
            }
            None => {
                eprintln!("  {brain}: kein Wert ermittelt (nicht erreichbar oder alles abgelehnt)");
                fehler += 1;
            }
        }
    }
    if fehler > 0 {
        1
    } else {
        0
    }
}

/// Parameter von `cmd_relay`.
///
/// Als Struct, damit die optionale Conversation-Wiederaufnahme (`--conversation-url`
/// / `--resume-last`) dazukommt, ohne die Argumentliste weiter zu wachsen.
pub struct RelayOptions<'a> {
    pub brain: &'a str,
    pub message: &'a str,
    pub message_file: Option<&'a str>,
    pub headless: bool,
    pub timeout: f64,
    pub json: bool,
    pub model: Option<&'a str>,
    /// Bestehende Provider-Konversation (URL); `None` = neuer Chat.
    pub conversation_url: Option<&'a str>,
    /// Zuletzt gespeicherte Conversation-URL des Brains verwenden (strikt).
    pub resume_last: bool,
    /// Laxer Resume: gespeicherte Conversation best-effort verwenden.
    pub resume_lax: bool,
}

pub fn cmd_relay(opts: RelayOptions<'_>) -> i32 {
    let text = match opts.message_file {
        Some(p) => match std::fs::read_to_string(p) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[relay] {p} nicht lesbar: {e}");
                return 2;
            }
        },
        None => opts.message.to_string(),
    };
    if text.trim().is_empty() {
        eprintln!("[relay] leere Nachricht — --message oder --message-file angeben");
        return 2;
    }
    let message = text.as_str();
    let to = if opts.timeout > 0.0 {
        Some(opts.timeout)
    } else {
        None
    };
    let brain = match resolve_brain_for_task(opts.brain, message) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[relay] {e}");
            return 2;
        }
    };
    let target = match resolve_conversation_target(
        &brain,
        opts.conversation_url,
        opts.resume_last,
        opts.resume_lax,
    ) {
        Ok(target) => target,
        Err(error) => {
            eprintln!("[relay] {error}");
            return 2;
        }
    };
    let started = std::time::Instant::now();
    // Ohne Conversation-Ziel bleibt der bisherige Pfad (neuer Chat je Relay).
    // Mit Ziel wird in dieser Konversation gesendet; ein fehlgeschlagenes
    // Wiederherstellen ist ein Fehler und kein stiller Wechsel — ausser der
    // ausdruecklich gewaehlte laxer Resume (`--resume-lax`).
    let outcome = match target.as_deref() {
        None => webagent::relay::relay_single_turn_with_session_url(
            &brain,
            message,
            opts.headless,
            to,
            opts.model,
        )
        .map(|outcome| (outcome.text, outcome.session_url)),
        Some(url) if opts.resume_lax => webagent::relay::relay_agent_turn_optional_conversation(
            &brain,
            message,
            opts.headless,
            to,
            opts.model,
            url,
        )
        .map(|outcome| (outcome.text, outcome.session_url)),
        Some(url) => webagent::relay::relay_agent_turn_required_conversation(
            &brain,
            message,
            opts.headless,
            to,
            opts.model,
            url,
        )
        .map(|outcome| (outcome.text, outcome.session_url)),
    };
    match outcome {
        Ok((reply, session_url)) => {
            // Der Stand folgt der **wirksamen** Konversation: der Provider darf
            // sie nach dem Senden legitim verschieben (B1). Gespeichert wird
            // nur eine URL, die zum Provider passt — sonst bleibt der
            // bisherige Stand unveraendert (fail-closed, keine Fremd-URLs).
            let effective = session_url.as_deref().or(target.as_deref());
            if let Some(url) = effective {
                match webagent_core::provider_sessions::validate_conversation_url(&brain, url) {
                    Ok(validated) => {
                        if let Err(error) =
                            webagent_core::provider_sessions::save_last_conversation_url(
                                &brain, &validated,
                            )
                        {
                            eprintln!("[relay] Conversation-URL nicht gespeichert: {error}");
                        }
                    }
                    Err(error) => {
                        eprintln!(
                            "[relay] Conversation-URL nicht gespeichert (keine Provider-Konversation): {error}"
                        );
                    }
                }
            }
            let r = BrainIoResult {
                brain: brain.to_string(),
                ok: true,
                answer: reply.clone(),
                latency_ms: started.elapsed().as_millis() as u64,
                reason: "ok".into(),
            };
            if opts.json {
                println!("{}", brain_io_json(&r));
            } else {
                println!("{reply}");
            }
            0
        }
        Err(e) => {
            let r = BrainIoResult {
                brain: brain.to_string(),
                ok: false,
                answer: String::new(),
                latency_ms: started.elapsed().as_millis() as u64,
                reason: e.to_string(),
            };
            if opts.json {
                println!("{}", brain_io_json(&r));
            } else {
                eprintln!("[relay] error: {e}");
            }
            1
        }
    }
}

/// Conversation-Ziel fuer den Relay bestimmen.
///
/// `None` = bisheriges Verhalten (neuer Chat je Relay). `Some(url)` = in
/// dieser Konversation senden; die URL muss zum konfigurierten Provider
/// passen (Origin + Conversation-Pfad).
///
/// `resume_lax` waehlt **ausdruecklich** das laxes Verhalten: die
/// gespeicherte URL wird best-effort verwendet und der Lauf darf bei
/// fehlgeschlagenem Wiederherstellen in einen neuen Chat fallen. Ohne das
/// Flag ist der Resume strikt (Fehler statt stiller Wechsel).
fn resolve_conversation_target(
    brain: &str,
    conversation_url: Option<&str>,
    resume_last: bool,
    resume_lax: bool,
) -> Result<Option<String>, String> {
    match (conversation_url, resume_last, resume_lax) {
        (Some(_), true, _) | (Some(_), _, true) => Err(
            "--conversation-url und --resume-last/--resume-lax schliessen sich gegenseitig aus"
                .to_string(),
        ),
        // Strikt und lax sind widerspruechliche Wahlen: sie schliessen sich
        // auch dann aus, wenn die CLI-Pruefung umgangen wurde (z. B. Aufruf
        // aus dem Code statt ueber die Kommandozeile). Ohne diese Abwehr
        // entschaede die Match-Reihenfolge still, welches Verhalten gilt.
        (None, true, true) => {
            Err("--resume-last und --resume-lax schliessen sich gegenseitig aus".to_string())
        }
        (Some(url), false, false) => {
            let validated = webagent_core::provider_sessions::validate_conversation_url(brain, url)
                .map_err(|e| format!("ungueltige Conversation-URL: {e}"))?;
            Ok(Some(validated))
        }
        // `--resume-lax` nutzt den gespeicherten Stand wie `--resume-last`;
        // der Unterschied ist ausschliesslich die Strenge des Wiederherstellens.
        (None, true, false) | (None, false, true) => {
            let stored = webagent_core::provider_sessions::last_conversation_url(brain)
                .ok_or_else(|| {
                    format!("keine gespeicherte Conversation-URL fuer {brain} — erst senden")
                })?;
            let validated =
                webagent_core::provider_sessions::validate_conversation_url(brain, &stored)
                    .map_err(|e| format!("gespeicherte Conversation-URL ungueltig: {e}"))?;
            Ok(Some(validated))
        }
        (None, false, false) => Ok(None),
    }
}

/// Stream-Statistik eines einzelnen Brain-Rufs (T-803, identische Semantik
/// wie das `brain_stream`-Transkript-Event des Controllers).
#[derive(Default)]
struct StreamStats {
    snapshots: usize,
    revisions: usize,
    saw_text: bool,
}

impl StreamStats {
    /// Echtes inkrementelles Streaming: mehr als ein Snapshot, keine Revision,
    /// und es kam tatsaechlich Text — eine gepufferte Endantwort oder ein
    /// Ersatz (Diagnose -> Antwort) zaehlt nie als Streaming.
    fn streamed_incrementally(&self) -> bool {
        self.snapshots > 1 && self.revisions == 0 && self.saw_text
    }
}

/// Zeigt die Roisse des Kontexts, den der Swarm einem Brain wirklich
/// uebergibt (Plan T-803). Fehlende Werte bleiben fehlend: `None` wird als
/// `-` ausgegeben, niemals erfunden.
struct SwarmContext {
    brain: String,
    repository: Option<String>,
    commit: Option<String>,
    branch: Option<String>,
    task: String,
    run_id: Option<String>,
    evidence_paths: Vec<String>,
    run_meta: Option<RunMeta>,
}

/// Git-Kontext des aktuellen Arbeitsverzeichnisses. Kein Git-Repo -> alle
/// drei Werte fehlen; Einzelausfaelle (z.B. detached HEAD) bleiben einzeln
/// fehlend.
fn swarm_git_context() -> (Option<String>, Option<String>, Option<String>) {
    let cwd = std::env::current_dir().unwrap_or_default();
    webagent::autoresearch::git_env(&cwd)
}

/// Belegpfade, die fuer diesen Lauf real existieren bzw. entstehen
/// (capability-proofs, Scores, Limits und das Run-Transcript). Eszaehlt nur,
/// was tatsaechlich auf der Platte liegt.
fn swarm_evidence_paths(run_id: Option<&str>) -> Vec<String> {
    let data = webagent::config::data_dir();
    let mut paths = Vec::new();
    for rel in [
        "capability/proofs.jsonl",
        "brain_score/events.jsonl",
        "code_score/events.jsonl",
        "brain_limits.json",
    ] {
        let p = data.join(rel);
        if p.exists() {
            paths.push(p.display().to_string());
        }
    }
    if let Some(id) = run_id {
        let p = data.join("runs").join(id).join("transcript.jsonl");
        paths.push(p.display().to_string());
    }
    paths
}

/// Legt einen Run im Ledger an und liefert Run-ID plus Meta fuer das
/// Transcript. Schlaegt das Ledger fehl, bleibt die Run-ID fehlend — der
/// Swarm laeuft trotzdem weiter (kein erfundener Beleg).
fn swarm_new_run(brain: &str, task: &str) -> (Option<String>, Option<RunMeta>) {
    let runs_dir = webagent::config::runs_dir();
    let store = RunStore::new(runs_dir.clone(), runs_dir.join("logs"));
    match store.create(brain, task) {
        Ok(meta) => (Some(meta.run_id.clone()), Some(meta)),
        Err(_) => (None, None),
    }
}

fn or_missing(v: &Option<String>) -> &str {
    v.as_deref().unwrap_or("-")
}

fn print_swarm_context(ctx: &SwarmContext) {
    println!("  Kontext fuer '{}':", ctx.brain);
    println!("    Ziel        : {}", ctx.brain);
    println!("    Repository  : {}", or_missing(&ctx.repository));
    println!("    Commit      : {}", or_missing(&ctx.commit));
    println!("    Branch      : {}", or_missing(&ctx.branch));
    println!("    Task        : {}", ctx.task);
    println!("    Run-ID      : {}", or_missing(&ctx.run_id));
    if ctx.evidence_paths.is_empty() {
        println!("    Belegpfade  : -");
    } else {
        println!("    Belegpfade  :");
        for p in &ctx.evidence_paths {
            println!("      - {}", p);
        }
    }
}

/// Schreibt den Brain-Ruf in das Run-Transcript (Spiegel des
/// Controller-`brain_stream`-Events): user, brain_stream-Statistik, Antwort.
fn record_swarm_run(run_meta: &Option<RunMeta>, task: &str, answer: &str, stats: &StreamStats) {
    let Some(meta) = run_meta else { return };
    let runs_dir = webagent::config::runs_dir();
    let t = Transcript::new(meta, &runs_dir);
    let _ = t.append("user", task, HashMap::new());
    let mut extra = HashMap::new();
    extra.insert("snapshots".to_string(), serde_json::json!(stats.snapshots));
    extra.insert("revisions".to_string(), serde_json::json!(stats.revisions));
    extra.insert("saw_text".to_string(), serde_json::json!(stats.saw_text));
    extra.insert(
        "streamed_incrementally".to_string(),
        serde_json::json!(stats.streamed_incrementally()),
    );
    let _ = t.append("system", "brain_stream", extra);
    if !answer.is_empty() {
        let _ = t.append("assistant", answer, HashMap::new());
    }
}

pub fn cmd_swarm(message: &str, headless: bool, timeout: f64, brains: &str, json: bool) -> i32 {
    let to = if timeout > 0.0 { Some(timeout) } else { None };
    let targets: Vec<String> = {
        let listed: Vec<String> = brains
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if listed.is_empty() {
            webagent::config::available_brain_ids()
        } else {
            listed
        }
    };
    if targets.is_empty() {
        if json {
            println!(r#"{{"brains":[],"synthesis":null,"error":"no_brains"}}"#);
        } else {
            eprintln!("[swarm] keine Brains");
        }
        return 2;
    }

    if !json {
        println!("[swarm] Phase 1 — {} Brains…", targets.len());
    }

    let mut results: Vec<BrainIoResult> = Vec::new();
    for brain in &targets {
        let started = std::time::Instant::now();
        // Kontext (T-803): vor jedem Brain ausgeben, was wirklich uebergeben
        // wird. Fehlende Werte bleiben fehlend, nichts wird erfunden.
        let (repository, commit, branch) = swarm_git_context();
        let (run_id, run_meta) = swarm_new_run(brain, message);
        let ctx = SwarmContext {
            brain: brain.clone(),
            repository,
            commit,
            branch,
            task: message.to_string(),
            run_id,
            evidence_paths: swarm_evidence_paths(run_meta.as_ref().map(|m| m.run_id.as_str())),
            run_meta,
        };
        if !json {
            println!("  [swarm] Antwortstream:");
            print_swarm_context(&ctx);
            print!("  > ");
        }
        // Derselbe Ereignisstrom wie Relay/UI/Controller: wachsende Snapshots
        // mit Append-Deltas, Replace bei Revision. Gepufferte Endantworten
        // zaehlen nicht als Streaming.
        use std::io::Write;
        use webagent::observer::{classify_stream_delta, StreamDelta};
        let mut last: String = String::new();
        let mut stats = StreamStats::default();
        let mut on_update = |txt: &str| match classify_stream_delta(&last, txt) {
            StreamDelta::Identical => {}
            StreamDelta::AppendDelta { addition } => {
                if !txt.trim().is_empty() {
                    stats.saw_text = true;
                }
                stats.snapshots += 1;
                if !json && !last.is_empty() {
                    print!("{addition}");
                    let _ = std::io::stdout().flush();
                }
                last = txt.to_string();
            }
            StreamDelta::Replace { .. } => {
                if !txt.trim().is_empty() {
                    stats.saw_text = true;
                }
                stats.revisions += 1;
                stats.snapshots += 1;
                if !json {
                    print!("\n  (antwort revidiert — Replace statt Praefixwachstum) ");
                    let _ = std::io::stdout().flush();
                }
                last = txt.to_string();
            }
        };
        let r = match webagent::relay::relay_single_turn_streaming(
            brain,
            message,
            headless,
            to,
            None,
            &mut on_update,
        ) {
            Ok(answer) => BrainIoResult {
                brain: brain.clone(),
                ok: true,
                answer,
                latency_ms: started.elapsed().as_millis() as u64,
                reason: "ok".into(),
            },
            Err(e) => BrainIoResult {
                brain: brain.clone(),
                ok: false,
                answer: String::new(),
                latency_ms: started.elapsed().as_millis() as u64,
                reason: e.to_string(),
            },
        };
        record_swarm_run(&ctx.run_meta, message, &r.answer, &stats);
        if !json {
            println!();
            let status = if r.ok { "ok" } else { "FAIL" };
            let preview: String = r.answer.chars().take(160).collect();
            println!(
                "  {:<10} {status:<4}  {}ms  {}{}",
                r.brain,
                r.latency_ms,
                if r.ok { preview } else { r.reason.clone() },
                if r.ok && r.answer.chars().count() > 160 {
                    "…"
                } else {
                    ""
                }
            );
        }
        results.push(r);
    }

    let ok_brains: Vec<&BrainIoResult> = results.iter().filter(|r| r.ok).collect();
    let synthesis = if ok_brains.is_empty() {
        None
    } else if ok_brains.len() == 1 {
        Some(ok_brains[0].clone())
    } else {
        // Reliability-Orch (wie REPL-Default), Fallback: erstes ok
        let board = webagent::brain_score::leaderboard();
        let score_of = |id: &str| -> f64 {
            board
                .iter()
                .find(|s| s.brain_id == id)
                .map(|s| s.reliability)
                .unwrap_or(0.0)
        };
        let orch = ok_brains
            .iter()
            .max_by(|a, b| {
                score_of(&a.brain)
                    .partial_cmp(&score_of(&b.brain))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|r| r.brain.as_str())
            .unwrap_or(ok_brains[0].brain.as_str());

        let joined: String = ok_brains
            .iter()
            .map(|r| format!("### {}\n{}", r.brain, r.answer))
            .collect::<Vec<_>>()
            .join("\n\n");
        let synth_prompt = format!(
            "Aufgabe: «{message}».\n\nDie beteiligten Modelle haben so geantwortet:\n\n{joined}\n\n\
             Führe diese Antworten zu einer einzigen, besten finalen Antwort zusammen. \
             Nenne Widersprüche, wenn es welche gibt. Du bist der Orchestrator ({orch})."
        );
        if !json {
            println!("[swarm] Phase 2/3 — Synthese via {orch}…");
        }
        let started = std::time::Instant::now();
        match webagent::relay::relay_single_turn(orch, &synth_prompt, headless, to, None) {
            Ok(answer) => Some(BrainIoResult {
                brain: orch.to_string(),
                ok: true,
                answer,
                latency_ms: started.elapsed().as_millis() as u64,
                reason: "ok".into(),
            }),
            Err(e) => Some(BrainIoResult {
                brain: orch.to_string(),
                ok: false,
                answer: String::new(),
                latency_ms: started.elapsed().as_millis() as u64,
                reason: e.to_string(),
            }),
        }
    };

    if json {
        let payload = serde_json::json!({
            "brains": results,
            "synthesis": synthesis,
        });
        match serde_json::to_string(&payload) {
            Ok(s) => println!("{s}"),
            Err(e) => {
                eprintln!("[swarm] json error: {e}");
                return 1;
            }
        }
    } else if let Some(s) = &synthesis {
        if s.ok {
            println!("\n[swarm ⇒ final via {}]\n{}\n", s.brain, s.answer);
        } else {
            println!("[swarm] Synthese fehlgeschlagen: {}", s.reason);
        }
    } else {
        println!("[swarm] Keine Antworten — Abbruch.");
    }

    let any_ok = results.iter().any(|r| r.ok);
    if any_ok {
        0
    } else {
        1
    }
}

pub fn cmd_oobe(brains: &str, skip_login: bool, yes: bool) -> i32 {
    match webagent::oobe::run_oobe_wizard(!yes, skip_login, brains, yes) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("[oobe] {e}");
            2
        }
    }
}

/// Loest `brain == "auto"` ueber den Auto-Router auf; andere IDs werden nur
/// als bekannt validiert. Fehler → Err mit klarer Meldung.
fn resolve_brain_for_task(brain: &str, task: &str) -> Result<String, String> {
    let brain = if brain == "auto" {
        webagent::api_bridge::select_auto_brain_for_cli(task)?
    } else {
        brain.to_string()
    };
    if webagent::api_bridge::available_brains().contains(&brain) {
        Ok(brain)
    } else {
        Err(format!(
            "Unbekanntes Brain '{brain}' — verfuegbar: {}",
            webagent::api_bridge::available_brains()
                .into_iter()
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }
}

/// Kanonische Eingabe `webagent ask`: Auto-Pfad (Default) oder `--chat`.
/// `run`/`relay` bleiben Aliasse; Claim/Proof nur auf `run`.
#[allow(clippy::too_many_arguments)]
pub fn cmd_ask(
    task: &str,
    brain: &str,
    _auto: bool,
    chat: bool,
    resume: Option<&str>,
    headless: bool,
    max_cycles: u32,
    no_memory: bool,
    json: bool,
    timeout: f64,
    model: Option<&str>,
    message_file: Option<&str>,
) -> i32 {
    use webagent::relay::relay_single_turn;

    if chat {
        if resume.is_some() {
            eprintln!("[ask] --resume gilt nur fuer den Auto-Pfad (ask / ask --auto)");
            return 2;
        }
        let text = match message_file {
            Some(p) => match std::fs::read_to_string(p) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("[ask] {p} nicht lesbar: {e}");
                    return 2;
                }
            },
            None => task.to_string(),
        };
        if text.trim().is_empty() {
            eprintln!("[ask] leere Nachricht — --task oder --message-file angeben");
            return 2;
        }
        let message = text.as_str();
        let to = if timeout > 0.0 { Some(timeout) } else { None };
        let brain = match resolve_brain_for_task(brain, message) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("[ask] {e}");
                return 2;
            }
        };
        let started = std::time::Instant::now();
        match relay_single_turn(&brain, message, headless, to, model) {
            Ok(reply) => {
                if json {
                    let r = BrainIoResult {
                        brain: brain.to_string(),
                        ok: true,
                        answer: reply.clone(),
                        latency_ms: started.elapsed().as_millis() as u64,
                        reason: "ok".into(),
                    };
                    println!("{}", brain_io_json(&r));
                } else {
                    println!("{reply}");
                }
                0
            }
            Err(e) => {
                if json {
                    let r = BrainIoResult {
                        brain: brain.to_string(),
                        ok: false,
                        answer: String::new(),
                        latency_ms: started.elapsed().as_millis() as u64,
                        reason: e.to_string(),
                    };
                    println!("{}", brain_io_json(&r));
                } else {
                    eprintln!("[ask] Fehler: {e}");
                }
                1
            }
        }
    } else {
        if message_file.is_some() || model.is_some() || timeout > 0.0 {
            eprintln!(
                "[ask] --message-file/--model/--timeout gelten nur fuer --chat (Alias: relay)"
            );
            return 2;
        }
        if task.trim().is_empty() {
            eprintln!("[ask] --task fehlt oder ist leer");
            return 2;
        }
        cmd_run(
            brain, task, resume, headless, max_cycles, no_memory, None, None, None, None,
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub fn cmd_run(
    brain: &str,
    task: &str,
    resume: Option<&str>,
    headless: bool,
    max_cycles: u32,
    no_memory: bool,
    complete_task: Option<&str>,
    proof_path: Option<&std::path::Path>,
    acquire_task: Option<&str>,
    completion_receipt: Option<&std::path::Path>,
) -> i32 {
    use webagent::browser::WebBrainBackend;
    use webagent::controller::{AgentController, RunOptions};
    use webagent::executor::PlatformShellExecutor;

    let board = std::path::Path::new("docs/TASKBOARD.json");
    let brain = match resolve_brain_for_task(brain, task) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[run] {e}");
            return 2;
        }
    };
    // T-806: Owner ist die echte Run-Bindung (aufgeloester Brain), nicht eine
    // fest codierte Agent-Identität — beide Claim-Schritte nutzen dieselbe
    // Größe, damit complete_claim den Claim eindeutig zuordnen kann.
    let task_owner = format!("webagent:{}", brain);
    if let Some(task_id) = acquire_task {
        if let Err(e) =
            webagent::taskboard::acquire_claim(board, task_id, &task_owner, &branch_name())
        {
            eprintln!("[run] Task-Claim verweigert: {e}");
            return 1;
        }
        println!("[run] task={task_id} status=claimed - Doppel-Claim verhindert");
    }

    let backend = match WebBrainBackend::from_config(&brain) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[run] {e}");
            return 2;
        }
    };
    let executor = PlatformShellExecutor::new();
    let mut controller = AgentController::new(backend, executor, max_cycles as usize);

    // Fortschritt auf stdout — auf stderr rendern PowerShell-Wrapper das als
    // roten NativeCommandError-Block, obwohl nichts kaputt ist (Dogfood-Fund 2026-07-20).
    println!(
        "[run] brain={} headless={} max_cycles={} — starte Embedded WebView…",
        brain, headless, max_cycles
    );
    let opts = RunOptions {
        suppress_memory_context: no_memory,
        ..RunOptions::default()
    };
    let result = match resume {
        Some(run_id) => controller.continue_run(run_id, task, &brain, headless, opts),
        None => controller.run_with_options(task, &brain, None, headless, opts),
    };
    match result {
        Ok(meta) => {
            println!(
                "[run] status={} run_id={} cycles={}",
                meta.status, meta.run_id, meta.cycles
            );
            if meta.status == "done" {
                if let Some(task_id) = complete_task {
                    let proof = proof_path.expect("clap enforces --proof-path");
                    let result = match completion_receipt {
                        Some(receipt_path) => {
                            // T-806 verifizierter Abschluss: das Brain-Manifest
                            // (Receipt) ist ein Antrag; nur ein gegen Run-ID,
                            // Commit, Brain und alle Pflichtkriterien geprüfter
                            // Antrag ergibt done. Ablehnungen landen im Run-Eventlog.
                            let receipt_json = std::fs::read_to_string(receipt_path)
                                .map_err(|e| format!("Receipt lesen: {e}"));
                            match receipt_json {
                                Ok(json) => {
                                    let receipt = match serde_json::from_str::<
                                        webagent::acceptance::CompletionReceipt,
                                    >(&json)
                                    {
                                        Ok(r) => r,
                                        Err(e) => {
                                            return {
                                                eprintln!(
                                                        "[run] Taskabschluss verweigert: Receipt ungueltig: {e}"
                                                    );
                                                1
                                            };
                                        }
                                    };
                                    let expected = webagent::acceptance::ExpectedCompletion {
                                        task_id: task_id.to_string(),
                                        run_id: meta.run_id.clone(),
                                        brain_id: brain.clone(),
                                        commit: head_commit(),
                                        run_status: meta.status.clone(),
                                    };
                                    let runs_dir = webagent::config::runs_dir();
                                    let store =
                                        RunStore::new(runs_dir.clone(), runs_dir.join("logs"));
                                    webagent::taskboard::complete_claim_verified(
                                        board,
                                        task_id,
                                        &task_owner,
                                        &branch_name(),
                                        proof,
                                        &receipt,
                                        &expected,
                                        &store,
                                    )
                                }
                                Err(e) => Err(e),
                            }
                        }
                        None => webagent::taskboard::complete_claim(
                            board,
                            task_id,
                            &task_owner,
                            &branch_name(),
                            proof,
                        ),
                    };
                    if let Err(e) = result {
                        eprintln!("[run] Taskabschluss verweigert: {e}");
                        return 1;
                    }
                    println!(
                        "[run] task={} status=done proof={}",
                        task_id,
                        proof.display()
                    );
                }
                0
            } else {
                1
            }
        }
        Err(e) => {
            eprintln!("[run] Fehler: {e}");
            1
        }
    }
}

fn branch_name() -> String {
    std::process::Command::new("git")
        .args(["branch", "--show-current"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_default()
}

/// Aktueller HEAD-Commit (SHA-1/256) für die Abschluss-Belegbindung: ein
/// Receipt gilt nur für den Commit, unter dem der Run wirklich lief.
fn head_commit() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub fn cmd_login_all(timeout_secs: u64, force: bool, parallel: usize) -> i32 {
    use std::time::Duration;

    let max_parallel = webagent::login::MAX_PARALLEL;
    let parallel = if parallel > max_parallel {
        eprintln!("[login-all] --parallel {parallel} gedeckelt auf {max_parallel}");
        max_parallel
    } else {
        parallel
    };
    if parallel == 0 {
        println!("[login-all] sequenziell, {timeout_secs}s pro Brain (profiles/<brain>)…");
    } else {
        println!("[login-all] parallel={parallel} (eigener Prozess je Brain, max {max_parallel})");
    }
    let results = webagent::login::login_all(Duration::from_secs(timeout_secs), parallel, force);
    let mut fail = 0usize;
    for r in &results {
        let tag = if r.skipped {
            "skip"
        } else if r.ok {
            "ok"
        } else {
            fail += 1;
            "FAIL"
        };
        println!("[login-all] [{tag}] {}: {}", r.brain_id, r.message);
    }
    println!(
        "[login-all] fertig: {}/{} ok, {} übersprungen, {} fail",
        results.iter().filter(|r| r.ok).count(),
        results.len(),
        results.iter().filter(|r| r.skipped).count(),
        fail
    );
    if fail > 0 {
        1
    } else {
        0
    }
}

pub fn cmd_login(
    brain: &str,
    timeout_secs: u64,
    force: bool,
    auto: bool,
    profile_dir: Option<&str>,
    account: Option<&str>,
) -> i32 {
    use std::path::{Path, PathBuf};
    use std::time::Duration;
    use webagent::browser::WebBrainBackend;
    use webagent_core::account_slots::{self, PRIMARY_SLOT_ID};

    // Im Shared-Betrieb loggt auch der Einzel-Login direkt ins read-only
    // Master-Hauptprofil (profiles/shared) statt nach profiles/<brain> —
    // ausser ein Account-Slot / profile-dir ist explizit gesetzt.
    let shared_mode =
        webagent::config::use_shared_browser() && profile_dir.is_none() && account.is_none();
    if shared_mode {
        webagent::config::unseal_master_profile();
    }
    let mut backend = match WebBrainBackend::from_config(brain) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[login] {e}");
            if shared_mode {
                webagent::config::seal_master_profile();
            }
            return 2;
        }
    };

    let mut slot_id = PRIMARY_SLOT_ID.to_string();
    if let Some(dir) = profile_dir.map(str::trim).filter(|s| !s.is_empty()) {
        let path = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&path);
        // Slot-ID aus Registry matchen oder active behalten.
        let reg = account_slots::load_or_migrate(brain);
        slot_id = reg
            .slots
            .iter()
            .find(|s| Path::new(&s.dir) == path.as_path())
            .map(|s| s.id.clone())
            .unwrap_or_else(|| reg.active.clone());
        let _ = account_slots::set_active(brain, &slot_id);
        backend = backend.with_profile_override(path);
        eprintln!("[login] {brain}: Profil-Override {}", dir);
    } else if let Some(acct) = account.map(str::trim).filter(|s| !s.is_empty()) {
        let reg = account_slots::load_or_migrate(brain);
        let slot = match reg.slot(acct) {
            Some(s) => s.clone(),
            None => {
                eprintln!("[login] {brain}: unbekannter Account-Slot {acct}");
                return 2;
            }
        };
        slot_id = slot.id.clone();
        let path = PathBuf::from(&slot.dir);
        let _ = std::fs::create_dir_all(&path);
        let _ = account_slots::set_active(brain, &slot_id);
        backend = backend.with_profile_override(path);
        eprintln!("[login] {brain}: Account-Slot {slot_id}");
    } else if shared_mode {
        backend = backend.with_profile_override(webagent::config::shared_profile_dir());
    } else {
        // Aktiven Slot aus Registry (acct-1 = kanonisch).
        let (_reg, dir, id) = account_slots::resolve_active_profile(brain);
        slot_id = id;
        let _ = std::fs::create_dir_all(&dir);
        backend = backend.with_profile_override(dir);
    }
    let timeout = Duration::from_secs(timeout_secs);
    let code = if force {
        eprintln!(
            "[login] {brain}: --force — Fenster bleibt {timeout_secs}s offen, unabhaengig vom Login-Check. \
             Fenster schliessen, sobald du fertig bist."
        );
        match backend.hold_window_open(timeout) {
            Ok(email) => {
                println!("[login] {brain}: Fenster geschlossen, Profil geschrieben ({slot_id}).");
                if let Some(ref e) = email {
                    println!("[login] {brain}: Account-Label {e}");
                }
                webagent::login::clear_breaker(brain);
                let _ = account_slots::set_logged_in_meta(brain, &slot_id, true, email.as_deref());
                webagent_core::circuit_breaker::clear(&account_slots::slot_breaker_key(
                    brain, &slot_id,
                ));
                0
            }
            Err(e) => {
                eprintln!("[login] {brain}: Fehler: {e}");
                1
            }
        }
    } else {
        if auto {
            eprintln!(
                "[login] {brain}: --auto — klicke Login-Kette selbst durch (Anmelden → ggf. Google-SSO)."
            );
        }
        match if auto {
            backend.try_auto_login(timeout)
        } else {
            backend.interactive_login(timeout)
        } {
            Ok(true) => {
                println!("[login] {brain}: Login erkannt und Session gespeichert ({slot_id}).");
                webagent::login::clear_breaker(brain);
                let _ = account_slots::set_logged_in(brain, &slot_id, true);
                webagent_core::circuit_breaker::clear(&account_slots::slot_breaker_key(
                    brain, &slot_id,
                ));
                0
            }
            Ok(false) => {
                eprintln!(
                    "[login] {brain}: kein Login innerhalb von {timeout_secs}s erkannt. Erneut versuchen mit --timeout \
                     oder --force (Erkennung ist bei manchen Brains zu optimistisch)."
                );
                1
            }
            Err(e) => {
                eprintln!("[login] {brain}: Fehler: {e}");
                1
            }
        }
    };
    if shared_mode {
        drop(backend);
        webagent::config::seal_master_profile();
    }
    code
}

pub fn cmd_show(brain: &str, port: u16) -> i32 {
    match brain_visibility_request(brain, "show", port) {
        Ok(msg) => {
            println!("{msg}");
            0
        }
        Err(e) => {
            eprintln!("[show] {e}");
            1
        }
    }
}

pub fn cmd_hide(brain: &str, port: u16) -> i32 {
    match brain_visibility_request(brain, "hide", port) {
        Ok(msg) => {
            println!("{msg}");
            0
        }
        Err(e) => {
            eprintln!("[hide] {e}");
            1
        }
    }
}

/// POST `/api/brains/{id}/show|hide` an die laufende Web-UI/API.
///
/// Bridge-Limitation: ohne laufenden `webagent ui` / `api serve` gibt es keinen
/// Live-Runtime-IPC; dieser CLI-Befehl spricht deshalb HTTP auf Loopback an.
/// In-Prozess-Reveal bleibt den Login-/Captcha-Pfaden und der API im selben
/// Prozess vorbehalten.
fn brain_visibility_request(brain: &str, action: &str, port: u16) -> Result<String, String> {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;

    let path = format!("/api/brains/{brain}/{action}");
    let req = format!(
        "POST {path} HTTP/1.1
Host: 127.0.0.1:{port}
Content-Length: 0
Connection: close

"
    );
    let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(|e| {
        format!(
            "keine laufende Web-UI/API auf 127.0.0.1:{port} ({e}).              Starte `webagent ui` oder `webagent api serve`, dann erneut `webagent {action} --brain {brain}`."
        )
    })?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok();
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("HTTP-Schreiben fehlgeschlagen: {e}"))?;
    let mut buf = Vec::new();
    stream
        .read_to_end(&mut buf)
        .map_err(|e| format!("HTTP-Lesen fehlgeschlagen: {e}"))?;
    let raw = String::from_utf8_lossy(&buf);
    let (status_line, rest) = raw
        .split_once(
            "
",
        )
        .unwrap_or((raw.as_ref(), ""));
    let body = rest
        .split(
            "

",
        )
        .nth(1)
        .unwrap_or("")
        .trim()
        .to_string();
    if status_line.contains(" 200 ") {
        Ok(if body.is_empty() {
            format!("{action} ok: {brain}")
        } else {
            body
        })
    } else {
        Err(format!("HTTP {status_line} — {body}"))
    }
}

/// Gemeinsames JSON-Envelope fuer Check-Kommandos (T-1033).
pub const CHECK_JSON_SCHEMA_VERSION: u32 = 1;

/// Baut das Diagnose-JSON aus den Live-Feldern (testbar ohne Browser).
#[allow(clippy::too_many_arguments)]
pub fn diagnose_json_value(
    brain: &str,
    session_state: &str,
    logged_in: bool,
    login_button_visible: bool,
    composer_found: bool,
    send_button_visible: bool,
    send_button_disabled: bool,
    send_button_clickable: bool,
    assistant_count: i32,
    cloudflare: bool,
    url: &str,
    send_probe: &str,
    healthy: bool,
    thread_match: Option<bool>,
) -> serde_json::Value {
    let mut payload = serde_json::json!({
        "schema_version": CHECK_JSON_SCHEMA_VERSION,
        "command": "diagnose",
        "ok": healthy && send_probe != "failed" && thread_match != Some(false),
        "brain": brain,
        "healthy": healthy,
        "session_state": session_state,
        "logged_in": logged_in,
        "login_button_visible": login_button_visible,
        "composer_found": composer_found,
        "send_button_visible": send_button_visible,
        "send_button_disabled": send_button_disabled,
        "send_button_clickable": send_button_clickable,
        "assistant_count": assistant_count,
        "cloudflare": cloudflare,
        "url": url,
        "send_probe": send_probe,
    });
    if let Some(matched) = thread_match {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("thread_match".into(), serde_json::json!(matched));
            obj.insert(
                "focused_url_sha256".into(),
                serde_json::json!(webagent_core::conversation_url::focused_url_sha256(Some(
                    url
                ))),
            );
        }
    }
    payload
}

#[allow(clippy::too_many_arguments)]
/// Entscheidung fuer den Send-Pfad: welcher Relay-Modus wird benutzt, oder
/// wird der Send abgebrochen?
#[derive(Debug)]
enum ProbeSendMode {
    /// Striktes Resume mit der gepinnten URL (kein stiller Chat-Wechsel).
    RequiredConversation(String),
    /// Neuer Chat je Relay (ohne gepinntes Ziel).
    SingleTurn,
}

/// Guard + Relay-Auswahl fuer den Send-Probe-Pfad.
///
/// Bei `send_probe=true` MUSS thread_match==true sein (None zählt als Mismatch)
/// UND gepinnt sein; dann wird strikt mit der gepinnten URL gesendet.
/// Ohne send_probe: SingleTurn (kein Send). Bei Mismatch/None: Fehler statt Send.
fn decide_probe_send(
    send_probe: bool,
    pinned_url: Option<&str>,
    thread_match: Option<bool>,
) -> Result<ProbeSendMode, String> {
    if !send_probe {
        return Ok(ProbeSendMode::SingleTurn);
    }
    if thread_match != Some(true) {
        return Err(String::from(
            "send_probe abgebrochen: thread_match nicht true (kein --conversation-url oder URL passt nicht zum gepinnten Thread)",
        ));
    }
    match pinned_url {
        Some(url) => Ok(ProbeSendMode::RequiredConversation(url.to_string())),
        None => Err(String::from(
            "send_probe abgebrochen: thread_match true ohne gepinnte URL",
        )),
    }
}

pub fn cmd_diagnose(
    brain: &str,
    headless: bool,
    timeout_secs: f64,
    send_probe: bool,
    probe_prompt: &str,
    conversation_url: Option<&str>,
    json: bool,
) -> i32 {
    use webagent::browser::WebBrainBackend;

    // --conversation-url kann auch mit --send-probe kombiniert werden: der
    // gepinnte Thread wird geoeffnet und geprueft, und beim Send-Pfad davor
    // geschuetzt, dass auf der falschen Seite gesendet wird.
    let pinned_url = match conversation_url {
        Some(raw) => {
            match webagent_core::provider_sessions::validate_conversation_url(brain, raw) {
                Ok(url) => Some(url),
                Err(e) => {
                    if json {
                        let payload = serde_json::json!({
                            "schema_version": CHECK_JSON_SCHEMA_VERSION,
                            "command": "diagnose",
                            "ok": false,
                            "brain": brain,
                            "error": e,
                        });
                        println!("{}", serde_json::to_string(&payload).unwrap_or_default());
                    } else {
                        eprintln!("[diagnose] {e}");
                    }
                    return 2;
                }
            }
        }
        None => None,
    };

    if pinned_url.is_some() {
        // Eine wiederverwendete Tab-Instanz darf beim gepinnten Diagnose-Lauf
        // nicht die Navigation ueberspringen und auf der Startseite landen.
        std::env::set_var("WEBAGENT_CONTINUE_PROVIDER_CHAT", "0");
    }
    if timeout_secs > 0.0 {
        std::env::set_var("WEBAGENT_PREFLIGHT_TIMEOUT_SECS", timeout_secs.to_string());
    }
    let preflight_secs = webagent_core::timeouts::preflight_timeout_secs();
    // 0 = kein Retry, 1 = einmal wiederholen (Default gegen WebView-Flakiness).
    let retries = std::env::var("WEBAGENT_PREFLIGHT_RETRIES")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(1)
        .min(5);

    let mut backend = match WebBrainBackend::from_config(brain) {
        Ok(b) => b,
        Err(e) => {
            if json {
                let payload = serde_json::json!({
                    "schema_version": CHECK_JSON_SCHEMA_VERSION,
                    "command": "diagnose",
                    "ok": false,
                    "brain": brain,
                    "error": e.to_string(),
                });
                println!("{}", serde_json::to_string(&payload).unwrap_or_default());
            } else {
                eprintln!("[diagnose] {e}");
            }
            return 2;
        }
    };
    if !json {
        println!(
            "[diagnose] {brain}: starte Browser (headless={headless}, preflight={preflight_secs}s, retries={retries})…"
        );
    }
    if let Some(ref url) = pinned_url {
        backend.set_start_url(url);
    }
    for attempt in 0..=retries {
        match backend.live_diagnose(headless) {
            Ok(d) => {
                let healthy = d.session_state == webagent_core::brain::SessionState::Ready
                    && d.logged_in
                    && d.composer_found
                    && !d.cloudflare;
                let thread_match = pinned_url.as_ref().map(|expected| {
                    webagent_core::conversation_url::thread_id_from_url(expected).is_some_and(
                        |id| {
                            webagent_core::conversation_url::focused_url_matches_thread_id(
                                &d.url, &id,
                            )
                        },
                    )
                });

                // Best-effort: E-Mail/Label in Account-Registry des aktiven Slots.
                if d.logged_in {
                    if let Some(ref email) = d.email {
                        let reg = webagent_core::account_slots::load_or_migrate(brain);
                        let _ = webagent_core::account_slots::set_slot_email(
                            brain,
                            &reg.active,
                            Some(email.as_str()),
                        );
                    }
                }

                // Guard + Relay-Auswahl: bei send_probe muss thread_match==true
                // UND gepinnt sein; sonst Abbruch ohne Fill/Send.
                let probe_mode =
                    match decide_probe_send(send_probe, pinned_url.as_deref(), thread_match) {
                        Ok(mode) => mode,
                        Err(msg) => {
                            if json {
                                let mut payload = diagnose_json_value(
                                    &d.brain_id,
                                    &format!("{:?}", d.session_state),
                                    d.logged_in,
                                    d.login_button_visible,
                                    d.composer_found,
                                    d.send_button_visible,
                                    d.send_button_disabled,
                                    d.send_button_clickable,
                                    d.assistant_count,
                                    d.cloudflare,
                                    &d.url,
                                    "failed",
                                    healthy,
                                    thread_match,
                                );
                                payload
                                    .as_object_mut()
                                    .map(|o| o.insert("error".into(), serde_json::json!(msg)));
                                println!("{}", serde_json::to_string(&payload).unwrap_or_default());
                            } else {
                                eprintln!("[diagnose] {msg}");
                            }
                            return 1;
                        }
                    };

                let mut probe_status = if send_probe { "pending" } else { "skipped" };
                if send_probe {
                    let timeout = if timeout_secs > 0.0 {
                        Some(timeout_secs)
                    } else {
                        None
                    };
                    // Send ueber die entschiedene Relay-Variante: bei gepinnter
                    // URL strikt Resume (kein stiller Chat-Wechsel), sonst
                    // SingleTurn. Nach dem Senden Drift-Bremse: tatsaechliche
                    // session_url muss zum gepinnten Thread passen, sonst Abbruch.
                    let outcome: Result<(String, Option<String>), _> = match &probe_mode {
                        ProbeSendMode::RequiredConversation(url) => {
                            webagent::relay::relay_agent_turn_required_conversation(
                                brain,
                                probe_prompt,
                                headless,
                                timeout,
                                None,
                                url,
                            )
                            .map(|o| (o.text, o.session_url))
                        }
                        ProbeSendMode::SingleTurn => webagent::relay::relay_single_turn(
                            brain,
                            probe_prompt,
                            headless,
                            timeout,
                            None,
                        )
                        .map(|t| (t, None)),
                    };
                    match outcome {
                        Ok((text, session_url)) => {
                            let drift_ok = pinned_url.as_deref().map(|expected| {
                                let id =
                                    webagent_core::conversation_url::thread_id_from_url(expected)
                                        .unwrap_or_default();
                                match session_url.as_deref() {
                                    Some(actual) => {
                                        webagent_core::conversation_url::focused_url_matches_thread_id(
                                            actual,
                                            &id,
                                        )
                                    }
                                    // Gepinnt aber keine session_url zurueckgeliefert:
                                    // Drift nicht nachweisbar -> failed (fail-closed).
                                    None => false,
                                }
                            }).unwrap_or(true);
                            if drift_ok && text.contains("DIAGNOSE_OK") {
                                probe_status = "ok";
                            } else if drift_ok {
                                probe_status = "failed";
                                if json {
                                    let payload = diagnose_json_value(
                                        &d.brain_id,
                                        &format!("{:?}", d.session_state),
                                        d.logged_in,
                                        d.login_button_visible,
                                        d.composer_found,
                                        d.send_button_visible,
                                        d.send_button_disabled,
                                        d.send_button_clickable,
                                        d.assistant_count,
                                        d.cloudflare,
                                        &d.url,
                                        probe_status,
                                        healthy,
                                        thread_match,
                                    );
                                    println!(
                                        "{}",
                                        serde_json::to_string(&payload).unwrap_or_default()
                                    );
                                } else {
                                    println!("    send_probe:     FEHLT (Antwort ohne Marker)");
                                }
                                return 1;
                            } else {
                                let msg = "send_probe abgebrochen: Drift nach Send, tatsaechliche Konversation passt nicht zum gepinnten Thread";
                                if json {
                                    let mut payload = diagnose_json_value(
                                        &d.brain_id,
                                        &format!("{:?}", d.session_state),
                                        d.logged_in,
                                        d.login_button_visible,
                                        d.composer_found,
                                        d.send_button_visible,
                                        d.send_button_disabled,
                                        d.send_button_clickable,
                                        d.assistant_count,
                                        d.cloudflare,
                                        &d.url,
                                        "failed",
                                        healthy,
                                        thread_match,
                                    );
                                    payload
                                        .as_object_mut()
                                        .map(|o| o.insert("error".into(), serde_json::json!(msg)));
                                    println!(
                                        "{}",
                                        serde_json::to_string(&payload).unwrap_or_default()
                                    );
                                } else {
                                    eprintln!("[diagnose] {msg}");
                                }
                                return 1;
                            }
                        }
                        Err(e) => {
                            probe_status = "failed";
                            if json {
                                let mut payload = diagnose_json_value(
                                    &d.brain_id,
                                    &format!("{:?}", d.session_state),
                                    d.logged_in,
                                    d.login_button_visible,
                                    d.composer_found,
                                    d.send_button_visible,
                                    d.send_button_disabled,
                                    d.send_button_clickable,
                                    d.assistant_count,
                                    d.cloudflare,
                                    &d.url,
                                    probe_status,
                                    healthy,
                                    thread_match,
                                );
                                payload.as_object_mut().map(|o| {
                                    o.insert("error".into(), serde_json::json!(e.to_string()))
                                });
                                println!("{}", serde_json::to_string(&payload).unwrap_or_default());
                            } else {
                                println!("    send_probe:     FEHLT ({e})");
                            }
                            return 1;
                        }
                    }
                }

                if json {
                    let mut payload = diagnose_json_value(
                        &d.brain_id,
                        &format!("{:?}", d.session_state),
                        d.logged_in,
                        d.login_button_visible,
                        d.composer_found,
                        d.send_button_visible,
                        d.send_button_disabled,
                        d.send_button_clickable,
                        d.assistant_count,
                        d.cloudflare,
                        &d.url,
                        probe_status,
                        healthy,
                        thread_match,
                    );
                    if let Some(ref email) = d.email {
                        if let Some(obj) = payload.as_object_mut() {
                            obj.insert("email".into(), serde_json::json!(email));
                        }
                    }
                    println!("{}", serde_json::to_string(&payload).unwrap_or_default());
                } else {
                    let ok = |b: bool| if b { "ok" } else { "FEHLT" };
                    println!("[diagnose] {}", d.brain_id);
                    println!("    session_state:  {:?}", d.session_state);
                    println!("    logged_in:      {}", d.logged_in);
                    println!("    login_button:   {}", d.login_button_visible);
                    println!("    composer:       {}", ok(d.composer_found));
                    println!("    assistant_msgs: {}", d.assistant_count);
                    println!("    cloudflare:     {}", d.cloudflare);
                    println!("    url:            {}", d.url);
                    if let Some(matched) = thread_match {
                        println!(
                            "    thread_match:   {} (focused_url_sha256={})",
                            ok(matched),
                            webagent_core::conversation_url::focused_url_sha256(Some(&d.url))
                        );
                    }
                    if let Some(ref email) = d.email {
                        println!("    account:        {email}");
                    }
                    match probe_status {
                        "ok" => println!("    send_probe:     ok (echter send+wait-Turn)"),
                        "skipped" => {
                            println!(
                                "    send_probe:     uebersprungen (nur Sichtbarkeit geprueft)"
                            )
                        }
                        _ => println!("    send_probe:     {probe_status}"),
                    }
                }

                return if healthy && thread_match != Some(false) && probe_status != "failed" {
                    0
                } else {
                    1
                };
            }
            Err(e) => {
                if attempt < retries {
                    if !json {
                        eprintln!("[diagnose] {brain}: Retry {}/{}: {e}", attempt + 1, retries);
                    }
                    continue;
                }
                if json {
                    let payload = serde_json::json!({
                        "schema_version": CHECK_JSON_SCHEMA_VERSION,
                        "command": "diagnose",
                        "ok": false,
                        "brain": brain,
                        "error": e.to_string(),
                    });
                    println!("{}", serde_json::to_string(&payload).unwrap_or_default());
                } else {
                    eprintln!("[diagnose] {brain}: Fehler: {e}");
                }
                return 1;
            }
        }
    }
    1
}

pub fn cmd_doctor(brain_ids: Option<Vec<String>>, json: bool) -> i32 {
    // Konfiguration aus config.rs laden
    let brains_config = webagent::config::brains();

    // Runs-Verzeichnis aus config.rs
    let runs_dir = webagent::config::runs_dir().to_string_lossy().to_string();

    let report = webagent::doctor::run_doctor(
        brain_ids,
        Some(&brains_config),
        &runs_dir,
        None, // list_runs_fn
        None, // load_fn
    );

    if json {
        // JSON-Ausgabe (Envelope an Diagnose angeglichen, T-1033)
        match serde_json::to_string_pretty(&serde_json::json!({
            "schema_version": CHECK_JSON_SCHEMA_VERSION,
            "command": "doctor",
            "ok": report.ok(),
            "timestamp": report.timestamp,
            "healthy": report.healthy_brain_ids(),
            "unhealthy": report.unhealthy_brain_ids(),
            "brains": report.brains.iter().map(|(id, check)| {
                (id, serde_json::json!({
                    "healthy": check.healthy(),
                    "selectors_ok": check.selectors_ok,
                    "selectors_path": check.selectors_path,
                    "selectors_mtime": check.selectors_mtime,
                    "profile_exists": check.profile_exists,
                    "profile_dir": check.profile_dir,
                    "profile_lock_files": check.profile_lock_files,
                    "last_done_run": check.last_done_run,
                    "last_done_run_age_hours": check.last_done_run_age_hours,
                    "login_state": check.login_state,
                    "recovery_hint": check.recovery_hint,
                }))
            }).collect::<HashMap<_, _>>(),
        })) {
            Ok(output) => println!("{}", output),
            Err(e) => {
                eprintln!("[doctor] JSON-Serialisierung fehlgeschlagen: {}", e);
                return 1;
            }
        }
    } else {
        // Menschenlesbare Ausgabe
        println!("[doctor] {}", report.timestamp);
        println!(
            "[doctor] healthy: {}",
            if report.healthy_brain_ids().is_empty() {
                "keine".to_string()
            } else {
                report.healthy_brain_ids().join(", ")
            }
        );
        if !report.unhealthy_brain_ids().is_empty() {
            println!(
                "[doctor] unhealthy: {}",
                report.unhealthy_brain_ids().join(", ")
            );
        }
        println!();

        let mut brain_ids: Vec<_> = report.brains.keys().collect();
        brain_ids.sort();

        for brain_id in brain_ids {
            let check = &report.brains[brain_id];
            let status_icon = if check.healthy() { "ok" } else { "PROBLEM" };
            println!("  [{}] {}", status_icon, brain_id);
            println!(
                "    selectors:  {} ({})",
                if check.selectors_ok { "ok" } else { "FEHLT" },
                check.selectors_path
            );
            println!(
                "    selectors:  mtime={}",
                if check.selectors_mtime.is_empty() {
                    "n/a"
                } else {
                    &check.selectors_mtime
                }
            );
            println!(
                "    profile:    {} ({})",
                if check.profile_exists { "ok" } else { "FEHLT" },
                check.profile_dir
            );
            if !check.profile_lock_files.is_empty() {
                println!("    locks:      {}", check.profile_lock_files.join(", "));
            }
            if !check.last_done_run.is_empty() {
                let age = check.last_done_run_age_hours;
                let age_str = if age >= 0.0 {
                    format!("{:.0}h", age)
                } else {
                    "unbekannt".to_string()
                };
                println!("    last_run:   {} ({})", check.last_done_run, age_str);
            } else {
                println!("    last_run:   keiner");
            }
            println!("    login_state: {}", check.login_state);
            if !check.recovery_hint.is_empty() {
                println!("    recovery:   {}", check.recovery_hint);
            }
            println!();
        }
    }

    if report.ok() {
        0
    } else {
        2
    }
}

pub fn cmd_watchdog(
    bot2bot_root: Option<String>,
    profile_dir: Option<String>,
    runs_dir: Option<String>,
    repair: bool,
    json: bool,
) -> i32 {
    use webagent::config;
    use webagent::run_store::RunStore;
    use webagent::watchdog;

    let bot2bot_root =
        bot2bot_root.unwrap_or_else(|| config::bot2bot_root().to_string_lossy().to_string());
    let profile_dir = profile_dir.unwrap_or_else(|| {
        config::profiles_dir()
            .join("shared")
            .to_string_lossy()
            .to_string()
    });
    let runs_dir = runs_dir.unwrap_or_else(|| config::runs_dir().to_string_lossy().to_string());

    let store = RunStore::new(config::runs_dir(), config::runs_dir().join("logs"));

    let report = watchdog::run_watchdog(
        &bot2bot_root,
        &profile_dir,
        &runs_dir,
        Some(&store),
        repair,
        None,
    );

    if json {
        match serde_json::to_string_pretty(&report) {
            Ok(output) => println!("{}", output),
            Err(e) => {
                eprintln!("[watchdog] JSON-Serialisierung fehlgeschlagen: {}", e);
                return 1;
            }
        }
    } else {
        println!("[watchdog] {}", report.timestamp);
        println!("[watchdog] orphaned_runs: {}", report.orphaned_runs.len());
        println!(
            "[watchdog] stale_bridge_locks: {}",
            report.stale_bridge_locks.len()
        );
        println!(
            "[watchdog] stale_profile_locks: {}",
            report.stale_profile_locks.len()
        );
        if repair {
            println!("[watchdog] repaired_runs: {}", report.repaired_runs.len());
            println!(
                "[watchdog] repaired_bridge_locks: {}",
                report.repaired_bridge_locks.len()
            );
            println!(
                "[watchdog] repaired_profile_locks: {}",
                report.repaired_profile_locks.len()
            );
        }
        if !report.errors.is_empty() {
            println!("[watchdog] errors: {}", report.errors.join(", "));
        }
        println!();
    }

    if (report.ok() && report.errors.is_empty()) || (repair && report.total_repaired() > 0) {
        0
    } else {
        2
    }
}

/// Führt einen Unterprozess aus und bricht nach `timeout_secs` ab.
/// Gibt `Some(true/false)` bei regulärem Exit zurück, `None` bei Timeout/Fehler.
pub fn run_command_with_timeout(cmd: &str, args: &[&str], timeout_secs: f64) -> Option<bool> {
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    let mut child = match Command::new(cmd)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return None,
    };

    let start = Instant::now();
    let limit = Duration::from_secs_f64(timeout_secs.max(1.0));
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status.success()),
            Ok(None) => {
                if start.elapsed() >= limit {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                thread::sleep(Duration::from_millis(200));
            }
            Err(_) => return None,
        }
    }
}

/// Bündelt die Read-only-Gates: doctor + watchdog (dry-run) + optional Test-Suite.
pub fn maintenance_healthy(do_pytest: bool, pytest_timeout: f64) -> bool {
    // 1) Doctor: alle konfigurierten Brains gesund?
    let brains_config = webagent::config::brains();
    let runs_dir = webagent::config::runs_dir().to_string_lossy().to_string();
    let doctor_report =
        webagent::doctor::run_doctor(None, Some(&brains_config), &runs_dir, None, None);
    if !doctor_report.ok() {
        return false;
    }

    // 2) Watchdog dry-run: keine Funde/Fehler?
    let store = RunStore::new(
        webagent::config::runs_dir(),
        webagent::config::runs_dir().join("logs"),
    );
    let wd = webagent::watchdog::run_watchdog(
        webagent::config::bot2bot_root().to_string_lossy().as_ref(),
        webagent::config::profiles_dir()
            .join("shared")
            .to_string_lossy()
            .as_ref(),
        &runs_dir,
        Some(&store),
        false,
        None,
    );
    if !wd.ok() || !wd.errors.is_empty() {
        return false;
    }

    // 3) Optional: Test-Suite
    if do_pytest {
        match run_command_with_timeout("cargo", &["test", "--quiet"], pytest_timeout) {
            Some(true) => {}
            _ => return false,
        }
    }

    true
}

pub fn cmd_maintenance_check(json: bool, pytest: bool, pytest_timeout: f64) -> i32 {
    let healthy = maintenance_healthy(pytest, pytest_timeout);

    if json {
        match serde_json::to_string_pretty(&serde_json::json!({
            "healthy": healthy,
            "pytest": pytest,
        })) {
            Ok(output) => println!("{}", output),
            Err(e) => {
                eprintln!(
                    "[maintenance-check] JSON-Serialisierung fehlgeschlagen: {}",
                    e
                );
                return 1;
            }
        }
    } else {
        println!("[maintenance-check] healthy={}", healthy);
        if pytest {
            println!("[maintenance-check] pytest={}", pytest);
        }
    }

    if healthy {
        0
    } else {
        2
    }
}

/// Verifikationslauf `webagent verify` (Phase 6 des Capability-Proof-Plans).
///
/// Faehrt fuer jede Brain die ausgewaehlten Faehigkeiten in EINER Sitzung,
/// misst sie real im Browser und schreibt je Befund einen Record in
/// `proofs.jsonl`. Die eigentliche Messlogik lebt in
/// `webagent::browser::verify`; hier passiert nur Argumentaufloesung, Loop,
/// Ausgabe und Exit-Code. Belege werden IMMER geschrieben (auch Unreachable),
/// aber es gibt keine Writes an `brain_score` oder `circuit_breaker` — der
/// Befund ist ein Klartext-Zeugnis, kein Level.
///
/// Exit-Code 0, wenn der Lauf durchlief (auch wenn einzelne Faehigkeiten
/// Unreachable sind); != 0 nur bei Konfigurations-/Store-Fehlern.
pub fn cmd_verify(brain_ids: Option<Vec<String>>, caps: Vec<String>, headless: bool) -> i32 {
    let (exit, _, _) = cmd_verify_inner(brain_ids, caps, headless, false);
    exit
}

fn cmd_verify_inner(
    brain_ids: Option<Vec<String>>,
    caps: Vec<String>,
    headless: bool,
    quiet: bool,
) -> (i32, usize, usize) {
    use std::io::Write;
    use webagent::browser::verify::{
        probe_message, resolve_verify_targets, verify_capabilities, verify_records,
    };
    use webagent::capability_proof::{record_proof, ProofOutcome};

    macro_rules! vprintln {
        ($($arg:tt)*) => { if !quiet { println!($($arg)*); } };
    }
    macro_rules! veprintln {
        ($($arg:tt)*) => { if !quiet { eprintln!($($arg)*); } };
    }

    let preflight_secs = webagent_core::timeouts::preflight_timeout_secs();
    let mut out = std::io::stdout();

    let (targets, warnings) = match resolve_verify_targets(&caps) {
        Ok(x) => x,
        Err(msg) => {
            veprintln!("[verify] {msg}");
            return (1, 0, 0);
        }
    };
    for w in &warnings {
        veprintln!("[verify] Warnung: {w}");
    }
    if targets.is_empty() {
        veprintln!("[verify] keine fahrbaren Faehigkeiten ausgewaehlt");
        return (1, 0, 0);
    }
    let ids: Vec<String> = match brain_ids {
        Some(ids) if !ids.is_empty() => ids,
        _ => webagent::config::available_brain_ids(),
    };
    if ids.is_empty() {
        veprintln!("[verify] keine Brains registriert");
        return (1, 0, 0);
    }
    let keys: Vec<&str> = targets.iter().map(|c| c.key).collect();
    vprintln!(
        "[verify] {} Brain(s), {} Faehigkeit(en): {}",
        ids.len(),
        keys.len(),
        keys.join(", ")
    );
    if caps.iter().any(|c| c == "stop_generation")
        && !(caps.iter().any(|c| c == "chat") && caps.iter().any(|c| c == "new_chat"))
    {
        vprintln!("[verify] stop_generation laeuft in der Generation-Sequenz: chat und new_chat werden mitbelegt");
    }
    out.flush().ok();
    let probe = probe_message(&webagent::now_rfc3339());
    let mut exit = 0;
    let mut measured = 0usize;
    let mut unreachable = 0usize;
    for id in &ids {
        vprintln!("[verify] {id}: Start");
        out.flush().ok();
        let mut backend = match webagent::browser::WebBrainBackend::from_config(id) {
            Ok(b) => b,
            Err(e) => {
                veprintln!("[verify] {id}: Backend-Konfiguration fehlt: {e}");
                exit = 1;
                continue;
            }
        };
        let results = verify_capabilities(&mut backend, headless, &targets, &probe, preflight_secs);
        for rec in verify_records(id, &results) {
            record_proof(rec);
        }
        for r in &results {
            match r.outcome {
                ProofOutcome::Unreachable => unreachable += 1,
                _ => measured += 1,
            }
            let status = match r.outcome {
                ProofOutcome::Passed => "Passed",
                ProofOutcome::Failed => "Failed",
                ProofOutcome::Unreachable => "Unreachable",
            };
            vprintln!(
                "[verify] {id}: {} = {status} ({}ms) – {}",
                r.measurement.capability_key,
                r.latency_ms,
                r.measurement.note
            );
            out.flush().ok();
        }
        out.flush().ok();
    }

    // Ein Lauf, der ausschliesslich `Unreachable` liefert, hat NICHTS gemessen.
    // `Unreachable` entzieht bewusst keinen Beleg (§6) — deshalb sieht so ein
    // Lauf im Store unauffaellig aus, und am 2026-08-09 waren 128 von 195
    // Eintraegen `start_failed`. Ohne diese Meldung sieht "fertig" aus wie
    // "geprueft", also genau die Selbsttaeuschung, gegen die das Feature gebaut
    // ist. Deshalb laut und mit Exitcode != 0.
    if measured == 0 && unreachable > 0 {
        veprintln!();
        veprintln!(
            "[verify] KEIN EINZIGER BELEG: alle {unreachable} Pruefungen endeten \
             'Unreachable' – dieser Lauf hat nichts gemessen."
        );
        veprintln!(
            "[verify] Bestehende Belege sind unveraendert (Unreachable entzieht nie). \
             Ursache pruefen: Login, Cloudflare, Browserstart, offener Circuit-Breaker."
        );
        exit = 1;
    }

    (exit, measured, unreachable)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Der Provider-Session-Store liegt im gemeinsamen Test-Datenverzeichnis
    /// (`%TEMP%\webagent_test_data`). Tests, die dieselbe Datei beschreiben,
    /// muessen sich serialisieren — sonst kollidierenLoesch- und Schreibzugriffe
    /// (Windows: „Zugriff verweigert").
    static PROVIDER_SESSION_STORE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn conversation_ziel_ohne_flag_bleibt_neuer_chat() {
        assert_eq!(
            resolve_conversation_target("chatgpt", None, false, false).unwrap(),
            None
        );
    }

    #[test]
    fn conversation_ziel_mit_beiden_flags_ist_ein_fehler() {
        let error = resolve_conversation_target(
            "chatgpt",
            Some("https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df"),
            true,
            false,
        )
        .expect_err("beide Flags zusammen sind unzulaessig");
        assert!(error.contains("schliessen sich"), "unerwartet: {error}");
    }

    #[test]
    fn conversation_url_und_resume_lax_schliessen_sich_aus() {
        let error = resolve_conversation_target(
            "chatgpt",
            Some("https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df"),
            false,
            true,
        )
        .expect_err("conversation-url und resume-lax sind unzulaessig");
        assert!(error.contains("schliessen sich"), "unerwartet: {error}");
    }

    #[test]
    fn resume_last_und_resume_lax_schliessen_sich_aus() {
        // Strikt und lax sind widerspruechliche Wahlen: der Resolver darf
        // sie auch dann nicht still priorisieren, wenn die CLI-Pruefung
        // umgangen wurde.
        let error = resolve_conversation_target("chatgpt", None, true, true)
            .expect_err("resume-last und resume-lax sind unzulaessig");
        assert!(error.contains("schliessen sich"), "unerwartet: {error}");
    }

    #[test]
    fn conversation_ziel_prueft_die_url_gegen_den_provider() {
        let ok = resolve_conversation_target(
            "chatgpt",
            Some("https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df"),
            false,
            false,
        )
        .expect("gueltige URL wird angenommen");
        assert_eq!(
            ok.as_deref(),
            Some("https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df")
        );
        // Fremder Origin, falscher Pfad und Landing-Seite sind abgelehnt.
        for url in [
            "https://evil.example/c/6b221439-3be8-83ed-b3d3-0cfb341565df",
            "https://chatgpt.com/backend-api/conversation",
            "https://chatgpt.com/",
        ] {
            assert!(
                resolve_conversation_target("chatgpt", Some(url), false, false).is_err(),
                "ungueltige URL wurde angenommen: {url}"
            );
        }
    }

    #[test]
    fn resume_last_braucht_einen_gespeicherten_stand() {
        let _serial = PROVIDER_SESSION_STORE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // Ohne gespeicherte URL ist --resume-last ein klarer Fehler.
        let store = webagent_core::provider_sessions::store_path("chatgpt");
        let _ = std::fs::remove_file(&store);
        let error = resolve_conversation_target("chatgpt", None, true, false)
            .expect_err("ohne gespeicherte URL gibt es kein Ziel");
        assert!(error.contains("keine gespeicherte"), "unerwartet: {error}");

        // Mit gespeicherter URL wird genau diese verwendet.
        let url = "https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df";
        webagent_core::provider_sessions::save_last_conversation_url("chatgpt", url)
            .expect("store schreibbar");
        let target = resolve_conversation_target("chatgpt", None, true, false)
            .expect("gespeicherte URL wird verwendet");
        assert_eq!(target.as_deref(), Some(url));
        let _ = std::fs::remove_file(&store);
    }

    #[test]
    fn resume_lax_zeigt_auf_den_gespeicherten_stand() {
        let _serial = PROVIDER_SESSION_STORE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // --resume-lax nutzt denselben gespeicherten Stand wie --resume-last;
        // der Unterschied ist ausschliesslich die Strenge des Wiederherstellens.
        let store = webagent_core::provider_sessions::store_path("chatgpt");
        let _ = std::fs::remove_file(&store);
        let error = resolve_conversation_target("chatgpt", None, false, true)
            .expect_err("ohne gespeicherte URL gibt es kein Ziel");
        assert!(error.contains("keine gespeicherte"), "unerwartet: {error}");

        let url = "https://chatgpt.com/c/6b221439-3be8-83ed-b3d3-0cfb341565df";
        webagent_core::provider_sessions::save_last_conversation_url("chatgpt", url)
            .expect("store schreibbar");
        let target = resolve_conversation_target("chatgpt", None, false, true)
            .expect("gespeicherte URL wird verwendet");
        assert_eq!(target.as_deref(), Some(url));
        let _ = std::fs::remove_file(&store);
    }

    #[test]
    fn test_startup_reconcile_runs_does_not_panic() {
        let repaired = startup_reconcile_runs();
        let _ = repaired;
    }

    #[test]
    fn test_maintenance_healthy_does_not_panic() {
        // Übt den Gate-Pfad (doctor + watchdog) ohne pytest aus.
        // Der Test besteht, wenn die Prüfung ohne Panic durchläuft.
        maintenance_healthy(false, 60.0);
    }

    #[test]
    fn t1033_diagnose_json_envelope() {
        let v = diagnose_json_value(
            "claude",
            "Ready",
            true,
            false,
            true,
            false,
            false,
            false,
            2,
            false,
            "https://claude.ai/new",
            "skipped",
            true,
            None,
        );
        assert_eq!(v["schema_version"], CHECK_JSON_SCHEMA_VERSION);
        assert_eq!(v["command"], "diagnose");
        assert_eq!(v["ok"], true);
        assert_eq!(v["brain"], "claude");
        assert_eq!(v["healthy"], true);
        assert_eq!(v["send_probe"], "skipped");
        assert!(v.get("url").is_some());
        assert!(v.get("composer_found").is_some());
        assert_eq!(v["send_button_visible"], false);
        assert_eq!(v["send_button_disabled"], false);
        assert_eq!(v["send_button_clickable"], false);
    }

    #[test]
    fn diagnose_json_reports_thread_match_and_hash() {
        let url = "https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2";
        let matched = diagnose_json_value(
            "muse",
            "Ready",
            true,
            false,
            true,
            false,
            false,
            false,
            2,
            false,
            url,
            "skipped",
            true,
            Some(true),
        );
        assert_eq!(matched["ok"], true);
        assert_eq!(matched["thread_match"], true);
        assert_eq!(
            matched["focused_url_sha256"],
            webagent_core::conversation_url::focused_url_sha256(Some(url))
        );
        assert_eq!(matched["send_button_visible"], false);
        assert_eq!(matched["send_button_disabled"], false);
        assert_eq!(matched["send_button_clickable"], false);

        let mismatched = diagnose_json_value(
            "muse",
            "Ready",
            true,
            false,
            true,
            false,
            false,
            false,
            2,
            false,
            "https://muse.ai/",
            "skipped",
            true,
            Some(false),
        );
        assert_eq!(mismatched["ok"], false);
        assert_eq!(mismatched["thread_match"], false);
        assert_eq!(mismatched["send_button_visible"], false);
        assert_eq!(mismatched["send_button_disabled"], false);
        assert_eq!(mismatched["send_button_clickable"], false);
        assert_eq!(
            mismatched["focused_url_sha256"],
            webagent_core::conversation_url::focused_url_sha256(Some("https://muse.ai/"))
        );
        assert!(!mismatched
            .to_string()
            .contains("focused_url_sha256\": \"https://"));
    }

    #[test]
    fn diagnose_json_none_thread_match_is_mismatch() {
        // None (kein --conversation-url) zaehlt als Mismatch: ok muss false sein,
        // damit send_probe vor dem Fill/Send abgebrochen wird.
        let url = "https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2";
        let none_match = diagnose_json_value(
            "muse", "Ready", true, false, true, false, false, false, 2, false, url, "failed", true,
            None,
        );
        assert_eq!(none_match["ok"], false);
        assert_eq!(none_match["thread_match"], serde_json::Value::Null);
        // Bei None ist focused_url_sha256 nicht im Payload (nur bei Some gesetzt).
        assert_eq!(none_match.get("focused_url_sha256"), None);
    }

    #[test]
    fn diagnose_combination_conversation_url_and_send_probe_allowed() {
        // --conversation-url und --send-probe sind kombinierbar; thread_match=true
        // ergibt ok=true, keinerlei Abbruch vor dem Send.
        let url = "https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2";
        let combo = diagnose_json_value(
            "muse",
            "Ready",
            true,
            false,
            true,
            false,
            false,
            false,
            2,
            false,
            url,
            "ok",
            true,
            Some(true),
        );
        assert_eq!(combo["ok"], true);
        assert_eq!(combo["thread_match"], true);
        assert_eq!(combo["send_probe"], "ok");
    }

    #[test]
    fn pinned_muse_thread_url_validates_and_matches_only_exact_thread() {
        let url = "https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2";
        assert_eq!(
            webagent_core::provider_sessions::validate_conversation_url("muse", url).as_deref(),
            Ok(url)
        );
        let id = webagent_core::conversation_url::thread_id_from_url(url)
            .expect("pinned Muse thread id");
        assert_eq!(id, "68132a24-52af-4733-90dc-4967300632c2");
        assert!(webagent_core::conversation_url::focused_url_matches_thread_id(url, &id));
        assert!(
            !webagent_core::conversation_url::focused_url_matches_thread_id(
                "https://muse.ai/",
                &id
            )
        );
        assert!(webagent_core::provider_sessions::validate_conversation_url(
            "muse",
            "https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2?x=1"
        )
        .is_err());
    }

    #[test]
    fn decide_probe_send_requires_conversation_when_pinned() {
        // Kombination --conversation-url + --send-probe: strikte Relay-Session
        // mit der gepinnten URL (kein stiller Chat-Wechsel).
        let url = "https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2";
        match decide_probe_send(true, Some(url), Some(true)) {
            Ok(ProbeSendMode::RequiredConversation(u)) => assert_eq!(u, url),
            Ok(_) => panic!("Expected RequiredConversation"),
            Err(e) => panic!("Unexpected error: {e}"),
        }
    }

    #[test]
    fn decide_probe_send_aborts_on_mismatch_before_send() {
        let url = "https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2";
        assert!(decide_probe_send(true, Some(url), Some(false)).is_err());
    }

    #[test]
    fn decide_probe_send_aborts_on_none_before_send() {
        let url = "https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2";
        assert!(decide_probe_send(true, Some(url), None).is_err());
        assert!(decide_probe_send(true, None, Some(true)).is_err());
        assert!(decide_probe_send(true, None, None).is_err());
    }

    #[test]
    fn decide_probe_send_no_probe_uses_single_turn() {
        // Ohne send_probe kein Send, also SingleTurn.
        match decide_probe_send(false, None, None) {
            Ok(ProbeSendMode::SingleTurn) => {}
            _ => panic!("Expected SingleTurn"),
        }
        match decide_probe_send(false, Some("https://muse.ai/"), Some(true)) {
            Ok(ProbeSendMode::SingleTurn) => {}
            _ => panic!("Expected SingleTurn"),
        }
    }
}
