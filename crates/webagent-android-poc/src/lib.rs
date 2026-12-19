//! Minimal Android WebView PoC built with [`wry`] and [`tao`].
//!
//! The Android entry point is driven by `wry`'s generated `WryActivity` and
//! `tao`'s JNI bindings. The app intentionally loads one URL and exposes an
//! IPC handler that logs JavaScript `postMessage` calls.

const DEFAULT_URL: &str = "https://example.com";

#[cfg(target_os = "android")]
mod android {
    use std::panic::{catch_unwind, AssertUnwindSafe};

    use std::cell::RefCell;
    use std::rc::Rc;

    use tao::{
        event::{Event, StartCause, WindowEvent},
        event_loop::{ControlFlow, EventLoop},
        platform::run_return::EventLoopExtRunReturn,
        window::{Window, WindowBuilder},
    };
    use wry::WebView;

    use crate::DEFAULT_URL;

    /// Create the window and webview when tao delivers its initial event.
    fn run() -> i32 {
        let mut event_loop = EventLoop::new();
        let mut windows: Vec<Window> = Vec::new();

        // `Rc<RefCell<Option<WebView>>>` erlaubt es, den ipc_handler (der
        // nur ein `IpcRequest` erhält) später auf das WebView-Objekt zu
        // zugreifen und per `evaluate_script` eine Antwort zurück ins
        // JavaScript zu senden. Alles läuft auf demselben UI-Thread,
        // daher reicht `Rc`. Die `RefCell` hält das WebView für die gesamte
        // Laufzeit des Event Loops lebendig.
        let webview_cell: Rc<RefCell<Option<WebView>>> = Rc::new(RefCell::new(None));
        let webview_cell_clone = webview_cell.clone();

        let exit_code = event_loop.run_return(move |event, target, control_flow| {
            *control_flow = ControlFlow::Wait;

            match event {
                Event::NewEvents(StartCause::Init) => {
                    let win = WindowBuilder::new()
                        .with_title("WebAgent Android POC")
                        .build(target)
                        .expect("failed to create Android window");

                    let wv = wry::WebViewBuilder::new()
                        .with_url(DEFAULT_URL)
                        .with_initialization_script(
                            r#"
window.ipc = window.ipc || {};
window.ipc.receive = function(msg) {
    console.log('webagent-android-poc: echo received: ' + msg);
};
console.log('webagent-android-poc: ready');
setTimeout(() => {
    if (window.ipc && window.ipc.postMessage) {
        window.ipc.postMessage('webagent-android-poc: ipc-test');
    }
}, 2000);
"#,
                        )
                        .with_on_page_load_handler(|event, url| match event {
                            wry::PageLoadEvent::Started => {
                                eprintln!("webagent-android-poc: page started: {url}")
                            }
                            wry::PageLoadEvent::Finished => {
                                eprintln!("webagent-android-poc: page finished: {url}")
                            }
                        })
                        .with_ipc_handler({
                            let cell = webview_cell_clone.clone();
                            move |request| {
                                eprintln!(
                                    "webagent-android-poc: ipc {} {}",
                                    request.method(),
                                    request.uri()
                                );
                                // Echo zurück ans JavaScript: der Init-Script hat
                                // `window.ipc.receive` registriert und loggt die
                                // Antwort. Das ist der JS-Bridge-Echo-Test.
                                if let Some(webview) = cell.borrow().as_ref() {
                                    let _ = webview.evaluate_script(
                                        "window.ipc.receive('webagent-android-poc: echo-pong')",
                                    );
                                }
                            }
                        })
                        .build(&win)
                        .expect("failed to create WebView");

                    // WebView-Referenz im Cell hinterlegen, damit der
                    // ipc_handler darauf zugreifen kann. Die Cell hält das
                    // WebView für die Lebensdauer des Event Loops lebendig.
                    *webview_cell.borrow_mut() = Some(wv);

                    // Keep the window alive for the lifetime of the event loop.
                    windows.push(win);
                }
                Event::WindowEvent {
                    event: WindowEvent::CloseRequested,
                    ..
                } => {
                    windows.clear();
                    *webview_cell.borrow_mut() = None;
                    *control_flow = ControlFlow::ExitWithCode(0);
                }
                _ => {}
            }
        });

        exit_code
    }

    fn run_catching() -> i32 {
        match catch_unwind(AssertUnwindSafe(run)) {
            Ok(code) => code,
            Err(_) => {
                eprintln!("webagent-android-poc: panic while running Android app");
                1
            }
        }
    }

    fn _start_app() {
        // Android does not permit unwinding out of JNI entries. Convert a
        // panic into a log message and a non-zero exit instead.
        std::process::exit(run_catching());
    }

    /// JNI entry point generated for the Android activity lifecycle.
    ///
    /// `tao::android_binding!` wires `WryActivity`'s lifecycle callbacks to
    /// `wry::android_setup` and [`run`]. The extra `wry::android_binding!`
    /// call installs the JNI methods used by wry's Kotlin helpers.
    #[no_mangle]
    pub extern "C" fn start_app() {
        tao::android_binding!(
            com_example,
            webagent_android_poc,
            WryActivity,
            wry::android_setup,
            _start_app
        );
        wry::android_binding!(com_example, webagent_android_poc);
    }
}
