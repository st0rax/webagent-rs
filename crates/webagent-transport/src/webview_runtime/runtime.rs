//! Public [WebViewRuntime] handle (commands to the UI thread).

use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::page_driver::{PageDriverError, Result};

use super::driver::WebViewPageDriver;
use super::lifecycle::run_event_loop;
use super::types::{RuntimeMessage, ViewId};

pub struct WebViewRuntime {
    tx: Sender<RuntimeMessage>,
    thread: Option<JoinHandle<()>>,
}

/// WebView2 haelt SingletonLock auf dem Profil. Nach Crash/schnellem Restart
/// ohne Join bleiben stale Lock-Dateien → naechster Start bekommt oft ein
/// leeres Temp-Profil (Login-Wand trotz Cookies auf Disk).
///
/// Nur `SingletonLock` anfassen — Cookie/Socket-Dateien mitzuloeschen hat
/// Live zu Fail-Fast `0xc0000409` beim schnellen Recycle beigetragen.
pub(crate) fn clear_stale_webview_locks(profile_dir: &Path) {
    let candidates = [
        profile_dir.join("EBWebView").join("SingletonLock"),
        profile_dir.join("SingletonLock"),
    ];
    for path in candidates {
        if !path.exists() {
            continue;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => webagent_core::bench_events::eprint_line(&format!(
                "[webview] stale lock entfernt: {}",
                path.display()
            )),
            Err(e) => webagent_core::bench_events::eprint_line(&format!(
                "[webview] lock noch belegt ({}): {}",
                path.display(),
                e
            )),
        }
    }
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
        let (resp_tx, resp_rx) = mpsc::channel();
        self.tx
            .send(RuntimeMessage::SetBounds {
                view_id,
                bounds,
                respond: resp_tx,
            })
            .map_err(|_| PageDriverError::Protocol("WebView-Thread beendet".into()))?;
        self.wake_and_wait(resp_rx, webagent_core::timeouts::webview_wake_timeout())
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
        let (resp_tx, resp_rx) = mpsc::channel();
        self.tx
            .send(RuntimeMessage::FocusView {
                view_id,
                focus,
                respond: resp_tx,
            })
            .map_err(|_| PageDriverError::Protocol("WebView-Thread beendet".into()))?;
        self.wake_and_wait(resp_rx, webagent_core::timeouts::webview_wake_timeout())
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
