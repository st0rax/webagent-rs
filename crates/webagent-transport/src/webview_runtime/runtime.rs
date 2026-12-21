//! Public [WebViewRuntime] handle (commands to the UI thread).

use std::fs;
use std::io;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::page_driver::{PageDriverError, Result};

use super::driver::WebViewPageDriver;
use super::lifecycle::run_event_loop;
use super::types::{RuntimeMessage, ViewId};

const LOCK_FILES: [&str; 3] = ["SingletonLock", "SingletonCookie", "SingletonSocket"];

fn remove_lock_entry(path: &Path) -> io::Result<()> {
    // Bei einem Symlink entfernt `remove_file` nur den Link selbst, nicht das Ziel (gewollt).
    fs::remove_file(path)
}

/// Removes stale lock entries for `profile_dir` when `probe` reports the profile is not in use.
///
/// Mitigates TOCTOU races with a concurrent starter by renaming each lock file to a
/// pid-scoped temporary name in `profile_dir` before unlinking (falling back to direct
/// removal if rename is unsupported) and re-checking `probe` before each file. A newly
/// created lock file from a concurrent starter is therefore not unlinked if `probe` now
/// observes an active profile, and `NotFound` errors from parallel cleanup or missing files
/// are tolerated cleanly.
fn clear_stale_webview_locks_with<F>(profile_dir: &Path, probe: F)
where
    F: Fn(&Path) -> bool,
{
    if probe(profile_dir) {
        return;
    }

    for (idx, name) in LOCK_FILES.iter().enumerate() {
        if probe(profile_dir) {
            return;
        }
        let entry = profile_dir.join(name);
        let staging = profile_dir.join(format!(".{name}.stale.{}.{idx}", std::process::id()));
        match fs::rename(&entry, &staging) {
            Ok(()) => {
                if let Err(err) = remove_lock_entry(&staging) {
                    if err.kind() != io::ErrorKind::NotFound {
                        eprintln!(
                            "warn: failed to remove staged webview lock {}: {err}",
                            staging.display()
                        );
                    }
                }
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(_) => {
                if let Err(err) = remove_lock_entry(&entry) {
                    if err.kind() != io::ErrorKind::NotFound {
                        eprintln!(
                            "warn: failed to remove stale webview lock {}: {err}",
                            entry.display()
                        );
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
fn profile_in_use(profile_dir: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;

    let lock_path = profile_dir.join("SingletonLock");
    match fs::symlink_metadata(&lock_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                // Öffnungsverhalten bei Symlinks ist unspezifiziert; konservativ als aktiv behandeln.
                return true;
            }
        }
        Err(err) => {
            return err.kind() != io::ErrorKind::NotFound;
        }
    }

    match fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&lock_path)
    {
        Ok(_file) => false,
        Err(err) => err.kind() != io::ErrorKind::NotFound,
    }
}

#[cfg(any(unix, test))]
fn is_browser_or_webview_context(cmdline: &str) -> bool {
    let lower = cmdline.to_ascii_lowercase();
    lower.contains("--user-data-dir")
        || lower.contains("--remote-debugging-port")
        || lower.contains("--type=")
        || lower.contains("chrome")
        || lower.contains("chromium")
        || lower.contains("webview")
        || lower.contains("webkit")
        || lower.contains("webagent")
}

#[cfg(unix)]
fn profile_in_use(profile_dir: &Path) -> bool {
    let normalized = normalize_profile_path(profile_dir);
    let entries = match fs::read_dir("/proc") {
        Ok(rd) => rd,
        Err(_) => return true,
    };

    for entry in entries.flatten() {
        let pid_name = entry.file_name();
        let pid_str = pid_name.to_string_lossy();
        if !pid_str.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }

        let cmdline_path = entry.path().join("cmdline");
        match fs::read(&cmdline_path) {
            Ok(bytes) => {
                let cmdline = String::from_utf8_lossy(&bytes).replace('\0', " ");
                if is_browser_or_webview_context(&cmdline)
                    && cmdline_matches_profile(&cmdline, &normalized)
                {
                    return true;
                }
            }
            Err(err) => {
                if err.kind() != io::ErrorKind::NotFound {
                    return true;
                }
            }
        }
    }

    false
}

#[cfg(any(unix, test))]
fn normalize_profile_path(profile: &Path) -> std::path::PathBuf {
    let resolved = fs::canonicalize(profile).unwrap_or_else(|_| profile.to_path_buf());
    let raw = resolved.to_string_lossy();
    let trimmed = raw.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        std::path::PathBuf::from(raw.as_ref())
    } else {
        std::path::PathBuf::from(trimmed)
    }
}

#[cfg(any(unix, test))]
fn is_boundary_before(cmdline: &str, idx: usize) -> bool {
    if idx == 0 {
        return false;
    }
    matches!(
        cmdline[..idx].chars().next_back(),
        Some(' ' | '\t' | '=' | ':' | '"' | '\'')
    )
}

#[cfg(any(unix, test))]
fn is_boundary_after(cmdline: &str, end_idx: usize) -> bool {
    if end_idx >= cmdline.len() {
        return true;
    }
    let rest = &cmdline[end_idx..];
    if matches!(rest.chars().next(), Some(' ' | '\t' | ':' | '"' | '\'')) {
        return true;
    }
    let trimmed = rest.trim_start_matches(['/', '\\']);
    if trimmed.len() < rest.len() {
        return trimmed.is_empty()
            || matches!(trimmed.chars().next(), Some(' ' | '\t' | ':' | '"' | '\''));
    }
    false
}

#[cfg(any(unix, test))]
fn cmdline_matches_profile(cmdline: &str, profile: &Path) -> bool {
    let norm_profile = normalize_profile_path(profile);
    let needle = norm_profile.to_string_lossy();
    if needle.is_empty() || needle.as_ref() == "/" {
        return false;
    }

    let mut search_from = 0;
    while let Some(rel_idx) = cmdline[search_from..].find(needle.as_ref()) {
        let idx = search_from + rel_idx;
        let end_idx = idx + needle.len();
        if idx > 0 && is_boundary_before(cmdline, idx) && is_boundary_after(cmdline, end_idx) {
            return true;
        }
        search_from = match cmdline[idx..].chars().next() {
            Some(ch) => idx + ch.len_utf8(),
            None => break,
        };
    }
    false
}

pub fn clear_stale_webview_locks(profile_dir: &Path) {
    clear_stale_webview_locks_with(profile_dir, profile_in_use);
}

pub struct WebViewRuntime {
    tx: Sender<RuntimeMessage>,
    thread: Option<JoinHandle<()>>,
}

impl WebViewRuntime {
    /// Startet den UI-Thread.
    pub fn launch(profile_dir: &Path, headless: bool) -> Result<Self> {
        let profile_dir = profile_dir.to_path_buf();
        std::fs::create_dir_all(&profile_dir)
            .map_err(|e| PageDriverError::Launch(format!("Profilverzeichnis: {e}")))?;
        clear_stale_webview_locks(&profile_dir);

        let (cmd_tx, cmd_rx) = mpsc::channel::<RuntimeMessage>();
        let cmd_tx_thread = cmd_tx.clone();

        let handle = thread::Builder::new()
            .name("webagent-webview".into())
            .spawn(move || run_event_loop(cmd_rx, profile_dir, headless))
            .map_err(|e| PageDriverError::Launch(e.to_string()))?;

        thread::sleep(Duration::from_millis(80));

        Ok(Self {
            tx: cmd_tx_thread,
            thread: Some(handle),
        })
    }

    /// Shutdown mit begrenztem Join + Cookie-Flush-Pause.
    ///
    /// Ohne das: `Drop` verwirft den UI-Thread, WebView2 haelt SingletonLock
    /// noch Sekunden, der naechste `launch` desselben Profils landet in einem
    /// leeren Temp-User-Data (sichtbarer Login-Button trotz Cookie-Datei).
    pub fn shutdown_flush(mut self) {
        let _ = self.tx.send(RuntimeMessage::Shutdown);
        if let Some(handle) = self.thread.take() {
            let (done_tx, done_rx) = mpsc::channel();
            thread::spawn(move || {
                let _ = handle.join();
                let _ = done_tx.send(());
            });
            let _ = done_rx.recv_timeout(Duration::from_secs(8));
        }
        // Kurz warten: volles 5s-Flush nur bei Login (surface::stop_and_flush).
        // Tool-Loops recyclen sonst zu aggressiv → WebView2 Fail-Fast.
        thread::sleep(Duration::from_millis(800));
    }

    /// Öffnet einen neuen Tab und liefert einen [`WebViewPageDriver`].
    ///
    /// **D-2 (Runde 2):** ein **leeres** `url` oeffnet den Tab **ohne**
    /// Navigation (about:blank). Das ist der Weg, den die Startpfade nutzen:
    /// `with_url` wuerde sofort navigieren — die harte Navigation faende damit
    /// **vor** dem Liveness-Gate statt. Mit leerer URL laeuft die Navigation
    /// spaeter durch das Gate.
    pub fn open_page(
        &self,
        profile_dir: &Path,
        url: &str,
        headless: bool,
        title: &str,
    ) -> Result<WebViewPageDriver> {
        let (resp_tx, resp_rx) = mpsc::channel();
        self.tx
            .send(RuntimeMessage::OpenPage {
                profile_dir: profile_dir.to_path_buf(),
                url: url.to_string(),
                headless,
                title: title.to_string(),
                respond: resp_tx,
            })
            .map_err(|_| PageDriverError::Launch("WebView-Thread beendet".into()))?;
        // `start()` has a bounded navigation timeout as well.  A longer
        // internal wait here used to let a wedged WebView outlive the runner's
        // deadline, leaving only a black window and no terminal controller
        // event in the transcript.
        let (_view_id, driver) =
            self.wake_and_wait(resp_rx, webagent_core::timeouts::webview_wake_timeout())?;
        Ok(driver)
    }

    /// Schließt einen Tab.
    pub fn close_page(&self, view_id: ViewId) -> Result<()> {
        let (resp_tx, resp_rx) = mpsc::channel();
        self.tx
            .send(RuntimeMessage::ClosePage {
                view_id,
                respond: resp_tx,
            })
            .map_err(|_| PageDriverError::Protocol("WebView-Thread beendet".into()))?;
        self.wake_and_wait(resp_rx, webagent_core::timeouts::webview_wake_timeout())
    }

    /// Fragt im UI-Thread, ob der Page-Slot zu `view_id` noch existiert.
    ///
    /// Ein fensterseitiges `CloseRequested` entfernt den Slot, aber nicht den
    /// gecachten `PooledTab`. Diese Abfrage ist die einzige verlaessliche
    /// Moeglichkeit, vor dem Wiederverwenden einer Driver-Kopie zu pruefen, ob
    /// das Fenster dahinter noch da ist.
    pub fn page_exists(&self, view_id: ViewId) -> Result<bool> {
        let (resp_tx, resp_rx) = mpsc::channel();
        self.tx
            .send(RuntimeMessage::PageExists {
                view_id,
                respond: resp_tx,
            })
            .map_err(|_| PageDriverError::Protocol("WebView-Thread beendet".into()))?;
        self.wake_and_wait(resp_rx, webagent_core::timeouts::webview_wake_timeout())
    }

    /// Holt ein Tab-Fenster auf den Bildschirm (Brain-Kachelansicht) oder parkt es wieder.
    ///
    /// `None` stellt exakt den Zustand ohne Kachelansicht wieder her: zurueck auf
    /// [`OFFSCREEN_POS`] und wieder aus der Taskleiste. Das Fenster bleibt in
    /// beiden Faellen sichtbar und fokussierbar — `with_visible(false)` wuerde
    /// den Enter-Absendeweg zerstoeren (siehe `open_page`).
    pub fn set_bounds(
        &self,
        view_id: ViewId,
        bounds: Option<crate::panel_sink::Rect>,
    ) -> Result<()> {
        self.set_bounds_within(
            view_id,
            bounds,
            webagent_core::timeouts::webview_wake_timeout(),
        )
    }

    /// Wie [`Self::set_bounds`], aber mit **eigenem** Kanal-Budget.
    ///
    /// D-2 (Runde 2): im Stall-Pfad darf das Onscreen-Holen nicht den
    /// Standard-Wake-Timeout (15 s) je Kommando blockieren — der komplette
    /// Stall-Pfad hat eine eigene, kurze Deadline.
    pub fn set_bounds_within(
        &self,
        view_id: ViewId,
        bounds: Option<crate::panel_sink::Rect>,
        timeout: Duration,
    ) -> Result<()> {
        let (resp_tx, resp_rx) = mpsc::channel();
        self.tx
            .send(RuntimeMessage::SetBounds {
                view_id,
                bounds,
                respond: resp_tx,
            })
            .map_err(|_| PageDriverError::Protocol("WebView-Thread beendet".into()))?;
        self.wake_and_wait(resp_rx, timeout)
    }

    /// Holt den Fokus ausdruecklich auf eine Kachel (`focus = true`) oder gibt
    /// ihn ans Terminalfenster zurueck (`focus = false`).
    ///
    /// Der Normalfall ist „kein Fokus": jedes Kachelfenster traegt
    /// `WS_EX_NOACTIVATE`, damit ein Klick oder ein Auftauchen auf dem Schirm
    /// dem Terminal nicht mitten im Tippen den Fokus wegreisst. Nur dieser
    /// Aufruf nimmt das Flag fuer die Dauer der Uebernahme weg — angestossen
    /// ausschliesslich durch Alt+Nummer bzw. Esc in der TUI.
    pub fn focus_view(&self, view_id: ViewId, focus: bool) -> Result<()> {
        self.focus_view_within(
            view_id,
            focus,
            webagent_core::timeouts::webview_wake_timeout(),
        )
    }

    /// Wie [`Self::focus_view`], aber mit **eigenem** Kanal-Budget (D-2 Runde 2).
    pub fn focus_view_within(&self, view_id: ViewId, focus: bool, timeout: Duration) -> Result<()> {
        let (resp_tx, resp_rx) = mpsc::channel();
        self.tx
            .send(RuntimeMessage::FocusView {
                view_id,
                focus,
                respond: resp_tx,
            })
            .map_err(|_| PageDriverError::Protocol("WebView-Thread beendet".into()))?;
        self.wake_and_wait(resp_rx, timeout)
    }

    fn wake_and_wait<T>(&self, resp_rx: Receiver<Result<T>>, timeout: Duration) -> Result<T> {
        match resp_rx.recv_timeout(timeout) {
            Ok(inner) => inner,
            Err(_) => Err(PageDriverError::Timeout(
                "WebView-Befehl nicht rechtzeitig beantwortet".into(),
            )),
        }
    }
}

impl Drop for WebViewRuntime {
    fn drop(&mut self) {
        let _ = self.tx.send(RuntimeMessage::Shutdown);
        // Begrenzt joinen: unbegrenztes join() hing bei eingefrorenem UI-Thread
        // im Cleanup. Komplett verwerfen liess SingletonLock am Profil kleben
        // → naechster Start mit leerem Temp-Profil / Login-Wand.
        let Some(handle) = self.thread.take() else {
            return;
        };
        let (done_tx, done_rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = handle.join();
            let _ = done_tx.send(());
        });
        let _ = done_rx.recv_timeout(Duration::from_secs(5));
    }
}

#[cfg(test)]
mod lock_cleanup_tests {
    use super::*;
    use std::path::PathBuf;

    fn make_temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("t1066-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn active_profile_keeps_locks() {
        let dir = make_temp_dir("active");
        for n in LOCK_FILES {
            fs::write(dir.join(n), b"x").expect("write");
        }
        clear_stale_webview_locks_with(&dir, |_| true);
        for n in LOCK_FILES {
            assert!(dir.join(n).exists());
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_removes_all_three() {
        let dir = make_temp_dir("stale");
        for n in LOCK_FILES {
            fs::write(dir.join(n), b"x").expect("write");
        }
        clear_stale_webview_locks_with(&dir, |_| false);
        for n in LOCK_FILES {
            assert!(!dir.join(n).exists());
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn full_profile_path_prevents_basename_collision() {
        let cmd = "/usr/bin/chrome --user-data-dir=/tmp/default --headless";
        assert!(!cmdline_matches_profile(
            cmd,
            Path::new("/home/u/profil/default")
        ));
        assert!(!cmdline_matches_profile(cmd, Path::new("/tmp/default2")));
        assert!(cmdline_matches_profile(cmd, Path::new("/tmp/default")));
        assert!(cmdline_matches_profile(cmd, Path::new("/tmp/default/")));
        let spaced = "/usr/bin/chrome --user-data-dir=/tmp/my profile/default";
        assert!(cmdline_matches_profile(
            spaced,
            Path::new("/tmp/my profile/default")
        ));
    }

    #[test]
    fn unrelated_process_context_does_not_trigger_browser_context() {
        let unrelated = "/usr/bin/python3 -m http.server --directory /tmp/default";
        assert!(!is_browser_or_webview_context(unrelated));

        let browser_ctx = "/usr/bin/chromium --user-data-dir=/tmp/default --headless";
        assert!(is_browser_or_webview_context(browser_ctx));
        assert!(cmdline_matches_profile(
            browser_ctx,
            Path::new("/tmp/default")
        ));
    }

    #[test]
    fn tab_separators_and_argv0_false_matches() {
        let argv0_match = "/tmp/default --flag";
        assert!(!cmdline_matches_profile(
            argv0_match,
            Path::new("/tmp/default")
        ));
        assert!(!is_boundary_before(argv0_match, 0));

        let tabbed = "/usr/bin/chrome\t--user-data-dir=/tmp/default\t--headless";
        assert!(cmdline_matches_profile(tabbed, Path::new("/tmp/default")));

        let colon_delimited = "/usr/bin/chrome --profile-path:/tmp/default:extra";
        assert!(cmdline_matches_profile(
            colon_delimited,
            Path::new("/tmp/default")
        ));
    }

    #[test]
    fn missing_or_partial_locks_and_not_found_tolerant() {
        let dir = make_temp_dir("partial");
        fs::write(dir.join("SingletonLock"), b"stale").expect("write SingletonLock");
        clear_stale_webview_locks_with(&dir, |_| false);
        for n in LOCK_FILES {
            assert!(!dir.join(n).exists());
        }

        // Second run on empty directory exercises NotFound tolerance cleanly.
        clear_stale_webview_locks_with(&dir, |_| false);
        let _ = fs::remove_dir_all(&dir);
    }
}
