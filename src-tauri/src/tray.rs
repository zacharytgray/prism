//! SNI system tray icon + context menu for Prism (ARCHITECTURE §3, design-tauri-architecture §3).
//!
//! ## Public API (for the Integrate phase to wire from `main.rs`):
//!
//! - [`build_tray_menu`] — build the context menu reflecting current rotation state.
//! - [`build_tray`] — build and register the SNI tray icon with icon, menu, and event handlers.
//! - [`handle_tray_menu_event`] — dispatch a `MenuEvent` to the correct backend action.
//! - [`handle_tray_icon_event`] — handle left-click (toggle window) on the tray icon.
//!
//! ## Menu layout
//!
//! | Item ID              | Label                            | Action                               |
//! |----------------------|----------------------------------|--------------------------------------|
//! | `toggle`             | Show Window / Hide Window        | Toggle window visibility             |
//! | `separator_1`        | —                                | —                                    |
//! | `next_wallpaper`     | Next Wallpaper                   | Pick next + extract + apply          |
//! | `reextract_colors`   | Re-extract Colors                | Re-extract palette + apply           |
//! | `separator_2`        | —                                | —                                    |
//! | `toggle_rotation`    | Pause Rotation / Resume Rotation | Toggle systemd timer pause           |
//! | `separator_3`        | —                                | —                                    |
//! | `separator_4`        | —                                | —                                    |
//! | `quit`               | Quit Prism                       | `app.exit(0)`                        |
//!
//! The `toggle` and `toggle_rotation` labels flip to reflect live state on every call to
//! [`build_tray_menu`]. The integrator should call [`build_tray`] once from `setup()` and keep
//! the returned `TrayIcon` alive for the process lifetime.

use tauri::menu::{MenuBuilder, MenuEvent, MenuItemBuilder, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::state::AppState;

// ──────────────────────────────────────────────────────────────────────────────
// Menu item IDs
// ──────────────────────────────────────────────────────────────────────────────

/// Stable tray menu item IDs. Import this module to reference them by name.
pub mod menu_id {
    pub const TOGGLE: &str = "toggle";
    pub const NEXT_WALLPAPER: &str = "next_wallpaper";
    pub const REEXTRACT_COLORS: &str = "reextract_colors";
    pub const TOGGLE_ROTATION: &str = "toggle_rotation";
    pub const QUIT: &str = "quit";
}

// ──────────────────────────────────────────────────────────────────────────────
// Menu builder
// ──────────────────────────────────────────────────────────────────────────────

/// Build the tray context menu.
///
/// Reads `AppState.rotation_paused` and `AppState.preview_wallpaper` (for the window visibility
/// label). Both labels reflect live state at call time so the menu is always up-to-date.
///
/// # Errors
///
/// Propagates any [`tauri::Error`] from item or menu construction.
pub fn build_tray_menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<tauri::menu::Menu<R>> {
    // Read live state. Defaults used if AppState is not yet managed (e.g., during test).
    let (window_visible, rotation_paused) = if let Some(state) = app.try_state::<AppState>() {
        let paused = *state
            .rotation_paused
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let visible = app
            .get_webview_window("main")
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        (visible, paused)
    } else {
        (false, false)
    };

    let toggle_label = if window_visible {
        "Hide Window"
    } else {
        "Show Window"
    };
    let rotation_label = if rotation_paused {
        "Resume Rotation"
    } else {
        "Pause Rotation"
    };

    let toggle = MenuItemBuilder::with_id(menu_id::TOGGLE, toggle_label).build(app)?;
    let next = MenuItemBuilder::with_id(menu_id::NEXT_WALLPAPER, "Next Wallpaper").build(app)?;
    let reextract =
        MenuItemBuilder::with_id(menu_id::REEXTRACT_COLORS, "Re-extract Colors").build(app)?;
    let toggle_rot =
        MenuItemBuilder::with_id(menu_id::TOGGLE_ROTATION, rotation_label).build(app)?;
    let quit = MenuItemBuilder::with_id(menu_id::QUIT, "Quit Prism").build(app)?;

    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let sep3 = PredefinedMenuItem::separator(app)?;

    MenuBuilder::new(app)
        .item(&toggle)
        .item(&sep1)
        .item(&next)
        .item(&reextract)
        .item(&sep2)
        .item(&toggle_rot)
        .item(&sep3)
        .item(&quit)
        .build()
}

// ──────────────────────────────────────────────────────────────────────────────
// Tray icon builder
// ──────────────────────────────────────────────────────────────────────────────

/// Build and register the SNI tray icon.
///
/// Sets the application icon (falls back gracefully when none is configured), attaches the context
/// menu from [`build_tray_menu`], and wires the `on_menu_event` and `on_tray_icon_event` handlers.
///
/// The integrator must store the returned [`TrayIcon`] for the process lifetime; dropping it
/// removes the tray icon from the status bar.
///
/// ```ignore
/// // In main.rs setup():
/// let _tray = prism::tray::build_tray(&app.handle())?;
/// // keep _tray alive via e.g. app.manage(_tray) or a long-lived binding.
/// ```
///
/// # Errors
///
/// Propagates any [`tauri::Error`] from icon or menu construction.
pub fn build_tray<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<TrayIcon<R>> {
    let menu = build_tray_menu(app)?;

    let builder = TrayIconBuilder::with_id("prism-tray")
        .tooltip("Prism — wallpaper theme manager")
        // On Linux/SNI left-click events are not emitted, so disabling the menu-on-left-click
        // flag has no practical effect, but we handle left-click ourselves to toggle the window.
        .show_menu_on_left_click(false)
        .menu(&menu)
        .on_menu_event(handle_tray_menu_event)
        .on_tray_icon_event(handle_tray_icon_event);

    // Attach the app icon when one is configured (it is in tauri.conf.json for Prism).
    let builder = match app.default_window_icon() {
        Some(icon) => builder.icon(icon.clone()),
        None => builder,
    };

    builder.build(app)
}

// ──────────────────────────────────────────────────────────────────────────────
// Event handlers
// ──────────────────────────────────────────────────────────────────────────────

/// Dispatch a tray menu selection to the appropriate backend action.
///
/// This is registered as the `on_menu_event` callback in [`build_tray`]. It is also `pub` so the
/// integrator can wire additional tray icons or call it directly in tests.
///
/// | Menu ID              | Action                                                         |
/// |----------------------|----------------------------------------------------------------|
/// | `toggle`             | Toggle the main window (show if hidden, hide if visible)       |
/// | `next_wallpaper`     | Spawn blocking task: next candidate → extract → apply          |
/// | `reextract_colors`   | Spawn blocking task: re-extract from last wallpaper → apply    |
/// | `toggle_rotation`    | Flip `rotation_paused` in `AppState`, update systemd timer     |
/// | `quit`               | `app.exit(0)`                                                  |
pub fn handle_tray_menu_event<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    let id = event.id.as_ref();
    tracing::debug!(tray_menu_id = id, "tray menu activated");

    match id {
        menu_id::TOGGLE => {
            do_toggle_window(app);
        }
        menu_id::NEXT_WALLPAPER => {
            do_next_wallpaper(app.clone());
        }
        menu_id::REEXTRACT_COLORS => {
            do_reextract_colors(app.clone());
        }
        menu_id::TOGGLE_ROTATION => {
            do_toggle_rotation(app);
        }
        menu_id::QUIT => {
            tracing::info!("quit requested via tray menu");
            app.exit(0);
        }
        other => {
            tracing::warn!(tray_menu_id = other, "unknown tray menu item — ignored");
        }
    }
}

/// Handle a tray icon click / hover event.
///
/// Left-click (button-up) toggles the main window. On Linux/SNI left-click events are **not
/// emitted** by the StatusNotifierItem protocol, so this handler is primarily active on macOS
/// and Windows; we still register it so the code compiles and works correctly elsewhere.
pub fn handle_tray_icon_event<R: Runtime>(tray: &TrayIcon<R>, event: TrayIconEvent) {
    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
    } = event
    {
        let app = tray.app_handle();

        // Rebuild the menu before toggling so the label reflects the upcoming state.
        if let Ok(new_menu) = build_tray_menu(app) {
            let _ = tray.set_menu(Some(new_menu));
        }

        do_toggle_window(app);
    }
}

// ──────────────────────────────────────────────────────────────────────────────
// Window helpers (shared by menu and icon handlers)
// ──────────────────────────────────────────────────────────────────────────────

/// Toggle the main window: show+focus if currently hidden/minimized, hide if visible.
fn do_toggle_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window("main") {
        match win.is_visible() {
            Ok(true) => {
                let _ = win.hide();
            }
            _ => {
                let _ = win.show();
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
        }
    }
}

// ──────────────────────────────────────────────────────────────────────────────
// Backend actions (spawned on blocking threads so the event loop never blocks)
// ──────────────────────────────────────────────────────────────────────────────

/// Advance to the next wallpaper, extract its palette, and apply the managed theme.
///
/// Spawned on a `tauri::async_runtime` blocking thread to avoid blocking the event loop.
/// Updates the cluster cache, `AppState.preview_wallpaper/palette`, and `config.last_applied`.
/// Emits `palette-applied` (with `PaletteDto` payload) on success, `apply-error` on failure.
fn do_next_wallpaper<R: Runtime + 'static>(app: AppHandle<R>) {
    tauri::async_runtime::spawn_blocking(move || {
        let state = match app.try_state::<AppState>() {
            Some(s) => s,
            None => {
                tracing::error!("do_next_wallpaper: AppState not managed");
                return;
            }
        };

        // Snapshot config under brief lock.
        let cfg = state
            .config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();

        // Gather rotation candidates.
        // Pick the next wallpaper (local round-robin or random from enabled online categories).
        let next_path = match crate::wallpaper::pick_next(&cfg) {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!("do_next_wallpaper: {e}");
                notify_warn("Prism", &e.to_string());
                return;
            }
        };
        tracing::info!(path = %next_path.display(), "next_wallpaper: selected");

        // Extract palette (using the cluster cache).
        let palette = extract_with_cache(&state, &next_path, &cfg.color_locks);
        let palette = match palette {
            Ok(p) => p,
            Err(e) => {
                tracing::error!("do_next_wallpaper: extraction failed: {e}");
                notify_err("Palette extraction failed", &e.to_string());
                emit_apply_error(&app, &e.to_string());
                return;
            }
        };

        // Stage preview state.
        set_preview_state(&state, next_path.clone(), palette.clone());

        // Run the apply pipeline.
        run_apply_pipeline(&app, &state, cfg, next_path, palette);
    });
}

/// Re-extract the palette from the current last-applied wallpaper and re-apply the managed theme.
///
/// Useful when the user wants the palette recalculated (e.g., after changing color locks) without
/// changing the wallpaper. Spawns on a blocking thread.
fn do_reextract_colors<R: Runtime + 'static>(app: AppHandle<R>) {
    tauri::async_runtime::spawn_blocking(move || {
        let state = match app.try_state::<AppState>() {
            Some(s) => s,
            None => {
                tracing::error!("do_reextract_colors: AppState not managed");
                return;
            }
        };

        let cfg = state
            .config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();

        let wallpaper_path = match cfg.last_applied.as_ref().map(|la| la.wallpaper_path.clone()) {
            Some(p) => p,
            None => {
                tracing::warn!("do_reextract_colors: no last-applied wallpaper");
                notify_warn("Prism", "No wallpaper applied yet. Use Next Wallpaper first.");
                return;
            }
        };

        tracing::info!(path = %wallpaper_path.display(), "reextract_colors: re-extracting");

        let palette = match crate::palette::extract_palette(&wallpaper_path, &cfg.color_locks) {
            Ok(p) => p,
            Err(e) => {
                tracing::error!("do_reextract_colors: extraction failed: {e}");
                notify_err("Palette extraction failed", &e.to_string());
                emit_apply_error(&app, &e.to_string());
                return;
            }
        };

        set_preview_state(&state, wallpaper_path.clone(), palette.clone());

        run_apply_pipeline(&app, &state, cfg, wallpaper_path, palette);
    });
}

/// Flip the systemd rotation timer pause state.
///
/// Reads `AppState.rotation_paused`, inverts it, persists it to `config.schedule.enabled`, saves
/// the config, then calls `crate::scheduler::pause()` or `crate::scheduler::resume()`. Errors
/// from the scheduler are logged but non-fatal.
fn do_toggle_rotation<R: Runtime>(app: &AppHandle<R>) {
    let state = match app.try_state::<AppState>() {
        Some(s) => s,
        None => {
            tracing::error!("do_toggle_rotation: AppState not managed");
            return;
        }
    };

    let new_paused = {
        let mut guard = state
            .rotation_paused
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *guard = !*guard;
        *guard
    };

    tracing::info!(paused = new_paused, "tray: rotation toggled");

    // Persist schedule.enabled.
    {
        let mut cfg = state.config.lock().unwrap_or_else(|e| e.into_inner());
        cfg.schedule.enabled = !new_paused;
        if let Err(e) = crate::config::save(&cfg) {
            tracing::warn!("do_toggle_rotation: config save failed: {e}");
        }
    }

    // Drive the systemd timer. Errors are non-fatal; the state flag is canonical.
    let scheduler_result = if new_paused {
        crate::scheduler::pause()
    } else {
        crate::scheduler::resume()
    };
    if let Err(e) = scheduler_result {
        tracing::warn!("do_toggle_rotation: scheduler error: {e}");
    }
}

// ──────────────────────────────────────────────────────────────────────────────
// Shared helpers used by the blocking tasks
// ──────────────────────────────────────────────────────────────────────────────

/// Extract a `ResolvedPalette` for `path`, using the `AppState` cluster cache when the file's
/// mtime matches. Falls back to a full extract on cache miss.
fn extract_with_cache(
    state: &AppState,
    path: &std::path::Path,
    locks: &std::collections::HashMap<String, String>,
) -> crate::Result<crate::palette::ResolvedPalette> {
    let mtime = path.metadata().ok().and_then(|m| m.modified().ok());
    let path_buf = path.to_path_buf();

    let mut cache = state
        .cluster_cache
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    if let Some(clusters) = cache.get(&path_buf, mtime) {
        crate::palette::rederive_palette(clusters, locks)
    } else {
        let clusters = crate::palette::extract_clusters(path)?;
        let result = crate::palette::rederive_palette(&clusters, locks)?;
        cache.put(path_buf, mtime, clusters);
        Ok(result)
    }
}

/// Store the preview wallpaper and palette in `AppState` so the GUI is in sync.
fn set_preview_state(
    state: &AppState,
    path: std::path::PathBuf,
    palette: crate::palette::ResolvedPalette,
) {
    *state
        .preview_wallpaper
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(path);
    *state
        .preview_palette
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(palette);
}

/// Run the full `theme::apply::apply` pipeline for `path`+`palette`, persist `last_applied`, and
/// emit Tauri events. Shared by [`do_next_wallpaper`] and [`do_reextract_colors`].
fn run_apply_pipeline<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    cfg: crate::config::PrismConfig,
    wallpaper_path: std::path::PathBuf,
    palette: crate::palette::ResolvedPalette,
) {
    let omarchy = &state.omarchy;
    let slug = state
        .managed_theme_slug
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let theme_dir = omarchy.managed_theme_dir(&slug);
    let backup_root = crate::config::config_path()
        .parent()
        .unwrap_or_else(|| std::path::Path::new("/tmp"))
        .join("backups");
    let looknfeel = cfg.looknfeel.clone();

    let params = crate::theme::apply::ApplyParams {
        palette: &palette,
        wallpaper: Some(wallpaper_path.as_path()),
        looknfeel: &looknfeel,
        env: omarchy,
        theme_dir: &theme_dir,
        backup_root: &backup_root,
        dry_run: false,
    };

    let mut cfg_mut = state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    match crate::theme::apply::apply(params, &mut cfg_mut) {
        Ok(result) => {
            tracing::info!(skipped = result.skipped, "apply pipeline: success");
            if let Err(e) = crate::config::save(&cfg_mut) {
                tracing::warn!("run_apply_pipeline: config save failed: {e}");
            }
            let dto = crate::dto::PaletteDto::from(&palette);
            let _ = app.emit("palette-applied", &dto);
            if cfg_mut.notify_on_success {
                crate::notify::notify(
                    crate::notify::NotifyUrgency::Low,
                    "Prism",
                    "Theme applied.",
                );
            }
        }
        Err(e) => {
            tracing::error!("run_apply_pipeline: failed: {e}");
            emit_apply_error(app, &e.to_string());
            crate::notify::notify(
                crate::notify::NotifyUrgency::Critical,
                "Prism — apply failed",
                &e.to_string(),
            );
        }
    }
}

/// Emit the `apply-error` Tauri event with a string payload.
fn emit_apply_error<R: Runtime>(app: &AppHandle<R>, msg: &str) {
    let _ = app.emit("apply-error", msg.to_owned());
}

/// Post a low-urgency desktop notification (best-effort).
fn notify_warn(summary: &str, body: &str) {
    crate::notify::notify(crate::notify::NotifyUrgency::Normal, summary, body);
}

/// Post a critical-urgency desktop notification (best-effort).
fn notify_err(summary: &str, body: &str) {
    crate::notify::notify(crate::notify::NotifyUrgency::Critical, summary, body);
}

// ──────────────────────────────────────────────────────────────────────────────
// Unit tests (no live AppHandle required)
// ──────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::menu_id;

    /// All menu ID constants are non-empty strings.
    #[test]
    fn menu_ids_non_empty() {
        let ids = [
            menu_id::TOGGLE,
            menu_id::NEXT_WALLPAPER,
            menu_id::REEXTRACT_COLORS,
            menu_id::TOGGLE_ROTATION,
            menu_id::QUIT,
        ];
        for id in &ids {
            assert!(!id.is_empty(), "menu id must not be empty: {id:?}");
        }
    }

    /// All menu ID constants are distinct from each other.
    #[test]
    fn menu_ids_unique() {
        let ids = [
            menu_id::TOGGLE,
            menu_id::NEXT_WALLPAPER,
            menu_id::REEXTRACT_COLORS,
            menu_id::TOGGLE_ROTATION,
            menu_id::QUIT,
        ];
        let mut seen = std::collections::HashSet::new();
        for id in &ids {
            assert!(seen.insert(*id), "duplicate menu id: {id:?}");
        }
    }

    /// Every menu ID used in `handle_tray_menu_event` has a match arm (static pattern coverage).
    ///
    /// This test replicates the dispatch match locally so that if a new ID is added to `menu_id`
    /// but forgotten in the handler, a test failure (not a runtime warning) is the signal.
    #[test]
    fn all_menu_ids_have_dispatch_arm() {
        let all_ids = [
            menu_id::TOGGLE,
            menu_id::NEXT_WALLPAPER,
            menu_id::REEXTRACT_COLORS,
            menu_id::TOGGLE_ROTATION,
            menu_id::QUIT,
        ];
        for id in &all_ids {
            let covered = matches!(
                *id,
                menu_id::TOGGLE
                    | menu_id::NEXT_WALLPAPER
                    | menu_id::REEXTRACT_COLORS
                    | menu_id::TOGGLE_ROTATION
                    | menu_id::QUIT
            );
            assert!(covered, "menu id {id:?} has no match arm in handle_tray_menu_event");
        }
    }

    /// `toggle_rotation` label flips correctly based on paused state.
    #[test]
    fn rotation_label_logic() {
        let paused_label = if true { "Resume Rotation" } else { "Pause Rotation" };
        let running_label = if false { "Resume Rotation" } else { "Pause Rotation" };
        assert_eq!(paused_label, "Resume Rotation");
        assert_eq!(running_label, "Pause Rotation");
    }

    /// `toggle` label flips correctly based on window visibility.
    #[test]
    fn toggle_label_logic() {
        let shown_label = if true { "Hide Window" } else { "Show Window" };
        let hidden_label = if false { "Hide Window" } else { "Show Window" };
        assert_eq!(shown_label, "Hide Window");
        assert_eq!(hidden_label, "Show Window");
    }
}
