//! UI event-loop thread, open/close page, network observation hooks.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use serde_json::Value;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::window::WindowBuilder;
use wry::WebViewBuilder;
#[cfg(windows)]
use wry::WebViewBuilderExtWindows;

use crate::page_driver::{PageDriverError, Result};

#[cfg(windows)]
use super::cdp::call_cdp_json;
use super::dispatch::dispatch_page;
use super::driver::WebViewPageDriver;
#[cfg(windows)]
use super::page_ops::browser_args;
use super::types::{PageMessage, PageSlot, RuntimeMessage, SharedRuntime, ViewId, OFFSCREEN_POS};
use super::window::{
    disable_native_script_dialogs, focus_view, foreground_hwnd, restore_foreground_if_taken,
    set_bounds, set_no_activate, wake_hwnd_compositor,
};

/// Main-Threads (panic in event_loop.rs) — dieser Loop laeuft aber bewusst im
/// dedizierten `webagent-webview`-Thread, damit die PageDriver-API sync bleibt.
/// `with_any_thread(true)` ist der von tao selbst genannte Weg dafuer.
pub(crate) fn build_event_loop() -> EventLoop<()> {
    #[cfg(windows)]
    {
        use tao::event_loop::EventLoopBuilder;
        use tao::platform::windows::EventLoopBuilderExtWindows;
        EventLoopBuilder::new().with_any_thread(true).build()
    }
    #[cfg(not(windows))]
    {
        EventLoop::new()
    }
}

pub(crate) fn run_event_loop(
    cmd_rx: Receiver<RuntimeMessage>,
    _default_profile: PathBuf,
    _default_headless: bool,
) {
    let mut event_loop: EventLoop<()> = build_event_loop();

    let mut rt = SharedRuntime {
        cmd_rx,
        pages: HashMap::new(),
        next_id: 1,
        web_context: None,
    };

    let mut shutdown = false;
    while !shutdown {
        shutdown = pump_runtime(&mut rt, &mut event_loop);

        // CloseRequested muss den Tab wirklich abraeumen. Der Handler war frueher
        // leer (nur ein Kommentar), wodurch das Fenster-X schlicht nichts tat: der
        // Nutzer konnte ein `login`-Fenster nicht schliessen und musste den Prozess
        // abschiessen. Die WindowId erst sammeln und nach `run_return` verarbeiten —
        // in der Closure ist `rt` nicht erneut ausleihbar.
        let mut to_close: Vec<tao::window::WindowId> = Vec::new();
        let _ = event_loop.run_return(|event, _, control_flow| {
            *control_flow = ControlFlow::Exit;
            if let Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } = &event
            {
                to_close.push(*window_id);
            }
        });
        for wid in to_close {
            // PageSlot fallen lassen => Window + WebView werden zerstoert, und der
            // page_rx verschwindet, sodass der wartende Agenten-Thread ein Err
            // bekommt statt ewig zu blockieren.
            rt.pages.retain(|_, slot| slot.window.id() != wid);
        }
    }
}

pub(crate) fn pump_runtime(rt: &mut SharedRuntime, event_loop: &mut EventLoop<()>) -> bool {
    while let Ok(msg) = rt.cmd_rx.try_recv() {
        match msg {
            RuntimeMessage::Shutdown => return true,
            RuntimeMessage::OpenPage {
                profile_dir,
                url,
                headless,
                title,
                respond,
            } => {
                let result = open_page(rt, event_loop, &profile_dir, &url, headless, &title);
                let _ = respond.send(result);
            }
            RuntimeMessage::ClosePage { view_id, respond } => {
                let result = close_page(rt, view_id);
                let _ = respond.send(result);
            }
            RuntimeMessage::PageExists { view_id, respond } => {
                let _ = respond.send(Ok(rt.pages.contains_key(&view_id)));
            }
            RuntimeMessage::SetBounds {
                view_id,
                bounds,
                respond,
            } => {
                let result = set_bounds(rt, view_id, bounds);
                let _ = respond.send(result);
            }
            RuntimeMessage::FocusView {
                view_id,
                focus,
                respond,
            } => {
                let result = focus_view(rt, view_id, focus);
                let _ = respond.send(result);
            }
        }
    }

    let view_ids: Vec<ViewId> = rt.pages.keys().copied().collect();
    for vid in view_ids {
        let mut pending: Vec<PageMessage> = Vec::new();
        if let Some(slot) = rt.pages.get(&vid) {
            while let Ok(msg) = slot.page_rx.try_recv() {
                pending.push(msg);
            }
        }
        if pending.is_empty() {
            continue;
        }
        let mut slot = rt.pages.remove(&vid).expect("slot");
        for msg in pending {
            dispatch_page(&mut slot, msg, event_loop);
        }
        rt.pages.insert(vid, slot);
    }

    false
}

/// T-940: registriert ausschließlich **lesende** CDP-Netzwerk-Sensoren.
///
/// Es wird nur `Network.enable` aufgerufen — kein Intercept, kein `Fetch.enable`,
/// keine Antwort- oder Anfragemanipulation. Die drei Events landen im
/// prozessglobalen, URL-redaktierten Log aus `network_observation`. Die
/// Closure im Rueckgabewert meldet die Receiver beim Tab-Ende wieder ab.
/// Nicht-Windows: CDP-Netzwerkbeobachtung ist an WebView2 gebunden. Der Opt-in
/// bleibt dort ohne Receiver, statt den plattformuebergreifenden Build zu brechen.
#[cfg(not(windows))]
pub(crate) fn attach_network_observation(
    _webview: &wry::WebView,
    _event_loop: &mut EventLoop<()>,
) -> Result<Option<Box<dyn FnOnce()>>> {
    Ok(None)
}

#[cfg(windows)]
pub(crate) fn attach_network_observation(
    webview: &wry::WebView,
    event_loop: &mut EventLoop<()>,
) -> Result<Option<Box<dyn FnOnce()>>> {
    use webagent_core::network_observation as net;
    use webview2_com::CoTaskMemPWSTR;
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::System::WinRT::EventRegistrationToken;
    use wry::WebViewExtWindows;

    if !net::observation_enabled() {
        return Ok(None);
    }

    type NetReceiver =
        webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DevToolsProtocolEventReceiver;
    // `create()` liefert die rohe COM-Schnittstelle, nicht den Wrapper.
    type NetHandler =
        webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DevToolsProtocolEventReceivedEventHandler;
    type NetRegistration = (NetReceiver, NetHandler, EventRegistrationToken);

    let proto = |message: String| PageDriverError::Protocol(message);
    unsafe {
        let core = webview
            .controller()
            .CoreWebView2()
            .map_err(|error| proto(error.to_string()))?;
        let mut registrations: Vec<NetRegistration> = Vec::new();

        macro_rules! register_net_event {
            ($event_name:literal, |$value:ident| $body:block) => {{
                let event_name = HSTRING::from($event_name);
                let receiver = core
                    .GetDevToolsProtocolEventReceiver(&event_name)
                    .map_err(|error| proto(error.to_string()))?;
                let handler = webview2_com::DevToolsProtocolEventReceivedEventHandler::create(
                    Box::new(move |_sender, args| {
                        if let Some(args) = args {
                            let mut raw = PWSTR::null();
                            if args.ParameterObjectAsJson(&mut raw).is_ok() {
                                let json = CoTaskMemPWSTR::from(raw).to_string();
                                if let Ok(value) = serde_json::from_str::<Value>(&json) {
                                    let $value = value;
                                    $body
                                }
                            }
                        }
                        Ok(())
                    }),
                );
                let mut token = EventRegistrationToken::default();
                receiver
                    .add_DevToolsProtocolEventReceived(&handler, &mut token)
                    .map_err(|error| proto(error.to_string()))?;
                registrations.push((receiver, handler, token));
            }};
        }

        register_net_event!("Network.requestWillBeSent", |event| {
            let request = event.get("request").cloned().unwrap_or(Value::Null);
            let request_id = event
                .get("requestId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let method = request
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let url = request.get("url").and_then(Value::as_str).unwrap_or("");
            let resource = event.get("type").and_then(Value::as_str).unwrap_or("Other");
            net::record_request(request_id, method, url, resource, net::now_ms());
        });

        register_net_event!("Network.responseReceived", |event| {
            let response = event.get("response").cloned().unwrap_or(Value::Null);
            let request_id = event
                .get("requestId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let url = response.get("url").and_then(Value::as_str).unwrap_or("");
            let status = response
                .get("status")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(u16::MAX as u64) as u16;
            let mime_type = response
                .get("mimeType")
                .and_then(Value::as_str)
                .unwrap_or("");
            net::record_response(request_id, url, status, mime_type, net::now_ms());
        });

        register_net_event!("Network.loadingFinished", |event| {
            let request_id = event
                .get("requestId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let encoded_bytes = event
                .get("encodedDataLength")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            net::record_finish(request_id, net::now_ms(), encoded_bytes);
        });

        call_cdp_json(webview, "Network.enable", "{}", event_loop)?;

        let cleanup: Box<dyn FnOnce()> = Box::new(move || {
            for (receiver, _handler, token) in registrations {
                let _ = receiver.remove_DevToolsProtocolEventReceived(token);
            }
        });
        Ok(Some(cleanup))
    }
}

/// D-2 (Runde 2): die Navigations-URL fuer den WebView-Builder.
///
/// **Leer (oder nur Leerzeichen) bedeutet: keine Navigation.** Der Tab
/// startet dann auf about:blank. Das ist der Weg der Startpfade: mit
/// `with_url` wuerde die harte Navigation sofort beginnen und damit **vor**
/// dem Liveness-Gate stattfinden — genau der Befund, den das Review in
/// Runde 1 gemeldet hat.
pub(crate) fn navigation_url(url: &str) -> Option<&str> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

pub(crate) fn open_page(
    rt: &mut SharedRuntime,
    event_loop: &mut EventLoop<()>,
    profile_dir: &Path,
    url: &str,
    headless: bool,
    title: &str,
) -> Result<(ViewId, WebViewPageDriver)> {
    std::fs::create_dir_all(profile_dir)
        .map_err(|e| PageDriverError::Launch(format!("Profilverzeichnis: {e}")))?;

    if rt.web_context.is_none() {
        rt.web_context = Some(wry::WebContext::new(Some(profile_dir.to_path_buf())));
    }

    let view_id = rt.next_id;
    rt.next_id += 1;

    // "headless" heisst hier: fuer den Nutzer unsichtbar, fuer Chromium aber ein
    // normales Fenster. `with_visible(false)` erfuellt nur die erste Haelfte: ein
    // nie gezeigtes Fenster kann keinen Fokus bekommen, also landen Tastendruecke
    // (press_enter) nirgends. Bei Brains ohne matchenden Send-Button ist Enter der
    // einzige Absende-Weg — der Relay lief dadurch headless in jeden Timeout, waehrend
    // er headed in Sekunden antwortete. Fenster off-screen statt versteckt.
    // Brain-Name im Fenstertitel: bei mehreren (auch off-screen) Fenstern —
    // Swarm, Worker-Pool — ist sonst im Task-Manager/Alt-Tab nicht erkennbar,
    // welches Fenster zu welchem Brain gehört (Storax-Wunsch 2026-07-20).
    let window_title = if title.trim().is_empty() {
        format!("webagent-{view_id}")
    } else {
        format!("webagent · {} ({view_id})", title.trim())
    };
    // Vor dem Show merken: tao zeigt ein fokussiertes Fenster mit SW_SHOW und
    // aktiviert es dabei. `WS_EX_NOACTIVATE` kommt erst nach `build()` und
    // nimmt einen schon gehaltenen Vordergrund nicht zurueck.
    let previous_foreground = if headless { foreground_hwnd() } else { 0 };
    let mut builder = WindowBuilder::new()
        .with_title(window_title)
        .with_inner_size(LogicalSize::new(1280.0, 900.0))
        .with_visible(true);
    if headless {
        builder = builder
            .with_position(tao::dpi::LogicalPosition::new(
                OFFSCREEN_POS.0,
                OFFSCREEN_POS.1,
            ))
            // tao 0.29: `focused(false)` setzt MARKER_DONT_FOCUS, und
            // `set_visible(true)` zeigt dann mit SW_SHOWNOACTIVATE statt SW_SHOW.
            .with_focused(false);
        // Off-Screen-Fenster nicht in der Taskleiste zeigen: dort ist es nur
        // ein toter Eintrag, den man weder sinnvoll fokussieren noch
        // maximieren kann (Storax-Beschwerde 2026-07-20). Sichtbar und
        // gerendert bleibt das Fenster; den Betriebssystem-Fokus braucht der
        // DOM-Absendeweg nicht.
        #[cfg(windows)]
        {
            use tao::platform::windows::WindowBuilderExtWindows;
            builder = builder.with_skip_taskbar(true);
        }
    }
    let window = builder
        .build(event_loop)
        .map_err(|e| PageDriverError::Launch(e.to_string()))?;

    // Agentenfenster duerfen den Fokus nicht an sich reissen. Off-screen fiel das
    // nicht auf; in der Kachelansicht liegen sie neben der TUI, und jedes
    // absendende oder neu auftauchende Brain wuerde dem Nutzer den Fokus mitten
    // im Tippen wegnehmen. Nur der interaktive (nicht-headless) Fall — z.B.
    // `login` — bleibt ein normales, aktivierbares Fenster.
    if headless {
        set_no_activate(&window, true);
        restore_foreground_if_taken(previous_foreground, &window);
    }

    let mut web_context = rt
        .web_context
        .take()
        .ok_or_else(|| PageDriverError::Launch("WebContext fehlt".into()))?;

    let init_script = r#"
Object.defineProperty(navigator, 'webdriver', { get: function() { return undefined; } });
"#;

    let mut builder = WebViewBuilder::with_web_context(&mut web_context)
        .with_visible(true)
        .with_initialization_script(init_script);
    if headless {
        // wry default `focused: true` ruft beim Erzeugen `MoveFocus` und kann
        // das Host-Fenster aktivieren, auch wenn es off-screen liegt.
        builder = builder.with_focused(false);
    }
    // D-2 (Runde 2): eine **leere** URL oeffnet den Tab ohne Navigation
    // (about:blank). Das ist der Weg der Startpfade: mit `with_url` wuerde die
    // harte Navigation sofort beginnen und damit **vor** dem Liveness-Gate
    // stattfinden — genau der Befund, den das Review in Runde 1 gemeldet hat.
    let builder = match navigation_url(url) {
        Some(target) => builder.with_url(target),
        None => builder,
    };
    // `with_additional_browser_args` gibt es nur fuer WebView2. Unter Linux
    // fuehrt WebKitGTK keine Kommandozeile, die Argumente entfallen ersatzlos.
    #[cfg(windows)]
    let builder = builder.with_additional_browser_args(browser_args());
    let webview = builder
        .build(&window)
        .map_err(|e| PageDriverError::Launch(e.to_string()))?;

    // Native JS-Dialoge (alert/confirm/prompt/beforeunload) sind fuer einen
    // Agenten-gesteuerten Tab reine Blocker: ohne Nutzer, der sie wegklickt,
    // frieren sie die geteilte Event-Loop fuer ALLE Tabs ein (siehe run_event_loop
    // -- eval_js pumpt dieselbe Loop, in der ein natives Modal haengen bleibt).
    // Deaktivieren statt behandeln: das Skript bekommt sofort einen Default-Wert
    // zurueck, es gibt gar nichts mehr zum Haengenbleiben.
    if let Err(e) = disable_native_script_dialogs(&webview) {
        webagent_core::bench_events::eprint_line(&format!(
            "[webview] Konnte native JS-Dialoge nicht deaktivieren: {e}"
        ));
    }

    // T-940: nur lesende Netzwerkbeobachtung, und nur mit ausdruecklichem
    // Opt-in. Der Regelbetrieb registriert keine CDP-Receiver.
    let network_cleanup = match attach_network_observation(&webview, event_loop) {
        Ok(cleanup) => cleanup,
        Err(error) => {
            webagent_core::bench_events::eprint_line(&format!(
                "[T940] CDP-Netzwerkbeobachtung nicht aktivierbar: {error}"
            ));
            None
        }
    };

    rt.web_context = Some(web_context);

    // Frischer Tab: Compositor sofort anstossen (ohne menschliche Maus).
    wake_hwnd_compositor(&window);
    if headless {
        set_no_activate(&window, true);
        restore_foreground_if_taken(previous_foreground, &window);
    }

    let (page_tx, page_rx) = mpsc::channel();
    rt.pages.insert(
        view_id,
        PageSlot {
            page_rx,
            window,
            webview,
            network_cleanup,
        },
    );

    let driver = WebViewPageDriver {
        view_id,
        page_tx,
        upload_paths: Arc::new(Mutex::new(Vec::new())),
    };

    Ok((view_id, driver))
}

pub(crate) fn close_page(rt: &mut SharedRuntime, view_id: ViewId) -> Result<()> {
    rt.pages.remove(&view_id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::navigation_url;

    /// D-2 (Runde 2): der Tab wird ohne Navigationsziel geoeffnet. Ohne diese
    /// Eigenschaft wuerde die initiale Navigation **vor** dem Liveness-Gate
    /// beginnen (Befund 1 des Reviews in Runde 1).
    #[test]
    fn leere_url_oeffnet_den_tab_ohne_navigation() {
        assert_eq!(navigation_url(""), None);
        assert_eq!(navigation_url("   "), None);
        assert_eq!(navigation_url("\t\n"), None);
    }

    /// D-2 (Runde 2): eine echte URL wird unveraendert (nur getrimmt) als
    /// Navigationsziel uebernommen.
    #[test]
    fn echte_url_bleibt_navigationsziel() {
        assert_eq!(
            navigation_url("https://chatgpt.com/"),
            Some("https://chatgpt.com/")
        );
        assert_eq!(
            navigation_url("  https://chatgpt.com/  "),
            Some("https://chatgpt.com/")
        );
    }
}
