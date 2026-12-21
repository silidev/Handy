//! Small frameless always-on-top volume popup opened from the tray menu.
//! Stays open until the user clicks its close button (does not auto-hide on blur).

use crate::audio_monitor;
use crate::settings;
use crate::system_playback;
use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, Size, WebviewWindowBuilder};

const VOLUME_POPUP_LABEL: &str = "volume_popup";
const POPUP_WIDTH: f64 = 320.0;
const POPUP_HEIGHT: f64 = 324.0;
const POPUP_EXPANDED_HEIGHT: f64 = 468.0;
const MARGIN_RIGHT: f64 = 20.0;
const MARGIN_BOTTOM: f64 = 20.0;

#[derive(Clone, Serialize, Type)]
pub struct VolumeSettings {
    pub mic_input_gain_db: f32,
    pub monitor_volume_db: f32,
    pub monitor_mode: bool,
}

#[derive(Clone, Serialize, Type)]
pub struct PlaybackDevicesState {
    pub devices: Vec<system_playback::SystemPlaybackDevice>,
    pub active_device_id: Option<String>,
    pub favorite_1: Option<settings::PlaybackDeviceFavorite>,
    pub favorite_2: Option<settings::PlaybackDeviceFavorite>,
}

fn default_position(app_handle: &AppHandle) -> Option<(i32, i32)> {
    let monitor = app_handle.primary_monitor().ok().flatten()?;
    let scale = monitor.scale_factor();
    let wa = monitor.work_area();
    let w_px = (POPUP_WIDTH * scale).round() as i32;
    let h_px = (POPUP_HEIGHT * scale).round() as i32;
    let x = wa.position.x + wa.size.width as i32 - w_px - (MARGIN_RIGHT * scale).round() as i32;
    let y = wa.position.y + wa.size.height as i32 - h_px - (MARGIN_BOTTOM * scale).round() as i32;
    Some((x, y))
}

fn ensure_volume_popup(app_handle: &AppHandle) -> Result<tauri::WebviewWindow, String> {
    if let Some(win) = app_handle.get_webview_window(VOLUME_POPUP_LABEL) {
        return Ok(win);
    }

    let url = tauri::WebviewUrl::App("src/volume-popup/index.html".into());
    let win = WebviewWindowBuilder::new(app_handle, VOLUME_POPUP_LABEL, url)
        .title("Handy Audio")
        .inner_size(POPUP_WIDTH, POPUP_HEIGHT)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;

    if let Some((x, y)) = default_position(app_handle) {
        let _ = win.set_position(tauri::Position::Physical(PhysicalPosition::new(x, y)));
    }

    Ok(win)
}

pub fn show_volume_popup(app_handle: &AppHandle) {
    match ensure_volume_popup(app_handle) {
        Ok(win) => {
            if let Some((x, y)) = default_position(app_handle) {
                let _ = win.set_position(tauri::Position::Physical(PhysicalPosition::new(x, y)));
            }
            let _ = win.show();
            let _ = win.set_focus();
        }
        Err(e) => {
            log::error!("Failed to open volume popup: {e}");
        }
    }
}

#[tauri::command]
#[specta::specta]
pub fn get_volume_settings(app: AppHandle) -> VolumeSettings {
    let s = settings::get_settings(&app);
    VolumeSettings {
        mic_input_gain_db: audio_monitor::clamp_mic_input_gain_db(s.mic_input_gain_db),
        monitor_volume_db: audio_monitor::clamp_monitor_volume_db(s.monitor_volume_db),
        monitor_mode: audio_monitor::is_enabled(),
    }
}

#[tauri::command]
#[specta::specta]
pub fn set_mic_input_gain_db(app: AppHandle, db: f32) -> Result<f32, String> {
    let clamped = audio_monitor::set_mic_input_gain_db(db);
    if clamped > 0.0 {
        audio_monitor::ensure_system_mic_max_volume(&app);
    }
    let mut s = settings::get_settings(&app);
    s.mic_input_gain_db = clamped;
    settings::write_settings(&app, s);
    Ok(clamped)
}

#[tauri::command]
#[specta::specta]
pub fn set_monitor_volume_db(app: AppHandle, db: f32) -> Result<f32, String> {
    let clamped = audio_monitor::set_monitor_volume_db(db);
    let mut s = settings::get_settings(&app);
    s.monitor_volume_db = clamped;
    settings::write_settings(&app, s);
    Ok(clamped)
}

#[tauri::command]
#[specta::specta]
pub fn set_monitor_mode(app: AppHandle, enabled: bool) -> bool {
    audio_monitor::set_enabled(&app, enabled);
    audio_monitor::is_enabled()
}

#[tauri::command]
#[specta::specta]
pub fn close_volume_popup(app: AppHandle) {
    set_volume_popup_expanded(app.clone(), false);
    if let Some(win) = app.get_webview_window(VOLUME_POPUP_LABEL) {
        let _ = win.hide();
    }
}

fn resolve_favorite_name(
    fav: Option<settings::PlaybackDeviceFavorite>,
    devices: &[system_playback::SystemPlaybackDevice],
) -> Option<settings::PlaybackDeviceFavorite> {
    fav.map(|mut f| {
        if let Some(live) = devices.iter().find(|d| d.id == f.id) {
            f.name = live.name.clone();
        }
        f
    })
}

#[tauri::command]
#[specta::specta]
pub fn get_playback_devices_state(app: AppHandle) -> Result<PlaybackDevicesState, String> {
    let devices = system_playback::list_playback_devices()?;
    let active_device_id = devices.iter().find(|d| d.is_default).map(|d| d.id.clone());
    let s = settings::get_settings(&app);
    Ok(PlaybackDevicesState {
        favorite_1: resolve_favorite_name(s.playback_favorite_1, &devices),
        favorite_2: resolve_favorite_name(s.playback_favorite_2, &devices),
        devices,
        active_device_id,
    })
}

#[tauri::command]
#[specta::specta]
pub fn set_system_playback_device(app: AppHandle, device_id: String) -> Result<String, String> {
    system_playback::set_default_playback_device(&device_id)?;
    audio_monitor::restart_if_enabled(&app);
    Ok(device_id)
}

#[tauri::command]
#[specta::specta]
pub fn set_playback_favorites(
    app: AppHandle,
    favorite_1: Option<settings::PlaybackDeviceFavorite>,
    favorite_2: Option<settings::PlaybackDeviceFavorite>,
) -> Result<(), String> {
    let mut s = settings::get_settings(&app);
    s.playback_favorite_1 = favorite_1;
    s.playback_favorite_2 = favorite_2;
    settings::write_settings(&app, s);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn set_volume_popup_expanded(app: AppHandle, expanded: bool) {
    let Some(win) = app.get_webview_window(VOLUME_POPUP_LABEL) else {
        return;
    };
    let target_height = if expanded {
        POPUP_EXPANDED_HEIGHT
    } else {
        POPUP_HEIGHT
    };
    if let (Ok(pos), Ok(size)) = (win.outer_position(), win.outer_size()) {
        let scale = win.scale_factor().unwrap_or(1.0);
        let new_h_px = (target_height * scale).round() as i32;
        if (size.height as i32 - new_h_px).abs() > 2 {
            let bottom_y = pos.y + size.height as i32;
            let min_y = win
                .current_monitor()
                .ok()
                .flatten()
                .map(|m| m.work_area().position.y)
                .unwrap_or(0);
            let new_y = (bottom_y - new_h_px).max(min_y);
            let _ = win.set_position(tauri::Position::Physical(PhysicalPosition::new(pos.x, new_y)));
        }
    }
    let _ = win.set_size(Size::Logical(LogicalSize::new(POPUP_WIDTH, target_height)));
}
