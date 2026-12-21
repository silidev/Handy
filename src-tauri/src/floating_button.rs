use crate::settings;
use log::{debug, info, warn};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindowBuilder};

static FORCE_VISIBLE: AtomicBool = AtomicBool::new(false);
static FOCUS_ALLOWS_BUTTON: AtomicBool = AtomicBool::new(true);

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

fn should_button_be_visible_for(
    overlay_visible: bool,
    force_visible: bool,
    focus_allows: bool,
) -> bool {
    !overlay_visible && (force_visible || focus_allows)
}

fn should_button_be_visible() -> bool {
    should_button_be_visible_for(
        crate::overlay::is_overlay_visible(),
        FORCE_VISIBLE.load(Ordering::SeqCst),
        FOCUS_ALLOWS_BUTTON.load(Ordering::SeqCst),
    )
}

#[cfg(target_os = "windows")]
fn show_topmost_no_activate(window: &tauri::webview::WebviewWindow) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    };

    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        if !should_button_be_visible() {
            return;
        }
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

fn is_rect_on_any_monitor(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    monitors: &[(i32, i32, u32, u32)],
) -> bool {
    let margin = 16.min(width / 2).min(height / 2);
    monitors.iter().any(|&(mx, my, mw, mh)| {
        x + width - margin > mx
            && x + margin < mx + mw as i32
            && y + height - margin > my
            && y + margin < my + mh as i32
    })
}

fn is_position_on_any_monitor(
    app_handle: &AppHandle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> bool {
    let Ok(monitors) = app_handle.available_monitors() else {
        return false;
    };
    let bounds: Vec<(i32, i32, u32, u32)> = monitors
        .into_iter()
        .map(|m| {
            let pos = m.position();
            let sz = m.size();
            (pos.x, pos.y, sz.width, sz.height)
        })
        .collect();
    is_rect_on_any_monitor(x, y, width, height, &bounds)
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
        if is_position_on_any_monitor(app_handle, x, y, approx_size, approx_size) {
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

            if !crate::overlay::is_overlay_visible() {
                show_floating_button(app_handle);
            }
            crate::text_field_focus::start_watcher(app_handle.clone());
            debug!("Floating trigger button window created");
        }
        Err(e) => {
            warn!("Failed to create floating trigger button window: {e}");
        }
    }
}

/// Returns whether the floating trigger button window exists.
pub fn is_floating_button_created(app_handle: &AppHandle) -> bool {
    app_handle
        .get_webview_window(FLOATING_BUTTON_LABEL)
        .is_some()
}

/// Returns whether the floating trigger button window is currently visible on screen.
pub fn is_floating_button_visible(app_handle: &AppHandle) -> bool {
    app_handle
        .get_webview_window(FLOATING_BUTTON_LABEL)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

/// Returns whether the floating trigger button is temporarily forced visible via tray click.
pub fn is_force_visible() -> bool {
    FORCE_VISIBLE.load(Ordering::SeqCst)
}

/// Moves the floating trigger button back to the primary monitor default position
/// if its current position is outside all connected monitors.
pub fn ensure_floating_button_on_screen(app_handle: &AppHandle) {
    let Some(window) = app_handle.get_webview_window(FLOATING_BUTTON_LABEL) else {
        return;
    };

    let s = settings::get_settings(app_handle);
    let win_logical_size = floating_window_size(s.floating_button_size);
    let fallback_size = win_logical_size.round() as i32;

    let current_on_screen = match window.outer_position() {
        Ok(pos) => {
            let (width, height) = window
                .outer_size()
                .map(|sz| (sz.width as i32, sz.height as i32))
                .unwrap_or((fallback_size, fallback_size));
            is_position_on_any_monitor(app_handle, pos.x, pos.y, width, height)
        }
        Err(_) => false,
    };

    if current_on_screen {
        return;
    }

    if let Some((x, y)) = default_position(app_handle, win_logical_size) {
        info!("Floating trigger button was off-screen; moving it to ({x}, {y})");
        move_floating_button(app_handle, x, y);
        save_floating_button_position(app_handle, x, y);
    } else {
        warn!("Floating trigger button was off-screen, but no primary monitor was found");
    }
}

/// Forces the floating trigger button visible until the next completed dictation.
pub fn force_show_floating_button(app_handle: &AppHandle) {
    ensure_floating_button_on_screen(app_handle);
    FORCE_VISIBLE.store(true, Ordering::SeqCst);
    show_floating_button(app_handle);
}

/// Clears the tray-click force-visible override after a completed dictation.
pub fn clear_force_visible(app_handle: &AppHandle) {
    FORCE_VISIBLE.store(false, Ordering::SeqCst);
    if !FOCUS_ALLOWS_BUTTON.load(Ordering::SeqCst) && !crate::overlay::is_overlay_visible() {
        hide_floating_button(app_handle);
    }
}

/// Updates visibility from the Windows text-field focus watcher (unless forced visible).
pub fn set_focus_allows_button(app_handle: &AppHandle, allows: bool) {
    FOCUS_ALLOWS_BUTTON.store(allows, Ordering::SeqCst);
    if crate::overlay::is_overlay_visible() || FORCE_VISIBLE.load(Ordering::SeqCst) {
        return;
    }
    let currently_visible = is_floating_button_visible(app_handle);
    if allows && !currently_visible {
        show_floating_button(app_handle);
    } else if !allows && currently_visible {
        hide_floating_button(app_handle);
    }
}

/// Shows the floating trigger button without stealing focus.
pub fn show_floating_button(app_handle: &AppHandle) {
    if !should_button_be_visible() {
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
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
            };

            let win = window.clone();
            let _ = window.run_on_main_thread(move || {
                let _ = win.hide();
                if let Ok(hwnd) = win.hwnd() {
                    unsafe {
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW,
                        );
                    }
                }
            });
        }

        #[cfg(not(target_os = "windows"))]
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
    }

    let _ = app_handle.emit_to(
        FLOATING_BUTTON_LABEL,
        "floating-button-config-changed",
        FloatingButtonConfigPayload { size, opacity },
    );
}

#[allow(dead_code)]
fn _unused(_: PhysicalSize<u32>) {}

#[cfg(test)]
mod tests {
    use super::{is_rect_on_any_monitor, should_button_be_visible_for};

    #[test]
    fn hidden_whenever_overlay_is_visible() {
        for force_visible in [false, true] {
            for focus_allows in [false, true] {
                assert!(!should_button_be_visible_for(
                    true,
                    force_visible,
                    focus_allows
                ));
            }
        }
    }

    #[test]
    fn visible_when_overlay_hidden_and_allowed() {
        assert!(!should_button_be_visible_for(false, false, false));
        assert!(should_button_be_visible_for(false, true, false));
        assert!(should_button_be_visible_for(false, false, true));
        assert!(should_button_be_visible_for(false, true, true));
    }

    #[test]
    fn rect_visibility_on_monitors() {
        let primary = [(0, 0, 1920, 1080)];
        assert!(is_rect_on_any_monitor(100, 100, 64, 64, &primary));
        // Off-screen to the right (e.g., disconnected second monitor)
        assert!(!is_rect_on_any_monitor(2000, 200, 64, 64, &primary));
        // Overlapping by less than 16px margin
        assert!(!is_rect_on_any_monitor(1904, 200, 64, 64, &primary));
        // Negative coordinates on a left-side secondary monitor
        let dual = [(-1920, 0, 1920, 1080), (0, 0, 1920, 1080)];
        assert!(is_rect_on_any_monitor(-500, 300, 64, 64, &dual));
        // No monitors reported
        assert!(!is_rect_on_any_monitor(100, 100, 64, 64, &[]));
    }
}
