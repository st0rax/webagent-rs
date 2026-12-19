//! Shared view IDs, command messages, and page slots for the WebView runtime.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use serde_json::Value;

use crate::page_driver::Result;

use super::driver::WebViewPageDriver;

pub(crate) type ViewId = u64;

/// Position fuer "headless"-Fenster: weit ausserhalb jedes realen Desktops, aber
/// fuer Chromium ein normales, fokussierbares Fenster (siehe `open_page`).
pub(crate) const OFFSCREEN_POS: (f64, f64) = (-32000.0, -32000.0);

/// Interne Befehle an den UI-Thread.
pub(crate) enum RuntimeMessage {
    OpenPage {
        profile_dir: PathBuf,
        url: String,
        headless: bool,
        /// Fenstertitel-Label (z.B. Brain-Name) — leer = generischer Titel.
        title: String,
        respond: Sender<Result<(ViewId, WebViewPageDriver)>>,
    },
    ClosePage {
        view_id: ViewId,
        respond: Sender<Result<()>>,
    },
    /// Nur lesen: lebt der Page-Slot zu dieser View-ID noch? Der Pool kann eine
    /// ID ueber ein geschlossenes Fenster hinweg cachen; Reveal wuerde sonst
    /// `Tab N existiert nicht` melden statt den Tab neu zu oeffnen.
    PageExists {
        view_id: ViewId,
        respond: Sender<Result<bool>>,
    },
    /// Fenster auf eine Bildschirmposition holen (Brain-Kachelansicht) oder wieder
    /// off-screen parken. `None` = zurueck auf [`OFFSCREEN_POS`], also exakt
    /// das Verhalten ohne Kachelansicht.
    SetBounds {
        view_id: ViewId,
        bounds: Option<crate::panel_sink::Rect>,
        respond: Sender<Result<()>>,
    },
    /// Fokus ausdruecklich auf eine Kachel holen (`true`) oder ihn ans
    /// Terminalfenster zurueckgeben (`false`). Siehe [`WebViewRuntime::focus_view`].
    FocusView {
        view_id: ViewId,
        focus: bool,
        respond: Sender<Result<()>>,
    },
    Shutdown,
}

/// Befehle eines einzelnen Tabs (vom Agenten-Thread).
pub(crate) enum PageMessage {
    Evaluate {
        expression: String,
        /// UI-seitiges Eval-Budget. Muss <= Kanal-Wartezeit des Drivers sein,
        /// sonst blockiert ein toter Renderer den Shared-UI-Thread laenger als
        /// der Aufrufer wartet und ClosePage/Recycle kommt nicht durch.
        timeout: Duration,
        respond: Sender<Result<Value>>,
    },
    EvaluateAsync {
        expression: String,
        respond: Sender<Result<Value>>,
    },
    Navigate {
        url: String,
        timeout: Duration,
        /// `true` laedt die Seite wirklich neu, auch wenn die Origin schon
        /// offen und bereit ist. Noetig, um eine bestimmte Provider-
        /// Konversation zu erreichen (die SPA laedt sie sonst nicht nach).
        force: bool,
        respond: Sender<Result<()>>,
    },
    CurrentUrl {
        respond: Sender<Result<String>>,
    },
    PressKey {
        key: String,
        code: String,
        virtual_key: i64,
        text: String,
        respond: Sender<Result<()>>,
    },
    InsertText {
        text: String,
        respond: Sender<Result<()>>,
    },
    ReplaceMultilineText {
        text: String,
        respond: Sender<Result<()>>,
    },
    ClickAt {
        x: f64,
        y: f64,
        respond: Sender<Result<()>>,
    },
    ClickAtTrusted {
        x: f64,
        y: f64,
        respond: Sender<Result<()>>,
    },
    MovePointer {
        x: f64,
        y: f64,
        respond: Sender<Result<()>>,
    },
    SetFileInputFiles {
        files: Vec<(String, Vec<u8>)>,
        respond: Sender<Result<Vec<PathBuf>>>,
    },
    PasteImageFromClipboard {
        mime_type: String,
        data: Vec<u8>,
        respond: Sender<Result<()>>,
    },
    CapturePng {
        respond: Sender<Result<Vec<u8>>>,
    },
    CapturePngClipBase64 {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        scale: f64,
        respond: Sender<Result<String>>,
    },
}

pub(crate) struct PageSlot {
    pub(crate) page_rx: Receiver<PageMessage>,
    /// Wird fuer die CloseRequested-Zuordnung ueber `window.id()` gelesen und haelt
    /// das Fenster am Leben — faellt der Slot, schliesst sich das Fenster.
    pub(crate) window: tao::window::Window,
    pub(crate) webview: wry::WebView,
    /// T-940: meldet die drei CDP-Netzwerk-Receiver beim Tab-Ende wieder ab.
    /// Die Closure haelt Receiver und Handler bewusst am Leben; ohne sie
    /// wuerde WebView2 auf einen bereits freigegebenen Callback feuern.
    pub(crate) network_cleanup: Option<Box<dyn FnOnce()>>,
}

impl Drop for PageSlot {
    fn drop(&mut self) {
        if let Some(cleanup) = self.network_cleanup.take() {
            cleanup();
        }
    }
}

pub(crate) struct SharedRuntime {
    pub(crate) cmd_rx: Receiver<RuntimeMessage>,
    pub(crate) pages: HashMap<ViewId, PageSlot>,
    pub(crate) next_id: ViewId,
    pub(crate) web_context: Option<wry::WebContext>,
}
