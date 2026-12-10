//! Chromium DevTools Protocol helpers (WebView2 in-process CDP).

#[cfg(windows)]
use std::thread;
use std::time::Duration;
#[cfg(windows)]
use std::time::Instant;

use serde_json::Value;
use tao::event_loop::EventLoop;

use crate::page_driver::{PageDriverError, Result};

#[cfg(windows)]
use super::page_ops::pump_once;

#[cfg(windows)]
/// CDP-Methode aufrufen und auf den Completion-Handler warten (on-device:
/// `CallDevToolsProtocolMethod` spricht denselben CDP-Kanal wie die
/// Remote-Debugging-Session, aber in-prozess — kein Port, kein WebSocket).
///
/// Wie bei `capture_png` und `eval_js`: die Event-Loop muss weiterlaufen,
/// sonst feuert der Completion-Handler nie und wir warten auf uns selbst.
pub(crate) fn call_cdp(
    webview: &wry::WebView,
    method: &str,
    params: &str,
    event_loop: &mut EventLoop<()>,
) -> Result<()> {
    call_cdp_json(webview, method, params, event_loop).map(|_| ())
}

#[cfg(windows)]
pub(crate) fn call_cdp_json(
    webview: &wry::WebView,
    method: &str,
    params: &str,
    event_loop: &mut EventLoop<()>,
) -> Result<Value> {
    call_cdp_json_timeout(webview, method, params, event_loop, Duration::from_secs(30))
}

/// Wie [`call_cdp_json`], aber mit explizitem Budget — Wake-Nudges duerfen den
/// UI-Thread nicht 30s blockieren, sonst gewinnt der Driver-Kanal-Timeout und
/// ClosePage/Recycle kommt nie durch (hands-off Live 2026-12-10).
#[cfg(windows)]
pub(crate) fn call_cdp_json_timeout(
    webview: &wry::WebView,
    method: &str,
    params: &str,
    event_loop: &mut EventLoop<()>,
    timeout: Duration,
) -> Result<Value> {
    use std::sync::mpsc;
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows::core::HSTRING;
    use wry::WebViewExtWindows;

    let proto = |e: String| PageDriverError::Protocol(e);
    unsafe {
        let core = webview
            .controller()
            .CoreWebView2()
            .map_err(|e| proto(e.to_string()))?;

        // `CallDevToolsProtocolMethod` nimmt PCWSTR — `&str` ist kein
        // `Param<PCWSTR>`, HSTRING dagegen schon.
        let method_wide = HSTRING::from(method);
        let params_wide = HSTRING::from(params);

        let (tx, rx) = mpsc::channel();
        let handler =
            CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, json| {
                let payload = json.to_string();
                let _ = tx.send((hr, payload));
                Ok(())
            }));
        core.CallDevToolsProtocolMethod(&method_wide, &params_wide, &handler)
            .map_err(|e| proto(e.to_string()))?;

        let deadline = Instant::now() + timeout;
        loop {
            match rx.try_recv() {
                Ok((hr, payload)) => {
                    hr.map_err(|e| proto(e.to_string()))?;
                    return serde_json::from_str(&payload)
                        .map_err(|e| proto(format!("{method}: ungueltige CDP-Antwort: {e}")));
                }
                Err(_) if Instant::now() >= deadline => {
                    return Err(PageDriverError::Timeout(format!(
                        "{method}: CDP-Antwort ausstehend"
                    )));
                }
                Err(_) => {}
            }
            pump_once(event_loop);
            thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(windows)]
pub(crate) fn capture_png_clip_base64(
    webview: &wry::WebView,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    scale: f64,
    event_loop: &mut EventLoop<()>,
) -> Result<String> {
    let params = serde_json::json!({
        "format": "png",
        "captureBeyondViewport": true,
        "fromSurface": true,
        "clip": {"x": x, "y": y, "width": width, "height": height, "scale": scale}
    });
    call_cdp_json(
        webview,
        "Page.captureScreenshot",
        &params.to_string(),
        event_loop,
    )
    .and_then(|value| {
        value
            .pointer("/data")
            .or_else(|| value.pointer("/result/data"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| PageDriverError::Protocol("Screenshot ohne Daten".into()))
    })
}

#[cfg(not(windows))]
pub(crate) fn capture_png_clip_base64(
    _webview: &wry::WebView,
    _x: f64,
    _y: f64,
    _width: f64,
    _height: f64,
    _scale: f64,
    _event_loop: &mut EventLoop<()>,
) -> Result<String> {
    Err(PageDriverError::NotAvailable(
        "Ausschnitt-Screenshot ist auf diesem Backend nicht verfuegbar".into(),
    ))
}

#[cfg(windows)]
pub(crate) fn eval_js_async(
    webview: &wry::WebView,
    expression: &str,
    event_loop: &mut EventLoop<()>,
) -> Result<Value> {
    let params = serde_json::json!({
        "expression": expression,
        "awaitPromise": true,
        "returnByValue": true,
        "userGesture": true
    });
    let response = call_cdp_json(webview, "Runtime.evaluate", &params.to_string(), event_loop)?;
    if let Some(details) = response.get("exceptionDetails") {
        return Err(PageDriverError::Protocol(format!(
            "JS-Ausnahme: {}",
            details
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("unbekannter Fehler")
        )));
    }
    Ok(response
        .pointer("/result/value")
        .or_else(|| response.pointer("/result/result/value"))
        .cloned()
        .unwrap_or(Value::Null))
}

#[cfg(not(windows))]
pub(crate) fn eval_js_async(
    _webview: &wry::WebView,
    _expression: &str,
    _event_loop: &mut EventLoop<()>,
) -> Result<Value> {
    Err(PageDriverError::NotAvailable(
        "Asynchrone Seitenauswertung ist auf diesem Backend nicht verfuegbar".into(),
    ))
}

#[cfg(windows)]
pub(crate) fn replace_multiline_text_cdp(
    webview: &wry::WebView,
    text: &str,
    event_loop: &mut EventLoop<()>,
) -> Result<()> {
    let key = |event_type: &str,
               key: &str,
               code: &str,
               virtual_key: i64,
               modifiers: i64,
               text: Option<&str>| {
        let mut value = serde_json::json!({
            "type": event_type,
            "key": key,
            "code": code,
            "windowsVirtualKeyCode": virtual_key,
            "nativeVirtualKeyCode": virtual_key,
            "modifiers": modifiers
        });
        if let Some(text) = text {
            value["text"] = Value::String(text.to_string());
            value["unmodifiedText"] = Value::String(text.to_string());
        }
        value.to_string()
    };

    // Trusted Ctrl+A followed by Backspace: unlike DOM mutations this updates
    // Lexical/ProseMirror's internal editor state and therefore stays cleared.
    call_cdp(
        webview,
        "Input.dispatchKeyEvent",
        &key("rawKeyDown", "a", "KeyA", 65, 2, None),
        event_loop,
    )?;
    call_cdp(
        webview,
        "Input.dispatchKeyEvent",
        &key("keyUp", "a", "KeyA", 65, 2, None),
        event_loop,
    )?;
    call_cdp(
        webview,
        "Input.dispatchKeyEvent",
        &key("rawKeyDown", "Backspace", "Backspace", 8, 0, None),
        event_loop,
    )?;
    call_cdp(
        webview,
        "Input.dispatchKeyEvent",
        &key("keyUp", "Backspace", "Backspace", 8, 0, None),
        event_loop,
    )?;

    let normalized = text.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    for (index, line) in lines.iter().enumerate() {
        call_cdp(
            webview,
            "Input.insertText",
            &serde_json::json!({"text": line}).to_string(),
            event_loop,
        )?;
        if index + 1 < lines.len() {
            call_cdp(
                webview,
                "Input.dispatchKeyEvent",
                &key("keyDown", "Enter", "Enter", 13, 8, Some("\r")),
                event_loop,
            )?;
            call_cdp(
                webview,
                "Input.dispatchKeyEvent",
                &key("keyUp", "Enter", "Enter", 13, 8, None),
                event_loop,
            )?;
        }
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn resolve_backend_object_id(
    webview: &wry::WebView,
    backend_node_id: i64,
    event_loop: &mut EventLoop<()>,
) -> Option<String> {
    let params = serde_json::json!({"backendNodeId": backend_node_id});
    call_cdp_json(webview, "DOM.resolveNode", &params.to_string(), event_loop)
        .ok()
        .and_then(|value| {
            value
                .pointer("/object/objectId")
                .or_else(|| value.pointer("/result/object/objectId"))
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        })
}

#[cfg(windows)]
pub(crate) fn call_function_on_json(
    webview: &wry::WebView,
    object_id: &str,
    function_declaration: &str,
    arguments: Option<Value>,
    event_loop: &mut EventLoop<()>,
) -> Option<Value> {
    let mut params = serde_json::json!({
        "objectId": object_id,
        "functionDeclaration": function_declaration,
        "returnByValue": true,
        "awaitPromise": false,
        "userGesture": true
    });
    if let Some(args) = arguments {
        params["arguments"] = args;
    }
    call_cdp_json(
        webview,
        "Runtime.callFunctionOn",
        &params.to_string(),
        event_loop,
    )
    .ok()
    .and_then(|value| {
        value
            .pointer("/result/value")
            .or_else(|| value.pointer("/result/result/value"))
            .cloned()
    })
}

/// Die zwei Events der vertrauenswuerdigen Pointer-Sequenz, als (Eventtyp,
/// CDP-Parameter-JSON). Als eigene Funktion, damit ein Test exakt pruefen kann,
/// welche Sequenz an die Engine geht — dieselbe Unterscheidung zwischen
/// Mechanismus-Test und Verhalten, die `press_key_script` schon traegt.
pub(crate) fn cdp_click_events(x: f64, y: f64) -> Vec<(&'static str, String)> {
    let base = |event_type: &str, button: Option<&str>, extra: &str| {
        let button = button
            .map(|value| format!(r#""button":"{value}","#))
            .unwrap_or_default();
        format!(
            // WebView2's in-process CDP implementation accepts the core
            // Chromium fields but rejects an explicit button=none on some
            // runtime revisions with E_INVALIDARG. Omitting button for the
            // move packet gives the protocol its default without weakening
            // the trusted pointer sequence.
            r#"{{"type":"{event_type}","x":{x},"y":{y},{button}{extra}}}"#,
            event_type = event_type,
            button = button,
            extra = extra
        )
    };
    [
        // A separate mouseMoved packet is unnecessary for a click and is
        // rejected by WebView2's CDP adapter on older runtimes. The pressed /
        // released pair already produces the trusted pointerdown/click path.
        (
            "mousePressed",
            Some("left"),
            r#""buttons":1,"clickCount":1"#,
        ),
        (
            "mouseReleased",
            Some("left"),
            r#""buttons":0,"clickCount":1"#,
        ),
    ]
    .iter()
    .map(|(e, button, extra)| (*e, base(e, *button, extra)))
    .collect()
}

/// Vertrauenswuerdiger Linksklick an Viewport-Koordinaten ueber die
/// CDP-Pointer-Sequenz (pressed -> released), wie sie auch Puppeteer/Playwright
/// als Kern des Klicks senden. Anders als [`click_at_js`] sind diese
/// Events `isTrusted=true` — genau das verlangt qwens Denkstufen-Menue.
pub(crate) fn click_at_trusted_cdp(
    webview: &wry::WebView,
    x: f64,
    y: f64,
    event_loop: &mut EventLoop<()>,
) -> Result<()> {
    // WebView2's CDP adapter historically accepted only integral viewport
    // coordinates, although Chromium's schema advertises doubles. DOM
    // bounding boxes routinely produce half-pixels (e.g. 321.5), which the
    // adapter reports as E_INVALIDARG and silently prevents delete/click
    // actions. Rounding stays inside the same target pixel and keeps the
    // trusted sequence valid across both implementations.
    for (_event, params) in cdp_click_events(x.round(), y.round()) {
        if let Err(error) = call_cdp(webview, "Input.dispatchMouseEvent", &params, event_loop) {
            if std::env::var_os("WEBAGENT_VERIFY_TRACE").is_some() {
                eprintln!("[cdp] Input.dispatchMouseEvent params={params} error={error}");
            }
            return Err(error);
        }
    }
    Ok(())
}

pub(crate) fn move_pointer_cdp(
    webview: &wry::WebView,
    x: f64,
    y: f64,
    event_loop: &mut EventLoop<()>,
) -> Result<()> {
    // Pointer-Moves sind instant oder tot — 30s Default von call_cdp waere
    // zu lang und blockiert den Shared-UI-Thread hinter einem toten CDP.
    move_pointer_cdp_timeout(webview, x, y, event_loop, Duration::from_secs(2))
}

/// Kurzer Pointer-Nudge fuer Compositor-Wake (kein 30s-Hang im Nav-Loop).
#[cfg(windows)]
pub(crate) fn move_pointer_cdp_timeout(
    webview: &wry::WebView,
    x: f64,
    y: f64,
    event_loop: &mut EventLoop<()>,
    timeout: Duration,
) -> Result<()> {
    let params = serde_json::json!({
        "type": "mouseMoved",
        "x": x.round(),
        "y": y.round(),
        "buttons": 0,
        "pointerType": "mouse"
    });
    call_cdp_json_timeout(
        webview,
        "Input.dispatchMouseEvent",
        &params.to_string(),
        event_loop,
        timeout,
    )
    .map(|_| ())
}

#[cfg(not(windows))]
pub(crate) fn move_pointer_cdp_timeout(
    webview: &wry::WebView,
    x: f64,
    y: f64,
    event_loop: &mut EventLoop<()>,
    timeout: Duration,
) -> Result<()> {
    let _ = (webview, x, y, event_loop, timeout);
    Err(PageDriverError::NotAvailable(
        "Pointer-Nudge: unter Linux kein CDP in WebKitGTK".into(),
    ))
}

/// DevTools-Protokoll ueber WebView2. WebKitGTK bietet keinen In-Prozess-CDP-
/// Kanal; wer echte Maus-/Tastatureingaben braucht, faellt unter Linux auf die
/// JS-Pfade zurueck.
#[cfg(not(windows))]
pub(crate) fn call_cdp(
    _webview: &wry::WebView,
    _method: &str,
    _params: &str,
    _event_loop: &mut EventLoop<()>,
) -> Result<()> {
    Err(PageDriverError::NotAvailable(
        "DevTools-Protokoll: unter Linux nicht verfuegbar (kein CDP in WebKitGTK)".into(),
    ))
}

#[cfg(not(windows))]
pub(crate) fn replace_multiline_text_cdp(
    _webview: &wry::WebView,
    _text: &str,
    _event_loop: &mut EventLoop<()>,
) -> Result<()> {
    Err(PageDriverError::NotAvailable(
        "Rich-Text-Ersetzung: unter Linux kein CDP in WebKitGTK".into(),
    ))
}
