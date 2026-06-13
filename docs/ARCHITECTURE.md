# Prism — Authoritative Architecture Specification

> ⚠️ **Historical design doc.** This (and the `design-*.md` files) captured the *initial* build
> contract. The app has since shipped features and changes not reflected below — the online
> **Wallhaven** wallpaper source, cached **thumbnails**, an **opaque** window (ghosting fix), a
> **Unix-socket** control channel (replacing SIGUSR1), a shadow-range knob, and extra IPC commands
> (`get_thumbnails`, `list_online_categories`, `online_source_enabled`, `set_online_source`,
> `set_online_category`, `search_online`, `download_online`). For **current behavior, build/run
> steps, and the gotchas that matter, read [`../CLAUDE.md`](../CLAUDE.md) (kept up to date) and the
> code.** This file remains useful for the original module/IPC design and rationale.

**Status**: BINDING (as of initial build). This document reconciles the five design docs
(`design-palette-engine.md`, `design-theme-templating.md`, `design-tauri-architecture.md`,
`design-data-model.md`, `design-maintenance-ops.md`) into a single contract. Where the design
docs conflict, the resolution recorded here WINS. Every implementer codes against this file and
`MANIFEST.md`. The companion `MANIFEST.md` lists every file, its phase, and its public API.

Codename/binary: **`prism`**. Managed theme slug: **`prism`** (directory
`~/.config/omarchy/themes/prism/`). Stack: Tauri v2 (Rust backend + TypeScript/Vite frontend,
**npm only**), single binary serving GUI + CLI (clap).

---

## 0. Reconciliation Decisions (binding)

These override any contradicting text in the individual design docs.

| # | Conflict across docs | DECISION |
|---|---|---|
| D1 | Managed slug: `prism-managed` (templating/data-model/maint) vs none stated | Slug is **`prism`**. Path `~/.config/omarchy/themes/prism/`. Configurable via `managed_theme_slug` (default `"prism"`). |
| D2 | `Palette` type defined 3 ways (f32 struct / flat String struct / String+HashMap) | Two distinct types: **`palette::Palette`** (engine-internal, `Srgb<f32>` + locks + `is_dark`) and **`ResolvedPalette`** (canonical wire+storage form, flat `#rrggbb` String fields, the ONLY palette serialized to TOML/JSON/IPC). `palette::Palette::resolve() -> ResolvedPalette` is the boundary. The `PaletteDto` of the tauri doc IS `ResolvedPalette` plus a `contrast_ok: bool` — see D3. |
| D3 | `PaletteDto` (tauri) vs `ResolvedPalette` | `ResolvedPalette` is the storage/engine wire type. `PaletteDto` = `ResolvedPalette` + `contrast_ok` + `is_dark`, used only on the IPC/CLI boundary. `From<&ResolvedPalette> for PaletteDto`. |
| D4 | Module layout: flat `theme.rs`/`palette.rs` (tauri) vs `theme/` dir (templating) vs split `theme_writer.rs`+`template.rs`+`omarchy.rs`+`backup.rs`+`scope_guard.rs` (maint) | Adopt the **modular directory** layout (see §3). `palette/` and `theme/` are directories. `omarchy.rs`, `backup.rs`, `scope_guard.rs`, `notify.rs`, `logging.rs`, `scheduler.rs`, `startup.rs`, `wallpaper.rs`, `categories.rs` are top-level single files. This maximizes parallel implementation with no shared-file edits. |
| D5 | Apply write strategy: per-file temp+rename into theme dir (templating) vs whole-dir `.prism-tmp` build + `rename` swap + timestamped backups (maint) | **Whole-directory atomic swap** wins. Build the complete theme into `<slug>.prism-tmp/`, snapshot the live dir to `~/.config/prism/backups/<unix-ms>/`, `rename`-swap. Per-file temp+rename is NOT used. |
| D6 | Undo source: config-embedded `last_applied` + `config.toml.bak` (data-model) vs `colors.toml.bak` (templating) vs `backups/<ts>/` dirs, last 10 (maint) | **Timestamped backup dirs** (`~/.config/prism/backups/<unix-ms>/`, retain 10) are the undo source. `config.last_applied` is kept ONLY for idempotency + status, not for undo. `config.toml.bak` / `colors.toml.bak` are NOT used. |
| D7 | Rotation units: `prism.timer`/`prism.service` (data-model — collides with daemon!) vs `prism-rotate.timer`/`prism-rotate.service` (tauri/maint) | Daemon unit = **`prism.service`**. Rotation = **`prism-rotate.timer`** + **`prism-rotate.service`**. No collision. Interval changes via drop-in `prism-rotate.timer.d/override.conf` + day-counting guard inside `rotate-tick`. |
| D8 | Rotation interval unit: days (data-model/tauri) vs hours (maint) | **Days** is the user-facing unit (`schedule.interval_days`). Timer fires daily (`OnUnitActiveSec`); `rotate-tick` decides via `last_rotated_at` whether `interval_days` have elapsed. |
| D9 | CLI list (tauri omits `undo`) | Canonical CLI: `toggle next apply extract rotate-tick status undo quit` + global `--dry-run` on `apply`/`extract`. See §6. |
| D10 | `colors.toml` ordering/format | Emitted by `ResolvedPalette::to_colors_toml()` exactly as in palette-engine §10 (24 keys + `active_border_color` + `active_tab_background`). |
| D11 | Quantizer crate: `kmeans_colors` (palette doc) vs `color_thief` (tauri Cargo) | **`kmeans_colors`** (k=8). `color_thief` is dropped. |
| D12 | `toml` crate version: `1` (palette) vs `0.8` (tauri/data-model) | **`toml = "0.8"`**. |
| D13 | Look & feel write target | The 10 look&feel knobs are written **into the managed theme's `hyprland.conf`** (theme-scoped), appended after the templated EH block in a fenced `# >>> prism looknfeel >>>` region. The global `~/.config/hypr/looknfeel.conf` path is a SEPARATE, explicit, confirmed-only action (`set_global_looknfeel`). EH ships `active_opacity`/`inactive_opacity` commented — Prism's region uncomments/overrides them. |
| D14 | Backups dir layout | `~/.config/prism/backups/<unix-ms>/` containing every file Prism wrote + `meta.toml`. Retain last 10, prune on startup. |
| D15 | `apply_theme` IPC takes no palette (tauri) but maint's `apply_palette` takes one | IPC `apply_theme()` applies the **current preview palette from `AppState`** (no args besides state/app). A separate `apply_wallpaper(path)` does extract+apply in one shot. `dry_run` is a bool arg on both. |

---

## 1. Process Model

Single long-lived binary that is BOTH the GUI daemon and the CLI.

```
prism (no subcommand)        -> GUI daemon (single-instance; 2nd bare launch shows window)
prism <subcommand>           -> stateless one-shot: load config, run, exit (never starts Tauri)
prism toggle | prism quit    -> target the running daemon via PID file + signals
```

- clap parses argv FIRST. If a subcommand is present, the matching `cli::cmd_*` runs and the
  process exits before `tauri::Builder` is ever constructed.
- GUI daemon: one `WebviewWindow` ("main"), SNI tray, `AppState`. The X button hides the window
  (`CloseRequested` -> `prevent_close` + `hide`); the process lives on as a tray icon. Quit only
  via tray "Quit", `prism quit`, or `app.exit(0)`.
- Daemon writes `~/.config/prism/prism.pid` on startup, removes it on clean exit.
- `prism toggle` -> read PID -> `SIGUSR1` -> daemon toggles window. If no PID file, `toggle`
  falls through and launches the GUI.
- `prism quit` -> read PID -> `SIGTERM` -> daemon exits. If no PID, no-op with message.

Autostart: systemd user unit `prism.service` (NOT a Tauri autostart plugin).

---

## 2. The Apply Pipeline (end to end)

This is the single most important contract. There are three public apply entry points
(`apply_theme`, `apply_wallpaper`, CLI `apply`/`next`/`rotate-tick`/`undo`) and they ALL funnel
through `theme::apply::apply(...)`. The pipeline is a pure blocking Rust function;
async IPC commands call it on a blocking task.

```
INPUTS: ResolvedPalette, Option<wallpaper:&Path>, &LookNFeel, &OmarchyEnv,
        theme_dir (~/.config/omarchy/themes/prism), backup_root (~/.config/prism/backups),
        dry_run: bool

theme::apply::apply(...)
 │
 ├─1 validate ──────────  palette::validate::validate_resolved(&palette)
 │                         WCAG: fg/bg >= 4.5 ; accent/bg >= 3.0 ; all 24 keys present + valid hex.
 │                         FAIL -> Err(PrismError::Validation(..)); NOTHING written. notify Critical.
 │
 ├─2 capability check ───  env.capability; if Absent -> proceed only if dry_run, else Err.
 │
 ├─3 expand templates ───  theme::expand::expand_all(&palette)  -> Vec<RenderedFile>
 │                         + static assets (theme::templates::STATIC_ASSETS)
 │                         + theme::looknfeel::render_block(&looknfeel) appended to hyprland.conf
 │
 ├─4a DRY-RUN branch ────  if dry_run: write all RenderedFile + VALIDATION.txt into
 │                         ~/.local/share/prism/dry-run/ ; return ApplyResult{dry_run:true}.
 │                         (managed dir + omarchy untouched.)
 │
 ├─4 build tmp dir ──────  tmp = theme_dir.with_extension("prism-tmp")  (sibling, same fs)
 │                         scope_guard.check_write(tmp) for every path
 │                         write colors.toml + all rendered + all static + create backgrounds/
 │                         + .prism-marker
 │
 ├─5 backup live dir ────  if theme_dir exists: backup::BackupManager.snapshot(theme_dir)
 │                         -> ~/.config/prism/backups/<unix-ms>/ (+ meta.toml). prune to 10.
 │
 ├─6 atomic swap ────────  fs::remove_dir_all(theme_dir).ok(); fs::rename(tmp, theme_dir)
 │                         (rename(2) atomic within same filesystem; copy+delete fallback w/ warn)
 │
 ├─7 ensure active ──────  theme::apply::ensure_managed_active(slug, &env)
 │                         reads current/theme.name; if != slug -> `omarchy-theme-set <slug>`
 │                         (one-time bootstrap only).
 │
 ├─8 refresh ────────────  `omarchy-theme-refresh`  (env: OMARCHY_THEME_SKIP_BACKGROUND inherited)
 │                         non-zero exit -> backup::restore_latest(theme_dir) + refresh again;
 │                         notify Critical; Err(PrismError::Script..).
 │
 ├─9 wallpaper ──────────  if Some(wallpaper) && capability has bg-set:
 │                         `omarchy-theme-bg-set <abs-path>`
 │
 ├─10 persist state ─────  config.last_applied = LastApplied{ wallpaper, palette };
 │                         config::save(&cfg) (atomic tmp+rename of config.toml)
 │
 └─11 notify + event ────  notify Low "Theme applied"; emit Tauri event `palette-applied`
                           (payload PaletteDto). return ApplyResult.
```

**Idempotency** (step 0, before validation): if `wallpaper == config.last_applied.wallpaper_path`
AND the freshly resolved palette equals `config.last_applied.palette` AND looknfeel unchanged,
skip steps 3–9 and return `ApplyResult{ skipped:true }`.

**Crash safety**: a crash between step 4 and step 6 leaves a `<slug>.prism-tmp/` dir; the live
dir is untouched. `startup::cleanup_stale_tmp(themes_dir)` removes any `*.prism-tmp` on next boot.

**Undo**: `theme::apply::undo()` = `backup::restore_latest(theme_dir)` (rename newest backup over
theme dir) + `omarchy-theme-refresh`. Wallpaper is NOT reverted (separate explicit action).
Errors if no backup.

---

## 3. Module Map (`src-tauri/src/`)

Ownership rule: **`main.rs` is written ONLY by the Integrate phase.** Every other module exposes
plain functions / `#[tauri::command]` fns / types for the integrator to register; no module edits
`main.rs`. No two non-integrator files share write ownership.

```
src-tauri/src/
  main.rs            [INTEGRATE]   clap dispatch, Tauri builder, plugin + command + tray wiring,
                                   window-event close intercept, SIGUSR1 handler, setup().
  lib.rs             [INTEGRATE]   pub mod re-exports for integration tests + CLI use.
  cli.rs             [BACKEND]     Cli/Command clap enums; cmd_* fns (call lib code, never IPC).
  error.rs           [FOUNDATION]  PrismError (the unified error model, §7) + Result alias.
  dto.rs             [FOUNDATION]  PaletteDto, LookAndFeelDto, CategoryDto, RotationDto, StatusDto,
                                   ApplyResult, ValidationReport + From conversions.
  config.rs          [FOUNDATION]  PrismConfig + sub-structs, load/save (atomic), pid helpers,
                                   last_applied checkpoint.
  state.rs           [FOUNDATION]  AppState + from_config; cluster cache.
  omarchy.rs         [FOUNDATION]  OmarchyEnv, OmarchyCapability, probe(), script_present, run_script.
  scope_guard.rs     [FOUNDATION]  ScopeGuard: managed-dir-only write enforcement.
  notify.rs          [FOUNDATION]  notify-send wrapper + NotifyUrgency.
  logging.rs         [FOUNDATION]  tracing init (rolling file ~/.local/share/prism/prism.log).
  palette/           [BACKEND]     pure-Rust palette engine (no Tauri types)
    mod.rs                         public API: extract_palette, rederive_palette, resolve
    types.rs                       palette::Palette, Anchors, OverrideLocks, WeightedColor
    extract.rs                     image downscale + kmeans -> Vec<WeightedColor>
    anchors.rs                     cluster -> bg/fg/accent (dark+light paths)
    ramp.rs                        16-color ANSI ramp derivation
    contrast.rs                    WCAG ratio + OKLab lightness enforcement
    override_.rs                   apply_overrides, derive_palette, lock tracking
    mapping.rs                     build_palette (UI colors + EH extras)
    resolved.rs                    ResolvedPalette (flat hex), to/from colors.toml, locks merge,
                                   validate_resolved
  theme/             [BACKEND]     templating + apply
    mod.rs                         re-exports apply, undo, ResolvedPalette passthrough
    templates.rs                   TemplateSet + TEMPLATES static (include_str!),
                                   STATIC_ASSETS static (include_bytes!)
    expand.rs                      build_sub_table, expand_template, expand_all -> Vec<RenderedFile>
    looknfeel.rs                   render_block(&LookNFeel) -> String (hyprland.conf region)
    apply.rs                       apply(), undo(), ensure_managed_active, run_refresh, run_bg_set,
                                   dry_run writer, ApplyResult
  backup.rs          [BACKEND]     BackupManager: snapshot/restore_latest/restore/prune/list, BackupMeta
  wallpaper.rs       [BACKEND]     scan_dirs, list_in_category, rotation_next, supported-ext filter
  categories.rs      [BACKEND]     tag/untag/add/remove/rename/rotation_candidates
  scheduler.rs       [BACKEND]     install_timer/remove_timer/update_interval/timer_is_active/
                                   pause/resume, drop-in override writer
  startup.rs         [BACKEND]     cleanup_stale_tmp, first_run_init (seed managed dir from EH),
                                   reconcile_on_startup (re-install timer if enabled)
  commands/          [BACKEND]     thin #[tauri::command] wrappers; one file per domain
    mod.rs                         pub use of every command (the integrator references these names)
    window.rs                      toggle_window, hide_window
    wallpaper.rs                   list_wallpapers, preview_wallpaper, apply_wallpaper
    palette.rs                     get_preview_palette, override_palette_keys, extract_palette
    apply.rs                       apply_theme, undo_last_apply
    looknfeel.rs                   get_looknfeel, set_looknfeel, set_global_looknfeel
    categories.rs                  list_categories, add_category, remove_category,
                                   tag_wallpaper, untag_wallpaper
    rotation.rs                    get_rotation, set_rotation_interval, set_rotation_paused
    status.rs                      get_status
  tray.rs            [BACKEND]     build_tray (returns built menu+handlers for integrator),
                                   menu builder fn, menu-event + icon-event handlers (pub fns).
```

CLI `cmd_*` functions and `commands::*` IPC wrappers are SIBLINGS that both delegate to the same
library modules (`theme::apply`, `palette`, `categories`, `scheduler`, `wallpaper`). Neither calls
the other. This is what keeps CLI subcommands stateless and GUI-independent.

---

## 4. Shared Rust Types (the contract)

### 4.1 Error model (`error.rs`)

ONE error enum crosses every boundary. IPC commands return `Result<T, String>` by mapping
`PrismError -> e.to_string()`. CLI maps to `eprintln! + exit(1)`.

```rust
pub type Result<T> = std::result::Result<T, PrismError>;

#[derive(Debug, thiserror::Error)]
pub enum PrismError {
    #[error("palette: {0}")]
    Palette(String),                                   // wraps palette engine errors
    #[error("validation failed: {0}")]
    Validation(String),                                // contrast / missing key / bad hex
    #[error("io error on {path}: {source}")]
    Io { path: String, #[source] source: std::io::Error },
    #[error("omarchy script `{script}` not found: {source}")]
    ScriptNotFound { script: &'static str, #[source] source: std::io::Error },
    #[error("omarchy script `{script}` exited {code:?}")]
    ScriptFailed { script: &'static str, code: Option<i32> },
    #[error("nothing to undo: no backup available")]
    NoBackup,
    #[error("write to {0} denied by scope guard")]
    ScopeViolation(String),
    #[error("config error: {0}")]
    Config(String),
    #[error("operation requires explicit confirmation")]
    NotConfirmed,
    #[error("omarchy environment unavailable (capability: {0:?})")]
    OmarchyAbsent(OmarchyCapability),
    #[error("{0}")]
    Other(String),
}
```

`palette::PaletteError` (engine-internal, in `palette/types.rs`) and `ApplyError` are folded into
`PrismError` via `From`. There is NO separate `ApplyError`/`PaletteValidationError` type at the
crate boundary — those design-doc enums become variants/messages of `PrismError`.

### 4.2 Engine palette (`palette/types.rs`)

```rust
use palette::Srgb;

pub struct WeightedColor { pub color: Srgb<f32>, pub weight: f32 }       // linear-light

#[derive(Clone, Debug)]
pub struct Anchors {
    pub background: Srgb<f32>, pub foreground: Srgb<f32>,
    pub accent: Srgb<f32>, pub is_dark: bool,
}

#[derive(Clone, Debug, Default)]
pub struct OverrideLocks {
    pub background: Option<Srgb<f32>>,
    pub foreground: Option<Srgb<f32>>,
    pub accent: Option<Srgb<f32>>,
}

#[derive(Clone, Debug)]
pub struct Palette {                 // engine working type, f32 colors
    pub background: Srgb<f32>, pub foreground: Srgb<f32>, pub accent: Srgb<f32>,
    pub cursor: Srgb<f32>, pub selection_background: Srgb<f32>, pub selection_foreground: Srgb<f32>,
    pub active_border_color: Srgb<f32>, pub active_tab_background: Srgb<f32>,
    pub ansi: [Srgb<f32>; 16],
    pub is_dark: bool, pub locks: OverrideLocks,
}

#[derive(Debug, thiserror::Error)]
pub enum PaletteError {
    #[error("image load failed: {0}")] ImageLoad(String),
    #[error("quantization produced no clusters")] EmptyClusters,
    #[error("contrast unconvergeable after {0} iters")] ContrastUnconvergeable(u32),
    #[error("invalid hex `{0}`")] InvalidHex(String),
}
```

### 4.3 Canonical resolved palette (`palette/resolved.rs`) — the ONE serialized palette

This is the single type that crosses TOML (colors.toml + config), JSON (CLI), and IPC. Flat,
`#rrggbb` strings.

```rust
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ResolvedPalette {
    pub background: String, pub foreground: String, pub accent: String, pub cursor: String,
    pub selection_background: String, pub selection_foreground: String,
    pub active_border_color: String, pub active_tab_background: String,
    pub color0:  String, pub color1:  String, pub color2:  String, pub color3:  String,
    pub color4:  String, pub color5:  String, pub color6:  String, pub color7:  String,
    pub color8:  String, pub color9:  String, pub color10: String, pub color11: String,
    pub color12: String, pub color13: String, pub color14: String, pub color15: String,
}

impl ResolvedPalette {
    pub fn to_colors_toml(&self) -> String;                       // palette-engine §10 format
    pub fn from_colors_toml(s: &str) -> crate::Result<Self>;
    pub fn color_at(&self, i: usize) -> &str;                     // "color{i}"
    pub fn get(&self, key: &str) -> Option<&str>;                 // any colors.toml key
    pub fn with_overrides(&self, locks: &std::collections::HashMap<String,String>) -> Self;
}

// boundary conversion
impl palette::Palette { pub fn resolve(&self) -> ResolvedPalette; }   // f32 -> #rrggbb (gamma enc)
```

### 4.4 Config types (`config.rs`)

```rust
#[derive(Debug, Clone, Serialize, Deserialize)] #[serde(default)]
pub struct PrismConfig {
    pub managed_theme_slug: String,                  // default "prism"
    #[serde(with = "path_vec")] pub wallpaper_dirs: Vec<PathBuf>,
    pub last_applied: Option<LastApplied>,
    pub color_locks: HashMap<String, String>,        // colors.toml key -> "#rrggbb"
    pub looknfeel: LookNFeel,
    pub categories: Vec<Category>,
    pub schedule: Schedule,
    pub notify_on_success: bool,                      // default true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastApplied { pub wallpaper_path: PathBuf, pub palette: ResolvedPalette }

#[derive(Debug, Clone, Serialize, Deserialize)] #[serde(default)]
pub struct LookNFeel {
    pub rounding: u32, pub active_opacity: f32, pub inactive_opacity: f32,
    pub blur_enabled: bool, pub blur_size: u32, pub blur_passes: u32,
    pub shadow_enabled: bool, pub gaps_in: u32, pub gaps_out: u32, pub border_size: u32,
}   // defaults: 12 / 0.92 / 0.85 / true / 8 / 3 / true / 4 / 8 / 2

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category { pub name: String, #[serde(with="path_vec")] pub paths: Vec<PathBuf> }

#[derive(Debug, Clone, Serialize, Deserialize)] #[serde(default)]
pub struct Schedule {
    pub enabled: bool, pub interval_days: u32,
    pub category_filter: String,                      // "" = all scanned
    pub last_rotated_at: String,                      // RFC3339 UTC, "" = never
}   // defaults: false / 1 / "" / ""
```

`config::load() -> Result<PrismConfig>`, `config::save(&PrismConfig) -> Result<()>` (atomic
tmp+rename), `config::config_path()`, `config::write_pid(u32)`, `config::remove_pid()`,
`config::read_pid() -> Option<u32>`, `config::checkpoint_apply(&mut cfg, wallpaper, palette)`.

### 4.5 AppState (`state.rs`)

```rust
pub struct AppState {
    pub config: Mutex<PrismConfig>,
    pub omarchy: OmarchyEnv,                          // immutable after probe
    pub rotation_paused: Mutex<bool>,
    pub managed_theme_slug: Mutex<String>,
    pub preview_wallpaper: Mutex<Option<PathBuf>>,
    pub preview_palette: Mutex<Option<ResolvedPalette>>,
    pub cluster_cache: Mutex<ClusterCache>,           // LRU (path,mtime)->Vec<WeightedColor>, cap 4
}
impl AppState { pub fn from_config(cfg: PrismConfig, omarchy: OmarchyEnv) -> Self; }
```

Mutation of `config` MUST be followed by `config::save`.

### 4.6 DTOs (`dto.rs`)

```rust
#[derive(Serialize, Deserialize, Clone)]
pub struct PaletteDto {                 // ResolvedPalette flattened + 2 extra fields
    /* all 24 ResolvedPalette fields, #rrggbb */ ..
    pub contrast_ok: bool,              // fg/bg>=4.5 && accent/bg>=3.0
    pub is_dark: bool,
}
impl From<&ResolvedPalette> for PaletteDto;          // computes contrast_ok + is_dark

#[derive(Serialize, Deserialize, Clone)]
pub struct LookAndFeelDto {             // identical fields to LookNFeel
    pub rounding: u32, pub active_opacity: f32, pub inactive_opacity: f32,
    pub blur_enabled: bool, pub blur_size: u32, pub blur_passes: u32,
    pub shadow_enabled: bool, pub gaps_in: u32, pub gaps_out: u32, pub border_size: u32,
}
#[derive(Serialize, Deserialize, Clone)] pub struct CategoryDto { pub name: String, pub paths: Vec<String>, pub count: usize }
#[derive(Serialize, Deserialize, Clone)] pub struct RotationDto { pub enabled: bool, pub interval_days: u32, pub paused: bool, pub category_filter: String, pub last_rotated_at: Option<String>, pub next_tick: Option<String> }
#[derive(Serialize, Deserialize, Clone)] pub struct StatusDto { pub active_wallpaper: Option<String>, pub managed_theme: String, pub capability: String, pub rotation: RotationDto, pub palette: Option<PaletteDto> }
#[derive(Serialize, Deserialize, Clone)] pub struct ApplyResult { pub wallpaper_path: Option<String>, pub backup_dir: Option<String>, pub skipped: bool, pub dry_run: bool }
#[derive(Serialize, Deserialize, Clone)] pub struct ValidationReport { pub fg_bg_ratio: f32, pub accent_bg_ratio: f32, pub fg_bg_ok: bool, pub accent_bg_ok: bool, pub all_keys_present: bool }
```

### 4.7 Omarchy env (`omarchy.rs`)

```rust
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub enum OmarchyCapability { Full, NoWallpaper, Degraded, Absent }

pub struct OmarchyEnv {
    pub omarchy_path: PathBuf, pub bin_dir: PathBuf,
    pub user_themes_dir: PathBuf,    // ~/.config/omarchy/themes
    pub current_dir: PathBuf,        // ~/.config/omarchy/current
    pub capability: OmarchyCapability,
}
impl OmarchyEnv {
    pub fn probe() -> Self;                                   // never panics
    pub fn managed_theme_dir(&self, slug: &str) -> PathBuf;   // user_themes_dir/slug
    pub fn run_script(&self, name: &'static str, args: &[&std::ffi::OsStr]) -> crate::Result<()>;
}
```

### 4.8 Rendered file + template set (`theme/`)

```rust
pub struct RenderedFile { pub filename: &'static str, pub content: String }   // expand.rs
pub struct StaticAsset  { pub filename: &'static str, pub bytes: &'static [u8] }
pub static STATIC_ASSETS: &[StaticAsset];                                     // templates.rs
```

---

## 5. Palette Engine Contract (`palette/`)

Pure Rust, zero Tauri/serde-wire types except `ResolvedPalette`. Constants and algorithms are
fixed by `design-palette-engine.md` (k=8, 128×128 Lanczos3 downscale, dark threshold L<0.18,
OKLab contrast enforcement fg/bg≥4.5 accent/bg≥3.0, ANSI ramp tint pull 0.25 cap ±30°).

Public API (`palette/mod.rs`):

```rust
pub use types::{Anchors, OverrideLocks, Palette, PaletteError, WeightedColor};
pub use resolved::ResolvedPalette;

/// Full pipeline disk -> ResolvedPalette. Locks come from config.color_locks (hex map).
pub fn extract_palette(image: &Path, locks: &HashMap<String,String>) -> Result<ResolvedPalette>;

/// Re-derive from cached clusters (no disk I/O) when only locks/overrides change.
pub fn rederive_palette(clusters: &[WeightedColor], locks: &HashMap<String,String>) -> Result<ResolvedPalette>;

/// Just the clusters (for caching). Used by extract_palette + override flow.
pub fn extract_clusters(image: &Path) -> Result<Vec<WeightedColor>>;

/// Validate a resolved palette (contrast + keys + hex). Used in apply step 1 + dry-run report.
pub fn validate_resolved(p: &ResolvedPalette) -> Result<()>;
pub fn validation_report(p: &ResolvedPalette) -> ValidationReport;
```

`color_locks` keys are `colors.toml` vocabulary (`background`/`foreground`/`accent` are the only
ones that re-derive the ramp; any other key is applied as a post-derivation override on the
matching `ResolvedPalette` field via `with_overrides`). Unknown keys -> `PrismError::Validation`.

---

## 6. CLI Surface (`cli.rs`)

```
prism                       launch GUI daemon (single-instance: show if running)
prism toggle                SIGUSR1 the daemon to show/hide; if not running, launch GUI
prism next                  next wallpaper (round-robin over candidates) + recolor + apply, exit
prism apply <IMAGE> [--dry-run]   set IMAGE as wallpaper, extract+apply palette, exit
prism extract <IMAGE> [--dry-run] extract palette; print ResolvedPalette JSON + validation, exit
prism rotate-tick           systemd-timer entry: if interval elapsed, next+apply; else no-op, exit
prism status [--format=json|waybar]   print status JSON (default) or waybar JSON line, exit
prism undo                  restore latest backup + omarchy-theme-refresh, exit
prism quit                  SIGTERM the daemon, exit
```

```rust
#[derive(Parser)] #[command(name="prism", about="Prism theme manager")]
pub struct Cli { #[command(subcommand)] pub command: Option<Command> }

#[derive(Subcommand)]
pub enum Command {
    Toggle,
    Next,
    Apply   { #[arg(value_name="IMAGE")] img: PathBuf, #[arg(long)] dry_run: bool },
    Extract { #[arg(value_name="IMAGE")] img: PathBuf, #[arg(long)] dry_run: bool },
    RotateTick,
    Status  { #[arg(long, value_enum, default_value="json")] format: StatusFormat },
    Undo,
    Quit,
}
pub fn dispatch(cmd: Command) -> crate::Result<()>;       // called from main when Some(cmd)
// individual: cmd_toggle, cmd_next, cmd_apply, cmd_extract, cmd_rotate_tick,
//             cmd_status, cmd_undo, cmd_quit
```

`status --format=waybar` emits `{"text":"<icon>","tooltip":"...","class":"prism"}`.

---

## 7. IPC Contract (`commands/`)

All commands are `#[tauri::command]`, registered by the integrator in `main.rs`'s
`generate_handler![]`. All fallible commands return `Result<T, String>` (mapped from `PrismError`).
DTO types are in §4.6. `state: State<'_, AppState>` and `app: AppHandle` injected by Tauri.

| Command | Args (besides state/app) | Returns | Purpose |
|---|---|---|---|
| `toggle_window` | — | `()` | Show if hidden, hide if shown. |
| `hide_window` | — | `()` | Hide the window. |
| `list_wallpapers` | `category: Option<String>` | `Vec<String>` | Sorted absolute paths in a category or across all `wallpaper_dirs`. |
| `preview_wallpaper` | `path: String` | `PaletteDto` | Set preview wallpaper in state, extract (cache clusters), store preview palette, return it. |
| `get_preview_palette` | — | `Option<PaletteDto>` | Current preview palette from state. |
| `override_palette_keys` | `overrides: HashMap<String,String>` | `PaletteDto` | Merge manual hex overrides into locks, re-derive from cached clusters, update preview palette. |
| `extract_palette` | `path: String` | `PaletteDto` | Stateless extract; no apply, no state mutation. |
| `apply_theme` | `dry_run: bool` | `ApplyResult` | Apply the current preview palette + preview wallpaper through the pipeline (§2). |
| `apply_wallpaper` | `path: String, dry_run: bool` | `PaletteDto` | Extract+apply a path in one shot; returns applied palette. |
| `undo_last_apply` | — | `()` | Restore latest backup + refresh. |
| `get_looknfeel` | — | `LookAndFeelDto` | Current managed theme look&feel (from config). |
| `set_looknfeel` | `params: LookAndFeelDto` | `()` | Persist + rewrite managed `hyprland.conf` looknfeel region + refresh. |
| `set_global_looknfeel` | `params: LookAndFeelDto, confirmed: bool` | `()` | GLOBAL write to `~/.config/hypr/looknfeel.conf` + `hyprctl reload`. `confirmed=false` -> `NotConfirmed`. Logged `[GLOBAL-WRITE]`. |
| `list_categories` | — | `Vec<CategoryDto>` | All categories with live counts. |
| `add_category` | `name: String, paths: Vec<String>` | `CategoryDto` | Create/merge a category. |
| `remove_category` | `name: String` | `()` | Delete a category. |
| `tag_wallpaper` | `category: String, path: String` | `()` | Add canonical path to category. |
| `untag_wallpaper` | `category: String, path: String` | `()` | Remove path from category. |
| `get_rotation` | — | `RotationDto` | Schedule + paused + next_tick. |
| `set_rotation_interval` | `days: u32` | `()` | Update config; install/update/remove timer (0 = disable). |
| `set_rotation_paused` | `paused: bool` | `()` | Pause/resume the timer; update state + config. |
| `get_status` | — | `StatusDto` | Full status (mirrors `prism status`). |

Emitted Tauri events: **`palette-applied`** (payload `PaletteDto`) on every successful apply;
**`apply-error`** (payload `String`) on failed apply.

---

## 8. Theme Templating Contract (`theme/`)

- **Placeholder forms** (verbatim from Omarchy): `{{ key }}` -> `#rrggbb`, `{{ key_strip }}` ->
  `rrggbb`, `{{ key_rgb }}` -> `r,g,b`. Unknown keys left untouched (forward-compatible).
- **14 templated files** (`assets/templates/*.tpl`, `include_str!`): walker.css, waybar.css,
  alacritty.toml, foot.ini, ghostty.conf, kitty.conf, mako.ini, btop.theme, hyprlock.conf,
  swayosd.css, hyprland.conf, gtk.css, vencord.theme.css, cava-theme.
- **8 static assets** (`assets/static/*`, `include_bytes!`): hyprland.lua, vscode.json,
  icons.theme, warp.yaml, waybar-theme, wofi.css, aether.override.css, aether.zed.json.
- **EH-specific mappings** are fixed in `design-theme-templating.md §1.3` (mako border->accent,
  hyprland border gradient -> `color6_strip`/`accent_strip`/`color2_strip` with literal alpha `55`
  preserved, hyprlock outer->`color5_rgb` check->`color6_rgb`, swayosd progress->`color3`,
  cava fg->accent). Structural CSS/animation/blur/rounding lines are static literals — a recolor
  is a pure `{{ }}` substitution and CANNOT alter structure.
- `expand_all(&ResolvedPalette) -> Vec<RenderedFile>` builds the sub-table once (regex compiled
  once via `LazyLock`) and expands all 14 templates.
- `looknfeel::render_block(&LookNFeel) -> String` produces the fenced region appended to
  `hyprland.conf` (uncommenting/overriding `active_opacity`/`inactive_opacity`, setting
  `rounding`, `blur{size passes}`, `shadow{enabled}`, `gaps_in/out`, `border_size`). Placed AFTER
  the templated EH block so it wins.

**Managed dir final contents** (`~/.config/omarchy/themes/prism/`): `colors.toml`,
the 14 expanded files, the 8 static files, `backgrounds/` (empty dir), `.prism-marker`.

---

## 9. Backup / Undo / Scope (`backup.rs`, `scope_guard.rs`)

- `BackupManager { backup_root: ~/.config/prism/backups, max_backups: 10 }`.
- `snapshot(managed_dir) -> PathBuf`: copy every file Prism wrote into `<root>/<unix-ms>/` plus
  `meta.toml { timestamp, theme_slug, wallpaper }`.
- `restore_latest(managed_dir)`: `remove_dir_all(managed_dir)` then copy newest backup back.
- `prune()`: FIFO by timestamp, keep newest 10. Called on startup.
- `ScopeGuard::managed_only(managed_dir)` rejects any write whose target does not `starts_with`
  an allowed dir. `with_global_looknfeel(managed, hypr_conf)` widens for the explicit global path.
  `check_write` -> `Err(PrismError::ScopeViolation)` in release; `debug_assert!` in debug.

---

## 10. Scheduling (`scheduler.rs`)

- Units: daemon `prism.service`; rotation `prism-rotate.service` (oneshot `prism rotate-tick`) +
  `prism-rotate.timer` (`OnBootSec=5min`, `OnUnitActiveSec=1d`, `Persistent=true`).
- Interval changes write `~/.config/systemd/user/prism-rotate.timer.d/override.conf`
  (`[Timer]\nOnUnitActiveSec=<days>d`) then `daemon-reload` + `restart prism-rotate.timer`.
  `set_rotation_interval(0)` removes the timer.
- `rotate-tick` guard: load config; if `!schedule.enabled` return Ok; if
  `now - last_rotated_at < interval_days` return Ok (no-op); else pick `rotation_next` over
  `categories::rotation_candidates`, extract+merge locks+validate, run pipeline, set
  `last_rotated_at`, save.
- `reconcile_on_startup`: if `schedule.enabled && !timer_is_active` -> reinstall timer.

---

## 11. Frontend Component Tree (`src/`, TypeScript + Vite + Svelte)

Framework: **Svelte 5 + Vite + TypeScript** (lightweight, matches the frosted-glass single-window
UI; no router needed). All backend access goes through a typed `lib/ipc.ts` wrapper over
`@tauri-apps/api/core` `invoke`, with mirror TS types of every DTO in `lib/types.ts`.

```
src/
  main.ts                      mount App, init event listeners (palette-applied, apply-error)
  App.svelte                   root: frosted chrome, TitleBar, tab switch (Wallpaper | Look&Feel | Settings)
  app.css                      global frost theme (backdrop-filter blur, EH-derived tokens)
  lib/
    ipc.ts                     typed wrappers: every command in §7 -> async fn
    types.ts                   PaletteDto, LookAndFeelDto, CategoryDto, RotationDto, StatusDto,
                               ApplyResult, ValidationReport (mirror dto.rs)
    stores.ts                  Svelte stores: previewPalette, status, categories, looknfeel, rotation
    color.ts                   hex helpers, contrast badge calc (display only)
  components/
    TitleBar.svelte            data-tauri-drag-region, min/close buttons, tab tabs
    WallpaperBrowser.svelte    category filter + grid of thumbnails (convertFileSrc)
    WallpaperPreview.svelte    large preview + Apply / Undo buttons + contrast badge
    PaletteEditor.svelte       swatches for bg/fg/accent + ramp; lock toggles -> override_palette_keys
    SwatchPicker.svelte        single color swatch + native-ish color input + lock toggle
    LookFeelPanel.svelte       sliders (rounding/opacity/blur/gaps/shadow/border) -> set_looknfeel
    GlobalWarnDialog.svelte    confirm dialog for set_global_looknfeel / walker frost
    CategoryManager.svelte     list/add/remove categories, tag/untag current wallpaper
    RotationPanel.svelte       interval days, enable/pause toggles -> rotation commands
    StatusBar.svelte           capability badge, active wallpaper, managed theme name
    Toast.svelte               surfaces apply-error / palette-applied events
```

Data flow: `WallpaperBrowser` -> `preview_wallpaper(path)` -> `previewPalette` store ->
`PaletteEditor` swatches; lock edits -> `override_palette_keys` -> store update; `Apply` ->
`apply_theme(false)` -> on `palette-applied` event refresh `status` store + toast.

---

## 12. Directory Layout (repo)

```
prism/
  Cargo.toml                      workspace root (members = ["src-tauri"])
  package.json                    npm scripts: dev/build/test/lint/fmt/clean
  vite.config.ts
  svelte.config.js
  tsconfig.json
  index.html                      Vite entry -> src/main.ts
  README.md
  docs/                           (this spec + design docs + MANIFEST.md)
  src/                            frontend (Svelte/TS) — see §11
  src-tauri/
    Cargo.toml                    crate `prism`, deps per §13
    tauri.conf.json               window config (§ tauri doc 4), bundle, identifier
    build.rs                      tauri_build::build()
    capabilities/default.json     Tauri v2 permissions (shell-execute allowlist, fs, notification)
    icons/                        tray.png (32x32 mono), icon.png (256), 128/48 variants
    assets/
      templates/*.tpl             14 templates (§8)
      static/*                    8 static assets (§8)
      colors.toml.default         seed palette (Event Horizon) for first-run managed dir
    src/                          backend modules — see §3
  packaging/
    prism.desktop
    prism.service
    prism-rotate.service
    prism-rotate.timer
    waybar-custom-prism.jsonc
    PKGBUILD
    install.sh
  tests/
    palette_test.rs               contrast math, ramp coverage, override locks, serialize roundtrip
    template_test.rs              all 3 placeholder forms, unknown-key passthrough, EH mapping
    backup_test.rs                snapshot/restore/prune-to-10
    config_test.rs               load/save roundtrip, defaults, atomic write
    integration/apply_dryrun.rs   full dry-run produces valid colors.toml, no desktop touch
    fixtures/                     dark-photo.jpg, light-sky.jpg, monochrome.jpg, event-horizon colors.toml
```

---

## 13. Crate Dependencies (`src-tauri/Cargo.toml`)

```toml
[package]
name = "prism"; version = "0.1.0"; edition = "2021"

[dependencies]
tauri = { version = "2", features = ["tray-icon", "image-png"] }
tauri-plugin-single-instance = "2"
tauri-plugin-shell = "2"
tauri-plugin-fs = "2"
tauri-plugin-notification = "2"

clap = { version = "4", features = ["derive"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
toml = "0.8"
thiserror = "1"
anyhow = "1"
dirs = "5"
which = "6"
chrono = { version = "0.4", features = ["serde"] }
signal-hook = "0.3"
regex = "1"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "json"] }
tracing-appender = "0.2"

image = { version = "0.25", default-features = false, features = ["jpeg", "png", "webp"] }
kmeans_colors = "0.6"
palette = "0.7"

[build-dependencies]
tauri-build = { version = "2", features = [] }
```

(`color_thief` dropped per D11; `toml` pinned 0.8 per D12.)

---

## 14. Implementation Phases & Parallelism

| Phase | Files (no two agents share a file) |
|---|---|
| **scaffold** | Cargo.toml(s), package.json, vite/svelte/ts config, index.html, tauri.conf.json, build.rs, capabilities/default.json, icons, README |
| **foundations** | error.rs, dto.rs, config.rs, state.rs, omarchy.rs, scope_guard.rs, notify.rs, logging.rs, lib/types.ts |
| **backend** | palette/* (one agent), theme/* (one agent), backup.rs, wallpaper.rs, categories.rs, scheduler.rs, startup.rs, cli.rs, commands/* + assets/templates + assets/static |
| **frontend** | src/main.ts, App.svelte, app.css, lib/ipc.ts, lib/stores.ts, lib/color.ts, components/* |
| **integrate** | main.rs, tray.rs, commands/mod.rs wiring, lib.rs (the ONLY phase that touches main.rs) |
| **packaging** | packaging/*, tests/* |

`main.rs` is owned exclusively by the integrate phase. Backend modules expose functions/commands;
they never edit `main.rs`. `tray.rs` exposes `build_tray`, `handle_tray_menu_event`,
`handle_tray_icon_event` as pub fns the integrator calls.

---

## 15. Invariants (binding)

1. All automatic writes target ONLY `~/.config/omarchy/themes/<slug>/` (enforced by `ScopeGuard`).
2. Apply validates WCAG contrast BEFORE any file is written; failure aborts with zero writes.
3. Apply is whole-dir atomic (build `*.prism-tmp`, snapshot backup, `rename` swap).
4. Re-applying identical (wallpaper, palette, looknfeel) is a no-op (idempotency check).
5. Stale `*.prism-tmp` dirs are cleaned on startup; crashes never corrupt the live theme.
6. Undo = restore newest of the last-10 backups + refresh; one apply always leaves one backup.
7. Global writes (`~/.config/hypr/looknfeel.conf`, walker frost) require `confirmed: bool` and are
   logged `[GLOBAL-WRITE]`; never automatic.
8. CLI subcommands are stateless (load config, run, exit); only `toggle`/`quit` touch the daemon.
9. Missing omarchy scripts degrade gracefully (capability enum) — never crash.
10. `ResolvedPalette` is the ONLY palette type serialized to disk/IPC/CLI; engine `Palette` is internal.
</content>
</invoke>
