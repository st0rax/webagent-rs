//! [WebViewPageDriver] — sync [PageDriver] over the WebView UI thread.

use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;

use crate::page_driver::{PageDriver, PageDriverError, Result};

use super::types::{PageMessage, ViewId};

/// Konkreter Page-Driver über den WebView-Thread.
#[derive(Clone)]
pub struct WebViewPageDriver {
    pub(crate) view_id: ViewId,
    pub(crate) page_tx: Sender<PageMessage>,
    /// Temporäre Upload-Dateien bleiben bis zum letzten Driver-Drop liegen:
    /// Provider laden sie nach `DOM.setFileInputFiles` oft asynchron hoch.
    pub(crate) upload_paths: Arc<Mutex<Vec<PathBuf>>>,
}

impl WebViewPageDriver {
    pub fn view_id(&self) -> ViewId {
        self.view_id
    }

    fn call<T>(&self, build: impl FnOnce(Sender<Result<T>>) -> PageMessage) -> Result<T> {
        self.call_with_timeout(webagent_core::timeouts::webview_recv_timeout(), build)
    }

    /// Wie [`Self::call`], aber mit explizitem Kanal-Timeout.
    ///
    /// Navigation und Eval brauchen laenger als der Standard-Recv (8s): sonst
    /// bricht der Treiber ab, waehrend der UI-Thread noch `navigate_url` /
    /// `eval_js` ausfuehrt — live als „Navigation timeout after 8.0s (limit 30s)"
    /// bzw. mistral/kimi/qwen page-timeout trotz gesetztem Nav-Limit.
    fn call_with_timeout<T>(
        &self,
        timeout: Duration,
        build: impl FnOnce(Sender<Result<T>>) -> PageMessage,
    ) -> Result<T> {
        let (tx, rx) = mpsc::channel();
        let msg = build(tx);
        self.page_tx
            .send(msg)
            .map_err(|_| PageDriverError::Protocol("WebView-Tab beendet".into()))?;
        // A hung WebView2 renderer must never hold the controller hostage for
        // the full run deadline.  The old 45 s per page call multiplied with
        // the polling loop and left the process looking frozen; the controller
        // needs a bounded failure so it can record the event and terminate the
        // run (or recreate the view).
        rx.recv_timeout(timeout).map_err(|_| {
            PageDriverError::Timeout(
                "Page-Befehl timeout (WebView moeglicherweise eingefroren)".into(),
            )
        })?
    }

    /// Kurzer Renderer-Ping vor Pool-Reuse. Scheitert der Ping, ist der Tab
    /// tot — Navigate wuerde den Shared-UI-Thread nur unnötig blockieren.
    pub(crate) fn ping(&self, timeout: Duration) -> bool {
        let channel_wait = timeout
            .checked_add(Duration::from_millis(500))
            .unwrap_or(timeout);
        self.call_with_timeout(channel_wait, |respond| PageMessage::Evaluate {
            expression: "1+1".to_string(),
            timeout,
            respond,
        })
        .ok()
        .and_then(|v| v.as_i64().or_else(|| v.as_u64().map(|n| n as i64)))
        .is_some_and(|n| n == 2)
    }

    /// Compositor-Wake mit kurzem Kanal-Budget (kein 8s-Hang pro Punkt).
    pub(crate) fn nudge_wake(&self) {
        let budget = Duration::from_millis(800);
        for (x, y) in [(1.0, 1.0), (8.0, 1.0), (12.0, 12.0)] {
            let _ = self.call_with_timeout(budget, |respond| PageMessage::MovePointer {
                x,
                y,
                respond,
            });
        }
    }
}

impl Drop for WebViewPageDriver {
    fn drop(&mut self) {
        // Clone-drops dürfen einen noch verwendeten Upload nicht vorzeitig
        // löschen. Der letzte Driver räumt die Dateien und ihre eindeutigen
        // Elternverzeichnisse auf.
        if Arc::strong_count(&self.upload_paths) != 1 {
            return;
        }
        let paths = self
            .upload_paths
            .lock()
            .map(|mut paths| std::mem::take(&mut *paths))
            .unwrap_or_default();
        let mut parents = Vec::new();
        for path in paths {
            if let Some(parent) = path.parent() {
                parents.push(parent.to_path_buf());
            }
            let _ = fs::remove_file(path);
        }
        parents.sort();
        parents.dedup();
        for parent in parents {
            let _ = fs::remove_dir(parent);
        }
    }
}

impl PageDriver for WebViewPageDriver {
    fn evaluate(&mut self, expression: &str) -> Result<Value> {
        let timeout = webagent_core::timeouts::webview_eval_timeout();
        // Kanal >= UI-Budget, sonst antwortet der Thread nach dem Recv-Abbruch
        // und blockiert ClosePage/Recycle weiterhin.
        let channel_wait = timeout
            .checked_add(Duration::from_secs(2))
            .unwrap_or(timeout);
        self.call_with_timeout(channel_wait, |respond| PageMessage::Evaluate {
            expression: expression.to_string(),
            timeout,
            respond,
        })
    }

    fn evaluate_async(&mut self, expression: &str) -> Result<Value> {
        self.call_with_timeout(webagent_core::timeouts::webview_eval_timeout(), |respond| {
            PageMessage::EvaluateAsync {
                expression: expression.to_string(),
                respond,
            }
        })
    }

    /// D-2: Liveness-Ping mit dem **kurzen** Kanal-Budget.
    ///
    /// Der Standardpfad (`evaluate`) haengt bis zum Eval-Budget (35 s); fuer
    /// die Entscheidung vor einer Navigation ist das zu lang. `ping` nutzt den
    /// uebergebenen Kanal-Timeout — der Aufrufer sieht also in Sekunden, ob
    /// der Renderer noch lebt.
    fn probe_liveness(&mut self, budget: Duration) -> bool {
        self.ping(budget)
    }

    fn navigate(&mut self, url: &str, timeout: Duration) -> Result<()> {
        // Kanal-Wartezeit >= Navigationsbudget (+ kurzer Puffer fuer Antwort).
        // Sonst gewinnt immer der 8s-Recv und der uebergebene Nav-Timeout ist tot.
        let channel_wait = timeout
            .checked_add(Duration::from_secs(2))
            .unwrap_or(timeout)
            .max(webagent_core::timeouts::webview_recv_timeout());
        self.call_with_timeout(channel_wait, |respond| PageMessage::Navigate {
            url: url.to_string(),
            timeout,
            force: false,
            respond,
        })
    }

    fn navigate_force(&mut self, url: &str, timeout: Duration) -> Result<()> {
        // Wie `navigate`, aber ohne Soft-Reuse: die Seite wird wirklich neu
        // geladen. Noetig, um eine konkrete Provider-Konversation zu erreichen.
        let channel_wait = timeout
            .checked_add(Duration::from_secs(2))
            .unwrap_or(timeout)
            .max(webagent_core::timeouts::webview_recv_timeout());
        self.call_with_timeout(channel_wait, |respond| PageMessage::Navigate {
            url: url.to_string(),
            timeout,
            force: true,
            respond,
        })
    }

    fn current_url(&mut self) -> Result<String> {
        self.call(|respond| PageMessage::CurrentUrl { respond })
    }

    fn press_key(&mut self, key: &str, code: &str, virtual_key: i64, text: &str) -> Result<()> {
        self.call(|respond| PageMessage::PressKey {
            key: key.to_string(),
            code: code.to_string(),
            virtual_key,
            text: text.to_string(),
            respond,
        })
    }

    fn insert_text(&mut self, text: &str) -> Result<()> {
        self.call(|respond| PageMessage::InsertText {
            text: text.to_string(),
            respond,
        })
    }

    fn replace_multiline_text(&mut self, text: &str) -> Result<()> {
        self.call(|respond| PageMessage::ReplaceMultilineText {
            text: text.to_string(),
            respond,
        })
    }

    fn click_at(&mut self, x: f64, y: f64) -> Result<()> {
        self.call(|respond| PageMessage::ClickAt { x, y, respond })
    }

    fn click_at_trusted(&mut self, x: f64, y: f64) -> Result<()> {
        self.call(|respond| PageMessage::ClickAtTrusted { x, y, respond })
    }

    fn move_pointer(&mut self, x: f64, y: f64) -> Result<()> {
        self.call(|respond| PageMessage::MovePointer { x, y, respond })
    }

    /// D-2 (Runde 2): Pointer-Bewegung mit **kurzem** Kanal-Budget.
    ///
    /// Der Standardweg (`call`) wartet `webview_recv_timeout()` (8 s). Im
    /// Liveness-Gate waeren das je Bewegung bis zu 8 s — das Gate waere dann
    /// langsamer als die Navigation, die es verhindern soll. Hier wartet der
    /// Kanal hoechstens `budget`; der Nudge wird trotzdem abgesetzt (der
    /// UI-Thread verarbeitet die Nachricht auch nach dem Timeout).
    fn move_pointer_bounded(&mut self, x: f64, y: f64, budget: Duration) -> Result<()> {
        self.call_with_timeout(budget, |respond| PageMessage::MovePointer { x, y, respond })
    }

    fn set_file_input_files(&mut self, files: &[(String, Vec<u8>)]) -> Result<()> {
        let paths = self.call(|respond| PageMessage::SetFileInputFiles {
            files: files.to_vec(),
            respond,
        })?;
        self.upload_paths
            .lock()
            .map_err(|_| PageDriverError::Protocol("Upload-Dateiliste gesperrt".into()))?
            .extend(paths);
        Ok(())
    }

    fn paste_image_from_clipboard(&mut self, mime_type: &str, data: &[u8]) -> Result<()> {
        self.call(|respond| PageMessage::PasteImageFromClipboard {
            mime_type: mime_type.to_string(),
            data: data.to_vec(),
            respond,
        })
    }

    fn capture_png(&mut self) -> Result<Vec<u8>> {
        self.call(|respond| PageMessage::CapturePng { respond })
    }

    fn capture_png_clip_base64(
        &mut self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        scale: f64,
    ) -> Result<String> {
        self.call(|respond| PageMessage::CapturePngClipBase64 {
            x,
            y,
            width,
            height,
            scale,
            respond,
        })
    }
}
