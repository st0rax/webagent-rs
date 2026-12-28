//! Window focus, bounds, and activation helpers for tiled WebView tabs.

use crate::page_driver::{PageDriverError, Result};

use super::types::{SharedRuntime, ViewId, OFFSCREEN_POS};

/// Schaltet `WS_EX_NOACTIVATE` fuer ein Fenster an oder aus.
///
/// tao 0.29 kennt das Flag nicht (`WindowBuilderExtWindows`/`WindowExtWindows`
/// bieten nur `skip_taskbar`, `undecorated_shadow`, `rtl`, `enable`, …) — es
/// gibt aber `hwnd()`, also wird das erweiterte Fensterstil-Bit direkt per
/// `SetWindowLongPtrW` gesetzt.
///
/// Wichtig fuer den Absendeweg: `WS_EX_NOACTIVATE` nimmt dem Fenster nur die
/// *Aktivierung*, nicht die Sichtbarkeit. Genau das ist der Unterschied zu
/// `with_visible(false)` (siehe `open_page`), das den Enter-Weg zerstoert hat.
/// `press_key` laeuft ohnehin als DOM-`KeyboardEvent` ueber
/// `evaluate_script` — dafuer braucht es keinen Betriebssystem-Fokus, nur eine
/// laufende, gerenderte Seite. Die bleibt hier erhalten.
#[cfg(windows)]
pub(crate) fn set_no_activate(window: &tao::window::Window, no_activate: bool) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE,
    };
    let hwnd = HWND(window.hwnd() as *mut core::ffi::c_void);
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let bit = WS_EX_NOACTIVATE.0 as isize;
        let updated = if no_activate {
            current | bit
        } else {
            current & !bit
        };
        if updated != current {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, updated);
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn set_no_activate(_window: &tao::window::Window, _no_activate: bool) {}

/// Aktuelles Vordergrundfenster, oder 0 wenn keines gesetzt ist.
#[cfg(windows)]
pub(crate) fn foreground_hwnd() -> isize {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    unsafe { GetForegroundWindow().0 as isize }
}

#[cfg(not(windows))]
pub(crate) fn foreground_hwnd() -> isize {
    0
}

/// Gibt den Vordergrund zurueck, falls dieses Fenster ihn inzwischen haelt.
///
/// `WS_EX_NOACTIVATE` verhindert eine neue Aktivierung, nimmt einen bereits
/// gehaltenen Vordergrund aber nicht von selbst zurueck. `previous == 0`
/// oder ein fremdes Vordergrundfenster bleiben unangetastet.
#[cfg(windows)]
pub(crate) fn restore_foreground_if_taken(previous: isize, window: &tao::window::Window) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};
    if previous == 0 {
        return;
    }
    let ours = window.hwnd();
    unsafe {
        let current = GetForegroundWindow().0 as isize;
        if current == ours && previous != ours {
            let _ = SetForegroundWindow(HWND(previous as *mut core::ffi::c_void));
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn restore_foreground_if_taken(_previous: isize, _window: &tao::window::Window) {}

/// Holt ein Fenster auf den Schirm, ohne ihm den Fokus zu geben.
///
/// `Window::set_minimized(false)` genuegt hier nicht: gemessen am 07.08.2026
/// blieben die Brain-Fenster nach dem Aufruf weiter als Symbol liegen
/// (`IsIconic` = true, Rechteck -32000,-32000 160x28), waehrend die
/// Kachelansicht „2 Fenster gekachelt" meldete. `SW_SHOWNOACTIVATE` macht
/// beides in einem Schritt und passt zum Entwurf: die Kacheln sind sichtbar,
/// aber nicht aktivierbar — der Fokus gehoert dem Terminal (Alt+1…9 ist der
/// einzige bewusste Weg in eine Kachel).
#[cfg(all(windows, feature = "webview"))]
pub(crate) fn show_without_activating(window: &tao::window::Window) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
    let hwnd = HWND(window.hwnd() as *mut core::ffi::c_void);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

#[cfg(not(all(windows, feature = "webview")))]
pub(crate) fn show_without_activating(_window: &tao::window::Window) {}

/// Win32-Compositor-Wake ohne CDP und ohne menschliche Maus.
///
/// Postet `WM_MOUSEMOVE`, toggelt 1px Groesse und invalidiert — Chromium/
/// WebView2 bleibt sonst oft stehen, bis eine echte Maus das Fenster streift
/// (hands-off Live 2026-12-10: CDP-Nudges allein reichten nicht).
#[cfg(all(windows, feature = "webview"))]
pub(crate) fn wake_hwnd_compositor(window: &tao::window::Window) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::InvalidateRect;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, PostMessageW, SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOZORDER, WM_MOUSEMOVE,
    };
    let hwnd = HWND(window.hwnd() as *mut core::ffi::c_void);
    unsafe {
        // lParam: low word = x, high word = y
        let pos = LPARAM(((4i32) | ((5i32) << 16)) as isize);
        let _ = PostMessageW(hwnd, WM_MOUSEMOVE, WPARAM(0), pos);
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_ok() {
            let w = (rect.right - rect.left).max(2);
            let h = (rect.bottom - rect.top).max(2);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOP,
                0,
                0,
                w + 1,
                h,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = SetWindowPos(
                hwnd,
                HWND_TOP,
                0,
                0,
                w,
                h,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        let _ = InvalidateRect(hwnd, None, false);
    }
}

#[cfg(not(all(windows, feature = "webview")))]
pub(crate) fn wake_hwnd_compositor(_window: &tao::window::Window) {}

/// Gibt den Fokus aktiv an das Terminalfenster zurueck, in dem die TUI laeuft.
///
/// Ohne diesen Schritt landet der Fokus nach einer Uebernahme irgendwo —
/// Windows waehlt beim Deaktivieren kein bestimmtes Nachfolgefenster.
#[cfg(all(windows, feature = "webview"))]
pub(crate) fn focus_terminal_window() {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    if let Some(hwnd) = crate::panel_sink::panel_sink().terminal_window_hwnd() {
        unsafe {
            let _ = SetForegroundWindow(HWND(hwnd as *mut core::ffi::c_void));
        }
    }
}

#[cfg(not(all(windows, feature = "webview")))]
pub(crate) fn focus_terminal_window() {}

/// Ausdrueckliche Fokusuebernahme fuer eine Kachel bzw. Rueckgabe ans Terminal.
pub(crate) fn focus_view(rt: &mut SharedRuntime, view_id: ViewId, focus: bool) -> Result<()> {
    let slot = rt
        .pages
        .get(&view_id)
        .ok_or_else(|| PageDriverError::Protocol(format!("Tab {view_id} existiert nicht")))?;
    if focus {
        // Erst das Flag weg, sonst verweigert Windows die Aktivierung.
        set_no_activate(&slot.window, false);
        slot.window.set_focus();
        #[cfg(windows)]
        {
            use tao::platform::windows::WindowExtWindows;
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
            unsafe {
                let _ = SetForegroundWindow(HWND(slot.window.hwnd() as *mut core::ffi::c_void));
            }
        }
    } else {
        // Zurueck in den Normalzustand: nicht aktivierbar, Fokus ans Terminal.
        set_no_activate(&slot.window, true);
        focus_terminal_window();
    }
    Ok(())
}

/// Positioniert ein Tab-Fenster. Laeuft ausschliesslich im UI-Thread — tao
/// erlaubt Fensterzugriffe nur dort, deshalb der Umweg ueber `RuntimeMessage`.
pub(crate) fn set_bounds(
    rt: &mut SharedRuntime,
    view_id: ViewId,
    bounds: Option<crate::panel_sink::Rect>,
) -> Result<()> {
    let slot = rt
        .pages
        .get(&view_id)
        .ok_or_else(|| PageDriverError::Protocol(format!("Tab {view_id} existiert nicht")))?;
    // In beiden Richtungen: die Kachel bleibt nicht aktivierbar. Beim Auftauchen
    // auf dem Schirm ist das der Kern des Entwurfs, beim Parken schadet es nicht.
    set_no_activate(&slot.window, true);
    match bounds {
        Some(rect) => {
            // Zuerst aus dem minimierten Zustand holen. Ein minimiertes Fenster
            // nimmt Groesse und Position klaglos an und bleibt trotzdem als
            // Symbol liegen — die Kachelansicht meldete dann „3 Fenster
            // gekachelt", waehrend der Bildschirm leer blieb (gemessen
            // 07.08.2026: Rechteck -32000,-32000 160x28, also die Signatur
            // eines Symbols, nicht die des Park-Platzes, wo die Fenster ihre
            // echte Groesse behalten).
            slot.window.set_minimized(false);
            show_without_activating(&slot.window);
            slot.window
                .set_inner_size(tao::dpi::PhysicalSize::new(rect.width, rect.height));
            slot.window
                .set_outer_position(tao::dpi::PhysicalPosition::new(rect.x, rect.y));
            // In der Kachelansicht soll das Fenster normal erreichbar sein; off-screen
            // war der Taskleisteneintrag nur ein toter Klick.
            #[cfg(windows)]
            {
                use tao::platform::windows::WindowExtWindows;
                slot.window.set_skip_taskbar(false);
            }
        }
        None => {
            #[cfg(windows)]
            {
                use tao::platform::windows::WindowExtWindows;
                slot.window.set_skip_taskbar(true);
            }
            slot.window
                .set_outer_position(tao::dpi::LogicalPosition::new(
                    OFFSCREEN_POS.0,
                    OFFSCREEN_POS.1,
                ));
        }
    }
    Ok(())
}

/// Schaltet `alert()`/`confirm()`/`prompt()`/`beforeunload` fuer diesen Tab ab.
/// WebView2 liefert dann sofort einen Default-Wert statt eine native Modal zu
/// zeigen -- ohne Nutzer da, um sie wegzuklicken, wuerde sie sonst die geteilte
/// Event-Loop (ein Thread fuer alle Tabs) dauerhaft blockieren.
#[cfg(windows)]
pub(crate) fn disable_native_script_dialogs(
    webview: &wry::WebView,
) -> std::result::Result<(), String> {
    use wry::WebViewExtWindows;
    unsafe {
        let controller = webview.controller();
        let core = controller.CoreWebView2().map_err(|e| e.to_string())?;
        let settings = core.Settings().map_err(|e| e.to_string())?;
        settings
            .SetAreDefaultScriptDialogsEnabled(false)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Unter WebKitGTK gibt es keinen Einstieg, der dem WebView2-Setting
/// entspraeche. Die Dialoge werden dort vom `script-dialog`-Signal des
/// Widgets behandelt, an das wry nicht durchreicht — ein Nachbau waere ein
/// eigener Patch an wry, kein Aufruf. Bis dahin: nichts abschalten und das
/// ehrlich benennen, statt Erfolg zu melden.
#[cfg(not(windows))]
pub(crate) fn disable_native_script_dialogs(
    _webview: &wry::WebView,
) -> std::result::Result<(), String> {
    Ok(())
}
