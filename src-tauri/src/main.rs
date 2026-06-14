// Prevent a console window on Windows in release. (Linux is the only supported target, but this
// is the standard Tauri guard and is harmless elsewhere.)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Prism entry point.
//!
//! Process model (ARCHITECTURE §1):
//!   1. clap parses argv FIRST. If a subcommand is present, the matching `cli::cmd_*` runs and
//!      the process exits before `tauri::Builder` is ever constructed.
//!   2. With no subcommand, the GUI daemon launches: single `WebviewWindow` ("main"), SNI tray,
//!      managed `AppState`, single-instance guard, a control socket for `toggle`, SIGTERM clean
//!      quit, and the X-button hides the window instead of quitting.

use std::sync::OnceLock;

use clap::Parser;
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

use prism::cli::{self, Cli};
use prism::state::AppState;

/// Global handle to the running app, installed in `setup()` so the signal-handler thread can
/// reach the window without a captured closure. Set exactly once.
static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

fn main() {
    let args = Cli::parse();

    // 1. CLI path: if a subcommand is present, run it and exit before any Tauri setup.
    if let Some(command) = args.command {
        match cli::dispatch(command) {
            Ok(()) => std::process::exit(0),
            Err(e) => {
                eprintln!("prism: {e}");
                std::process::exit(1);
            }
        }
    }

    // 2. GUI daemon path.
    run_daemon();
}

/// Build and run the Tauri daemon.
fn run_daemon() {
    // webkitgtk's DMABUF renderer crashes / throws Wayland protocol errors on NVIDIA under
    // Hyprland (verified on this machine: GBM buffer allocation fails, window show aborts with
    // "Gdk Error 71 Protocol error"). Disabling it falls back to a stable SHM/GL path — perf is
    // irrelevant for a small editor UI. Set before the webview spawns; honor a user override.
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }

    // Initialize tracing to a rolling file; keep the guard alive for the whole process.
    let _log_guard = match prism::logging::init_logging() {
        Ok(g) => Some(g),
        Err(e) => {
            eprintln!("prism: logging init failed: {e}");
            None
        }
    };

    // Probe omarchy + load config -> AppState.
    let omarchy = prism::omarchy::OmarchyEnv::probe();
    let config = match prism::config::load() {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("config load failed: {e}; using defaults");
            prism::config::PrismConfig::default()
        }
    };
    tracing::info!(capability = ?omarchy.capability, "prism daemon starting");

    let app_state = AppState::from_config(config, omarchy);

    // Write the PID file so `prism toggle` / `prism quit` can reach us. Removed on clean exit.
    if let Err(e) = prism::config::write_pid(std::process::id()) {
        tracing::warn!("could not write pid file: {e}");
    }

    let app = tauri::Builder::default()
        // A second bare `prism` launch focuses the existing window instead of starting a new daemon.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main_window(app);
        }))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(app_state)
        // Commands are referenced at their defining-module paths: `tauri::generate_handler!`
        // looks up macro-generated `__cmd__*` helper items that live alongside each `#[command]`
        // fn and are NOT carried by the `pub use` re-exports in `commands/mod.rs`.
        .invoke_handler(tauri::generate_handler![
            prism::commands::window::toggle_window,
            prism::commands::window::hide_window,
            prism::commands::wallpaper::list_wallpapers,
            prism::commands::wallpaper::get_thumbnails,
            prism::commands::wallpaper::preview_wallpaper,
            prism::commands::wallpaper::apply_wallpaper,
            prism::commands::wallpaper::import_wallpapers,
            prism::commands::palette::get_preview_palette,
            prism::commands::palette::get_color_locks,
            prism::commands::palette::override_palette_keys,
            prism::commands::palette::extract_palette,
            prism::commands::apply::apply_theme,
            prism::commands::apply::undo_last_apply,
            prism::commands::looknfeel::get_looknfeel,
            prism::commands::looknfeel::set_looknfeel,
            prism::commands::looknfeel::set_global_looknfeel,
            prism::commands::categories::list_categories,
            prism::commands::categories::add_category,
            prism::commands::categories::remove_category,
            prism::commands::categories::tag_wallpaper,
            prism::commands::categories::untag_wallpaper,
            prism::commands::rotation::get_rotation,
            prism::commands::rotation::set_rotation_interval,
            prism::commands::rotation::set_rotation_paused,
            prism::commands::rotation::set_rotation_category,
            prism::commands::status::get_status,
            prism::commands::online::list_online_categories,
            prism::commands::online::online_source_enabled,
            prism::commands::online::set_online_source,
            prism::commands::online::set_online_category,
            prism::commands::online::search_online,
            prism::commands::online::download_online,
            prism::commands::online::get_online_per_page,
            prism::commands::online::set_online_per_page,
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            // Make the handle reachable from the signal thread.
            let _ = APP_HANDLE.set(handle.clone());

            // Boot hygiene: clean stale *.prism-tmp, seed managed dir on first run, reinstall
            // rotation timer if it should be running. Each is best-effort and non-fatal.
            {
                let state = handle.state::<AppState>();
                let cfg = state.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let themes_dir = state.omarchy.user_themes_dir.clone();

                if let Err(e) = prism::startup::cleanup_stale_tmp(&themes_dir) {
                    tracing::warn!("cleanup_stale_tmp: {e}");
                }
                if let Err(e) = prism::startup::first_run_init(&state.omarchy, &cfg) {
                    tracing::warn!("first_run_init: {e}");
                }
                if let Err(e) = prism::startup::reconcile_on_startup(&cfg) {
                    tracing::warn!("reconcile_on_startup: {e}");
                }

                // Reflect the persisted schedule state into the live pause flag.
                *state.rotation_paused.lock().unwrap_or_else(|e| e.into_inner()) =
                    !cfg.schedule.enabled;
            }

            // Build + register the SNI tray. Keep it alive for the process lifetime by managing it.
            match prism::tray::build_tray(&handle) {
                Ok(tray) => {
                    app.manage(tray);
                }
                Err(e) => {
                    tracing::error!("tray build failed: {e}");
                }
            }

            // Serve the control socket (`prism toggle` etc.) and install the SIGTERM handler
            // (systemd stop / `prism quit`). NOTE: we deliberately do NOT handle SIGUSR1 —
            // JavaScriptCore reserves it for its own VM internals, so using it for IPC segfaults.
            install_control_socket(&handle);
            install_signal_handlers();

            Ok(())
        })
        .on_window_event(|window, event| {
            // The X button hides the window; the daemon lives on as a tray icon.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building prism");

    // Run the event loop. `prism quit` (SIGTERM) and the tray "Quit" item both end the process;
    // on any clean exit we remove the PID file.
    app.run(|_app_handle, event| {
        if let tauri::RunEvent::ExitRequested { .. } = event {
            let _ = prism::config::remove_pid();
            prism::config::remove_socket();
        }
    });

    // Reached on a normal loop exit (defensive — RunEvent::Exit also fires).
    let _ = prism::config::remove_pid();
    prism::config::remove_socket();
}

/// Show + focus the main window (used by single-instance + SIGUSR1 fallthrough).
fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

/// Toggle the main window: hide if visible, show+focus if hidden.
fn toggle_main_window(app: &AppHandle) {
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

/// Spawn the daemon control-socket listener. `prism toggle` (and `show`/`hide`/`quit`) connect to
/// `config::socket_path()` and write a one-line command; we marshal the corresponding window op
/// onto the UI thread via `run_on_main_thread`.
///
/// This replaces SIGUSR1-based toggling. JavaScriptCore (webkit) installs its own SIGUSR1 handler
/// for VM internals; routing a foreign SIGUSR1 through `signal_hook`'s previous-handler chain
/// lands in JSC's handler with an unexpected context and segfaults. A socket sidesteps the entire
/// signal-collision class.
fn install_control_socket(app: &AppHandle) {
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::UnixListener;

    let path = prism::config::socket_path();
    // Clear a stale socket left by a previous unclean exit, and ensure the parent dir exists.
    let _ = std::fs::remove_file(&path);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("could not bind control socket {}: {e}", path.display());
            return;
        }
    };
    tracing::info!("control socket listening at {}", path.display());

    let app = app.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let mut line = String::new();
            if BufReader::new(stream).read_line(&mut line).is_err() {
                continue;
            }
            match line.trim() {
                "toggle" => {
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || toggle_main_window(&a));
                }
                "show" => {
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || show_main_window(&a));
                }
                "hide" => {
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        if let Some(win) = a.get_webview_window("main") {
                            let _ = win.hide();
                        }
                    });
                }
                "quit" => {
                    let _ = prism::config::remove_pid();
                    prism::config::remove_socket();
                    let _ = app.emit("prism-quitting", ());
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || a.exit(0));
                }
                other => tracing::warn!("unknown control command: {other:?}"),
            }
        }
    });
}

/// Spawn a background thread that listens for SIGTERM (clean quit) — driven by `prism quit` and
/// `systemctl --user stop`. SIGUSR1 is intentionally not handled (see `install_control_socket`).
fn install_signal_handlers() {
    use signal_hook::consts::SIGTERM;
    use signal_hook::iterator::Signals;

    let mut signals = match Signals::new([SIGTERM]) {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("could not register signal handler: {e}");
            return;
        }
    };

    std::thread::spawn(move || {
        for signal in signals.forever() {
            let Some(app) = APP_HANDLE.get() else { continue };
            if signal == SIGTERM {
                tracing::info!("SIGTERM received -> quitting");
                let _ = prism::config::remove_pid();
                prism::config::remove_socket();
                let _ = app.emit("prism-quitting", ());
                app.exit(0);
            }
        }
    });
}
