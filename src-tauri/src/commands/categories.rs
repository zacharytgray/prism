//! Category IPC commands (ARCHITECTURE §7).

use std::path::PathBuf;

use tauri::State;

use crate::config::Category;
use crate::dto::CategoryDto;
use crate::state::AppState;
use crate::{categories, wallpaper};

/// Build a [`CategoryDto`] with a live count of the supported images currently on disk.
fn to_dto(cat: &Category) -> CategoryDto {
    let live = wallpaper::list_in_category(cat);
    CategoryDto {
        name: cat.name.clone(),
        paths: cat.paths.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
        count: live.len(),
    }
}

/// All categories with live counts.
#[tauri::command]
pub async fn list_categories(state: State<'_, AppState>) -> Result<Vec<CategoryDto>, String> {
    let cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
    Ok(cfg.categories.iter().map(to_dto).collect())
}

/// Create/merge a category.
#[tauri::command]
pub async fn add_category(
    state: State<'_, AppState>,
    name: String,
    paths: Vec<String>,
) -> Result<CategoryDto, String> {
    let pathbufs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let dto = {
        let mut cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        let cat = categories::add_category(&mut cfg, &name, pathbufs).map_err(|e| e.to_string())?;
        crate::config::save(&cfg).map_err(|e| e.to_string())?;
        to_dto(&cat)
    };
    Ok(dto)
}

/// Delete a category.
#[tauri::command]
pub async fn remove_category(state: State<'_, AppState>, name: String) -> Result<(), String> {
    let mut cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
    categories::remove_category(&mut cfg, &name).map_err(|e| e.to_string())?;
    crate::config::save(&cfg).map_err(|e| e.to_string())?;
    Ok(())
}

/// Add a canonical path to a category.
#[tauri::command]
pub async fn tag_wallpaper(
    state: State<'_, AppState>,
    category: String,
    path: String,
) -> Result<(), String> {
    let mut cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
    categories::tag_wallpaper(&mut cfg, &category, &PathBuf::from(path))
        .map_err(|e| e.to_string())?;
    crate::config::save(&cfg).map_err(|e| e.to_string())?;
    Ok(())
}

/// Remove a path from a category.
#[tauri::command]
pub async fn untag_wallpaper(
    state: State<'_, AppState>,
    category: String,
    path: String,
) -> Result<(), String> {
    let mut cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
    categories::untag_wallpaper(&mut cfg, &category, &PathBuf::from(path))
        .map_err(|e| e.to_string())?;
    crate::config::save(&cfg).map_err(|e| e.to_string())?;
    Ok(())
}
