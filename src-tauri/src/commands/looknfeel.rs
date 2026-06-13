//! Look & feel get/set + global write IPC commands (ARCHITECTURE §7, D13).

use std::ffi::OsStr;
use std::path::PathBuf;

use tauri::State;

use crate::config::LookNFeel;
use crate::dto::LookAndFeelDto;
use crate::scope_guard::ScopeGuard;
use crate::state::AppState;
use crate::theme;

use super::wallpaper::{backup_root, commit_config};

impl From<&LookNFeel> for LookAndFeelDto {
    fn from(l: &LookNFeel) -> Self {
        LookAndFeelDto {
            rounding: l.rounding,
            active_opacity: l.active_opacity,
            inactive_opacity: l.inactive_opacity,
            blur_enabled: l.blur_enabled,
            blur_size: l.blur_size,
            blur_passes: l.blur_passes,
            shadow_enabled: l.shadow_enabled,
            shadow_range: l.shadow_range,
            gaps_in: l.gaps_in,
            gaps_out: l.gaps_out,
            border_size: l.border_size,
        }
    }
}

impl From<&LookAndFeelDto> for LookNFeel {
    fn from(d: &LookAndFeelDto) -> Self {
        LookNFeel {
            rounding: d.rounding,
            active_opacity: d.active_opacity,
            inactive_opacity: d.inactive_opacity,
            blur_enabled: d.blur_enabled,
            blur_size: d.blur_size,
            blur_passes: d.blur_passes,
            shadow_enabled: d.shadow_enabled,
            shadow_range: d.shadow_range,
            gaps_in: d.gaps_in,
            gaps_out: d.gaps_out,
            border_size: d.border_size,
        }
    }
}

/// Current managed theme look & feel (from config).
#[tauri::command]
pub async fn get_looknfeel(state: State<'_, AppState>) -> Result<LookAndFeelDto, String> {
    let cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
    Ok(LookAndFeelDto::from(&cfg.looknfeel))
}

/// Persist the look & feel knobs, then rewrite the managed `hyprland.conf` looknfeel region by
/// re-running the apply pipeline against the currently applied palette + refreshing. If nothing
/// has been applied yet, the values are persisted and no refresh is attempted.
#[tauri::command]
pub async fn set_looknfeel(
    state: State<'_, AppState>,
    params: LookAndFeelDto,
) -> Result<(), String> {
    let new_looknfeel = LookNFeel::from(&params);

    // Snapshot the data the pipeline needs. IMPORTANT: do NOT pre-write `new_looknfeel` into the
    // cfg the pipeline reads — `apply`'s idempotency check compares `cfg.looknfeel` (the
    // last-applied look & feel) against the requested `looknfeel`. If we mutated it here first the
    // check would see "unchanged" and skip the write, so the slider change would never reach the
    // live desktop. We pass the PRE-mutation cfg + the new look & feel; `apply` step 10 persists
    // the new value via its own checkpoint/save (and `commit_config` below refreshes state).
    let (mut cfg, slug, applied) = {
        let cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        let slug = cfg.managed_theme_slug.clone();
        let applied = cfg.last_applied.clone();
        (cfg.clone(), slug, applied)
    };

    // Without a previously applied palette there is no managed theme to rewrite. Persist the new
    // look & feel directly so the value is not lost, then return.
    let applied = match applied {
        Some(a) => a,
        None => {
            let mut cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
            cfg.looknfeel = new_looknfeel;
            crate::config::save(&cfg).map_err(|e| e.to_string())?;
            return Ok(());
        }
    };

    let env = state.omarchy.clone();
    let theme_dir = env.managed_theme_dir(&slug);
    let backup_root = backup_root().map_err(|e| e.to_string())?;
    let palette = applied.palette;
    let wallpaper = applied.wallpaper_path;

    let (result_cfg, apply_res) = tauri::async_runtime::spawn_blocking(move || {
        // wallpaper is None here: a look&feel change must not re-set the background.
        let res = theme::apply::apply(
            theme::apply::ApplyParams {
                palette: &palette,
                wallpaper: None,
                looknfeel: &new_looknfeel,
                env: &env,
                theme_dir: &theme_dir,
                backup_root: &backup_root,
                dry_run: false,
            },
            &mut cfg,
        );
        let _ = &wallpaper; // retained for clarity; intentionally not re-applied
        (cfg, res)
    })
    .await
    .map_err(|e| e.to_string())?;

    apply_res.map_err(|e| e.to_string())?;
    commit_config(&state, result_cfg).map_err(|e| e.to_string())?;
    Ok(())
}

/// GLOBAL write to `~/.config/hypr/looknfeel.conf` + `hyprctl reload`. Requires `confirmed`.
/// This is the one sanctioned write outside the managed theme dir; it is scope-guarded with the
/// widened allow-list and logged `[GLOBAL-WRITE]`.
#[tauri::command]
pub async fn set_global_looknfeel(
    state: State<'_, AppState>,
    params: LookAndFeelDto,
    confirmed: bool,
) -> Result<(), String> {
    if !confirmed {
        return Err(crate::PrismError::NotConfirmed.to_string());
    }

    let looknfeel = LookNFeel::from(&params);
    let slug = {
        let s = state
            .managed_theme_slug
            .lock()
            .map_err(|_| "slug lock poisoned".to_string())?;
        s.clone()
    };
    let env = state.omarchy.clone();
    let managed_dir = env.managed_theme_dir(&slug);

    let hypr_conf = global_looknfeel_path().map_err(|e| e.to_string())?;

    let guard = ScopeGuard::with_global_looknfeel(&managed_dir, &hypr_conf);

    tauri::async_runtime::spawn_blocking(move || -> crate::Result<()> {
        guard.check_write(&hypr_conf)?;
        if let Some(parent) = hypr_conf.parent() {
            std::fs::create_dir_all(parent).map_err(|e| crate::PrismError::Io {
                path: parent.display().to_string(),
                source: e,
            })?;
        }

        // Read the existing user-owned looknfeel.conf so we MERGE Prism's fenced region into it
        // instead of clobbering the user's hand-edited global config. A missing file means the
        // user has no global overrides yet — start from an empty document so `inject_into`
        // simply appends our fenced region.
        let existing = match std::fs::read_to_string(&hypr_conf) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => {
                return Err(crate::PrismError::Io {
                    path: hypr_conf.display().to_string(),
                    source: e,
                })
            }
        };

        // Take a ONE-TIME timestamped backup before the first global write so the action is
        // reversible. Only back up an existing file, and only if we haven't already (a `.bak`
        // already present means a prior global write captured the pristine original — never
        // overwrite it with a Prism-modified copy).
        if !existing.is_empty() {
            let backup = hypr_conf.with_extension(format!("conf.prism-bak.{}", unix_ms()));
            // Keep a single canonical "first" backup too, so the very first pristine state is
            // always recoverable even after multiple edits.
            let first_backup = hypr_conf.with_extension("conf.prism-orig.bak");
            if !first_backup.exists() {
                std::fs::copy(&hypr_conf, &first_backup).map_err(|e| crate::PrismError::Io {
                    path: first_backup.display().to_string(),
                    source: e,
                })?;
            }
            std::fs::copy(&hypr_conf, &backup).map_err(|e| crate::PrismError::Io {
                path: backup.display().to_string(),
                source: e,
            })?;
        }

        // Splice (or replace) only the fenced `# >>> prism looknfeel >>>` region, preserving all
        // surrounding user content.
        let merged = theme::looknfeel::inject_into(&existing, &looknfeel);

        tracing::warn!(target: "prism", "[GLOBAL-WRITE] {}", hypr_conf.display());
        // Atomic write: temp + rename so a crash can't leave a half-written global config.
        let tmp = hypr_conf.with_extension("conf.prism-tmp");
        std::fs::write(&tmp, merged.as_bytes()).map_err(|e| crate::PrismError::Io {
            path: tmp.display().to_string(),
            source: e,
        })?;
        std::fs::rename(&tmp, &hypr_conf).map_err(|e| crate::PrismError::Io {
            path: hypr_conf.display().to_string(),
            source: e,
        })?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    // Reload Hyprland so the global change takes effect immediately. Best-effort.
    let env2 = state.omarchy.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        env2.run_script("hyprctl", &[OsStr::new("reload")])
    })
    .await;

    Ok(())
}

/// `~/.config/hypr/looknfeel.conf`.
fn global_looknfeel_path() -> crate::Result<PathBuf> {
    let base = dirs::config_dir()
        .ok_or_else(|| crate::PrismError::Config("no XDG config dir".into()))?;
    Ok(base.join("hypr").join("looknfeel.conf"))
}

/// Unix-ms timestamp for naming the per-write backup of the global looknfeel.conf.
fn unix_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}
