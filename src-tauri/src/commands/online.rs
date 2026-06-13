//! Online (Wallhaven) wallpaper source IPC commands (ARCHITECTURE §7 extension).
//!
//! Browsing/applying online wallpapers reuses the local path: `download_online` fetches an image
//! into the per-category cache and returns its path; the frontend then drives the existing
//! `preview_wallpaper` / `apply_wallpaper` commands on that path. These commands only manage the
//! online config (categories + source toggle) and the search/download.

use tauri::State;

use crate::config::{self, OnlineCategory};
use crate::state::AppState;
use crate::wallhaven::{self, WallhavenResult};

/// The toggleable online categories (name + query + enabled).
#[tauri::command]
pub fn list_online_categories(state: State<'_, AppState>) -> Result<Vec<OnlineCategory>, String> {
    let cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
    Ok(cfg.online.categories.clone())
}

/// Whether the online source is the active wallpaper source for cycling/rotation.
#[tauri::command]
pub fn online_source_enabled(state: State<'_, AppState>) -> Result<bool, String> {
    let cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
    Ok(cfg.online.enabled)
}

/// Turn the online source on/off (when on, Next/rotation pull random from enabled categories).
#[tauri::command]
pub fn set_online_source(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    let cfg = {
        let mut g = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        g.online.enabled = enabled;
        g.clone()
    };
    config::save(&cfg).map_err(|e| e.to_string())
}

/// Enable/disable a single online category by name.
#[tauri::command]
pub fn set_online_category(
    state: State<'_, AppState>,
    name: String,
    enabled: bool,
) -> Result<(), String> {
    let cfg = {
        let mut g = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        if let Some(c) = g.online.categories.iter_mut().find(|c| c.name == name) {
            c.enabled = enabled;
        }
        g.clone()
    };
    config::save(&cfg).map_err(|e| e.to_string())
}

/// Search Wallhaven (community-curated favorites, SFW, wide, high-res) for `query`. `light` biases
/// toward white-dominant wallpapers for the Light category.
#[tauri::command]
pub async fn search_online(
    query: String,
    page: u32,
    light: bool,
) -> Result<Vec<WallhavenResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        wallhaven::search_opts(&query, "favorites", page.max(1), light)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// Download a chosen Wallhaven image into the category cache; returns the local path so the
/// frontend can `preview_wallpaper` / `apply_wallpaper` it like any local wallpaper.
#[tauri::command]
pub async fn download_online(
    url: String,
    id: String,
    ext: String,
    category: String,
) -> Result<String, String> {
    let result = WallhavenResult {
        id,
        url,
        thumb: String::new(),
        resolution: String::new(),
        ext,
    };
    tauri::async_runtime::spawn_blocking(move || wallhaven::download(&result, &category))
        .await
        .map_err(|e| e.to_string())?
        .map(|p| p.to_string_lossy().into_owned())
        .map_err(|e| e.to_string())
}
