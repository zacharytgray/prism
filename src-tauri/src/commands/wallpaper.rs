//! Wallpaper browse/preview/apply IPC commands (ARCHITECTURE §7).

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Emitter, State};

use crate::config::PrismConfig;
use crate::dto::PaletteDto;
use crate::palette::{self, ResolvedPalette, WeightedColor};
use crate::state::AppState;
use crate::{theme, wallpaper};

/// File mtime (best-effort) used as the cache key alongside the path.
fn mtime_of(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Sorted absolute paths in a category, or across all `wallpaper_dirs` when `None`.
#[tauri::command]
pub async fn list_wallpapers(
    state: State<'_, AppState>,
    category: Option<String>,
) -> Result<Vec<String>, String> {
    // Snapshot the config so we don't hold the lock across the directory scan.
    let (dirs, categories) = {
        let cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        (cfg.wallpaper_dirs.clone(), cfg.categories.clone())
    };

    let paths: Vec<PathBuf> = match category {
        Some(name) => {
            let cat = categories
                .iter()
                .find(|c| c.name == name)
                .ok_or_else(|| format!("unknown category `{name}`"))?;
            wallpaper::list_in_category(cat)
        }
        None => wallpaper::scan_dirs(&dirs).map_err(|e| e.to_string())?,
    };

    let mut out: Vec<String> = paths
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    out.sort();
    Ok(out)
}

/// Resolve cached thumbnail paths for a list of wallpapers, generating any that are missing.
///
/// Returned paths align 1:1 with the input order; a path that fails to thumbnail maps to itself
/// so the UI still renders the full image. Generation runs on a blocking thread pool so the event
/// loop is never stalled.
#[tauri::command]
pub async fn get_thumbnails(paths: Vec<String>) -> Result<Vec<String>, String> {
    let inputs: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    let thumbs =
        tauri::async_runtime::spawn_blocking(move || crate::thumbnail::ensure_many(&inputs))
            .await
            .map_err(|e| e.to_string())?;
    Ok(thumbs
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect())
}

/// Local library dir where user-uploaded wallpapers are copied. Lives under the already-scanned
/// `~/.config/prism/wallpapers/` so imports show up in the Local grid without extra config.
fn uploads_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("prism")
        .join("wallpapers")
        .join("uploads")
}

/// Image extensions accepted for import (matches what the scanner will later list).
fn is_supported_image(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).as_deref(),
        Some("jpg" | "jpeg" | "png" | "webp")
    )
}

/// Pick a non-clobbering destination: if `dest` exists, append `-1`, `-2`, … before the extension.
fn unique_dest(dest: PathBuf) -> PathBuf {
    if !dest.exists() {
        return dest;
    }
    let stem = dest.file_stem().and_then(|s| s.to_str()).unwrap_or("wallpaper").to_string();
    let ext = dest.extension().and_then(|e| e.to_str()).unwrap_or("jpg").to_string();
    let dir = dest.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| uploads_dir());
    for n in 1..10_000 {
        let candidate = dir.join(format!("{stem}-{n}.{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dest
}

/// Copy user-chosen image files into the local upload library, returning the new local paths.
///
/// The frontend gets the source paths from a native file dialog. Non-image files are skipped.
/// Imports land in `~/.config/prism/wallpapers/uploads/` and appear in the Local grid (grouped as
/// "My Uploads") on the next refresh.
#[tauri::command]
pub async fn import_wallpapers(paths: Vec<String>) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Vec<String>, String> {
        let dir = uploads_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("create uploads dir: {e}"))?;
        let mut imported = Vec::new();
        for p in paths {
            let src = PathBuf::from(&p);
            if !is_supported_image(&src) || !src.is_file() {
                continue;
            }
            let Some(fname) = src.file_name() else { continue };
            let dest = unique_dest(dir.join(fname));
            std::fs::copy(&src, &dest).map_err(|e| format!("copy {p}: {e}"))?;
            imported.push(dest.to_string_lossy().into_owned());
        }
        Ok(imported)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Set preview wallpaper in state, extract (caching clusters), store preview palette, return it.
#[tauri::command]
pub async fn preview_wallpaper(
    state: State<'_, AppState>,
    path: String,
) -> Result<PaletteDto, String> {
    let pathbuf = PathBuf::from(&path);
    let mtime = mtime_of(&pathbuf);

    // Reuse cached clusters when the (path, mtime) matches; otherwise extract from disk.
    let cached: Option<Vec<WeightedColor>> = {
        let cache = state
            .cluster_cache
            .lock()
            .map_err(|_| "cluster cache lock poisoned".to_string())?;
        cache.get(&pathbuf, mtime).map(|c| c.to_vec())
    };

    let clusters = match cached {
        Some(c) => c,
        None => {
            let extracted = palette::extract_clusters(&pathbuf).map_err(|e| e.to_string())?;
            let mut cache = state
                .cluster_cache
                .lock()
                .map_err(|_| "cluster cache lock poisoned".to_string())?;
            cache.put(pathbuf.clone(), mtime, extracted.clone());
            extracted
        }
    };

    let locks = {
        let cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        cfg.color_locks.clone()
    };

    let resolved = palette::rederive_palette(&clusters, &locks).map_err(|e| e.to_string())?;

    {
        let mut preview = state
            .preview_wallpaper
            .lock()
            .map_err(|_| "preview wallpaper lock poisoned".to_string())?;
        *preview = Some(pathbuf);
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

/// Extract + apply a path in one shot; returns the applied palette.
#[tauri::command]
pub async fn apply_wallpaper(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    dry_run: bool,
) -> Result<PaletteDto, String> {
    let pathbuf = PathBuf::from(&path);

    // Snapshot everything the blocking pipeline needs.
    let (mut cfg, slug) = {
        let cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        (cfg.clone(), cfg.managed_theme_slug.clone())
    };
    let locks = cfg.color_locks.clone();

    // Extract fresh from disk (one-shot path; no preview-cache dependency).
    let resolved = palette::extract_palette(&pathbuf, &locks).map_err(|e| e.to_string())?;

    let env = state.omarchy.clone();
    let theme_dir = env.managed_theme_dir(&slug);
    let backup_root = backup_root().map_err(|e| e.to_string())?;
    let looknfeel = cfg.looknfeel.clone();
    let palette_for_pipeline = resolved.clone();
    let wp = pathbuf.clone();

    // Run the blocking apply pipeline off the async runtime.
    let (result_cfg, _apply) = tauri::async_runtime::spawn_blocking(move || {
        let res = theme::apply::apply(
            theme::apply::ApplyParams {
                palette: &palette_for_pipeline,
                wallpaper: Some(wp.as_path()),
                looknfeel: &looknfeel,
                env: &env,
                theme_dir: &theme_dir,
                backup_root: &backup_root,
                dry_run,
            },
            &mut cfg,
        );
        (cfg, res)
    })
    .await
    .map_err(|e| e.to_string())?;

    let apply = _apply.map_err(|e| {
        let _ = app.emit("apply-error", e.to_string());
        e.to_string()
    })?;

    // Persist the checkpointed config and refresh state.
    commit_config(&state, result_cfg).map_err(|e| e.to_string())?;

    let dto = PaletteDto::from(&resolved);
    if !apply.dry_run {
        let _ = app.emit("palette-applied", dto.clone());
    }
    Ok(dto)
}

/// Helper kept module-private: re-derive a [`ResolvedPalette`] from a path, honoring config locks.
#[allow(dead_code)]
pub(crate) fn extract_for(path: &Path, cfg: &PrismConfig) -> crate::Result<ResolvedPalette> {
    palette::extract_palette(path, &cfg.color_locks)
}

/// Backups root: `<config dir>/backups` (sibling of `config.toml`). Derived without holding any
/// lock so the blocking apply pipeline can receive an owned path.
pub(crate) fn backup_root() -> crate::Result<PathBuf> {
    let cfg_path = crate::config::config_path();
    let dir = cfg_path
        .parent()
        .map(|p| p.join("backups"))
        .ok_or_else(|| crate::PrismError::Config("config path has no parent".into()))?;
    Ok(dir)
}

/// Replace the daemon's in-memory config with `new_cfg`, persist it atomically, and keep the
/// cached managed-theme slug in sync. Called after any pipeline run that checkpoints config.
pub(crate) fn commit_config(state: &AppState, new_cfg: PrismConfig) -> crate::Result<()> {
    let slug = new_cfg.managed_theme_slug.clone();
    crate::config::save(&new_cfg)?;
    {
        let mut cfg = state
            .config
            .lock()
            .map_err(|_| crate::PrismError::Config("config lock poisoned".into()))?;
        *cfg = new_cfg;
    }
    if let Ok(mut s) = state.managed_theme_slug.lock() {
        *s = slug;
    }
    Ok(())
}
