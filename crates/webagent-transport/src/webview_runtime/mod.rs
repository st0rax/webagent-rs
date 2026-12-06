//! Embedded WebView (wry/tao) — dedizierter UI-Event-Loop-Thread, sync API via mpsc.
//!
//! Ersetzt Chrome+CDP: ein verstecktes Fenster (`with_visible(false)`) pro Tab,
//! Steuerung über [`PageDriver`].
//!
//! T-1039: Monolith `webview_runtime.rs` in fokussierte Module zerlegt
//! (types / runtime / driver / lifecycle / window / dispatch / page_ops / cdp / paste).

mod cdp;
mod dispatch;
mod driver;
mod file_input;
mod lifecycle;
mod page_ops;
mod paste;
mod runtime;
mod types;
mod window;

#[cfg(test)]
mod tests;

pub use driver::WebViewPageDriver;
pub use runtime::WebViewRuntime;

// Re-exports for `file_input` helpers (Windows CDP path).
#[cfg(windows)]
pub(crate) use cdp::{
    call_cdp_json, call_function_on_json, click_at_trusted_cdp, resolve_backend_object_id,
};
#[cfg(windows)]
pub(crate) use page_ops::pump_once;

#[cfg(test)]
pub(crate) use cdp::cdp_click_events;
#[cfg(test)]
pub(crate) use page_ops::{parse_eval_result, press_key_script, wrap_eval};
