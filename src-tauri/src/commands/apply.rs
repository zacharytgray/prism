//! Apply + undo IPC commands (ARCHITECTURE §7, §2).

use tauri::{AppHandle, Emitter, State};

use crate::dto::{ApplyResult, PaletteDto};
use crate::state::AppState;
use crate::theme;

use super::wallpaper::{backup_root, commit_config};

/// Apply the current preview palette + preview wallpaper through the pipeline (ARCHITECTURE §2).
#[tauri::command]
pub async fn apply_theme(
    app: AppHandle,
    state: State<'_, AppState>,
    dry_run: bool,
) -> Result<ApplyResult, String> {
    // Pull the current preview palette (required) + preview wallpaper (optional).
    let palette = {
        let pal = state
            .preview_palette
            .lock()
            .map_err(|_| "preview palette lock poisoned".to_string())?;
        pal.clone()
            .ok_or_else(|| "no preview palette; preview a wallpaper first".to_string())?
    };
    let wallpaper = {
        let wp = state
            .preview_wallpaper
            .lock()
            .map_err(|_| "preview wallpaper lock poisoned".to_string())?;
        wp.clone()
    };

    let (mut cfg, slug) = {
        let cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        (cfg.clone(), cfg.managed_theme_slug.clone())
    };

    let env = state.omarchy.clone();
    let theme_dir = env.managed_theme_dir(&slug);
    let backup_root = backup_root().map_err(|e| e.to_string())?;
    let looknfeel = cfg.looknfeel.clone();
    let palette_for_event = palette.clone();

    let (result_cfg, apply_res) = tauri::async_runtime::spawn_blocking(move || {
        let res = theme::apply::apply(
            theme::apply::ApplyParams {
                palette: &palette,
                wallpaper: wallpaper.as_deref(),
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

    let apply = apply_res.map_err(|e| {
        let _ = app.emit("apply-error", e.to_string());
        e.to_string()
    })?;

    commit_config(&state, result_cfg).map_err(|e| e.to_string())?;

    if !apply.dry_run {
        let _ = app.emit("palette-applied", PaletteDto::from(&palette_for_event));
    }
    Ok(apply)
}

/// Restore the latest backup + refresh.
#[tauri::command]
pub async fn undo_last_apply(state: State<'_, AppState>) -> Result<(), String> {
    let slug = {
        let s = state
            .managed_theme_slug
            .lock()
            .map_err(|_| "slug lock poisoned".to_string())?;
        s.clone()
    };
    let env = state.omarchy.clone();
    let theme_dir = env.managed_theme_dir(&slug);
    let backup_root = backup_root().map_err(|e| e.to_string())?;

    tauri::async_runtime::spawn_blocking(move || theme::apply::undo(&theme_dir, &backup_root, &env))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}
