//! Dispatch a [PageMessage] against a live [PageSlot].

use tao::event_loop::EventLoop;

use super::cdp::{
    capture_png_clip_base64, click_at_trusted_cdp, eval_js_async, move_pointer_cdp,
    replace_multiline_text_cdp,
};
use super::file_input::set_file_input_files_cdp;
use super::page_ops::{
    capture_png, click_at_js, current_url, eval_js_with_timeout, insert_text_js, navigate_url,
    navigate_url_force, press_key_js,
};
use super::paste::paste_image_from_clipboard;
use super::types::{PageMessage, PageSlot};

pub(crate) fn dispatch_page(slot: &mut PageSlot, msg: PageMessage, event_loop: &mut EventLoop<()>) {
    match msg {
        PageMessage::Evaluate {
            expression,
            timeout,
            respond,
        } => {
            let r = eval_js_with_timeout(&slot.webview, &expression, event_loop, timeout);
            let _ = respond.send(r);
        }
        PageMessage::EvaluateAsync {
            expression,
            respond,
        } => {
            let r = eval_js_async(&slot.webview, &expression, event_loop);
            let _ = respond.send(r);
        }
        PageMessage::Navigate {
            url,
            timeout,
            force,
            respond,
        } => {
            let r = if force {
                navigate_url_force(&slot.webview, &slot.window, &url, timeout, event_loop)
            } else {
                navigate_url(&slot.webview, &slot.window, &url, timeout, event_loop)
            };
            let _ = respond.send(r);
        }
        PageMessage::CurrentUrl { respond } => {
            let r = current_url(&slot.webview);
            let _ = respond.send(r);
        }
        PageMessage::PressKey {
            key,
            code,
            virtual_key,
            text,
            respond,
        } => {
            let r = press_key_js(&slot.webview, &key, &code, virtual_key, &text, event_loop);
            let _ = respond.send(r);
        }
        PageMessage::InsertText { text, respond } => {
            let r = insert_text_js(&slot.webview, &text, event_loop);
            let _ = respond.send(r);
        }
        PageMessage::ReplaceMultilineText { text, respond } => {
            let r = replace_multiline_text_cdp(&slot.webview, &text, event_loop);
            let _ = respond.send(r);
        }
        PageMessage::ClickAt { x, y, respond } => {
            let r = click_at_js(&slot.webview, x, y, event_loop);
            let _ = respond.send(r);
        }
        PageMessage::ClickAtTrusted { x, y, respond } => {
            let r = click_at_trusted_cdp(&slot.webview, x, y, event_loop);
            let _ = respond.send(r);
        }
        PageMessage::MovePointer { x, y, respond } => {
            // Soft-reuse / nudge_wake geht nur ueber MovePointer — ohne HWND
            // zuerst haengt CDP auf compositor-toten mistral-Tabs (hands-off).
            super::window::wake_hwnd_compositor(&slot.window);
            let r = move_pointer_cdp(&slot.webview, x, y, event_loop);
            let _ = respond.send(r);
        }
        PageMessage::SetFileInputFiles { files, respond } => {
            let r = set_file_input_files_cdp(&slot.webview, &files, event_loop);
            let _ = respond.send(r);
        }
        PageMessage::PasteImageFromClipboard {
            mime_type,
            data,
            respond,
        } => {
            let r = paste_image_from_clipboard(
                &slot.webview,
                &slot.window,
                &mime_type,
                &data,
                event_loop,
            );
            let _ = respond.send(r);
        }
        PageMessage::CapturePng { respond } => {
            let r = capture_png(&slot.webview, event_loop);
            let _ = respond.send(r);
        }
        PageMessage::CapturePngClipBase64 {
            x,
            y,
            width,
            height,
            scale,
            respond,
        } => {
            let r = capture_png_clip_base64(&slot.webview, x, y, width, height, scale, event_loop);
            let _ = respond.send(r);
        }
    }
}
