use crate::settings;
use log::{debug, warn};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindowBuilder};

const FLOATING_BUTTON_LABEL: &str = "floating_button";
const FLOATING_BUTTON_PADDING: f64 = 12.0;
const DEFAULT_MARGIN_RIGHT: f64 = 24.0;
const DEFAULT_MARGIN_BOTTOM: f64 = 72.0;

#[derive(Clone, Serialize)]
struct FloatingButtonConfigPayload {
    size: u32,
    opacity: f32,
}

fn floating_window_size(button_size: u32) -> f64 {
    (button_size.clamp(32, 128) as f64) + FLOATING_BUTTON_PADDING
}

#[cfg(target_os = "windows")]
fn configure_no_activate(window: &tauri::webview::WebviewWindow) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    };

    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let new_style = ex_style
                    | (WS_EX_NOACTIVATE.0 as isize)
                    | (WS_EX_TOOLWINDOW.0 as isize)
                    | (WS_EX_TOPMOST.0 as isize);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_style);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    });
}

#[cfg(target_os = "windows")]
fn update_window_region(window: &tauri::webview::WebviewWindow, button_size: u32) {
    use windows::Win32::Graphics::Gdi::{
        CreateEllipticRgn, DeleteObject, SetWindowRgn, HGDIOBJ,
    };

    let clamped = button_size.clamp(32, 128) as f64;
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        let Ok(hwnd) = win.hwnd() else { return };
        let Ok(inner) = win.inner_size() else { return };
        let scale = win.scale_factor().unwrap_or(1.0);
        let btn_px = (clamped * scale).round() as i32;
        let pad_x = ((inner.width as i32) - btn_px).max(0) / 2;
        let pad_y = ((inner.height as i32) - btn_px).max(0) / 2;
        // +1px on right/bottom so the 1.5px CSS border isn't clipped by GDI bounds.
        let right = (pad_x + btn_px + 1).min(inner.width as i32);
        let bottom = (pad_y + btn_px + 1).min(inner.height as i32);

        unsafe {
            let hrgn = CreateEllipticRgn(pad_x, pad_y, right, bottom);
            if !hrgn.is_invalid() {
                // SetWindowRgn takes ownership of hrgn on success (non-zero return).
                if SetWindowRgn(hwnd, Some(hrgn), true) == 0 {
                    let _ = DeleteObject(HGDIOBJ(hrgn.0));
                }
            }
        }
    });
}

#[cfg(target_os = "windows")]
fn show_topmost_no_activate(window: &tauri::webview::WebviewWindow) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    };

    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        if let Ok(hwnd) = win.hwnd() {
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    });
}

fn is_position_on_any_monitor(app_handle: &AppHandle, x: i32, y: i32, size: i32) -> bool {
    let Ok(monitors) = app_handle.available_monitors() else {
        return false;
    };
    let margin = 16;
    monitors.into_iter().any(|m| {
        let pos = m.position();
        let sz = m.size();
        x + size - margin > pos.x
            && x + margin < pos.x + sz.width as i32
            && y + size - margin > pos.y
            && y + margin < pos.y + sz.height as i32
    })
}

fn default_position(app_handle: &AppHandle, win_logical_size: f64) -> Option<(i32, i32)> {
    let monitor = app_handle.primary_monitor().ok().flatten()?;
    let scale = monitor.scale_factor();
    let pos = monitor.position();
    let size = monitor.size();
    let win_px = (win_logical_size * scale).round() as i32;
    let x = pos.x + size.width as i32 - win_px - (DEFAULT_MARGIN_RIGHT * scale).round() as i32;
    let y = pos.y + size.height as i32 - win_px - (DEFAULT_MARGIN_BOTTOM * scale).round() as i32;
    Some((x, y))
}

fn resolve_initial_position(app_handle: &AppHandle, win_logical_size: f64) -> Option<(i32, i32)> {
    let s = settings::get_settings(app_handle);
    if let (Some(x), Some(y)) = (s.floating_button_x, s.floating_button_y) {
        let approx_size = win_logical_size.round() as i32;
        if is_position_on_any_monitor(app_handle, x, y, approx_size) {
            return Some((x, y));
        }
    }
    default_position(app_handle, win_logical_size)
}

/// Creates the semi-transparent always-on-top floating trigger button window.
pub fn create_floating_button(app_handle: &AppHandle) {
    if app_handle
        .get_webview_window(FLOATING_BUTTON_LABEL)
        .is_some()
    {
        return;
    }

    let s = settings::get_settings(app_handle);
    let win_size = floating_window_size(s.floating_button_size);

    let mut builder = WebviewWindowBuilder::new(
        app_handle,
        FLOATING_BUTTON_LABEL,
        tauri::WebviewUrl::App("src/floating-button/index.html".into()),
    )
    .title("Handy Trigger")
    .resizable(false)
    .inner_size(win_size, win_size)
    .shadow(false)
    .maximizable(false)
    .minimizable(false)
    .closable(false)
    .accept_first_mouse(true)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .transparent(true)
    .focusable(false)
    .focused(false)
    .visible(false);

    if let Some(data_dir) = crate::portable::data_dir() {
        builder = builder.data_directory(data_dir.join("webview"));
    }

    match builder.build() {
        Ok(window) => {
            #[cfg(target_os = "windows")]
            configure_no_activate(&window);

            if let Some((x, y)) = resolve_initial_position(app_handle, win_size) {
                let _ = window.set_position(tauri::Position::Physical(PhysicalPosition::new(x, y)));
                let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                    win_size, win_size,
                )));
            }

            #[cfg(target_os = "windows")]
            {
                update_window_region(&window, s.floating_button_size);
                let app_for_event = app_handle.clone();
                let win_for_event = window.clone();
                window.on_window_event(move |event| {
                    if matches!(
                        event,
                        tauri::WindowEvent::ScaleFactorChanged { .. }
                            | tauri::WindowEvent::Resized(_)
                    ) {
                        let size = settings::get_settings(&app_for_event).floating_button_size;
                        update_window_region(&win_for_event, size);
                    }
                });
            }

            if !crate::overlay::is_session_showing() {
                show_floating_button(app_handle);
            }
            debug!("Floating trigger button window created");
        }
        Err(e) => {
            warn!("Failed to create floating trigger button window: {e}");
        }
    }
}

/// Shows the floating trigger button without stealing focus.
pub fn show_floating_button(app_handle: &AppHandle) {
    if crate::overlay::is_session_showing() {
        return;
    }
    if let Some(window) = app_handle.get_webview_window(FLOATING_BUTTON_LABEL) {
        #[cfg(target_os = "windows")]
        show_topmost_no_activate(&window);

        #[cfg(not(target_os = "windows"))]
        let _ = window.show();
    }
}

/// Hides the floating trigger button (e.g., while the recording overlay is visible).
pub fn hide_floating_button(app_handle: &AppHandle) {
    if let Some(window) = app_handle.get_webview_window(FLOATING_BUTTON_LABEL) {
        let _ = window.hide();
    }
}

/// Returns the floating trigger button's current physical `(x, y)` position.
pub fn get_floating_button_position(app_handle: &AppHandle) -> Option<(i32, i32)> {
    let window = app_handle.get_webview_window(FLOATING_BUTTON_LABEL)?;
    let pos = window.outer_position().ok()?;
    Some((pos.x, pos.y))
}

/// Moves the floating trigger button to physical coordinates `(x, y)` without stealing focus.
pub fn move_floating_button(app_handle: &AppHandle, x: i32, y: i32) {
    let Some(window) = app_handle.get_webview_window(FLOATING_BUTTON_LABEL) else {
        return;
    };

    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE,
        };
        if let Ok(hwnd) = window.hwnd() {
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = window.set_position(tauri::Position::Physical(PhysicalPosition::new(x, y)));
    }
}

/// Persists the floating trigger button's physical position in settings.
pub fn save_floating_button_position(app_handle: &AppHandle, x: i32, y: i32) {
    let mut s = settings::get_settings(app_handle);
    s.floating_button_x = Some(x);
    s.floating_button_y = Some(y);
    settings::write_settings(app_handle, s);
}

/// Applies updated floating button size and opacity from settings live.
pub fn apply_floating_button_appearance(app_handle: &AppHandle) {
    let s = settings::get_settings(app_handle);
    let size = s.floating_button_size.clamp(32, 128);
    let opacity = s.floating_button_opacity.clamp(0.15, 1.0);
    let win_size = floating_window_size(size);

    if let Some(window) = app_handle.get_webview_window(FLOATING_BUTTON_LABEL) {
        let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
            win_size, win_size,
        )));
        #[cfg(target_os = "windows")]
        update_window_region(&window, size);
    }

    let _ = app_handle.emit_to(
        FLOATING_BUTTON_LABEL,
        "floating-button-config-changed",
        FloatingButtonConfigPayload { size, opacity },
    );
}

#[allow(dead_code)]
fn _unused(_: PhysicalSize<u32>) {}
