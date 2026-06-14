//! Rotation IPC commands (ARCHITECTURE §7, §10).

use tauri::State;

use crate::config::Schedule;
use crate::dto::RotationDto;
use crate::scheduler;
use crate::state::AppState;

/// Assemble a [`RotationDto`] from a schedule + the live paused flag + timer next-tick.
pub(crate) fn build_rotation_dto(schedule: &Schedule, paused: bool) -> RotationDto {
    let last_rotated_at = if schedule.last_rotated_at.is_empty() {
        None
    } else {
        Some(schedule.last_rotated_at.clone())
    };
    let next_tick = if schedule.enabled && !paused {
        scheduler::next_tick()
    } else {
        None
    };
    RotationDto {
        enabled: schedule.enabled,
        interval_days: schedule.interval_days,
        paused,
        category_filter: schedule.category_filter.clone(),
        last_rotated_at,
        next_tick,
    }
}

/// Schedule + paused + next_tick.
#[tauri::command]
pub async fn get_rotation(state: State<'_, AppState>) -> Result<RotationDto, String> {
    let schedule = {
        let cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        cfg.schedule.clone()
    };
    let paused = *state
        .rotation_paused
        .lock()
        .map_err(|_| "rotation paused lock poisoned".to_string())?;
    Ok(build_rotation_dto(&schedule, paused))
}

/// Update config; install/update/remove the systemd timer (`0` disables rotation).
#[tauri::command]
pub async fn set_rotation_interval(state: State<'_, AppState>, days: u32) -> Result<(), String> {
    // Persist the schedule change first.
    {
        let mut cfg = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        if days == 0 {
            cfg.schedule.enabled = false;
        } else {
            cfg.schedule.enabled = true;
            cfg.schedule.interval_days = days;
        }
        crate::config::save(&cfg).map_err(|e| e.to_string())?;
    }

    // Drive the systemd timer off the async runtime (it shells out + reloads units).
    tauri::async_runtime::spawn_blocking(move || -> crate::Result<()> {
        if days == 0 {
            scheduler::remove_timer()
        } else if scheduler::timer_is_active() {
            scheduler::update_timer_interval(days)
        } else {
            scheduler::install_timer(days)
        }
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    // Disabling rotation also clears the paused flag.
    if days == 0 {
        if let Ok(mut p) = state.rotation_paused.lock() {
            *p = false;
        }
    }
    Ok(())
}

/// Set the local cycling category filter (`""` = all scanned wallpaper dirs). Only meaningful when
/// the online source is off — online cycling draws from the enabled online categories instead.
#[tauri::command]
pub async fn set_rotation_category(
    state: State<'_, AppState>,
    category: String,
) -> Result<(), String> {
    let cfg = {
        let mut g = state.config.lock().map_err(|_| "config lock poisoned".to_string())?;
        g.schedule.category_filter = category;
        g.clone()
    };
    crate::config::save(&cfg).map_err(|e| e.to_string())
}

/// Pause/resume the timer; update state + config.
#[tauri::command]
pub async fn set_rotation_paused(state: State<'_, AppState>, paused: bool) -> Result<(), String> {
    {
        let mut p = state
            .rotation_paused
            .lock()
            .map_err(|_| "rotation paused lock poisoned".to_string())?;
        *p = paused;
    }

    tauri::async_runtime::spawn_blocking(move || -> crate::Result<()> {
        if paused {
            scheduler::pause()
        } else {
            scheduler::resume()
        }
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    Ok(())
}
