# Prism — Tauri v2 Architecture Design

**Status**: Decision-complete design. Build directly from this document.

---

## 1. Process Model

Prism runs as a **single long-lived process** that simultaneously serves as both the GUI
application and the CLI entry-point. A second invocation of `prism` (with no subcommand, i.e.,
"open the window") is deflected by the single-instance plugin, which signals the already-running
instance to show/raise its window, then exits immediately. Every other CLI subcommand is
**stateless** — the binary performs the operation directly (reading `~/.config/prism/config.toml`
and calling the same Rust library code used by the GUI) and then exits. No IPC to the running
instance is needed for CLI subcommands; they are self-contained invocations.

**Run-in-background**: The Tauri window is closeable (the X button hides it, not quits). The
process stays alive as a tray icon. Quitting is only via the tray "Quit" item or `prism quit`.
There is **no autostart plugin** — a systemd user unit handles autostart instead (see §8).

```
prism (running daemon)
├── tray icon (SNI via StatusNotifierItem)
├── one WebviewWindow ("main")  — shown/hidden, never destroyed
└── background Rust state (AppState)
```

---

## 2. Single-Instance Enforcement

Plugin: `tauri-plugin-single-instance` v2.

When a second `prism` (bare, no subcommand) is launched:
1. The plugin fires `on_second_instance` in the running process.
2. The handler calls `show_window()` (defined in §4).
3. The second process exits with code 0.

CLI subcommands bypass single-instance entirely — `clap` parses `args` first; if a subcommand
is present, the binary runs it and exits before Tauri is even initialized (see §6).

**`Cargo.toml` dependency:**
```toml
tauri-plugin-single-instance = "2"
```

---

## 3. System Tray (SNI)

Tauri v2 SNI tray via `tauri::tray::TrayIconBuilder`. The tray icon is the **primary user
entry-point** on a Hyprland desktop where waybar's `tray` module renders it.

**Icon**: `icons/tray.png` (32×32 px, template-style monochrome) compiled into the binary via
`include_bytes!` fallback; also registered as a named icon `prism-tray` for icon-theme lookup.

**Context menu** (built with `tauri::menu::MenuBuilder`):

| Item ID             | Label               | Action                                     |
|---------------------|---------------------|--------------------------------------------|
| `toggle`            | Show / Hide         | Show window if hidden, hide if shown       |
| `separator_1`       | —                   | —                                          |
| `next_wallpaper`    | Next Wallpaper      | Pick next wallpaper, extract, apply theme  |
| `apply_current`     | Re-apply Theme      | Re-run template expansion + refresh        |
| `separator_2`       | —                   | —                                          |
| `pause_rotation`    | Pause Rotation      | Suspend the systemd timer                  |
| `resume_rotation`   | Resume Rotation     | Unsuspend the systemd timer                |
| `separator_3`       | —                   | —                                          |
| `quit`              | Quit Prism          | `app.exit(0)`                              |

`pause_rotation` and `resume_rotation` are mutually exclusive — whichever is applicable is shown.
The tray handler reads `AppState.rotation_paused` to decide which to render at menu-open time by
rebuilding the menu on each `on_tray_icon_event(TrayIconEvent::Click { button: Left, ... })`.

**Left-click** on the tray icon also toggles show/hide (same as `toggle` menu item).

**Wiring in `main.rs`:**
```rust
let tray = TrayIconBuilder::new()
    .icon(app.default_window_icon().unwrap().clone())
    .menu(&build_tray_menu(app.handle())?)
    .on_menu_event(handle_tray_menu_event)
    .on_tray_icon_event(handle_tray_icon_event)
    .build(app)?;
```

---

## 4. Window Configuration

**One window**, defined in `tauri.conf.json` under `windows[0]`:

```json
{
  "label": "main",
  "title": "Prism",
  "url": "index.html",
  "width": 1080,
  "height": 720,
  "minWidth": 800,
  "minHeight": 560,
  "resizable": true,
  "decorations": false,
  "transparent": true,
  "visible": false,
  "center": true,
  "focus": true,
  "skipTaskbar": true
}
```

- `decorations: false` — custom frosted chrome is rendered in the WebView (matching Event Horizon
  glass aesthetic). Dragging is handled by `data-tauri-drag-region` on the title bar div.
- `transparent: true` — allows the CSS `backdrop-filter: blur(...)` frost effect to composite
  against the real desktop. Requires webkit2gtk-4.1's compositing path; this is confirmed present.
- `visible: false` at startup — window appears only on explicit show.
- `skipTaskbar: true` — tray-only, no taskbar entry (Hyprland respects this via the
  `_NET_WM_STATE_SKIP_TASKBAR` hint).

**Show/hide helper** (used by tray, single-instance handler, and IPC command):
```rust
fn show_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.set_focus();
        let _ = win.unminimize();
    }
}

fn hide_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
    }
}

fn toggle_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
        } else {
            let _ = win.show();
            let _ = win.set_focus();
        }
    }
}
```

**Close button** intercept — prevents destruction, hides instead:
```rust
.on_window_event(|window, event| {
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        window.hide().unwrap();
    }
})
```

---

## 5. App State (`tauri::State`)

One global state struct, registered via `app.manage(...)`:

```rust
// src-tauri/src/state.rs

use std::sync::Mutex;

pub struct AppState {
    pub config: Mutex<PrismConfig>,
    pub rotation_paused: Mutex<bool>,
    /// Slug of the currently managed prism theme, e.g. "prism-managed"
    pub managed_theme_slug: Mutex<String>,
    /// Absolute path of the wallpaper currently in the preview pane (not yet applied)
    pub preview_wallpaper: Mutex<Option<std::path::PathBuf>>,
    /// Extracted palette from preview_wallpaper, ready for apply
    pub preview_palette: Mutex<Option<crate::palette::Palette>>,
}

impl AppState {
    pub fn from_config(config: PrismConfig) -> Self {
        let slug = config.managed_theme_slug.clone();
        let paused = config.rotation_paused;
        AppState {
            rotation_paused: Mutex::new(paused),
            managed_theme_slug: Mutex::new(slug),
            config: Mutex::new(config),
            preview_wallpaper: Mutex::new(None),
            preview_palette: Mutex::new(None),
        }
    }
}
```

`PrismConfig` is the deserialized form of `~/.config/prism/config.toml`. Any mutation to
`AppState.config` must be followed by a `config::save(...)` call to persist to disk.

**Registration in `main.rs`:**
```rust
let config = prism::config::load()?;
app.manage(AppState::from_config(config));
```

---

## 6. CLI Surface (clap)

The same binary serves GUI and CLI. `clap` parsing happens **before** Tauri builder runs.

```
prism                     → launch GUI (single-instance: show if already running)
prism toggle              → show/hide window of running instance (via show_window IPC)
prism next                → pick next wallpaper, extract palette, apply managed theme, exit
prism apply <IMAGE>       → set <IMAGE> as wallpaper, extract + apply palette, exit
prism extract <IMAGE>     → print extracted palette JSON to stdout, exit
prism rotate-tick         → pick next wallpaper per schedule config, called by systemd timer, exit
prism status              → print JSON: {active_wallpaper, managed_theme, rotation, next_tick}, exit
prism quit                → send SIGTERM to running instance (via PID file), exit
```

**Entry point (`src-tauri/src/main.rs`):**

```rust
fn main() {
    let cli = Cli::parse();          // clap derive macro, see src-tauri/src/cli.rs

    match cli.command {
        Some(Command::Toggle)       => { cli::cmd_toggle(); return; }
        Some(Command::Next)         => { cli::cmd_next(); return; }
        Some(Command::Apply { img }) => { cli::cmd_apply(&img); return; }
        Some(Command::Extract { img }) => { cli::cmd_extract(&img); return; }
        Some(Command::RotateTick)   => { cli::cmd_rotate_tick(); return; }
        Some(Command::Status)       => { cli::cmd_status(); return; }
        Some(Command::Quit)         => { cli::cmd_quit(); return; }
        None                        => { /* fall through to Tauri */ }
    }

    run_tauri_app();
}
```

**`src-tauri/src/cli.rs` — clap definitions:**

```rust
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "prism", about = "Prism theme manager")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Show window if hidden, hide if shown
    Toggle,
    /// Advance to the next wallpaper and recolor the managed theme
    Next,
    /// Set a specific wallpaper and recolor the managed theme
    Apply {
        #[arg(value_name = "IMAGE")]
        img: PathBuf,
    },
    /// Extract and print the palette from an image as JSON (stdout)
    Extract {
        #[arg(value_name = "IMAGE")]
        img: PathBuf,
    },
    /// Advance wallpaper per schedule; called by the systemd timer
    RotateTick,
    /// Print current status as JSON
    Status,
    /// Quit the running Prism daemon
    Quit,
}
```

### CLI-to-daemon communication

`toggle` and `quit` target the **running daemon**. Both use a **PID file** approach — no local
socket, no D-Bus:

- Daemon writes its PID to `~/.config/prism/prism.pid` on startup, removes it on exit.
- `prism toggle`: reads PID → sends `SIGUSR1` → daemon's signal handler calls `toggle_window()`.
- `prism quit`: reads PID → sends `SIGTERM` → daemon exits cleanly.

If no PID file exists (daemon not running), `toggle` starts the GUI normally (falls through to
`run_tauri_app()`); `quit` is a no-op with a message.

**Rationale**: A local Unix socket is heavier and requires async in the CLI path. SIGUSR1 is
zero-dependency and fits the existing `custom/friday` pattern on this machine.

**SIGUSR1 handler registration in daemon (`src-tauri/src/main.rs`):**

```rust
use signal_hook::{consts::SIGUSR1, iterator::Signals};

fn register_signal_handlers(app_handle: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut signals = Signals::new([SIGUSR1]).expect("signal registration");
        for _ in signals.forever() {
            toggle_window(&app_handle);
        }
    });
}
```

Dependency: `signal-hook = "0.3"` in `Cargo.toml`.

---

## 7. Tauri IPC Command List

All commands live in `src-tauri/src/commands/`. They are registered via
`.invoke_handler(tauri::generate_handler![...])`. Each command is `async` where it may do I/O.

### Window control

```rust
#[tauri::command]
pub fn toggle_window(app: AppHandle);

#[tauri::command]
pub fn hide_window(app: AppHandle);
```

### Wallpaper browsing

```rust
/// List all wallpapers in a category. Returns sorted absolute paths.
#[tauri::command]
pub async fn list_wallpapers(
    category: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String>;

/// Set the preview wallpaper; triggers palette extraction in background.
/// Returns the extracted palette immediately (blocks until extraction done).
#[tauri::command]
pub async fn preview_wallpaper(
    path: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<PaletteDto, String>;
```

### Palette and apply

```rust
/// Return the palette for the current preview wallpaper (from state cache).
#[tauri::command]
pub async fn get_preview_palette(
    state: State<'_, AppState>,
) -> Result<Option<PaletteDto>, String>;

/// Override one or more palette keys manually; re-derives the ramp.
/// `overrides` is a JSON object: { "accent": "#ff00aa", "background": "#101010" }
#[tauri::command]
pub async fn override_palette_keys(
    overrides: std::collections::HashMap<String, String>,
    state: State<'_, AppState>,
) -> Result<PaletteDto, String>;

/// Commit: write colors.toml + expanded templates + call omarchy-theme-refresh.
/// Returns true on success.
#[tauri::command]
pub async fn apply_theme(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String>;

/// Apply a specific image path without going through preview state.
#[tauri::command]
pub async fn apply_wallpaper(
    path: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<PaletteDto, String>;

/// Undo the last apply (restore backup colors.toml + refresh).
#[tauri::command]
pub async fn undo_last_apply(
    state: State<'_, AppState>,
) -> Result<(), String>;

/// Extract palette from image, return JSON — does NOT apply anything.
#[tauri::command]
pub async fn extract_palette(
    path: String,
) -> Result<PaletteDto, String>;
```

### Look & feel (hyprland.conf sliders)

```rust
/// Read the current managed theme's look & feel overrides.
#[tauri::command]
pub async fn get_looknfeel(
    state: State<'_, AppState>,
) -> Result<LookAndFeelDto, String>;

/// Write look & feel overrides to the managed theme's hyprland.conf + refresh.
#[tauri::command]
pub async fn set_looknfeel(
    params: LookAndFeelDto,
    state: State<'_, AppState>,
) -> Result<(), String>;
```

### Categories

```rust
/// List configured wallpaper categories.
#[tauri::command]
pub async fn list_categories(
    state: State<'_, AppState>,
) -> Result<Vec<CategoryDto>, String>;

/// Add a new category (name + directory path).
#[tauri::command]
pub async fn add_category(
    name: String,
    path: String,
    state: State<'_, AppState>,
) -> Result<CategoryDto, String>;

/// Remove a category by name.
#[tauri::command]
pub async fn remove_category(
    name: String,
    state: State<'_, AppState>,
) -> Result<(), String>;
```

### Rotation schedule

```rust
/// Get current rotation config.
#[tauri::command]
pub async fn get_rotation(
    state: State<'_, AppState>,
) -> Result<RotationDto, String>;

/// Set rotation interval (days). 0 = disabled.
#[tauri::command]
pub async fn set_rotation_interval(
    days: u32,
    state: State<'_, AppState>,
) -> Result<(), String>;

/// Pause or resume the systemd timer.
#[tauri::command]
pub async fn set_rotation_paused(
    paused: bool,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String>;
```

### Status

```rust
/// Full status — mirrors `prism status` JSON output.
#[tauri::command]
pub async fn get_status(
    state: State<'_, AppState>,
) -> Result<StatusDto, String>;
```

### DTO types (`src-tauri/src/dto.rs`)

```rust
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
pub struct PaletteDto {
    pub background:            String,  // #rrggbb
    pub foreground:            String,
    pub accent:                String,
    pub cursor:                String,
    pub selection_background:  String,
    pub selection_foreground:  String,
    pub active_border_color:   String,
    pub active_tab_background: String,
    pub color0:  String, pub color1:  String, pub color2:  String, pub color3:  String,
    pub color4:  String, pub color5:  String, pub color6:  String, pub color7:  String,
    pub color8:  String, pub color9:  String, pub color10: String, pub color11: String,
    pub color12: String, pub color13: String, pub color14: String, pub color15: String,
    pub contrast_ok: bool,    // WCAG fg/bg >= 4.5:1 and accent/bg >= 3.0:1
}

#[derive(Serialize, Deserialize, Clone)]
pub struct LookAndFeelDto {
    pub rounding:         u32,    // px
    pub active_opacity:   f32,    // 0.0–1.0
    pub inactive_opacity: f32,
    pub blur_enabled:     bool,
    pub blur_size:        u32,
    pub blur_passes:      u32,
    pub shadow_enabled:   bool,
    pub gaps_in:          u32,    // px
    pub gaps_out:         u32,
    pub border_size:      u32,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct CategoryDto {
    pub name: String,
    pub path: String,
    pub count: usize,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct RotationDto {
    pub enabled:  bool,
    pub interval_days: u32,
    pub paused:   bool,
    pub next_tick: Option<String>,  // RFC 3339 or null
}

#[derive(Serialize, Deserialize, Clone)]
pub struct StatusDto {
    pub active_wallpaper:  Option<String>,
    pub managed_theme:     String,
    pub rotation:          RotationDto,
    pub palette:           Option<PaletteDto>,
}
```

---

## 8. Plugin Choices

| Plugin | Version | Purpose |
|--------|---------|---------|
| `tauri-plugin-single-instance` | 2 | Deflect second bare-launch to show window |
| `tauri-plugin-shell` | 2 | `setsid uwsm-app -- omarchy-theme-refresh` etc. |
| `tauri-plugin-fs` | 2 | File picker / directory listing in commands |
| `tauri-plugin-notification` | 2 | `notify-send` fallback for errors/apply success |
| `signal-hook` | 0.3 | SIGUSR1 from `prism toggle` → toggle_window |

**No autostart plugin** — a systemd user unit is cleaner and fits the uwsm/Hyprland environment:

```ini
# ~/.config/systemd/user/prism.service
[Unit]
Description=Prism theme manager daemon
PartOf=graphical-session.target
After=graphical-session.target

[Service]
ExecStart=%h/.local/bin/prism
Restart=on-failure
RestartSec=3

[Install]
WantedBy=graphical-session.target
```

Enabled at install time with `systemctl --user enable --now prism.service`.

**Rotation timer:**

```ini
# ~/.config/systemd/user/prism-rotate.timer
[Unit]
Description=Prism wallpaper rotation timer

[Timer]
OnCalendar=daily
Persistent=true
Unit=prism-rotate.service

[Install]
WantedBy=timers.target
```

```ini
# ~/.config/systemd/user/prism-rotate.service
[Unit]
Description=Prism wallpaper rotation

[Service]
Type=oneshot
ExecStart=%h/.local/bin/prism rotate-tick
```

The timer interval is encoded in the `OnCalendar` expression but the actual day-based interval is
managed by Prism writing a `last_applied` timestamp and comparing in `rotate-tick` — allowing
sub-daily or multi-day intervals without editing the unit file. (The timer fires daily; `rotate-tick`
decides whether it is actually time to rotate.)

---

## 9. `main.rs` Full Wiring

```rust
// src-tauri/src/main.rs

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod commands;
mod config;
mod dto;
mod palette;
mod state;
mod tray;
mod theme;

use clap::Parser;
use cli::Cli;
use state::AppState;
use tauri::{Manager, WindowEvent};

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Some(cmd) => {
            // All CLI subcommands are stateless — run and exit.
            if let Err(e) = cli::dispatch(cmd) {
                eprintln!("prism: {e}");
                std::process::exit(1);
            }
            return;
        }
        None => { /* launch GUI */ }
    }

    run_tauri_app();
}

fn run_tauri_app() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // Second bare invocation → show window.
            show_window(app);
        }))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            // Load config and init state.
            let cfg = config::load().unwrap_or_default();
            app.manage(AppState::from_config(cfg));

            // Write PID file.
            config::write_pid(std::process::id())?;

            // Build tray.
            tray::build(app.handle())?;

            // Register SIGUSR1 → toggle_window.
            let handle = app.handle().clone();
            register_signal_handlers(handle);

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                window.hide().unwrap();
            }
        })
        .invoke_handler(tauri::generate_handler![
            // Window
            commands::toggle_window,
            commands::hide_window,
            // Wallpaper
            commands::list_wallpapers,
            commands::preview_wallpaper,
            commands::get_preview_palette,
            commands::override_palette_keys,
            commands::apply_theme,
            commands::apply_wallpaper,
            commands::undo_last_apply,
            commands::extract_palette,
            // Look & feel
            commands::get_looknfeel,
            commands::set_looknfeel,
            // Categories
            commands::list_categories,
            commands::add_category,
            commands::remove_category,
            // Rotation
            commands::get_rotation,
            commands::set_rotation_interval,
            commands::set_rotation_paused,
            // Status
            commands::get_status,
        ])
        .run(tauri::generate_context!())
        .expect("prism: fatal Tauri error");

    // Cleanup PID file on normal exit.
    config::remove_pid();
}

fn show_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.set_focus();
        let _ = win.unminimize();
    }
}

fn toggle_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
        } else {
            let _ = win.show();
            let _ = win.set_focus();
        }
    }
}

fn register_signal_handlers(handle: tauri::AppHandle) {
    use signal_hook::{consts::SIGUSR1, iterator::Signals};
    std::thread::spawn(move || {
        let mut signals = Signals::new([SIGUSR1]).expect("signal registration");
        for _ in signals.forever() {
            toggle_window(&handle);
        }
    });
}
```

---

## 10. File Layout (`src-tauri/src/`)

```
src-tauri/
├── Cargo.toml
├── tauri.conf.json
├── build.rs
├── icons/
│   ├── tray.png               (32×32 monochrome)
│   └── icon.png               (app icon, 256×256)
└── src/
    ├── main.rs                (entry, clap dispatch, tauri builder)
    ├── cli.rs                 (Cli + Command enums; cmd_* functions)
    ├── commands/
    │   ├── mod.rs             (re-exports)
    │   ├── window.rs          (toggle_window, hide_window)
    │   ├── wallpaper.rs       (list_wallpapers, preview_wallpaper, apply_*)
    │   ├── palette.rs         (get_preview_palette, override_palette_keys, extract_palette)
    │   ├── looknfeel.rs       (get_looknfeel, set_looknfeel)
    │   ├── categories.rs      (list/add/remove_category)
    │   ├── rotation.rs        (get/set_rotation*, set_rotation_paused)
    │   └── status.rs          (get_status)
    ├── config.rs              (load/save PrismConfig, PID file helpers)
    ├── dto.rs                 (PaletteDto, LookAndFeelDto, CategoryDto, RotationDto, StatusDto)
    ├── palette.rs             (extraction engine: image + color_thief/kmeans_colors; WCAG enforcement)
    ├── state.rs               (AppState struct + from_config)
    ├── theme.rs               (write colors.toml, expand templates, call omarchy-theme-refresh)
    └── tray.rs                (build_tray_menu, handle_tray_menu_event, handle_tray_icon_event)
```

---

## 11. `Cargo.toml` Dependencies (key entries)

```toml
[package]
name = "prism"
version = "0.1.0"
edition = "2021"

[dependencies]
tauri            = { version = "2", features = ["tray-icon", "image-png"] }
tauri-plugin-single-instance = "2"
tauri-plugin-shell           = "2"
tauri-plugin-fs              = "2"
tauri-plugin-notification    = "2"

clap    = { version = "4", features = ["derive"] }
serde   = { version = "1", features = ["derive"] }
serde_json = "1"
toml    = "0.8"

image         = "0.25"
color_thief   = "0.2"
palette       = "0.7"    # OKLab/HSL math for WCAG adjustment

signal-hook   = "0.3"
anyhow        = "1"
dirs          = "5"      # XDG home paths

[build-dependencies]
tauri-build = { version = "2", features = [] }
```

---

## 12. Config File Schema (`~/.config/prism/config.toml`)

```toml
managed_theme_slug = "prism-managed"

[rotation]
enabled        = false
interval_days  = 7
paused         = false
last_applied   = ""          # RFC 3339 or empty

[[categories]]
name = "General"
path = "~/.config/omarchy/backgrounds"

[[categories]]
name = "Managed"
path = "~/.config/omarchy/themes/prism-managed/backgrounds"

[locked_colors]
# Keys present here are not overridden by auto-extraction.
# accent = "#ff00aa"
```

---

## Summary of Key Decisions

1. **CLI subcommands are fully stateless** — they load config, run their operation, and exit without any IPC; only `toggle` and `quit` target the daemon, via SIGUSR1 and SIGTERM through a PID file (`~/.config/prism/prism.pid`), requiring no socket or D-Bus machinery.
2. **Single-instance plugin** deflects a bare second `prism` launch to show the window; the clap dispatch runs before Tauri initializes so CLI subcommands always bypass it cleanly.
3. **Window is decoration-free and transparent** (`decorations: false, transparent: true`), hidden at startup, close-button-intercepted to hide rather than quit — keeping the frosted glass chrome entirely in the WebView.
4. **No autostart plugin** — a systemd user unit (`prism.service`) starts the daemon; rotation is a separate `prism-rotate.timer` + `prism-rotate.service` pair calling `prism rotate-tick`, with day-counting logic in Rust rather than calendar expressions.
5. **Tray menu is rebuilt on open** to reflect live state (pause/resume rotation); left-click on the tray icon triggers toggle-show/hide, matching the `custom/friday` precedent on this machine.
6. **All IPC commands follow `Result<T, String>`** with typed DTOs in `dto.rs`; the 19-command surface covers the full product surface (wallpaper browse/preview/apply, palette override, look-and-feel sliders, categories, rotation, status) with no catch-all or eval-style commands.
