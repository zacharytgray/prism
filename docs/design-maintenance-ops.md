# Prism — Maintenance, Safety, Packaging & Operational Design

_Design specialist document. Implementation-ready. Build directly from this._

---

## 1. Omarchy Upgrade Survival

### Strategy: Ride the CLI, Never Vendor the Internals

Prism calls Omarchy scripts as external processes rather than reimplementing their logic. This means an Omarchy upgrade that changes internals does not break Prism as long as the public CLI surface is stable.

**The two scripts Prism calls at runtime:**

```
omarchy-theme-refresh            # re-applies current theme (sets OMARCHY_THEME_SKIP_BACKGROUND=1 internally)
omarchy-theme-bg-set <path>      # repoints current/background symlink and relaunches swaybg
```

No other Omarchy scripts are invoked at runtime. `omarchy-theme-set` is NOT called by Prism; refresh is always used because Prism owns the theme dir and has already written the files.

### Presence Detection

At startup (and before any apply operation), Prism checks for required scripts and the OMARCHY_PATH environment variable:

```rust
// src-tauri/src/omarchy.rs

/// Scripts that must exist for full operation.
const REQUIRED_SCRIPTS: &[&str] = &[
    "omarchy-theme-refresh",
    "omarchy-theme-bg-set",
];

/// Scripts used for optional features (wallpaper cycling).
const OPTIONAL_SCRIPTS: &[&str] = &[
    "omarchy-theme-bg-next",
];

#[derive(Debug, Clone, PartialEq)]
pub enum OmarchyCapability {
    Full,           // all required scripts present
    NoWallpaper,    // omarchy-theme-bg-set missing; theme recolor still works
    Degraded,       // omarchy-theme-refresh missing; write files but skip apply
    Absent,         // OMARCHY_PATH unset or no scripts on PATH
}

pub struct OmarchyEnv {
    pub omarchy_path: PathBuf,          // $OMARCHY_PATH
    pub bin_dir: PathBuf,               // $OMARCHY_PATH/bin
    pub user_themes_dir: PathBuf,       // ~/.config/omarchy/themes/
    pub current_dir: PathBuf,           // ~/.config/omarchy/current/
    pub capability: OmarchyCapability,
}

impl OmarchyEnv {
    /// Probe at startup. Never panics; returns Absent if environment is broken.
    pub fn probe() -> Self { ... }

    /// Returns true if `cmd` is on PATH.
    fn script_present(cmd: &str) -> bool {
        which::which(cmd).is_ok()
    }
}
```

`OMARCHY_PATH` is read from the process environment; if absent, Prism falls back to `~/.local/share/omarchy` as a default guess and logs a warning.

### Graceful Degradation Table

| Capability | What Still Works | What Is Disabled |
|---|---|---|
| `Full` | Everything | — |
| `NoWallpaper` | Theme recolor, palette edit, manual bg pick | Wallpaper rotation, `omarchy-theme-bg-set` call |
| `Degraded` | Palette extraction, template write to theme dir | Auto-apply; user must manually run `omarchy-theme-refresh` |
| `Absent` | UI, palette editor, dry-run mode | All apply operations |

When capability < `Full`, the "Apply" button in the UI shows a warning badge. A `notify-send` notification explains what is missing and how to fix it (re-install Omarchy, check PATH).

### Version-Change Tolerance

Prism writes files that Omarchy reads; it does not parse Omarchy's own output except:

1. Reading `~/.config/omarchy/current/theme.name` (a plain text file with the slugified name).
2. Reading `colors.toml` from the managed theme dir (a file Prism itself wrote).

Both are owned by Prism. If Omarchy adds new template targets, they are handled transparently because Prism only writes `colors.toml` and its own expanded files — Omarchy's template engine fills everything else. No Omarchy upgrade can break Prism's writes.

---

## 2. Failure and Rollback Model

### Validation Before Apply

Every generated `colors.toml` must pass validation before any file is written to the live theme dir or `omarchy-theme-refresh` is called.

```rust
// src-tauri/src/palette.rs

/// WCAG contrast ratio between two sRGB colors (relative luminance formula).
pub fn contrast_ratio(fg: Srgb<u8>, bg: Srgb<u8>) -> f32 { ... }

#[derive(Debug, thiserror::Error)]
pub enum PaletteValidationError {
    #[error("fg/bg contrast {actual:.2} < 4.5 (WCAG AA)")]
    InsufficientFgBgContrast { actual: f32 },

    #[error("accent/bg contrast {actual:.2} < 3.0")]
    InsufficientAccentContrast { actual: f32 },

    #[error("missing required key: {key}")]
    MissingKey { key: String },

    #[error("invalid hex color for key {key}: {value}")]
    InvalidHex { key: String, value: String },
}

/// Required keys in a valid colors.toml.
const REQUIRED_KEYS: &[&str] = &[
    "accent", "cursor", "foreground", "background",
    "selection_foreground", "selection_background",
    "color0", "color1", "color2", "color3", "color4", "color5", "color6", "color7",
    "color8", "color9", "color10", "color11", "color12", "color13", "color14", "color15",
];

/// Validates a palette map before writing. Returns all errors found (not just the first).
pub fn validate_palette(
    palette: &HashMap<String, String>,
) -> Result<(), Vec<PaletteValidationError>> { ... }
```

Validation runs in the Rust backend, not the frontend. The frontend receives a `ValidationResult` via Tauri command and shows per-error UI feedback before allowing apply.

### Atomic Write Protocol

No in-place overwrites. Every write that could corrupt the desktop uses a temp-then-rename sequence:

```rust
// src-tauri/src/theme_writer.rs

pub struct ThemeWriter {
    managed_dir: PathBuf,   // ~/.config/omarchy/themes/<managed-slug>/
    backup_dir: PathBuf,    // ~/.config/prism/backups/<timestamp>/
}

impl ThemeWriter {
    /// Full apply sequence. Returns Err if validation fails; no files touched on error.
    pub async fn apply(&self, palette: &Palette, expanded_files: &[ExpandedFile]) -> Result<()> {
        // 1. Validate — abort on any error
        validate_palette(&palette.to_map())?;

        // 2. Backup current state
        self.backup_current()?;

        // 3. Write to a temp dir alongside managed_dir
        let tmp = self.managed_dir.with_extension("prism-tmp");
        fs::create_dir_all(&tmp)?;
        self.write_all_to(&tmp, palette, expanded_files)?;

        // 4. Atomic swap: rename tmp over managed_dir
        //    On Linux, rename(2) within the same fs is atomic.
        fs::remove_dir_all(&self.managed_dir).ok();
        fs::rename(&tmp, &self.managed_dir)?;

        // 5. Call omarchy-theme-refresh
        self.run_refresh()?;

        Ok(())
    }
}
```

`fs::rename` is atomic within the same filesystem; `~/.config/prism/` and `~/.config/omarchy/` are both on the same root filesystem on this machine. If they were on different filesystems (e.g. tmpfs), the writer falls back to copy-then-delete but logs a warning.

### Backup and Restore

Before every apply, the current managed theme directory is snapshotted:

```
~/.config/prism/backups/
  <unix-timestamp-ms>/
    colors.toml
    hyprland.conf          # only files Prism wrote; walker.css, waybar.css, etc.
    waybar.css
    ...
    meta.toml              # { "timestamp": ..., "theme_slug": "...", "wallpaper": "..." }
```

Prism retains the **last 10 backups** and prunes older ones on startup. Backup pruning uses a FIFO based on `meta.toml` timestamp.

```rust
// src-tauri/src/backup.rs

pub struct BackupManager {
    backup_root: PathBuf,   // ~/.config/prism/backups/
    max_backups: usize,     // 10
}

impl BackupManager {
    pub fn snapshot(&self, managed_dir: &Path) -> Result<PathBuf> { ... }
    pub fn restore_latest(&self, managed_dir: &Path) -> Result<()> { ... }
    pub fn restore(&self, backup_dir: &Path, managed_dir: &Path) -> Result<()> { ... }
    pub fn prune(&self) -> Result<()> { ... }  // called on startup
    pub fn list(&self) -> Result<Vec<BackupMeta>> { ... }
}
```

The CLI exposes `prism undo` which calls `BackupManager::restore_latest` then re-runs `omarchy-theme-refresh`. The UI exposes an "Undo last apply" action in the tray menu.

### Never-Break-Desktop Invariants

1. Prism NEVER modifies `~/.config/omarchy/current/theme/` directly. Only `omarchy-theme-refresh` does that; Prism only writes into `~/.config/omarchy/themes/<managed-slug>/`.
2. If `omarchy-theme-refresh` fails (non-zero exit), Prism immediately calls restore on the backup and notifies the user via `notify-send`.
3. If Prism crashes mid-write (after backup, before rename), the managed theme dir may be in the `prism-tmp` state. On next startup, Prism detects a leftover `*.prism-tmp` directory and cleans it up before doing anything else.

```rust
// src-tauri/src/startup.rs

pub fn cleanup_stale_tmp(themes_dir: &Path) {
    for entry in fs::read_dir(themes_dir).into_iter().flatten().flatten() {
        let p = entry.path();
        if p.extension().map_or(false, |e| e == "prism-tmp") {
            let _ = fs::remove_dir_all(&p);
            log::warn!("Cleaned up stale tmp dir: {:?}", p);
        }
    }
}
```

---

## 3. Strict Scoping Rules

### Managed-Theme-Only Writes (Default)

All automatic palette/wallpaper operations write **only** to `~/.config/omarchy/themes/<managed-slug>/`. The managed slug is configurable in Prism's own config (default: `prism-managed`). Prism never writes to:

- `~/.config/hypr/` (global Hyprland config)
- `~/.config/walker/` (walker theme/layout)
- `~/.config/omarchy/themed/` (user template overrides)
- Any stock theme under `~/.local/share/omarchy/themes/`
- Any other user theme under `~/.config/omarchy/themes/` (only the managed slug)

The `ThemeWriter` enforces this at construction time: it takes a `managed_dir: PathBuf` and all write operations are path-joined to it. No write method accepts an arbitrary path.

### Global / Outside-Theme Writes (Explicit Opt-In)

Two categories of change touch files outside the managed theme:

**A. `~/.config/hypr/looknfeel.conf` — persistent cross-theme baseline**

This affects ALL themes (opacity, rounding, blur defaults apply even when the user switches to Tokyo Night). The UI exposes these controls under a clearly labeled "Global baseline (all themes)" section with a persistent warning badge:

```
⚠ These settings apply to ALL Omarchy themes, not just the managed theme.
  They modify ~/.config/hypr/looknfeel.conf directly.
  [ Cancel ]  [ Apply globally ]
```

The confirmation dialog shows the exact file path that will be modified and a diff of the change. The Tauri command signature makes the intent explicit:

```rust
#[tauri::command]
pub async fn apply_global_looknfeel(
    change: LooknfeelChange,
    confirmed: bool,   // must be true; frontend sets this after user clicks "Apply globally"
) -> Result<()> {
    if !confirmed {
        return Err(PrismError::NotConfirmed);
    }
    // write to ~/.config/hypr/looknfeel.conf
    // reload via: hyprctl reload
}
```

**B. Walker frost theme installation**

Installing/updating the `omarchy-frost` walker theme writes to `~/.config/walker/themes/omarchy-frost/`. This is a one-time setup action, not part of the auto-apply flow. It is only accessible via a dedicated "Install walker frost theme" button in Settings, behind a separate confirmation:

```
⚠ This writes to ~/.config/walker/themes/omarchy-frost/ and sets
  ~/.config/walker/config.toml theme = "omarchy-frost".
  This is a one-time global change.
  [ Cancel ]  [ Install ]
```

Both global actions are logged to the Prism log with `[GLOBAL-WRITE]` prefix so they are easily auditable.

### Enforcement in Code

```rust
// src-tauri/src/scope_guard.rs

/// Path access policy enforced by all write operations.
pub struct ScopeGuard {
    allowed_dirs: Vec<PathBuf>,
}

impl ScopeGuard {
    pub fn managed_only(managed_dir: &Path) -> Self {
        Self { allowed_dirs: vec![managed_dir.to_owned()] }
    }

    pub fn with_global_looknfeel(managed_dir: &Path, hypr_config: &Path) -> Self {
        Self { allowed_dirs: vec![managed_dir.to_owned(), hypr_config.to_owned()] }
    }

    /// Panics in debug builds; returns Err in release builds if path is outside allowed dirs.
    pub fn check_write(&self, target: &Path) -> Result<()> {
        let ok = self.allowed_dirs.iter().any(|d| target.starts_with(d));
        debug_assert!(ok, "ScopeGuard: write to {:?} not allowed", target);
        if ok { Ok(()) } else { Err(PrismError::ScopeViolation(target.to_owned())) }
    }
}
```

---

## 4. Logging and Notifications

### Log File

Prism writes structured logs to `~/.local/share/prism/prism.log`. Log rotation: 5 files × 2 MiB max each (managed by the `tracing-appender` rolling file appender with a custom size-based trigger — use `tracing-appender` + a 2 MiB size check, or use the `rolling-file` crate).

```rust
// src-tauri/src/logging.rs

pub fn init_logging() {
    let file_appender = tracing_appender::rolling::never(
        dirs::data_local_dir().unwrap().join("prism"),
        "prism.log",
    );
    // structured JSON lines for easy grep
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_writer(file_appender)
        .with_env_filter(EnvFilter::from_default_env().add_directive(Level::INFO.into()))
        .finish();
    tracing::subscriber::set_global_default(subscriber).unwrap();
}
```

Log levels used:
- `ERROR` — any failed apply, omarchy script failure, backup failure
- `WARN` — degraded omarchy capability, stale tmp cleanup, fallback paths
- `INFO` — every apply (palette summary, wallpaper path, duration), startup probe result
- `DEBUG` — per-template expansion, contrast scores, intermediate palette steps

Every `[GLOBAL-WRITE]` event is logged at `INFO` with full path and diff.

### notify-send Notifications

Prism sends desktop notifications via `notify-send` (not libnotify directly; spawn the binary). This keeps the notification system consistent with Omarchy's own scripts.

```rust
// src-tauri/src/notify.rs

const APP_NAME: &str = "Prism";
const ICON: &str = "prism";   // resolved from icon theme; falls back to "color-management"

pub enum NotifyUrgency { Low, Normal, Critical }

pub fn notify(urgency: NotifyUrgency, summary: &str, body: &str) {
    let urgency_flag = match urgency {
        NotifyUrgency::Low => "low",
        NotifyUrgency::Normal => "normal",
        NotifyUrgency::Critical => "critical",
    };
    let _ = std::process::Command::new("notify-send")
        .args([
            "--app-name", APP_NAME,
            "--icon", ICON,
            "--urgency", urgency_flag,
            "--expire-time", "4000",
            summary,
            body,
        ])
        .spawn();
    // fire-and-forget; never block on notification
}
```

**When notifications fire:**

| Event | Urgency | Summary | Body |
|---|---|---|---|
| Apply success | Low | "Theme applied" | "Wallpaper: <basename>  Accent: <hex>" |
| Apply failed, rollback succeeded | Critical | "Apply failed — restored previous" | "<error message>" |
| Apply failed, rollback failed | Critical | "Apply failed — desktop may be broken" | "Restore manually: prism undo" |
| Omarchy scripts missing | Normal | "Prism: degraded mode" | "omarchy-theme-refresh not found. Install Omarchy or check PATH." |
| Wallpaper rotation ran | Low | "Wallpaper rotated" | "<new basename>" |
| Dry-run complete | Low | "Prism dry-run complete" | "Output in ~/.local/share/prism/dry-run/" |

Notifications for non-critical events (success, rotation) are suppressed if the user has enabled "quiet mode" in Prism config (`notify_on_success = false`).

---

## 5. Strict Scoping — Managed Theme Slug

The managed slug is stored in `~/.config/prism/config.toml`:

```toml
[theme]
managed_slug = "prism-managed"   # ~/.config/omarchy/themes/prism-managed/
```

Prism creates this directory on first run if it does not exist, seeding it from Event Horizon's `colors.toml` (with all keys present) as a safe baseline. The directory is tagged with a `prism-marker` file so Prism can verify it owns the dir and warn if the user accidentally points the slug at an existing theme:

```
~/.config/omarchy/themes/prism-managed/
  .prism-marker          # JSON: { "version": "1", "created_at": "...", "do_not_edit": true }
  colors.toml
  hyprland.conf
  walker.css             # only if Prism generates it; otherwise omarchy template engine handles it
  waybar.css
  ...
```

If `managed_slug` is changed in config, Prism migrates by copying the backup chain and updating `meta.toml` entries; the old slug directory is left in place (not deleted) so Omarchy can still switch to it.

---

## 6. Build and Dev Workflow

### Technology Stack

- Rust 1.95+ (stable), Cargo workspace.
- TypeScript + Vite (frontend, under `src/`).
- Tauri v2 CLI via npm scripts. **npm only** (pnpm and bun are absent).
- No Go, no Python runtime deps.

### Directory Layout

```
prism/
  src-tauri/
    src/
      main.rs           # Tauri app entry, tray setup, window management
      lib.rs            # re-exports; used by integration tests
      omarchy.rs        # OmarchyEnv, capability probe, script runner
      palette.rs        # extraction, validation, ANSI ramp derivation, OKLab adjustments
      template.rs       # .tpl expansion (mirrors omarchy-theme-set-templates logic in Rust)
      theme_writer.rs   # ThemeWriter, atomic write, omarchy-theme-refresh call
      backup.rs         # BackupManager
      scope_guard.rs    # ScopeGuard
      notify.rs         # notify-send wrapper
      logging.rs        # tracing init
      config.rs         # PrismConfig (serde + toml), load/save
      state.rs          # AppState (Arc<Mutex<...>>, shared across commands)
      commands/
        apply.rs        # apply_palette, apply_wallpaper, apply_global_looknfeel (Tauri commands)
        palette.rs      # extract_palette, validate_palette (Tauri commands)
        wallpaper.rs    # list_wallpapers, add_category, rotate_tick (Tauri commands)
        status.rs       # get_status (capability + current theme info)
        backup.rs       # list_backups, restore_backup (Tauri commands)
      startup.rs        # cleanup_stale_tmp, first-run init
    Cargo.toml
  src/
    main.ts
    App.svelte          # or React; TBD by frontend design doc
    ...
  packaging/
    prism.desktop
    prism.service
    prism-rotate.service
    prism-rotate.timer
    waybar-custom-prism.jsonc   # snippet for waybar custom/prism module
    install.sh
  tests/
    palette_test.rs     # unit tests (Rust)
    template_test.rs
    integration/
      apply_dryrun.rs
  package.json
  Cargo.toml            # workspace root
```

### npm Scripts (`package.json`)

```json
{
  "scripts": {
    "dev":    "tauri dev",
    "build":  "tauri build",
    "test":   "cargo test --workspace && npm run test:frontend",
    "test:frontend": "vite test",
    "lint":   "cargo clippy --workspace -- -D warnings && eslint src/",
    "fmt":    "cargo fmt --all && prettier --write src/",
    "clean":  "cargo clean && rm -rf dist src-tauri/target"
  }
}
```

### Dev Cycle

```bash
# One-time setup
npm install                      # install Tauri CLI + frontend deps

# Development (hot-reload frontend, rebuild Rust on change)
npm run dev

# Full production build → produces src-tauri/target/release/prism
npm run build

# Tests only (no Tauri window needed)
cargo test --workspace

# Dry-run apply without touching the live desktop
prism apply --dry-run wallpaper.png
```

The `--dry-run` flag is also available via the Tauri command:

```rust
#[tauri::command]
pub async fn apply_palette(
    palette: Palette,
    wallpaper: Option<PathBuf>,
    dry_run: bool,
    state: tauri::State<'_, AppState>,
) -> Result<ApplyResult> { ... }
```

---

## 7. Dry-Run Mode

Dry-run writes the full expanded theme to a separate temp directory without calling `omarchy-theme-refresh` or modifying the managed theme dir:

```
~/.local/share/prism/dry-run/
  colors.toml
  hyprland.conf
  waybar.css
  walker.css
  ...
  VALIDATION.txt    # human-readable contrast report
```

`VALIDATION.txt` format:

```
Palette Validation Report
=========================
fg/bg contrast:      7.23:1   [PASS >= 4.5]
accent/bg contrast:  4.11:1   [PASS >= 3.0]
color0 (bg):         #1c2030
color1 (red):        #e95678
...
```

The CLI `prism extract <img>` runs palette extraction + dry-run and prints the validation report to stdout (no desktop changes). This is the primary debugging tool for the palette engine.

---

## 8. Packaging on Arch Linux

### Install Layout

```
/usr/bin/prism                                  # compiled binary
/usr/share/applications/prism.desktop           # desktop entry
/usr/share/icons/hicolor/256x256/apps/prism.png # tray icon (also 48x48, 128x128)
/usr/share/prism/templates/                     # bundled .tpl files for managed theme
  colors.toml.default                           # seeded Event Horizon colors as baseline
/usr/lib/systemd/user/prism.service             # autostart unit
/usr/lib/systemd/user/prism-rotate.service      # one-shot rotate unit (called by timer)
/usr/lib/systemd/user/prism-rotate.timer        # schedule timer
/usr/share/doc/prism/waybar-custom-prism.jsonc  # waybar snippet (not auto-installed)
```

### PKGBUILD Key Sections

```bash
# packaging/PKGBUILD (skeleton)
pkgname=prism
pkgver=0.1.0
pkgrel=1
depends=('webkit2gtk-4.1' 'libsoup3' 'libnotify' 'swaybg' 'hicolor-icon-theme')
makedepends=('rust' 'npm' 'pkgconf')

build() {
  cd "$srcdir/prism"
  npm ci
  npm run build
}

package() {
  cd "$srcdir/prism"
  install -Dm755 src-tauri/target/release/prism "$pkgdir/usr/bin/prism"
  install -Dm644 packaging/prism.desktop "$pkgdir/usr/share/applications/prism.desktop"
  install -Dm644 assets/prism-256.png "$pkgdir/usr/share/icons/hicolor/256x256/apps/prism.png"
  install -Dm644 packaging/prism.service "$pkgdir/usr/lib/systemd/user/prism.service"
  install -Dm644 packaging/prism-rotate.service "$pkgdir/usr/lib/systemd/user/prism-rotate.service"
  install -Dm644 packaging/prism-rotate.timer "$pkgdir/usr/lib/systemd/user/prism-rotate.timer"
  install -Dm644 packaging/waybar-custom-prism.jsonc "$pkgdir/usr/share/doc/prism/waybar-custom-prism.jsonc"
}
```

### Desktop Entry (`packaging/prism.desktop`)

```ini
[Desktop Entry]
Name=Prism
Comment=Wallpaper-driven dynamic theming for Omarchy
Exec=prism toggle
Icon=prism
Type=Application
Categories=Settings;DesktopSettings;
Keywords=theme;wallpaper;color;omarchy;hyprland;
NoDisplay=true
StartupWMClass=prism
```

`NoDisplay=true` keeps it off the application launcher (it lives in the tray). Users who want it in Walker can flip this.

### Systemd User Units

**`packaging/prism.service`** — autostart the tray app:

```ini
[Unit]
Description=Prism theme manager
PartOf=graphical-session.target
After=graphical-session.target

[Service]
Type=simple
ExecStart=/usr/bin/prism
Restart=on-failure
RestartSec=5s
Environment=WAYLAND_DISPLAY=wayland-1

[Install]
WantedBy=graphical-session.target
```

**`packaging/prism-rotate.service`** — one-shot wallpaper rotation (called by timer):

```ini
[Unit]
Description=Prism wallpaper rotation tick
After=graphical-session.target

[Service]
Type=oneshot
ExecStart=/usr/bin/prism rotate-tick
```

**`packaging/prism-rotate.timer`** — schedule for rotation:

```ini
[Unit]
Description=Prism wallpaper rotation schedule
After=graphical-session.target

[Timer]
# Default: every 24 hours. Prism config overrides this via `systemctl --user edit prism-rotate.timer`.
# The timer interval is also stored in ~/.config/prism/config.toml as the user-facing setting;
# prism-rotate.timer is the enforcement mechanism.
OnBootSec=1min
OnUnitActiveSec=24h
Persistent=true

[Install]
WantedBy=timers.target
```

The rotation interval in `~/.config/prism/config.toml` (`rotation_interval_hours`) is synced to the timer's `OnUnitActiveSec` by Prism when the user changes it in the UI:

```rust
// src-tauri/src/commands/wallpaper.rs

pub async fn set_rotation_interval(hours: u32) -> Result<()> {
    // 1. Update config.toml
    // 2. Write ~/.config/systemd/user/prism-rotate.timer.d/override.conf:
    //    [Timer]
    //    OnUnitActiveSec=<hours>h
    // 3. systemctl --user daemon-reload && systemctl --user restart prism-rotate.timer
}
```

The override drop-in `~/.config/systemd/user/prism-rotate.timer.d/override.conf` is the correct mechanism; it does not modify the installed unit file.

### Enable After Install

```bash
systemctl --user enable --now prism.service
systemctl --user enable --now prism-rotate.timer
```

### Waybar Custom Module (Fallback)

`/usr/share/doc/prism/waybar-custom-prism.jsonc` — copy relevant section into `~/.config/waybar/modules/`:

```jsonc
// waybar custom/prism module — fallback when SNI tray is unavailable
// Add "custom/prism" to modules-right in your waybar config.
"custom/prism": {
    "exec": "prism status --format=waybar",
    "return-type": "json",
    "interval": 60,
    "on-click": "prism toggle",
    "on-click-right": "prism next",
    "on-scroll-up": "prism next",
    "tooltip": true
}
```

`prism status --format=waybar` outputs:

```json
{"text": "", "tooltip": "Prism — prism-managed\nWallpaper: sunset.png\nAccent: #26bbd9", "class": "prism"}
```

The `text` field uses a Nerd Font icon (U+F53E, palette icon). The SNI tray is the primary interface; this module is documented but not auto-installed.

---

## 9. Test Strategy

### Unit Tests (Rust, in `tests/` and inline `#[cfg(test)]`)

All unit tests run with `cargo test --workspace` and must not touch the filesystem (use in-memory or tempdir).

**Palette tests (`tests/palette_test.rs`):**

```rust
#[test]
fn test_contrast_ratio_known_values() {
    // WCAG spec example: black on white = 21:1
    let white = Srgb::new(255u8, 255, 255);
    let black = Srgb::new(0u8, 0, 0);
    let ratio = contrast_ratio(white, black);
    assert!((ratio - 21.0).abs() < 0.1);
}

#[test]
fn test_validate_palette_passes_event_horizon() {
    let palette = event_horizon_palette(); // hardcoded in test fixture
    assert!(validate_palette(&palette.to_map()).is_ok());
}

#[test]
fn test_validate_palette_rejects_low_contrast() {
    let mut p = event_horizon_palette().to_map();
    p.insert("foreground".into(), "#1d1f27".into()); // near-identical to background
    let errs = validate_palette(&p).unwrap_err();
    assert!(errs.iter().any(|e| matches!(e, PaletteValidationError::InsufficientFgBgContrast { .. })));
}

#[test]
fn test_ansi_ramp_derivation_covers_all_16() {
    let palette = derive_ansi_ramp(Srgb::new(0x1cu8, 0x1e, 0x26), Srgb::new(0xfau8, 0xda, 0xd1), Srgb::new(0x26u8, 0xbb, 0xd9));
    assert_eq!(palette.ansi.len(), 16);
}

#[test]
fn test_oklab_adjust_preserves_hue() { ... }
```

**Template expansion tests (`tests/template_test.rs`):**

```rust
#[test]
fn test_expand_key_variants() {
    let tpl = "bg={{ background }} strip={{ background_strip }} rgb={{ background_rgb }}";
    let mut vars = HashMap::new();
    vars.insert("background".into(), "#1c1e26".into());
    let out = expand_template(tpl, &vars);
    assert_eq!(out, "bg=#1c1e26 strip=1c1e26 rgb=28,30,38");
}

#[test]
fn test_unknown_placeholder_left_unchanged() {
    // undefined keys are left as-is so template errors are visible
    let tpl = "x={{ undefined_key }}";
    let out = expand_template(tpl, &HashMap::new());
    assert_eq!(out, "x={{ undefined_key }}");
}
```

**Backup manager tests:**

```rust
#[test]
fn test_backup_prunes_to_max() {
    let tmp = tempdir().unwrap();
    let mgr = BackupManager { backup_root: tmp.path().to_owned(), max_backups: 3 };
    for _ in 0..5 { mgr.snapshot(&tmp.path().join("fake")).unwrap(); }
    mgr.prune().unwrap();
    assert_eq!(mgr.list().unwrap().len(), 3);
}
```

### Dry-Run Integration Test

`tests/integration/apply_dryrun.rs` — uses a real tempdir as the "managed dir" and a fixture wallpaper:

```rust
#[tokio::test]
async fn test_dry_run_produces_valid_colors_toml() {
    let managed = tempdir().unwrap();
    let wallpaper = PathBuf::from("tests/fixtures/sample_wallpaper.jpg");
    let writer = ThemeWriter::new(managed.path(), /* dry_run = */ true);
    let palette = extract_palette(&wallpaper).await.unwrap();
    let result = writer.apply(&palette, &[]).await.unwrap();
    // In dry-run, managed dir is untouched; output is in dry-run dir
    let dry_out = dirs::data_local_dir().unwrap().join("prism/dry-run/colors.toml");
    assert!(dry_out.exists());
    // Parse and validate
    let content = fs::read_to_string(dry_out).unwrap();
    assert!(content.contains("background"));
}
```

Dry-run tests do not call `omarchy-theme-refresh`. The `OmarchyEnv` is constructed with `capability = Absent` in test context.

### CI / What "Test" Covers

```
cargo test --workspace            # all unit + integration tests
cargo clippy --workspace          # lints (CI gate)
cargo fmt --all --check           # formatting (CI gate)
```

No end-to-end tests against a live Hyprland session (those are manual via `npm run dev` on friday).

---

## 10. Project README Outline

The README at `/home/user/Code/Github/prism/README.md` should be expanded to cover:

```markdown
# Prism

Wallpaper-driven dynamic theming + visual theme editor for Omarchy (Hyprland).

## What it does
[2-3 sentence summary: wallpaper → palette → managed theme → omarchy-theme-refresh]

## Requirements
- Omarchy 3.x (provides omarchy-theme-refresh, omarchy-theme-bg-set)
- webkit2gtk-4.1, libsoup3
- Rust 1.95+, npm, node v20+

## Install
[From PKGBUILD / AUR; manual binary install steps]

## Usage
### Tray app
[SNI tray icon; left-click opens editor; right-click menu]

### CLI
prism toggle          # show/hide editor window
prism next            # next wallpaper + recolor
prism apply <img>     # apply specific wallpaper
prism extract <img>   # extract + print palette (dry-run, no apply)
prism rotate-tick     # advance rotation (called by systemd timer)
prism undo            # restore previous theme state
prism status          # print current theme/wallpaper/capability

### Waybar integration
[Link to /usr/share/doc/prism/waybar-custom-prism.jsonc; explain SNI tray is primary]

### Wallpaper rotation
[systemctl --user enable --now prism-rotate.timer; interval via Prism UI or config.toml]

## Configuration
~/.config/prism/config.toml — [table of keys with defaults]

## Backups / undo
[~/.config/prism/backups/, prism undo, last 10 states]

## Scoping and safety
[Managed theme dir only; global changes are explicit opt-in with warnings]

## Development
npm install && npm run dev
cargo test --workspace

## License
[TBD]
```

---

## Summary of Key Decisions

1. **Omarchy CLI delegation**: Prism calls only `omarchy-theme-refresh` and `omarchy-theme-bg-set` at runtime; it never reimplements their logic, so Omarchy upgrades are absorbed automatically. Missing scripts trigger graceful capability degradation (four-level enum) with `notify-send` alerts, not crashes.

2. **Validate-before-write, atomic-rename, backup-first**: Every apply validates WCAG contrast on the full palette, snapshots the previous theme state to `~/.config/prism/backups/<timestamp>/`, writes to a `.prism-tmp` sibling directory, and uses `rename(2)` for the atomic swap — `omarchy-theme-refresh` is only called if all three prior steps succeed; failure at any point auto-restores the backup.

3. **ScopeGuard enforces managed-slug-only writes**: The `ThemeWriter` and `ScopeGuard` types hard-block writes outside `~/.config/omarchy/themes/<managed-slug>/`; global `looknfeel.conf` and walker theme installs require a `confirmed: bool` Tauri command parameter and surface a diff-and-confirm dialog in the UI, flagged with `[GLOBAL-WRITE]` in the log.

4. **npm (not pnpm/bun) for the build chain**: `npm ci` + `npm run build` → `tauri build`; `cargo test --workspace` for unit/integration tests; no external test runners needed.

5. **Arch packaging via PKGBUILD + four installed files**: binary at `/usr/bin/prism`, two systemd user units (`prism.service` + `prism-rotate.timer`/`.service`), desktop entry (NoDisplay), and a documented waybar `custom/prism` JSON snippet (not auto-installed); SNI tray is primary, custom module is the fallback.

6. **Dry-run mode writes to `~/.local/share/prism/dry-run/`** with a human-readable `VALIDATION.txt` contrast report; `prism extract <img>` is the primary palette debugging tool and never touches the live desktop; unit tests cover contrast math, template expansion (all three placeholder forms), and backup pruning with in-memory / tempdir fixtures only.
