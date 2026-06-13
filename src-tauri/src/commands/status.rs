//! Status IPC command (ARCHITECTURE §7).

use tauri::State;

use crate::dto::{PaletteDto, StatusDto};
use crate::state::AppState;

use super::rotation::build_rotation_dto;

/// Full status (mirrors `prism status`).
#[tauri::command]
pub async fn get_status(state: State<'_, AppState>) -> Result<StatusDto, String> {
    let (schedule, slug, last_applied) = {
        let cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        (
            cfg.schedule.clone(),
            cfg.managed_theme_slug.clone(),
            cfg.last_applied.clone(),
        )
    };
    let paused = *state
        .rotation_paused
        .lock()
        .map_err(|_| "rotation paused lock poisoned".to_string())?;

    let capability = format!("{:?}", state.omarchy.capability);

    let active_wallpaper = last_applied
        .as_ref()
        .map(|a| a.wallpaper_path.to_string_lossy().into_owned());
    let palette = last_applied
        .as_ref()
        .map(|a| PaletteDto::from(&a.palette));

    Ok(StatusDto {
        active_wallpaper,
        managed_theme: slug,
        capability,
        rotation: build_rotation_dto(&schedule, paused),
        palette,
    })
}
