//! Palette preview/override/extract IPC commands (ARCHITECTURE §7).

use std::collections::HashMap;
use std::path::PathBuf;

use tauri::State;

use crate::dto::PaletteDto;
use crate::palette::{self, WeightedColor};
use crate::state::AppState;

/// Current preview palette from state.
#[tauri::command]
pub async fn get_preview_palette(state: State<'_, AppState>) -> Result<Option<PaletteDto>, String> {
    let pal = state
        .preview_palette
        .lock()
        .map_err(|_| "preview palette lock poisoned".to_string())?;
    Ok(pal.as_ref().map(PaletteDto::from))
}

/// Merge manual hex overrides into the config locks, re-derive from cached clusters for the
/// current preview wallpaper, update the stored preview palette, and return it.
#[tauri::command]
pub async fn override_palette_keys(
    state: State<'_, AppState>,
    overrides: HashMap<String, String>,
) -> Result<PaletteDto, String> {
    // The preview wallpaper must be set so we have clusters to re-derive from.
    let preview_path: PathBuf = {
        let preview = state
            .preview_wallpaper
            .lock()
            .map_err(|_| "preview wallpaper lock poisoned".to_string())?;
        preview
            .clone()
            .ok_or_else(|| "no preview wallpaper set; call preview_wallpaper first".to_string())?
    };

    // Merge the new overrides into the persistent color_locks.
    let merged_locks: HashMap<String, String> = {
        let mut cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        for (k, v) in &overrides {
            cfg.color_locks.insert(k.clone(), v.clone());
        }
        cfg.color_locks.clone()
    };

    // Fetch cached clusters (fall back to a disk extract if the cache was evicted).
    let mtime = std::fs::metadata(&preview_path)
        .and_then(|m| m.modified())
        .ok();
    let clusters: Vec<WeightedColor> = {
        let cache = state
            .cluster_cache
            .lock()
            .map_err(|_| "cluster cache lock poisoned".to_string())?;
        cache.get(&preview_path, mtime).map(|c| c.to_vec())
    }
    .map(Ok)
    .unwrap_or_else(|| palette::extract_clusters(&preview_path).map_err(|e| e.to_string()))?;

    let resolved = palette::rederive_palette(&clusters, &merged_locks).map_err(|e| e.to_string())?;

    // Persist the merged locks (config was mutated) and update the preview palette.
    {
        let cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        crate::config::save(&cfg).map_err(|e| e.to_string())?;
    }
    {
        let mut pal = state
            .preview_palette
            .lock()
            .map_err(|_| "preview palette lock poisoned".to_string())?;
        *pal = Some(resolved.clone());
    }

    Ok(PaletteDto::from(&resolved))
}

/// Stateless extract; no apply, no state mutation. Honors persisted color locks for consistency
/// with what an apply would produce.
#[tauri::command]
pub async fn extract_palette(
    state: State<'_, AppState>,
    path: String,
) -> Result<PaletteDto, String> {
    let locks = {
        let cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        cfg.color_locks.clone()
    };
    let resolved =
        palette::extract_palette(&PathBuf::from(path), &locks).map_err(|e| e.to_string())?;
    Ok(PaletteDto::from(&resolved))
}
