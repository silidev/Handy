use crate::remote_asr_client;
use crate::settings::{get_settings, write_settings, AppSettings, RemoteAsrProfile};
use tauri::{AppHandle, Emitter};

#[tauri::command]
#[specta::specta]
pub async fn save_remote_asr_profile(
    app: AppHandle,
    profile: RemoteAsrProfile,
) -> Result<(), String> {
    if profile.id.trim().is_empty() {
        return Err("Profile ID must not be empty".to_string());
    }
    let mut settings = get_settings(&app);
    if let Some(existing) = settings
        .remote_asr_profiles
        .iter_mut()
        .find(|p| p.id == profile.id)
    {
        *existing = profile.clone();
    } else {
        settings.remote_asr_profiles.push(profile.clone());
    }
    let remote_id = AppSettings::remote_model_id(&profile.id);
    if !profile.enabled && settings.selected_model == remote_id {
        settings.selected_model = String::new();
    }
    write_settings(&app, settings);
    let _ = app.emit("models-updated", ());
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn delete_remote_asr_profile(
    app: AppHandle,
    profile_id: String,
) -> Result<(), String> {
    let mut settings = get_settings(&app);
    settings
        .remote_asr_profiles
        .retain(|p| p.id != profile_id);
    settings.remote_asr_api_keys.remove(&profile_id);
    let remote_id = AppSettings::remote_model_id(&profile_id);
    if settings.selected_model == remote_id {
        settings.selected_model = String::new();
    }
    write_settings(&app, settings);
    let _ = app.emit("models-updated", ());
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn set_remote_asr_api_key(
    app: AppHandle,
    profile_id: String,
    api_key: String,
) -> Result<(), String> {
    let mut settings = get_settings(&app);
    if api_key.trim().is_empty() {
        settings.remote_asr_api_keys.remove(&profile_id);
    } else {
        settings
            .remote_asr_api_keys
            .insert(profile_id, api_key.trim().to_string());
    }
    write_settings(&app, settings);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn test_remote_asr_connection(
    app: AppHandle,
    profile_id: String,
) -> Result<String, String> {
    let settings = get_settings(&app);
    let profile = settings
        .remote_asr_profiles
        .iter()
        .find(|p| p.id == profile_id)
        .ok_or_else(|| format!("Remote ASR profile not found: {profile_id}"))?
        .clone();
    let api_key = settings
        .remote_asr_api_keys
        .get(&profile.id)
        .cloned()
        .unwrap_or_default();

    // Send 0.5 s of silence (8000 samples at 16 kHz) to verify endpoint + auth.
    let silence = vec![0.0_f32; 8_000];
    remote_asr_client::transcribe_remote(&profile, &api_key, &silence, None)
        .await
        .map_err(|e| e.to_string())
}
