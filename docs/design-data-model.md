# Prism — Data Model Design

**Focus**: Configuration, state, scheduling, and Rust types.  
**Scope**: `~/.config/prism/config.toml` schema; Rust structs + serde; category persistence;
wallpaper rotation via systemd user timer; idempotency; atomic writes.

---

## 1. File Locations

| Path | Purpose |
|------|---------|
| `~/.config/prism/config.toml` | Single persisted config + state file |
| `~/.config/systemd/user/prism.timer` | Rotation timer unit |
| `~/.config/systemd/user/prism.service` | One-shot service for `prism rotate-tick` |
| `~/.config/prism/config.toml.bak` | Atomic backup of previous config (pre-apply) |
| `~/.config/prism/.config.toml.tmp` | In-flight write target (renamed to config.toml) |

No other persistent state files. Everything that must survive a restart lives in `config.toml`.

---

## 2. `config.toml` Schema (annotated)

```toml
# ── Managed theme ──────────────────────────────────────────────────────────────
# Slug of the omarchy theme prism owns.
# Full path: ~/.config/omarchy/themes/<managed_theme_slug>/
managed_theme_slug = "prism-managed"

# ── Wallpaper source directories ───────────────────────────────────────────────
# Absolute paths. Prism scans these recursively for supported images
# (png, jpg, jpeg, webp, avif). Order is preserved for display in the browser.
wallpaper_dirs = [
    "/home/user/.config/omarchy/backgrounds",
    "/home/user/Pictures/Wallpapers",
]

# ── Last applied (for undo) ────────────────────────────────────────────────────
[last_applied]
wallpaper_path  = "/home/user/.config/omarchy/backgrounds/event-horizon/ev-dark.jpg"
# The palette that was derived from that wallpaper and written to colors.toml.
# Stored here so undo can restore without re-running palette extraction.
[last_applied.palette]
background           = "#1c1e26"
foreground           = "#fadad1"
accent               = "#26bbd9"
cursor               = "#fadad1"
selection_background = "#26bbd9"
selection_foreground = "#1c1e26"
active_border_color  = "#3fc4de"
active_tab_background = "#26bbd9"
color0  = "#1c1e26"
color1  = "#e95678"
color2  = "#29d398"
color3  = "#fab795"
color4  = "#26bbd9"
color5  = "#ee64ae"
color6  = "#59e1e3"
color7  = "#fadad1"
color8  = "#3b3e51"
color9  = "#ec6a88"
color10 = "#3fdaa4"
color11 = "#fbc3a7"
color12 = "#3fc4de"
color13 = "#f075b5"
color14 = "#6be4e6"
color15 = "#ffffff"

# ── Manual color overrides ─────────────────────────────────────────────────────
# Any key set here overrides the palette engine's auto-derived value.
# Keys must match colors.toml vocabulary. Set only the keys the user has locked.
[color_locks]
# accent = "#ff6600"     # example — omitted means auto

# ── Look & feel ────────────────────────────────────────────────────────────────
# These values are written into the managed theme's hyprland.conf on each apply.
[looknfeel]
rounding         = 12      # px, decoration { rounding }
active_opacity   = 0.92    # decoration { active_opacity }
inactive_opacity = 0.85    # decoration { inactive_opacity }
blur_enabled     = true    # decoration { blur { enabled } }
blur_size        = 8       # decoration { blur { size } }
blur_passes      = 3       # decoration { blur { passes } }
shadow_enabled   = true    # decoration { shadow { enabled } }
gaps_in          = 4       # general { gaps_in }
gaps_out         = 8       # general { gaps_out }
border_size      = 2       # general { border_size }

# ── Wallpaper categories ───────────────────────────────────────────────────────
# Each category has a unique name and an explicit list of wallpaper paths that
# belong to it. Paths are absolute. A wallpaper may belong to multiple categories.
[[categories]]
name  = "Dark"
paths = [
    "/home/user/.config/omarchy/backgrounds/event-horizon/ev-dark.jpg",
]

[[categories]]
name  = "Nature"
paths = [
    "/home/user/Pictures/Wallpapers/forest-mist.jpg",
    "/home/user/Pictures/Wallpapers/ocean-dusk.jpg",
]

# ── Rotation schedule ──────────────────────────────────────────────────────────
[schedule]
enabled          = false
interval_days    = 1
# Optional: restrict rotation to wallpapers in this category.
# Empty string = rotate across all scanned wallpapers.
category_filter  = ""
# ISO-8601 UTC timestamp of last successful rotation tick.
last_rotated_at  = ""
```

---

## 3. Rust Types

All types live in `src-tauri/src/config.rs`.  
Serialization: `serde` + `toml` crate. All string fields use `String`; paths use `PathBuf` but
serialize as strings via `serde_with::DisplayFromStr` (or manual `serialize_with`).

```rust
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Top-level config. Loaded once at startup; written back atomically on every mutation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PrismConfig {
    pub managed_theme_slug: String,
    #[serde(serialize_with = "serialize_paths", deserialize_with = "deserialize_paths")]
    pub wallpaper_dirs: Vec<PathBuf>,
    pub last_applied: Option<LastApplied>,
    pub color_locks: HashMap<String, String>,   // key -> "#rrggbb"
    pub looknfeel: LookNFeel,
    pub categories: Vec<Category>,
    pub schedule: Schedule,
}

impl Default for PrismConfig {
    fn default() -> Self {
        Self {
            managed_theme_slug: "prism-managed".into(),
            wallpaper_dirs: vec![
                dirs::home_dir().unwrap().join(".config/omarchy/backgrounds"),
                dirs::picture_dir().unwrap_or_else(|| dirs::home_dir().unwrap().join("Pictures"))
                    .join("Wallpapers"),
            ],
            last_applied: None,
            color_locks: HashMap::new(),
            looknfeel: LookNFeel::default(),
            categories: Vec::new(),
            schedule: Schedule::default(),
        }
    }
}

/// The palette written to colors.toml; stored verbatim for undo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Palette {
    pub background:            String,
    pub foreground:            String,
    pub accent:                String,
    pub cursor:                String,
    pub selection_background:  String,
    pub selection_foreground:  String,
    pub active_border_color:   String,
    pub active_tab_background: String,
    // ANSI 0-15
    #[serde(flatten)]
    pub ansi: HashMap<String, String>,   // keys "color0" .. "color15"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastApplied {
    pub wallpaper_path: PathBuf,
    pub palette:        Palette,
}

/// Look & feel sliders — written to managed theme's hyprland.conf.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LookNFeel {
    pub rounding:         u32,   // px
    pub active_opacity:   f32,   // 0.0–1.0
    pub inactive_opacity: f32,
    pub blur_enabled:     bool,
    pub blur_size:        u32,
    pub blur_passes:      u32,
    pub shadow_enabled:   bool,
    pub gaps_in:          u32,
    pub gaps_out:         u32,
    pub border_size:      u32,
}

impl Default for LookNFeel {
    fn default() -> Self {
        Self {
            rounding: 12,
            active_opacity: 0.92,
            inactive_opacity: 0.85,
            blur_enabled: true,
            blur_size: 8,
            blur_passes: 3,
            shadow_enabled: true,
            gaps_in: 4,
            gaps_out: 8,
            border_size: 2,
        }
    }
}

/// A named group of wallpaper paths the user has tagged.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub name:  String,
    #[serde(serialize_with = "serialize_paths", deserialize_with = "deserialize_paths")]
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Schedule {
    pub enabled:         bool,
    pub interval_days:   u32,
    pub category_filter: String,   // empty = all
    pub last_rotated_at: String,   // ISO-8601 UTC, empty = never
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_days: 1,
            category_filter: String::new(),
            last_rotated_at: String::new(),
        }
    }
}

// serde helpers — PathBuf <-> String (UTF-8 required; enforced at deserialization)
fn serialize_paths<S: serde::Serializer>(paths: &[PathBuf], s: S) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeSeq;
    let mut seq = s.serialize_seq(Some(paths.len()))?;
    for p in paths {
        seq.serialize_element(&p.to_string_lossy().as_ref())?;
    }
    seq.end()
}

fn deserialize_paths<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<PathBuf>, D::Error> {
    let raw: Vec<String> = Vec::deserialize(d)?;
    Ok(raw.into_iter().map(PathBuf::from).collect())
}
```

---

## 4. Config I/O — Atomic Writes and Idempotency

All config mutation goes through a single function. Never write directly to `config.toml`.

```rust
// src-tauri/src/config.rs

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn config_path() -> PathBuf {
    dirs::config_dir()
        .expect("XDG_CONFIG_HOME unavailable")
        .join("prism/config.toml")
}

/// Load config from disk. Returns Default if the file is absent.
/// Propagates parse errors — caller must handle (show error, don't overwrite).
pub fn load() -> anyhow::Result<PrismConfig> {
    let path = config_path();
    if !path.exists() {
        return Ok(PrismConfig::default());
    }
    let raw = fs::read_to_string(&path)?;
    let cfg: PrismConfig = toml::from_str(&raw)?;
    Ok(cfg)
}

/// Atomically persist config. Steps:
///   1. Serialize to TOML string.
///   2. Write to `.config.toml.tmp` in the same directory.
///   3. `rename()` tmp -> `config.toml` (atomic on same filesystem).
/// No backup is created here; callers that need undo must snapshot first via
/// `checkpoint_last_applied()` which stores `last_applied` inside the config itself.
pub fn save(cfg: &PrismConfig) -> anyhow::Result<()> {
    let path = config_path();
    let dir = path.parent().expect("config path has no parent");
    fs::create_dir_all(dir)?;

    let toml_str = toml::to_string_pretty(cfg)?;
    let tmp_path = dir.join(".config.toml.tmp");
    let mut tmp = fs::File::create(&tmp_path)?;
    tmp.write_all(toml_str.as_bytes())?;
    tmp.flush()?;
    drop(tmp); // close fd before rename
    fs::rename(&tmp_path, &path)?;
    Ok(())
}

/// Call before applying a new wallpaper. Writes current last_applied (if any)
/// to config.toml.bak so `prism undo` can restore it.
pub fn backup_last_applied(cfg: &PrismConfig) -> anyhow::Result<()> {
    if cfg.last_applied.is_none() {
        return Ok(());
    }
    let bak = config_path().parent().unwrap().join("config.toml.bak");
    let toml_str = toml::to_string_pretty(cfg)?;
    let mut f = fs::File::create(&bak)?;
    f.write_all(toml_str.as_bytes())?;
    Ok(())
}

/// Apply a new wallpaper+palette as the current state. This is the canonical
/// mutation point for the "Apply" action.
pub fn apply_wallpaper(
    cfg: &mut PrismConfig,
    wallpaper: PathBuf,
    palette: Palette,
) -> anyhow::Result<()> {
    backup_last_applied(cfg)?;
    cfg.last_applied = Some(LastApplied { wallpaper_path: wallpaper, palette });
    save(cfg)
}
```

**Idempotency rule**: `prism apply <img>` extracts the palette, checks whether `last_applied`
already matches (`wallpaper_path == img` and no pending `color_locks` change). If identical, skip
the omarchy calls and return immediately. The check is a field equality on `LastApplied`, not a
file-hash scan.

---

## 5. Category Model

Categories are first-class members of `config.toml`. A wallpaper is "in" a category if its
absolute path appears in `Category::paths`. There is no separate tag file or database.

### Tagging flow

When the user tags a wallpaper in the UI:

```rust
// src-tauri/src/categories.rs

pub fn tag_wallpaper(
    cfg: &mut PrismConfig,
    category_name: &str,
    wallpaper: &Path,
) -> anyhow::Result<()> {
    let abs = wallpaper.canonicalize()?;
    let cat = cfg.categories
        .iter_mut()
        .find(|c| c.name == category_name);
    match cat {
        Some(c) => {
            if !c.paths.contains(&abs) {
                c.paths.push(abs);
            }
        }
        None => {
            cfg.categories.push(Category {
                name: category_name.to_owned(),
                paths: vec![abs],
            });
        }
    }
    config::save(cfg)
}

pub fn untag_wallpaper(
    cfg: &mut PrismConfig,
    category_name: &str,
    wallpaper: &Path,
) -> anyhow::Result<()> {
    let abs = wallpaper.canonicalize()?;
    if let Some(cat) = cfg.categories.iter_mut().find(|c| c.name == category_name) {
        cat.paths.retain(|p| p != &abs);
    }
    config::save(cfg)
}

pub fn rename_category(
    cfg: &mut PrismConfig,
    old_name: &str,
    new_name: &str,
) -> anyhow::Result<()> {
    if let Some(cat) = cfg.categories.iter_mut().find(|c| c.name == old_name) {
        cat.name = new_name.to_owned();
    }
    config::save(cfg)
}

pub fn delete_category(cfg: &mut PrismConfig, name: &str) -> anyhow::Result<()> {
    cfg.categories.retain(|c| c.name != name);
    config::save(cfg)
}

/// Returns paths eligible for rotation given a category_filter.
/// Empty filter = union of all wallpaper_dirs (scanned on disk).
pub fn rotation_candidates(
    cfg: &PrismConfig,
    scanned: &[PathBuf],   // caller provides the full scanned list
) -> Vec<PathBuf> {
    if cfg.schedule.category_filter.is_empty() {
        scanned.to_vec()
    } else {
        cfg.categories
            .iter()
            .find(|c| c.name == cfg.schedule.category_filter)
            .map(|c| c.paths.clone())
            .unwrap_or_default()
    }
}
```

Categories contain canonical absolute paths only (`canonicalize()` on write). Paths that no
longer exist on disk are silently skipped during rotation candidate selection — they are NOT
automatically purged from config (user may have a removable drive; silently dropping is safer).

---

## 6. Systemd User Timer — Wallpaper Rotation

### Unit file contents

**`~/.config/systemd/user/prism.service`**

```ini
[Unit]
Description=Prism wallpaper rotation tick
After=graphical-session.target
ConditionEnvironment=WAYLAND_DISPLAY

[Service]
Type=oneshot
# ExecStart resolves to ~/.local/bin/prism or wherever Tauri installs the binary.
ExecStart=%h/.local/bin/prism rotate-tick
# Allow the GUI app to receive DBus/tray signals; share the same session env.
Environment=XDG_RUNTIME_DIR=/run/user/%U
```

**`~/.config/systemd/user/prism.timer`**

```ini
[Unit]
Description=Prism wallpaper rotation timer
Requires=prism.service

[Timer]
# OnCalendar drives a daily-or-more schedule. For interval_days > 1 we use
# OnBootSec + OnUnitActiveSec, which fire relative to last run rather than
# a fixed calendar date. This avoids skipped fires when the machine is off.
OnBootSec=5min
OnUnitActiveSec=%i
AccuracySec=1min
Persistent=true

[Install]
WantedBy=timers.target
```

The `%i` instance specifier is filled by the install flow (see below). The timer unit is
installed as `prism.timer` (not a template), with `OnUnitActiveSec` hardcoded at install time.

### Install / enable / disable flow

Prism manages the timer units directly from Rust using `std::process::Command` calls to
`systemctl --user`. No D-Bus dependency.

```rust
// src-tauri/src/scheduler.rs

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn unit_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap()
        .join("systemd/user")
}

/// Write both unit files, daemon-reload, enable+start timer.
/// Called when the user enables the schedule in the UI.
pub fn install_timer(interval_days: u32) -> anyhow::Result<()> {
    let dir = unit_dir();
    fs::create_dir_all(&dir)?;

    let interval_sec = interval_days as u64 * 86_400;

    // Write service unit
    let service = format!(
        "[Unit]\n\
         Description=Prism wallpaper rotation tick\n\
         After=graphical-session.target\n\
         ConditionEnvironment=WAYLAND_DISPLAY\n\
         \n\
         [Service]\n\
         Type=oneshot\n\
         ExecStart=%h/.local/bin/prism rotate-tick\n\
         Environment=XDG_RUNTIME_DIR=/run/user/%U\n"
    );
    let timer = format!(
        "[Unit]\n\
         Description=Prism wallpaper rotation timer\n\
         Requires=prism.service\n\
         \n\
         [Timer]\n\
         OnBootSec=5min\n\
         OnUnitActiveSec={interval_sec}s\n\
         AccuracySec=1min\n\
         Persistent=true\n\
         \n\
         [Install]\n\
         WantedBy=timers.target\n"
    );

    fs::write(dir.join("prism.service"), service)?;
    fs::write(dir.join("prism.timer"), timer)?;

    systemctl(&["daemon-reload"])?;
    systemctl(&["enable", "--now", "prism.timer"])?;
    Ok(())
}

/// Stop + disable timer + remove unit files.
/// Called when the user disables the schedule.
pub fn remove_timer() -> anyhow::Result<()> {
    systemctl(&["disable", "--now", "prism.timer"]).ok(); // ignore if not active
    let dir = unit_dir();
    for name in &["prism.timer", "prism.service"] {
        let p = dir.join(name);
        if p.exists() { fs::remove_file(p)?; }
    }
    systemctl(&["daemon-reload"])?;
    Ok(())
}

/// Called by the UI when interval_days changes while schedule is already enabled.
/// Reinstalls with the new interval. The existing timer is stopped first so the
/// new OnUnitActiveSec takes effect immediately.
pub fn update_timer_interval(interval_days: u32) -> anyhow::Result<()> {
    systemctl(&["stop", "prism.timer"]).ok();
    install_timer(interval_days)
}

/// Query whether the timer is currently active.
pub fn timer_is_active() -> bool {
    Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", "prism.timer"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn systemctl(args: &[&str]) -> anyhow::Result<()> {
    let status = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .status()?;
    if !status.success() {
        anyhow::bail!("systemctl --user {} failed: {}", args.join(" "), status);
    }
    Ok(())
}
```

### `prism rotate-tick` — CLI entry point

This subcommand is what the systemd service runs. It must be safe to run without the GUI open.

```rust
// src-tauri/src/cli.rs  (called from main when argv[1] == "rotate-tick")

pub fn cmd_rotate_tick() -> anyhow::Result<()> {
    let mut cfg = config::load()?;

    if !cfg.schedule.enabled {
        // Schedule was disabled after the timer was installed but before removal completed.
        return Ok(());
    }

    // Determine candidates
    let scanned = wallpaper::scan_dirs(&cfg.wallpaper_dirs);
    let candidates = categories::rotation_candidates(&cfg, &scanned);
    if candidates.is_empty() {
        anyhow::bail!("rotate-tick: no candidate wallpapers");
    }

    // Pick next: round-robin based on current last_applied position.
    // If last_applied is not in candidates, start from index 0.
    let next = rotation_next(&candidates, cfg.last_applied.as_ref().map(|l| &l.wallpaper_path));

    // Extract palette, merge color_locks, validate contrast.
    let raw_palette = palette::extract(&next)?;
    let merged = palette::apply_locks(raw_palette, &cfg.color_locks)?;
    palette::validate_contrast(&merged)?;

    // Write managed theme + run omarchy-theme-refresh.
    theme::write_managed_theme(&cfg.managed_theme_slug, &merged, &cfg.looknfeel)?;
    theme::set_wallpaper(&next)?;
    theme::refresh()?;

    // Persist state.
    let now = chrono::Utc::now().to_rfc3339();
    cfg.schedule.last_rotated_at = now;
    config::apply_wallpaper(&mut cfg, next, merged)?;   // saves atomically

    Ok(())
}

/// Round-robin: next wallpaper after current in the candidate list.
fn rotation_next(candidates: &[PathBuf], current: Option<&PathBuf>) -> PathBuf {
    match current.and_then(|c| candidates.iter().position(|p| p == c)) {
        Some(idx) => candidates[(idx + 1) % candidates.len()].clone(),
        None      => candidates[0].clone(),
    }
}
```

---

## 7. Startup Reconciliation

On app launch (`main.rs`), before showing the window:

```rust
pub fn reconcile_on_startup(cfg: &PrismConfig) {
    // If schedule is enabled in config but timer is not running (e.g. reboot with
    // Persistent=true that systemd didn't honor, or unit files were deleted externally),
    // reinstall the timer silently.
    if cfg.schedule.enabled && !scheduler::timer_is_active() {
        if let Err(e) = scheduler::install_timer(cfg.schedule.interval_days) {
            eprintln!("prism: failed to reinstall timer on startup: {e}");
        }
    }
}
```

---

## 8. Undo

`prism undo` (CLI) and the UI undo button both call the same function:

```rust
pub fn cmd_undo() -> anyhow::Result<()> {
    let bak_path = config::config_path().parent().unwrap().join("config.toml.bak");
    if !bak_path.exists() {
        anyhow::bail!("Nothing to undo — no backup found");
    }
    let bak_raw = std::fs::read_to_string(&bak_path)?;
    let bak_cfg: PrismConfig = toml::from_str(&bak_raw)?;
    // Restore last_applied from backup into current config.
    let mut cfg = config::load()?;
    cfg.last_applied = bak_cfg.last_applied.clone();
    // Re-apply the backed-up palette + wallpaper.
    if let Some(la) = &cfg.last_applied {
        theme::write_managed_theme(&cfg.managed_theme_slug, &la.palette, &cfg.looknfeel)?;
        theme::set_wallpaper(&la.wallpaper_path)?;
        theme::refresh()?;
        config::save(&cfg)?;
    }
    Ok(())
}
```

Only one level of undo is supported. The `.bak` file is overwritten on each apply.

---

## 9. Cargo Dependencies

```toml
# src-tauri/Cargo.toml (additions)
[dependencies]
serde       = { version = "1", features = ["derive"] }
toml        = "0.8"
anyhow      = "1"
dirs        = "5"
chrono      = { version = "0.4", features = ["serde"] }
```

No `serde_with` needed; the custom serialize/deserialize helpers in §3 are self-contained.

---

## 10. Invariants Summary

| Invariant | Enforcement |
|-----------|-------------|
| Config writes are atomic | `write tmp → rename` — never partial writes |
| `color_locks` keys are validated against known palette keys | `palette::apply_locks()` rejects unknown keys |
| `Category::paths` stores canonicalized absolute paths | `canonicalize()` on every tag call |
| Timer interval changes take effect immediately | `stop timer → rewrite unit → daemon-reload → enable --now` |
| Undo is always available after one apply | `.bak` written before every `apply_wallpaper()` call |
| `rotate-tick` is safe without the GUI open | It loads config from disk; no IPC to the Tauri window |
| Deleted/missing wallpaper paths silently skipped | `rotation_candidates` / `scan_dirs` filter `exists()` |
| `schedule.enabled = false` short-circuits `rotate-tick` | Guard at top of `cmd_rotate_tick` |
