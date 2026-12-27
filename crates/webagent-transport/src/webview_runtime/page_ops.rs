//! JS/DOM helpers: eval, navigate, keys, clicks, screenshots, browser args.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use tao::event_loop::{ControlFlow, EventLoop};
use tao::platform::run_return::EventLoopExtRunReturn;

use crate::page_driver::{PageDriverError, Result};

/// Baut die WebView2-Argumente fuer `with_additional_browser_args`.
///
/// WICHTIG: Das MUSS der Builder-Weg sein, NICHT die Umgebungsvariable
/// `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` — wry 0.47 setzt die Argumente
/// immer selbst (`options.set_additional_browser_arguments`, webview2/mod.rs),
/// und sobald sie explizit gesetzt sind, ignoriert WebView2 die
/// Umgebungsvariable komplett. Bis 2026-08-11 landeten weder die Perf-Flags
/// noch das Fake-Audio dort, wo sie wirken sollten.
///
/// Weil `with_additional_browser_args` die wry-Defaults ERSETZT, werden sie
/// hier mitgefuehrt: `--disable-features=msWebOOUI,msPdfOOUI,
/// msSmartScreenProtection` (wry-Default) plus `--autoplay-policy=...` bei
/// aktivem Autoplay.
///
/// Perf-Flags gegen Chromiums Okklusions-Drosselung: ein vollstaendig
/// verdecktes Fenster wird als "backgrounded" behandelt — Timer und
/// Streaming-JS werden gedrosselt, und ein Verify-Lauf wirkte eingefroren, bis
/// die Maus das Fenster aktivierte (beobachtet 2026-08-11, alle Brains).
#[cfg(windows)]
pub(crate) fn browser_args() -> String {
    // `CalculateNativeWinOcclusion` ist die Windows-Occlusion-Erkennung von
    // Chromium selbst: verdeckte Fenster gelten als "hintergrund", und Timer/
    // Streaming werden gedrosselt, bis das Fenster in den Vordergrund kommt
    // (beobachtet 2026-08-11: verify-Fenster kamen erst nach min/max in Gang).
    // Die backgrounding-Flags reduzieren das Throttling, aber nur das
    // Abschalten der Erkennung beendet es.
    let mut args =
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion"
            .to_string();

    for a in [
        "--autoplay-policy=no-user-gesture-required",
        "--disable-backgrounding-occluded-windows",
        "--disable-background-timer-throttling",
        "--disable-renderer-backgrounding",
    ] {
        args.push(' ');
        args.push_str(a);
    }

    // Fake-Audio opt-in: eine WAV-Datei ersetzt die Mikrofon-Freigabe, damit
    // die Transkription belegbar im Composer landet. Bewusst Opt-in —
    // `--use-fake-ui-for-media-stream` erteilt die Freigabe ohne Rueckfrage.
    if let Ok(path) = std::env::var("WEBAGENT_FAKE_AUDIO") {
        let path = path.trim().to_string();
        if !path.is_empty() && std::path::Path::new(&path).is_file() {
            for a in [
                "--use-fake-ui-for-media-stream".to_string(),
                "--use-fake-device-for-media-stream".to_string(),
                format!("--use-file-for-fake-audio-capture={path}"),
            ] {
                args.push(' ');
                args.push_str(&a);
            }
            webagent_core::bench_events::eprint_line(&format!(
                "[webview] Mikrofon wird aus {path} gespeist"
            ));
        } else {
            webagent_core::bench_events::eprint_line(&format!(
                "[webview] WEBAGENT_FAKE_AUDIO zeigt auf keine Datei: {path} — ignoriert"
            ));
        }
    }

    args
}

#[cfg(windows)]
/// Nimmt den Seiteninhalt als PNG auf (`ICoreWebView2::CapturePreview`).
///
/// Bewusst der WebView2-eigene Weg statt eines Fenster-Screenshots per GDI:
/// er braucht kein sichtbares, unverdecktes Fenster und liefert genau den
/// Seiteninhalt ohne Fensterrahmen — headless nutzbar, also auch aus einem
/// Automationslauf heraus.
pub(crate) fn capture_png(
    webview: &wry::WebView,
    event_loop: &mut EventLoop<()>,
) -> Result<Vec<u8>> {
    use std::sync::mpsc;
    use webview2_com::CapturePreviewCompletedHandler;
    use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
    use windows::Win32::System::Com::STREAM_SEEK_SET;
    use wry::WebViewExtWindows;

    let proto = |e: String| PageDriverError::Protocol(e);
    unsafe {
        let core = webview
            .controller()
            .CoreWebView2()
            .map_err(|e| proto(e.to_string()))?;
        // `true` = der Stream gibt seinen Speicher beim Freigeben selbst zurueck.
        let stream = CreateStreamOnHGlobal(None, true).map_err(|e| proto(e.to_string()))?;

        let (tx, rx) = mpsc::channel();
        let handler = CapturePreviewCompletedHandler::create(Box::new(move |hr| {
            let _ = tx.send(hr);
            Ok(())
        }));
        core.CapturePreview(
            webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
            &stream,
            &handler,
        )
        .map_err(|e| proto(e.to_string()))?;

        // Wie bei `eval_js`: die Event-Loop muss weiterlaufen, sonst feuert der
        // Completion-Handler nie und wir warten auf uns selbst.
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            match rx.try_recv() {
                Ok(hr) => {
                    hr.map_err(|e| proto(e.to_string()))?;
                    break;
                }
                Err(_) if Instant::now() >= deadline => {
                    return Err(PageDriverError::Timeout("CapturePreview timeout".into()));
                }
                Err(_) => {}
            }
            pump_once(event_loop);
            thread::sleep(Duration::from_millis(5));
        }

        stream
            .Seek(0, STREAM_SEEK_SET, None)
            .map_err(|e| proto(e.to_string()))?;
        let mut out = Vec::new();
        let mut buf = [0u8; 64 * 1024];
        loop {
            let mut got: u32 = 0;
            stream
                .Read(
                    buf.as_mut_ptr() as *mut core::ffi::c_void,
                    buf.len() as u32,
                    Some(&mut got),
                )
                .ok()
                .map_err(|e| proto(e.to_string()))?;
            if got == 0 {
                break;
            }
            out.extend_from_slice(&buf[..got as usize]);
        }
        if out.is_empty() {
            return Err(proto("CapturePreview lieferte 0 Bytes".into()));
        }
        Ok(out)
    }
}

/// Screenshot ueber die WebView2-eigene CapturePreview-Schnittstelle. Unter
/// WebKitGTK gibt es keine Entsprechung, die ohne sichtbares Fenster
/// auskaeme — `shot` bleibt dort unverfuegbar, statt ein leeres PNG zu
/// liefern und Erfolg zu behaupten.
#[cfg(not(windows))]
pub(crate) fn capture_png(
    _webview: &wry::WebView,
    _event_loop: &mut EventLoop<()>,
) -> Result<Vec<u8>> {
    Err(PageDriverError::NotAvailable(
        "Screenshot: unter Linux nicht verfuegbar (WebView2-CapturePreview fehlt in WebKitGTK)"
            .into(),
    ))
}

/// Verpackt einen JS-Ausdruck fuer `evaluate_script_with_callback`.
///
/// Zwei Fallen, beide gemessen (siehe Tests unten):
/// - **Kein `async`/`await`.** WebView2 serialisiert das Ergebnis des Skripts; eine
///   async-IIFE liefert ein Promise, und das serialisiert zu `{}`. Der frühere
///   Wrapper tat genau das — jedes `evaluate` kam als `{}` zurueck, wodurch jede
///   DOM-Abfrage (Login-Status, Composer, Antworten) leer aussah. `awaitPromise`
///   gab es nur bei CDP; hier braucht es kein Ausdruck.
/// - **Kein `JSON.stringify`.** Gibt das Skript einen String zurueck, kodiert
///   WebView2 ihn ein zweites Mal (`"\"{\\\"ok\\\":true}\""`). Das Objekt direkt
///   zurueckgeben liefert sauberes `{"ok":true,...}`.
pub(crate) fn wrap_eval(expression: &str) -> String {
    format!(
        r#"(function(){{try{{return {{ok:true,value:({expression})}};}}catch(e){{return {{ok:false,error:String(e)}};}}}})()"#
    )
}

pub(crate) fn parse_eval_result(raw: String) -> Result<Value> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "null" || trimmed == "undefined" {
        return Ok(Value::Null);
    }
    let v: Value = serde_json::from_str(trimmed)
        .map_err(|e| PageDriverError::Protocol(format!("JSON-Parse: {e} ({trimmed})")))?;
    if let Some(ok) = v.get("ok").and_then(|x| x.as_bool()) {
        if ok {
            return Ok(v.get("value").cloned().unwrap_or(Value::Null));
        }
        let err = v
            .get("error")
            .and_then(|x| x.as_str())
            .unwrap_or("JS-Fehler");
        return Err(PageDriverError::Protocol(format!("JS-Ausnahme: {err}")));
    }
    Ok(v)
}

pub(crate) fn pump_once(event_loop: &mut EventLoop<()>) {
    let _ = event_loop.run_return(|_, _, control_flow| {
        *control_flow = ControlFlow::Exit;
    });
}

pub(crate) fn eval_js(
    webview: &wry::WebView,
    expression: &str,
    event_loop: &mut EventLoop<()>,
) -> Result<Value> {
    eval_js_with_timeout(
        webview,
        expression,
        event_loop,
        webagent_core::timeouts::webview_eval_timeout(),
    )
}

pub(crate) fn eval_js_with_timeout(
    webview: &wry::WebView,
    expression: &str,
    event_loop: &mut EventLoop<()>,
    timeout: Duration,
) -> Result<Value> {
    let (tx, rx) = mpsc::channel();
    let js = wrap_eval(expression);
    webview
        .evaluate_script_with_callback(&js, move |result| {
            let _ = tx.send(result);
        })
        .map_err(|e| PageDriverError::Protocol(e.to_string()))?;
    let deadline = Instant::now() + timeout;
    let raw = loop {
        if let Ok(r) = rx.try_recv() {
            break r;
        }
        if Instant::now() >= deadline {
            return Err(PageDriverError::Timeout("evaluate timeout".into()));
        }
        pump_once(event_loop);
        thread::sleep(Duration::from_millis(5));
    };
    parse_eval_result(raw)
}

/// `document.readyState` gilt als navigationsbereit.
pub(crate) fn navigation_ready_state(state: Option<&str>) -> bool {
    matches!(state, Some("complete") | Some("interactive"))
}

/// Gleiche Origin (Scheme+Host+Port). Liegt bewusst in page_ops (unter
/// browser_pool), damit Soft-Reuse/Navigate keinen Aufwaerts-Import brauchen.
#[allow(dead_code)] // soft-reuse nutzt inzwischen same_conversation; Helper bleibt fuer Origin-Checks
pub(crate) fn same_browser_origin(current: &str, target: &str) -> bool {
    fn origin(url: &str) -> Option<String> {
        let url = url.trim();
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))?;
        let hostport = rest.split('/').next()?.to_ascii_lowercase();
        if hostport.is_empty() {
            return None;
        }
        let scheme = if url.starts_with("https://") {
            "https"
        } else {
            "http"
        };
        Some(format!("{scheme}://{hostport}"))
    }
    match (origin(current), origin(target)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// Compositor-Wake ohne menschliche Maus: Win32-HWND zuerst (kein CDP-Hang),
/// dann kurzes CDP + JS. Budget klein halten.
fn nudge_compositor(
    webview: &wry::WebView,
    window: &tao::window::Window,
    event_loop: &mut EventLoop<()>,
) {
    super::window::wake_hwnd_compositor(window);
    #[cfg(windows)]
    {
        let budget = Duration::from_millis(400);
        let _ = super::cdp::move_pointer_cdp_timeout(webview, 1.0, 1.0, event_loop, budget);
        let _ = super::cdp::move_pointer_cdp_timeout(webview, 8.0, 2.0, event_loop, budget);
        let _ = super::cdp::move_pointer_cdp_timeout(webview, 12.0, 12.0, event_loop, budget);
        let _ = eval_js_with_timeout(
            webview,
            "(()=>{try{window.dispatchEvent(new MouseEvent('mousemove',{clientX:3,clientY:3,bubbles:true}));document.dispatchEvent(new MouseEvent('mousemove',{clientX:9,clientY:4,bubbles:true}));return 1;}catch(e){return 0;}})()",
            event_loop,
            Duration::from_millis(500),
        );
    }
    #[cfg(not(windows))]
    {
        let _ = (webview, event_loop);
    }
}

fn wait_document_ready(
    webview: &wry::WebView,
    window: &tao::window::Window,
    timeout: Duration,
    event_loop: &mut EventLoop<()>,
) -> Result<()> {
    let deadline = Instant::now() + timeout;
    let mut ticks = 0u32;
    while Instant::now() < deadline {
        // Alle ~1s Compositor wecken — sonst bleibt Chromium oft bis zur
        // ersten echten Mausbewegung stehen (kein menschlicher Input noetig).
        if ticks.is_multiple_of(5) {
            nudge_compositor(webview, window, event_loop);
        }
        ticks = ticks.saturating_add(1);
        match eval_js_with_timeout(
            webview,
            "document.readyState",
            event_loop,
            Duration::from_secs(1),
        ) {
            Ok(v) if navigation_ready_state(v.as_str()) => {
                nudge_compositor(webview, window, event_loop);
                return Ok(());
            }
            _ => {}
        }
        thread::sleep(Duration::from_millis(200));
    }
    Err(PageDriverError::Timeout(format!(
        "Navigation nicht bereit nach {:.1}s (readyState)",
        timeout.as_secs_f64()
    )))
}

pub(crate) fn navigate_url(
    webview: &wry::WebView,
    window: &tao::window::Window,
    url: &str,
    timeout: Duration,
    event_loop: &mut EventLoop<()>,
) -> Result<()> {
    nudge_compositor(webview, window, event_loop);
    // Soft-reuse nur wenn wir SCHON auf derselben Conversation-URL sitzen.
    // Frueher: same_origin + readyState → Skip. Das hat Pin-Restore von
    // `chatgpt.com/` nach `chatgpt.com/c/<id>` stillschweigend verworfen
    // (Live-Hub: endlose Session-Drift / Pin verworfen).
    let already_on_target = current_url(webview).ok().is_some_and(|cur| {
        webagent_core::conversation_url::same_conversation(&cur, url)
            && eval_js_with_timeout(
                webview,
                "document.readyState",
                event_loop,
                Duration::from_millis(800),
            )
            .ok()
            .is_some_and(|v| navigation_ready_state(v.as_str()))
    });
    if already_on_target {
        nudge_compositor(webview, window, event_loop);
        return Ok(());
    }
    webview
        .load_url(url)
        .map_err(|e| PageDriverError::Protocol(e.to_string()))?;
    // Frueher: Ok(()) trotz Timeout — Aufrufer hielten eine halbfertige/
    // eingefrorene Seite fuer navigiert und liessen den Pool-Tab liegen.
    wait_document_ready(webview, window, timeout, event_loop)
}

pub(crate) fn navigate_url_force(
    webview: &wry::WebView,
    window: &tao::window::Window,
    url: &str,
    timeout: Duration,
    event_loop: &mut EventLoop<()>,
) -> Result<()> {
    // Kein Soft-Reuse: die Ziel-URL wird wirklich geladen. Das ist noetig,
    // wenn die SPA auf derselben Origin steht (z. B. Landingpage) und eine
    // bestimmte Konversation geladen werden soll.
    nudge_compositor(webview, window, event_loop);
    webview
        .load_url(url)
        .map_err(|e| PageDriverError::Protocol(e.to_string()))?;
    wait_document_ready(webview, window, timeout, event_loop)
}

pub(crate) fn current_url(webview: &wry::WebView) -> Result<String> {
    webview
        .url()
        .map_err(|e| PageDriverError::Protocol(e.to_string()))
}

pub(crate) fn js_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// Baut das Skript fuer [`press_key_js`].
///
/// Eigene Funktion, damit der Absendeweg pruefbar bleibt: Enter wird als
/// DOM-`KeyboardEvent` an `document.activeElement` geschickt, also **innerhalb**
/// der Seite. Er haengt damit nicht am Fenster-Fokus des Betriebssystems —
/// genau deshalb darf die Kachel `WS_EX_NOACTIVATE` tragen. Was er braucht, ist
/// eine sichtbare, laufende Seite; die nimmt ihm `WS_EX_NOACTIVATE` nicht,
/// `with_visible(false)` dagegen schon.
pub(crate) fn press_key_script(key: &str, code: &str, virtual_key: i64, text: &str) -> String {
    let key = js_string(key);
    let code = js_string(code);
    let text = js_string(text);
    let js = format!(
        r#"(function(){{
var el=document.activeElement||document.body;
var o={{key:{key},code:{code},bubbles:true}};
if({vk}){{o.keyCode={vk};o.which={vk};}}
el.dispatchEvent(new KeyboardEvent('keydown',o));
if({text}.length){{try{{document.execCommand('insertText',false,{text});}}catch(e){{}}}}
el.dispatchEvent(new KeyboardEvent('keyup',o));
return true;}})()"#,
        key = key,
        code = code,
        vk = virtual_key,
        text = text
    );
    js
}

pub(crate) fn press_key_js(
    webview: &wry::WebView,
    key: &str,
    code: &str,
    virtual_key: i64,
    text: &str,
    event_loop: &mut EventLoop<()>,
) -> Result<()> {
    let js = press_key_script(key, code, virtual_key, text);
    eval_js(webview, &js, event_loop)?;
    Ok(())
}

pub(crate) fn insert_text_js(
    webview: &wry::WebView,
    text: &str,
    event_loop: &mut EventLoop<()>,
) -> Result<()> {
    let t = js_string(text);
    let js = format!(
        r#"(function(){{
var el=document.activeElement||document.body;
el.focus();
try{{document.execCommand('insertText',false,{t});return true;}}catch(e){{}}
try{{
  if(el.isContentEditable){{el.textContent=(el.textContent||'')+{t};el.dispatchEvent(new InputEvent('input',{{bubbles:true,data:{t}}}));}}
  else if('value' in el){{el.value=(el.value||'')+{t};el.dispatchEvent(new Event('input',{{bubbles:true}}));}}
  return true;
}}catch(e2){{return false;}}
}})()"#
    );
    eval_js(webview, &js, event_loop)?;
    Ok(())
}

pub(crate) fn click_at_js(
    webview: &wry::WebView,
    x: f64,
    y: f64,
    event_loop: &mut EventLoop<()>,
) -> Result<()> {
    let js = format!(
        r#"(function(){{
var x={x},y={y};
var el=document.elementFromPoint(x,y);
if(!el)return false;
// Der vollstaendige Ereignisweg in der Reihenfolge eines echten Mausklicks:
// pointerdown -> mousedown -> pointerup -> mouseup -> click. Radix-basierte
// Oberflaechen (Perplexitys Modellmenue, gemessen 2026-08-12) oeffnen sich
// auf pointerdown und blieben ohne diese beiden Ereignisse geschlossen.
var pd=new PointerEvent('pointerdown',{{clientX:x,clientY:y,bubbles:true,pointerId:1,isPrimary:true,button:0,pointerType:'mouse'}});
var pu=new PointerEvent('pointerup',{{clientX:x,clientY:y,bubbles:true,pointerId:1,isPrimary:true,button:0,pointerType:'mouse'}});
['pointerdown','mousedown','pointerup','mouseup','click'].forEach(function(t){{
  el.dispatchEvent(t==='pointerdown'?pd:t==='pointerup'?pu:new MouseEvent(t,{{clientX:x,clientY:y,bubbles:true,button:0}}));
}});
try{{el.focus();}}catch(e){{}}
return true;}})()"#
    );
    eval_js(webview, &js, event_loop)?;
    Ok(())
}

#[cfg(test)]
mod navigation_ready_tests {
    use super::navigation_ready_state;

    #[test]
    fn interactive_and_complete_count_as_ready() {
        assert!(navigation_ready_state(Some("interactive")));
        assert!(navigation_ready_state(Some("complete")));
    }

    #[test]
    fn loading_and_missing_are_not_ready() {
        assert!(!navigation_ready_state(Some("loading")));
        assert!(!navigation_ready_state(Some("uninitialized")));
        assert!(!navigation_ready_state(None));
    }
}
