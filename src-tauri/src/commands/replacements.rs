use crate::replacements::{self, ImportReplacementsResult};
use crate::settings::{get_settings, write_settings, ReplacementRule};
use std::path::Path;
use tauri::AppHandle;

#[tauri::command]
#[specta::specta]
pub fn update_replacements(app: AppHandle, replacements: Vec<ReplacementRule>) -> Result<(), String> {
    let mut settings = get_settings(&app);
    settings.replacements = replacements;
    write_settings(&app, settings);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn import_replacements_tsv(
    app: AppHandle,
    path: String,
    replace_all: bool,
) -> Result<ImportReplacementsResult, String> {
    replacements::import_from_file(&app, Path::new(&path), replace_all)
}

#[tauri::command]
#[specta::specta]
pub fn export_replacements_tsv(app: AppHandle, path: String) -> Result<usize, String> {
    replacements::export_to_file(&app, Path::new(&path))
}
