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

impl WebViewRuntime {
    /// Startet den UI-Thread.
    pub fn launch(profile_dir: &Path, headless: bool) -> Result<Self> {
        let profile_dir = profile_dir.to_path_buf();
        std::fs::create_dir_all(&profile_dir)
            .map_err(|e| PageDriverError::Launch(format!("Profilverzeichnis: {e}")))?;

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
        // Ein eingefrorener WebView2-UI-Thread darf den Controller beim Cleanup
        // nicht erneut blockieren. `join()` war hier unbounded: der eigentliche
        // Page-Call lief zwar in sein Timeout, danach hing `brain.start` aber
        // trotzdem im Drop und erzeugte weder `brain.start end` noch einen
        // terminalen Transkript-Eintrag. Das JoinHandle wird bewusst verworfen;
        // der Shutdown wird weiterhin signalisiert, und ein gesunder Thread
        // beendet sich selbst.
        let _ = self.thread.take();
    }
}
