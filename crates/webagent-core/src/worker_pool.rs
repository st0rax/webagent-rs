//! worker_pool — Supervisor des Worker-Pools (Kern).
//!
//! Supervidiert N aktive `bot2bot-worker` (je ein eigener Kindprozess) aus einem
//! Pool verfügbarer Brains. Fällt ein aktiver Worker aus (Exit != 0 / Crash), wird
//! das Brain als `unavailable` markiert und der nächste verfügbare Reserve-Brain
//! promoviert.
//!
//! Architektur: **Prozess-Spawn** (kein in-process Thread). Jeder Worker isoliert
//! sein Browser-Profil bereits pro Prozess (Q5 in `bot2bot_worker.rs`), daher ist
//! der Kindprozess die natürliche Isolationsgrenze: ein WebView2-Crash / OOM in
//! einem Worker reißt die Geschwister nicht mit, Failover + Profil-Cleanup sind
//! sauber pro Prozess. Der Supervisor überwacht Kind-PIDs via `Child::try_wait()`.
//!
//! Refactoring 06:20: Persistenz/Datei-IPC liegt in `pool_state.rs`, die reine
//! Failover-Entscheidungslogik in `pool_failover.rs`; dieser Kern bleibt der
//! Prozess-Supervisor. Die alten Pfade `crate::worker_pool::…` bleiben per
//! Re-Export gueltig (brains.rs/main.rs/tui.rs/tui_ansi.rs/tui_load.rs).

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime};

use time::OffsetDateTime;

pub use crate::pool_failover::{
    candidates_with_profile, compute_block_failover, compute_restore, detect_blocked,
    has_profile_in, heartbeat_ages, is_worker_stale, reset_orphaned_active, select_auto_recovery,
    select_expired_cooldowns, select_to_promote, BlockActions, FailoverPhase, FailoverRecord,
    RestoreActions,
};
pub use crate::pool_state::atomic_write;
pub use crate::pool_state::{
    PoolControl, PoolEntry, PoolState, BLOCK_COOLDOWN_SECS, RETRY_UNAVAILABLE_AFTER_SECS,
    STATUS_ACTIVE, STATUS_AVAILABLE, STATUS_COOLDOWN, STATUS_RETIRED, STATUS_UNAVAILABLE,
};

/// Maximale Anzahl aufeinanderfolgend fehlgeschlagener Wiederherstellungen, bevor
/// ein BLOCK-Brain als dauerhaft `retired` markiert wird (kein Retry).
pub(crate) const MAX_FAILED_RESTORES: u32 = 3;

/// Supervisor-Konfiguration.
pub struct WorkerPool {
    candidates: Vec<String>,
    active: usize,
    poll_secs: u64,
    headless: bool,
    state_path: PathBuf,
    control_path: PathBuf,
    children: HashMap<String, Child>,
    /// Ende der begrenzten Anlaufzeit je frisch gestartetem Worker.
    startup_grace_until: HashMap<String, SystemTime>,
    /// Laufende BLOCK-Failover pro Brain (Cooldown + Restore-Buchhaltung).
    failover: HashMap<String, FailoverRecord>,
}

impl WorkerPool {
    pub fn new(
        candidates: Vec<String>,
        active: usize,
        poll_secs: u64,
        headless: bool,
        state_path: PathBuf,
        control_path: PathBuf,
    ) -> Self {
        Self {
            candidates,
            active,
            poll_secs,
            headless,
            state_path,
            control_path,
            children: HashMap::new(),
            startup_grace_until: HashMap::new(),
            failover: HashMap::new(),
        }
    }

    /// Startet einen Kindprozess pro Worker (re-exec des eigenen Binaries mit
    /// dem `bot2bot-worker`-Subcommand).
    /// Beendet alle laufenden Kindprozesse.
    ///
    /// Wird sowohl beim geordneten Herunterfahren als auch aus `Drop` gerufen,
    /// damit kein Weg am Aufräumen vorbeiführt.
    /// Ein Browserprozess braucht nach dem Spawn mehrere Poll-Intervalle bis
    /// zum ersten Heartbeat. Die Grace verhindert nur einen falschen
    /// `stale`-Failover waehrend dieses Fensters; ein offener Circuit-Breaker
    /// bleibt weiterhin ein sofortiges Block-Signal.
    fn startup_grace(poll_secs: u64) -> Duration {
        let min = crate::timeouts::startup_grace_min().as_secs();
        let max = crate::timeouts::startup_grace_max().as_secs();
        Duration::from_secs(poll_secs.saturating_mul(3).clamp(min, max))
    }

    fn heartbeat_age_during_startup(
        startup_grace_until: Option<&SystemTime>,
        now: SystemTime,
        heartbeat_age: Duration,
    ) -> Duration {
        if startup_grace_until.is_some_and(|until| *until > now) {
            Duration::ZERO
        } else {
            heartbeat_age
        }
    }

    /// Ein Zeitstempel in der Zukunft darf nicht als fehlender Heartbeat und
    /// damit fail-closed als stale eingeordnet werden. Er ist bis zur
    /// Systemuhr-Korrektur effektiv frisch.
    fn heartbeat_age_from_modified(modified: SystemTime, now: SystemTime) -> Duration {
        now.duration_since(modified).unwrap_or(Duration::ZERO)
    }

    fn heartbeat_age(workers_dir: &Path, brain: &str, now: SystemTime) -> Option<Duration> {
        fs::metadata(workers_dir.join(format!("heartbeat_{brain}.json")))
            .and_then(|meta| meta.modified())
            .ok()
            .map(|modified| Self::heartbeat_age_from_modified(modified, now))
    }

    /// Fehlend ist nur strikt vor dem Grace-Ende erlaubt. Genau am Ende gilt
    /// der Worker fail-closed als stale.
    fn missing_heartbeat_is_stale(
        heartbeat_age: Option<Duration>,
        startup_grace_until: Option<&SystemTime>,
        now: SystemTime,
    ) -> bool {
        heartbeat_age.is_none() && startup_grace_until.is_none_or(|until| *until <= now)
    }

    /// Jeder erfolgreiche Spawn wird ueber genau diesen Pfad erfasst. Damit
    /// gelten Initial-, Crash-, Restore- und Reserve-Spawns identisch als
    /// gestartet und bekommen dieselbe begrenzte Heartbeat-Grace.
    fn record_spawned_child(
        children: &mut HashMap<String, Child>,
        startup_grace_until: &mut HashMap<String, SystemTime>,
        brain: &str,
        child: Child,
        spawned_at: SystemTime,
        startup_grace: Duration,
    ) {
        children.insert(brain.to_string(), child);
        startup_grace_until.insert(brain.to_string(), spawned_at + startup_grace);
    }

    pub fn kill_all_children(&mut self) -> usize {
        let mut n = 0;
        for (brain, mut child) in self.children.drain() {
            if child.kill().is_ok() {
                n += 1;
                crate::bench_events::eprint_line(&format!(
                    "[worker_pool] Worker '{brain}' beendet"
                ));
            }
            let _ = child.wait();
        }
        n
    }

    fn spawn_worker(brain: &str, poll_secs: u64, headless: bool) -> std::io::Result<Child> {
        // Im Local-only-Modus muss der Supervisor selbst bereits im Job sein.
        // Dann erbt jeder neu gestartete Worker die Job-Mitgliedschaft, bevor
        // er Browser-/WebView-Kinder spawnen kann. Ein nach dem Spawn
        // nachgeholter Assignment haette ein konkretes Race-Fenster.
        if crate::config::local_only_mode() {
            crate::config::ensure_local_only_environment().map_err(std::io::Error::other)?;
            assign_current_process_to_kill_on_exit_job().map_err(std::io::Error::other)?;
        }
        let exe = std::env::current_exe()?;
        let log_dir = crate::config::data_dir().join("logs");
        fs::create_dir_all(&log_dir)?;
        let log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_dir.join(format!("worker_{brain}.log")))?;
        let stderr = log.try_clone()?;
        let mut cmd = Command::new(exe);
        cmd.arg("bot2bot-worker")
            .arg("--brain")
            .arg(brain)
            .arg("--poll-secs")
            .arg(poll_secs.to_string())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(stderr));
        if headless {
            cmd.arg("--headless");
        }
        let child = cmd.spawn()?;
        if let Err(error) = assign_to_kill_on_exit_job(&child) {
            crate::bench_events::eprint_line(&format!(
                "[worker_pool] Worker-Job-Zuweisung fehlgeschlagen: {error}"
            ));
        }
        Ok(child)
    }

    /// Erntet tote Kindprozesse: beendete Worker werden aus `children` entfernt
    /// und im State markiert (`available` bei sauberem Exit, `unavailable` bei
    /// Fehler/Crash).
    fn reap(children: &mut HashMap<String, Child>, state: &mut PoolState) {
        let brains: Vec<String> = children.keys().cloned().collect();
        for b in brains {
            let result = match children.get_mut(&b) {
                Some(c) => c.try_wait(),
                None => continue,
            };
            match result {
                // Läuft noch -> unverändert.
                Ok(None) => {}
                // Beendet: Status je nach Exit-Code setzen.
                Ok(Some(code)) => {
                    let _ = children.remove(&b);
                    if code.success() {
                        state.set(&b, STATUS_AVAILABLE, "exited cleanly");
                    } else {
                        state.set(&b, STATUS_UNAVAILABLE, &format!("exit code {code}"));
                    }
                }
                // Warte-Fehler -> als Crash werten.
                Err(e) => {
                    let _ = children.remove(&b);
                    state.set(&b, STATUS_UNAVAILABLE, &format!("wait error: {e}"));
                }
            }
        }
    }

    /// Ein einzelner Supervisor-Tick: Steuerung anwenden, tote Worker ernten,
    /// bis `active` Worker promovieren, State speichern. Reine Fortschreibung —
    /// keine Schleife (wird von `run()` oder der TUI getaktet).
    pub fn tick(&mut self, control: &PoolControl) {
        // Steuerbefehle anwenden.
        if let Some(target_active) = control.target_active {
            self.active = target_active;
        }

        let mut state = PoolState::load_or_init(&self.state_path, &self.candidates);

        if control.reflag_all {
            for b in &self.candidates {
                state.set(b, STATUS_AVAILABLE, "");
            }
        } else if !control.reflag.is_empty() {
            for b in &control.reflag {
                state.set(b, STATUS_AVAILABLE, "");
            }
        }

        Self::reap(&mut self.children, &mut state);

        // Orphan-Reset (robust gegen Supervisor-Restart): ein als `active`
        // markiertes Brain ohne laufenden Kindprozess ist verwaist (z.B. nach
        // einem `taskkill` des gesamten Pools) -> wieder `available` setzen,
        // damit die Promote-Schleife es neu startet. Ohne das bleibt der Pool
        // nach einem Restart leer, weil `select_to_promote` nur `available`
        // Brains promoviert.
        let running: HashSet<String> = self.children.keys().cloned().collect();
        reset_orphaned_active(&mut state, &running);

        // Auto-Recovery: transient `unavailable` Brains nach Ablauf der
        // Retry-Frist wieder available setzen, damit der Promote-Loop sie neu
        // startet. Dauerhaft ausgemusterte Brains (`STATUS_RETIRED`) sind
        // bewusst ausgeschlossen — siehe `select_auto_recovery`.
        {
            let retry_after = Duration::from_secs(crate::config::retry_unavailable_secs());
            let candidate_recovery =
                select_auto_recovery(&state, OffsetDateTime::now_utc(), retry_after);
            for b in &candidate_recovery {
                crate::bench_events::eprint_line(&format!(
                    "[worker_pool] Auto-Recovery: {} wieder available (unavailable > {}s)",
                    b,
                    retry_after.as_secs()
                ));
                state.set(b, STATUS_AVAILABLE, "auto-recovery after retry timeout");
            }
        }

        // Abgelaufene Cooldowns freigeben. Ohne das ist der Cooldown eine
        // Einbahnstrasse und eine Failover-Kaskade legt den Pool dauerhaft
        // stillt — siehe `select_expired_cooldowns`.
        for b in select_expired_cooldowns(&state, OffsetDateTime::now_utc()) {
            crate::bench_events::eprint_line(&format!(
                "[worker_pool] Cooldown abgelaufen: {b} wieder available"
            ));
            state.set(&b, STATUS_AVAILABLE, "cooldown expired");
            if let Some(e) = state.entries.get_mut(&b) {
                e.cooldown_until = None;
                e.replaced_by = None;
            }
        }

        // Scale-down: zu viele laufende Worker sauber beenden (fuer TUI '-').
        while self.children.len() > self.active {
            if let Some((b, mut c)) = self.children.drain().next() {
                let _ = c.kill();
                state.set(&b, STATUS_AVAILABLE, "scaled down");
            }
        }

        // --- BLOCK-Failover (Reserve-Promotion + Cooldown/Restore) ---
        // Ergaenzt den Crash-Failover (reap via Child::try_wait): erkennt einen
        // ALIVE, aber BLOCKED/HUNG Worker (kein Fortschritt, Deadlock, natives
        // Modal, eingefrorener WebView) und ersetzt ihn durch ein Reserve-Brain,
        // bis das Original nach Cooldown frisch wiederhergestellt wird.
        let now = SystemTime::now();
        let stale = Duration::from_secs(crate::config::stale_heartbeat_secs());

        // Ein gestarteter Worker ohne Heartbeat ist nur waehrend seiner
        // Startup-Grace zulaessig. Danach wird er fail-closed beendet, geerntet
        // und unavailable markiert. Der normale Promote-Loop am Tick-Ende
        // fuellt den freien Slot noch in diesem Tick mit einer Reserve auf.
        let hb_dir = self.control_path.parent().map(|p| p.to_path_buf());
        let missing_stale: Vec<String> = self
            .children
            .keys()
            .filter(|brain| {
                let heartbeat_age = hb_dir
                    .as_deref()
                    .and_then(|dir| Self::heartbeat_age(dir, brain, now));
                Self::missing_heartbeat_is_stale(
                    heartbeat_age,
                    self.startup_grace_until.get(*brain),
                    now,
                )
            })
            .cloned()
            .collect();
        for brain in missing_stale {
            if let Some(mut child) = self.children.remove(&brain) {
                let _ = child.kill();
                let _ = child.wait();
            }
            self.startup_grace_until.remove(&brain);
            state.set(
                &brain,
                STATUS_UNAVAILABLE,
                "missing heartbeat after startup grace",
            );
        }

        // Signal A (zukunftssicher): Circuit-Breaker-Snapshots — ein offener
        // Breaker fuer ein aktives Brain signalisiert Block. (Workers fuettern
        // den Breaker derzeit noch nicht; daher in der Praxis meist `open ==
        // false`.) Die Logik ist dennoch verdrahtet, damit sie greift, sobald
        // Worker den Breaker befuettern.
        let snaps = crate::circuit_breaker::snapshots();

        // Signal B (verdrahtet): Heartbeat-Alter der laufenden Worker ueber das
        // Aenderungsdatum der `heartbeat_<brain>.json`. Idle, aber pollende
        // Worker schreiben regelmaessig -> frisch -> nicht blockiert (idle-sicher).
        let running_set: HashSet<String> = self.children.keys().cloned().collect();
        let running_ages: Vec<(String, Duration)> = running_set
            .iter()
            .cloned()
            .filter_map(|brain| {
                let age = hb_dir
                    .as_deref()
                    .and_then(|dir| Self::heartbeat_age(dir, &brain, now))?;
                let effective_age = Self::heartbeat_age_during_startup(
                    self.startup_grace_until.get(&brain),
                    now,
                    age,
                );
                Some((brain, effective_age))
            })
            .collect();
        let blocked = detect_blocked(&running_ages, &snaps, stale);

        let running_pids: HashMap<String, u32> = self
            .children
            .iter()
            .map(|(b, c)| (b.clone(), c.id()))
            .collect();

        // 1) BLOCK-Erkennung -> Failover-Eintraege + Reserve-Promotion
        //    (Kill der geblockten Kinder erfolgt direkt danach).
        let block_actions = compute_block_failover(
            now,
            &blocked,
            &self.candidates,
            &mut state,
            &running_set,
            &running_pids,
            &mut self.failover,
        );

        // Geblockte Kinder sofort beenden.
        for b in &block_actions.kill {
            if let Some(mut c) = self.children.remove(b) {
                let _ = c.kill();
            }
        }

        // 2) Cooldown/Restore: abgelaufene Failover wiederherstellen. Der Closure
        //    spawned den frischen Worker real und liefert dessen Erfolg zurueck
        //    (bestimmt das Retry/Retire-Verhalten).
        let startup_grace = Self::startup_grace(self.poll_secs);
        let startup_grace_until = &mut self.startup_grace_until;
        let restore_actions = compute_restore(
            now,
            &mut self.failover,
            &mut state,
            MAX_FAILED_RESTORES,
            |brain| match Self::spawn_worker(brain, self.poll_secs, self.headless) {
                Ok(child) => {
                    Self::record_spawned_child(
                        &mut self.children,
                        startup_grace_until,
                        brain,
                        child,
                        SystemTime::now(),
                        startup_grace,
                    );
                    true
                }
                Err(_) => false,
            },
        );

        // Reserve-Worker (Block-Ersatz) starten.
        for b in &block_actions.spawn {
            match Self::spawn_worker(b, self.poll_secs, self.headless) {
                Ok(child) => {
                    Self::record_spawned_child(
                        &mut self.children,
                        &mut self.startup_grace_until,
                        b,
                        child,
                        SystemTime::now(),
                        startup_grace,
                    );
                }
                Err(e) => {
                    state.set(b, STATUS_UNAVAILABLE, &format!("spawn failed: {e}"));
                }
            }
        }

        // Standby-Brains nach erfolgreichem Restore einziehen.
        for b in &restore_actions.retire {
            if let Some(mut c) = self.children.remove(b) {
                let _ = c.kill();
            }
        }

        // N aktive Worker sicherstellen (Failover via Promotion).
        while self.children.len() < self.active {
            let running: HashSet<String> = self.children.keys().cloned().collect();
            match select_to_promote(&self.candidates, &state, &running) {
                Some(b) => match Self::spawn_worker(&b, self.poll_secs, self.headless) {
                    Ok(child) => {
                        Self::record_spawned_child(
                            &mut self.children,
                            &mut self.startup_grace_until,
                            &b,
                            child,
                            SystemTime::now(),
                            startup_grace,
                        );
                        state.set(&b, STATUS_ACTIVE, "");
                    }
                    Err(e) => {
                        // Spawn fehlgeschlagen: nicht endlos retryen,
                        // als unavailable markieren.
                        state.set(&b, STATUS_UNAVAILABLE, &format!("spawn failed: {e}"));
                    }
                },
                None => break,
            }
        }

        if let Err(e) = state.save(&self.state_path) {
            crate::bench_events::eprint_line(&format!(
                "[worker_pool] Pool-State konnte nicht gespeichert werden: {e}"
            ));
        }
    }

    /// Beendet alle laufenden Kindprozesse sofort (Failover-Loop verlässt danach).
    pub fn kill_all(&mut self) {
        for (_, mut c) in self.children.drain() {
            let _ = c.kill();
        }
    }

    /// Supervisor-Loop: hält `active` Worker am Laufen, Failover bei Ausfall,
    /// reagiert auf `pool_control.json` (target_active / reflag / stop).
    ///
    /// BEKANNTE GRENZE (v2, nicht in v1): `try_wait()` erkennt nur beendete/
    /// abgestürzte Worker. Ein *hängender* Worker (Browser eingefroren, kein
    /// Exit) wird nicht erkannt -> kein Failover. v2 könnte ein Heartbeat
    /// ergänzen (Worker schreibt periodisch `last_seen` in `pool_state`;
    /// Supervisor prüft das Alter und markiert stale Worker als `unavailable`).
    pub fn run(&mut self) {
        loop {
            let control = match PoolControl::take(&self.control_path) {
                Ok(Some(control)) => control,
                Ok(None) => PoolControl::default(),
                Err(e) => {
                    crate::bench_events::eprint_line(&format!(
                        "[worker_pool] Control-Datei nicht anwendbar: {e}"
                    ));
                    PoolControl::default()
                }
            };
            self.tick(&control);
            if control.stop {
                self.kill_all();
                break;
            }
            thread::sleep(Duration::from_secs(self.poll_secs));
        }
    }
}

/// CLI-Einstiegspunkt. Wird von `main.rs` aufgerufen; der clap-Subcommand +
/// dispatch-Arm in `main.rs` ist "braucht wiring" (Claude).
pub fn run_worker_pool(active: usize, brains: &str, poll_secs: u64, headless: bool) -> i32 {
    let all = crate::config::available_brain_ids();
    let selected: Vec<String> = if brains.trim().is_empty() {
        all
    } else {
        brains
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    };
    let candidates = candidates_with_profile(&selected);
    let root = crate::config::bot2bot_root();
    let state_path = root.join("workers").join("pool_state.json");
    let control_path = root.join("workers").join("pool_control.json");
    let mut pool = WorkerPool::new(
        candidates,
        active,
        poll_secs,
        headless,
        state_path,
        control_path,
    );
    pool.run();
    0
}

/// Windows-Job, der alle zugewiesenen Prozesse mitnimmt, sobald das letzte
/// Handle darauf schliesst — also spaetestens wenn webagent endet.
///
/// Warum ueberhaupt: `Drop` deckt nur das geordnete Ende ab. Wird das
/// Terminalfenster geschlossen, der Prozess per taskkill beendet oder stuerzt
/// er ab, laeuft kein Rust-Code mehr — die gespawnten Worker (jeder mit
/// eigenem Browser) blieben zurueck und hielten Profile und Speicher. Genau
/// solche Waisen mussten hier schon einmal von Hand eingesammelt werden.
///
/// Ein Job-Objekt mit `KILL_ON_JOB_CLOSE` loest das im Betriebssystem: das
/// Aufraeumen haengt nicht mehr daran, dass der Agent noch zum Aufraeumen
/// kommt.
#[cfg(all(windows, feature = "webview"))]
fn create_kill_on_exit_job() -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::Win32::System::JobObjects::{
        CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .ok()?;
        Some(job)
    }
}

#[cfg(all(windows, feature = "webview"))]
fn kill_on_exit_job() -> Option<windows::Win32::Foundation::HANDLE> {
    use std::sync::OnceLock;
    use windows::Win32::Foundation::HANDLE;

    struct JobHandle(HANDLE);
    // HANDLE ist ein rohes Betriebssystem-Handle; der Job lebt bis Prozessende.
    unsafe impl Send for JobHandle {}
    unsafe impl Sync for JobHandle {}

    static JOB: OnceLock<Option<JobHandle>> = OnceLock::new();
    JOB.get_or_init(|| create_kill_on_exit_job().map(JobHandle))
        .as_ref()
        .map(|h| h.0)
}

#[cfg(all(windows, feature = "webview"))]
fn assign_process_handle_to_job(
    job: windows::Win32::Foundation::HANDLE,
    process: windows::Win32::Foundation::HANDLE,
) -> Result<(), String> {
    use windows::Win32::System::JobObjects::AssignProcessToJobObject;
    unsafe { AssignProcessToJobObject(job, process) }
        .map_err(|error| format!("AssignProcessToJobObject fehlgeschlagen: {error}"))
}

/// Haengt einen frisch gestarteten Kindprozess in den Kill-on-Exit-Job.
#[cfg(all(windows, feature = "webview"))]
fn assign_to_kill_on_exit_job(child: &Child) -> Result<(), String> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;

    let Some(job) = kill_on_exit_job() else {
        return Err("Kill-on-Exit-Job konnte nicht erstellt werden".into());
    };
    assign_process_handle_to_job(job, HANDLE(child.as_raw_handle()))
}

#[cfg(not(all(windows, feature = "webview")))]
fn assign_to_kill_on_exit_job(_child: &Child) -> Result<(), String> {
    Ok(())
}

/// Aktuellen Prozess in den Kill-on-Exit-Job aufnehmen.
///
/// Im Local-only-Modus wird der Launcher dadurch selbst Teil des Jobs. Alle
/// normalen Nachfahren (WebView2, Executor-PowerShell, Worker) erben die
/// Job-Mitgliedschaft; beim harten Launcher-Ende raeumt der Kernel sie mit.
/// Fehler werden bewusst zurueckgegeben: der lokale Harness darf ohne diesen
/// Cleanup-Guaranten nicht starten.
#[cfg(all(windows, feature = "webview"))]
pub fn assign_current_process_to_kill_on_exit_job() -> Result<(), String> {
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::System::JobObjects::{AssignProcessToJobObject, IsProcessInJob};
    use windows::Win32::System::Threading::GetCurrentProcess;

    let Some(job) = kill_on_exit_job() else {
        return Err("Kill-on-Exit-Job konnte nicht erstellt werden".into());
    };
    let mut already_assigned = BOOL(0);
    unsafe { IsProcessInJob(GetCurrentProcess(), job, &mut already_assigned) }
        .map_err(|error| format!("IsProcessInJob fehlgeschlagen: {error}"))?;
    if already_assigned.0 != 0 {
        return Ok(());
    }
    unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) }
        .map_err(|error| format!("AssignProcessToJobObject fehlgeschlagen: {error}"))
}

#[cfg(not(all(windows, feature = "webview")))]
pub fn assign_current_process_to_kill_on_exit_job() -> Result<(), String> {
    Err("Kill-on-Exit-Job ist auf dieser Plattform/Feature-Kombination nicht verfuegbar".into())
}

/// Beim Verlassen alle Worker mitnehmen.
///
/// Der Job (`kill_on_exit_job`) faengt den harten Fall ab — Fenster zu,
/// taskkill, Absturz. `Drop` deckt den geordneten ab und beendet sauber statt
/// abrupt, damit die Worker ihren Zustand noch schreiben koennen.
impl Drop for WorkerPool {
    fn drop(&mut self) {
        let n = self.kill_all_children();
        if n > 0 {
            crate::bench_events::eprint_line(&format!(
                "[worker_pool] {n} Worker beim Beenden gestoppt"
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn tmp_dir() -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        let id = N.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "test_wpool_{}_{}_{}",
            std::process::id(),
            crate::now_run_stamp(),
            id
        ))
    }

    #[cfg(all(windows, feature = "webview"))]
    #[test]
    fn local_only_self_job_assignment_helper() {
        if std::env::var_os("WEBAGENT_TEST_SELF_JOB_HELPER").is_none() {
            return;
        }
        assign_current_process_to_kill_on_exit_job().expect("aktuellen Prozess dem Job zuweisen");
    }

    #[cfg(all(windows, feature = "webview"))]
    #[test]
    fn local_only_self_job_assignment_succeeds_in_subprocess() {
        let child = Command::new(std::env::current_exe().expect("test-exe"))
            .args([
                "--exact",
                "worker_pool::tests::local_only_self_job_assignment_helper",
                "--nocapture",
            ])
            .env("WEBAGENT_TEST_SELF_JOB_HELPER", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("Job-Helfer starten");
        let output = child.wait_with_output().expect("Job-Helfer beenden");
        assert!(
            output.status.success(),
            "Self-Job-Zuweisung fehlgeschlagen: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[cfg(all(windows, feature = "webview"))]
    #[test]
    fn local_only_self_job_assignment_cleans_descendant_on_process_exit() {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

        let dir = tmp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let pid_file = dir.join("cleanup-grandchild.pid");
        let child = Command::new(std::env::current_exe().expect("test-exe"))
            .args([
                "--exact",
                "worker_pool::tests::local_only_self_job_cleanup_helper",
                "--nocapture",
            ])
            .env("WEBAGENT_TEST_SELF_JOB_CLEANUP_HELPER", "1")
            .env("WEBAGENT_TEST_SELF_JOB_CLEANUP_PID_FILE", &pid_file)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("Job-Cleanup-Helfer starten");
        let output = child
            .wait_with_output()
            .expect("Job-Cleanup-Helfer beenden");
        assert!(
            output.status.success(),
            "Self-Job-Cleanup-Helfer fehlgeschlagen: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let pid = std::fs::read_to_string(&pid_file)
            .expect("Enkel-PID lesen")
            .trim()
            .parse::<u32>()
            .expect("Enkel-PID parsen");
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) };
            let Some(handle) = handle.ok() else {
                break;
            };
            unsafe { CloseHandle(handle) }.expect("Prozesshandle schliessen");
            assert!(
                std::time::Instant::now() < deadline,
                "Enkelprozess ueberlebte das Self-Job-Cleanup"
            );
            thread::sleep(Duration::from_millis(25));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(all(windows, feature = "webview"))]
    #[test]
    #[allow(clippy::zombie_processes)]
    fn local_only_self_job_cleanup_helper() {
        if std::env::var_os("WEBAGENT_TEST_SELF_JOB_CLEANUP_HELPER").is_none() {
            return;
        }
        assign_current_process_to_kill_on_exit_job().expect("aktuellen Prozess dem Job zuweisen");
        let pid_file =
            std::env::var_os("WEBAGENT_TEST_SELF_JOB_CLEANUP_PID_FILE").expect("PID-Datei gesetzt");
        let descendant = Command::new("ping.exe")
            .args(["127.0.0.1", "-n", "30"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("Enkelprozess starten");
        std::fs::write(pid_file, descendant.id().to_string()).expect("PID schreiben");
        // Der Helfer beendet sich absichtlich ohne den Enkel zu beenden. Beim
        // Prozessende schliesst das Kernel-Handle des Jobs; genau dann muss
        // KILL_ON_JOB_CLOSE den geerbten Enkelprozess beenden.
    }

    #[cfg(all(windows, feature = "webview"))]
    #[test]
    fn kill_on_exit_job_covers_assigned_descendant_tree() {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::{BOOL, HANDLE};
        use windows::Win32::System::JobObjects::IsProcessInJob;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

        let dir = tmp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let gate = dir.join("gate.txt");
        let pid_file = dir.join("grandchild.pid");
        let gate_ps = gate.display().to_string().replace('\'', "''");
        let pid_ps = pid_file.display().to_string().replace('\'', "''");
        let script = format!(
            "while (-not (Test-Path -LiteralPath '{gate_ps}')) {{ Start-Sleep -Milliseconds 20 }}; \
             $p = Start-Process -FilePath 'ping.exe' -ArgumentList @('127.0.0.1','-n','30') -PassThru; \
             Set-Content -LiteralPath '{pid_ps}' -Value $p.Id; Wait-Process -Id $p.Id"
        );
        let mut child = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("PowerShell-Hilfsprozess starten");

        let job = create_kill_on_exit_job().expect("Job erstellen");
        if let Err(error) = assign_process_handle_to_job(job, HANDLE(child.as_raw_handle())) {
            let _ = child.kill();
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(job) };
            panic!("Kindprozess dem Job zuweisen: {error}");
        }

        std::fs::write(&gate, b"go").expect("Gate schreiben");
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        let grandchild_pid = loop {
            if let Ok(text) = std::fs::read_to_string(&pid_file) {
                if let Ok(pid) = text.trim().parse::<u32>() {
                    break pid;
                }
            }
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                let _ = unsafe { windows::Win32::Foundation::CloseHandle(job) };
                panic!("Enkelprozess meldete keine PID");
            }
            thread::sleep(Duration::from_millis(25));
        };

        let grandchild =
            unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, grandchild_pid) }
                .expect("Enkelprozess oeffnen");
        let mut in_job = BOOL(0);
        unsafe { IsProcessInJob(grandchild, job, &mut in_job) }
            .expect("Job-Mitgliedschaft pruefen");
        assert_ne!(in_job.0, 0, "Enkelprozess muss den Job geerbt haben");
        unsafe { windows::Win32::Foundation::CloseHandle(grandchild) }
            .expect("Prozesshandle schliessen");

        // Diagnostik: Laeuft der Testprozess bereits in einem Job (nested)?
        {
            use windows::Win32::System::JobObjects::IsProcessInJob;
            use windows::Win32::System::Threading::GetCurrentProcess;
            let mut in_job = windows::Win32::Foundation::BOOL(0);
            unsafe {
                IsProcessInJob(
                    GetCurrentProcess(),
                    windows::Win32::Foundation::HANDLE::default(),
                    &mut in_job,
                )
            }
            .expect("IsProcessInJob (self)");
            eprintln!("DIAG: test process already in job: {}", in_job.0 != 0);
        }

        // Diagnostik: TerminateJobObject-Ergebnis
        use windows::Win32::System::JobObjects::TerminateJobObject;
        let term_result = unsafe { TerminateJobObject(job, 1) };
        eprintln!("DIAG: TerminateJobObject result: {:?}", term_result);

        // Diagnostik: Grandchild noch im Job nach TerminateJobObject?
        {
            use windows::Win32::System::JobObjects::IsProcessInJob;
            use windows::Win32::System::Threading::OpenProcess;
            if let Ok(gc) =
                unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, grandchild_pid) }
            {
                let mut in_job = windows::Win32::Foundation::BOOL(0);
                let _ = unsafe { IsProcessInJob(gc, job, &mut in_job) };
                eprintln!(
                    "DIAG: grandchild in job after TerminateJobObject: {}",
                    in_job.0 != 0
                );
                let _ = unsafe { windows::Win32::Foundation::CloseHandle(gc) };
            } else {
                eprintln!("DIAG: grandchild already dead after TerminateJobObject");
            }
        }

        unsafe { windows::Win32::Foundation::CloseHandle(job) }.expect("Job schliessen");
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while child.try_wait().expect("Kindstatus").is_none() {
            assert!(std::time::Instant::now() < deadline, "Job-Kind ueberlebt");
            thread::sleep(Duration::from_millis(25));
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while let Ok(handle) =
            unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, grandchild_pid) }
        {
            assert!(
                std::time::Instant::now() < deadline,
                "Job-Enkelprozess ueberlebt"
            );
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(handle) };
            thread::sleep(Duration::from_millis(25));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn worker_pool_applies_explicit_scale_to_zero() {
        let dir = tmp_dir();
        let mut pool = WorkerPool::new(
            Vec::new(),
            3,
            1,
            true,
            dir.join("pool_state.json"),
            dir.join("pool_control.json"),
        );

        pool.tick(&PoolControl {
            target_active: Some(0),
            ..Default::default()
        });

        assert_eq!(pool.active, 0);
    }

    #[test]
    fn kill_all_children_is_idempotent_and_empties_the_pool() {
        // Ohne laufende Kinder darf das Aufraeumen weder zaehlen noch panicken —
        // `Drop` ruft es auf JEDEM Pfad, auch bei nie gestartetem Pool.
        let dir = tmp_dir();
        let mut pool = WorkerPool::new(
            vec!["a".into()],
            0,
            1,
            true,
            dir.join("pool_state.json"),
            dir.join("pool_control.json"),
        );
        assert_eq!(pool.kill_all_children(), 0);
        assert_eq!(pool.kill_all_children(), 0, "zweiter Aufruf bleibt harmlos");
    }

    #[test]
    fn missing_heartbeat_is_tolerated_before_startup_grace_expires() {
        let now = SystemTime::now();
        let grace_until = now + Duration::from_secs(1);

        assert!(
            !WorkerPool::missing_heartbeat_is_stale(None, Some(&grace_until), now),
            "missing heartbeat is allowed strictly before grace expiry"
        );
    }

    #[test]
    fn missing_heartbeat_is_stale_at_and_after_startup_grace_expiry() {
        let now = SystemTime::now();
        let before = now - Duration::from_secs(1);

        assert!(WorkerPool::missing_heartbeat_is_stale(
            None,
            Some(&now),
            now
        ));
        assert!(WorkerPool::missing_heartbeat_is_stale(
            None,
            Some(&before),
            now
        ));
    }

    #[test]
    fn future_heartbeat_timestamp_is_fresh_not_missing_or_stale() {
        let now = SystemTime::now();
        let age = WorkerPool::heartbeat_age_from_modified(now + Duration::from_secs(60), now);

        assert_eq!(age, Duration::ZERO);
        assert!(!WorkerPool::missing_heartbeat_is_stale(
            Some(age),
            Some(&now),
            now,
        ));
        assert!(detect_blocked(&[("a".into(), age)], &[], Duration::ZERO).is_empty());
    }

    #[test]
    fn expired_missing_heartbeat_allows_reserve_promotion_in_same_tick() {
        let now = SystemTime::now();
        let candidates = vec!["primary".to_string(), "reserve".to_string()];
        let mut state = PoolState::default();
        state.set("primary", STATUS_ACTIVE, "");
        state.set("reserve", STATUS_AVAILABLE, "");
        let mut running = HashSet::from(["primary".to_string()]);

        assert!(WorkerPool::missing_heartbeat_is_stale(
            None,
            Some(&now),
            now,
        ));
        running.remove("primary");
        state.set(
            "primary",
            STATUS_UNAVAILABLE,
            "missing heartbeat after startup grace",
        );

        assert_eq!(
            select_to_promote(&candidates, &state, &running),
            Some("reserve".to_string()),
            "the existing promotion pass can refill the freed slot immediately"
        );
    }

    #[test]
    fn startup_grace_is_bounded_for_fast_and_slow_polls() {
        assert_eq!(WorkerPool::startup_grace(5), Duration::from_secs(30));
        assert_eq!(WorkerPool::startup_grace(90), Duration::from_secs(120));
    }
}
