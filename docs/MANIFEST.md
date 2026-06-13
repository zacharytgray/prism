# Prism — File Manifest

Exhaustive, final list of every file to be created. Phases: `scaffold` → `foundations` →
`backend` → `frontend` → `integrate` → `packaging`. No two files in the same phase share write
ownership; `src-tauri/src/main.rs`, `tray.rs`, `lib.rs`, and `commands/mod.rs` are owned by the
**integrate** phase only. Coded against `ARCHITECTURE.md`.

## Scaffold

| Path | Kind | Purpose | Public API |
|---|---|---|---|
| `Cargo.toml` | config | Workspace root, `members=["src-tauri"]` | — |
| `package.json` | packaging | npm scripts (dev/build/test/lint/fmt/clean), frontend deps | scripts |
| `vite.config.ts` | config | Vite + Svelte + Tauri dev server config | — |
| `svelte.config.js` | config | Svelte 5 compiler config | — |
| `tsconfig.json` | config | TS strict config | — |
| `index.html` | html | Vite entry, mounts `src/main.ts` | — |
| `README.md` | doc | Overview, install, usage, CLI, config (replaces stub) | — |
| `.gitignore` | config | Ignore target/, dist/, node_modules/ (exists; extend) | — |
| `src-tauri/Cargo.toml` | config | Crate `prism`, deps per ARCHITECTURE §13 | — |
| `src-tauri/build.rs` | rust | `tauri_build::build()` | — |
| `src-tauri/tauri.conf.json` | config | Window (decorations:false, transparent, hidden), bundle, identifier | — |
| `src-tauri/capabilities/default.json` | config | Tauri v2 perms: shell allowlist (omarchy-* / systemctl / notify-send / hyprctl), fs, notification | — |
| `src-tauri/icons/tray.png` | asset | 32×32 monochrome tray icon | — |
| `src-tauri/icons/icon.png` | asset | 256×256 app icon (+ 128/48 variants) | — |
| `src-tauri/assets/colors.toml.default` | asset | Event Horizon seed palette for first-run managed dir | — |

## Foundations (`src-tauri/src/`)

| Path | Kind | Purpose | Public API |
|---|---|---|---|
| `error.rs` | rust | Unified error model | `PrismError`, `Result<T>` |
| `dto.rs` | rust | IPC/CLI wire types + From conversions | `PaletteDto`, `LookAndFeelDto`, `CategoryDto`, `RotationDto`, `StatusDto`, `ApplyResult`, `ValidationReport` |
| `config.rs` | rust | Config schema + atomic I/O + PID | `PrismConfig`, `LastApplied`, `LookNFeel`, `Category`, `Schedule`, `load`, `save`, `config_path`, `write_pid`, `read_pid`, `remove_pid`, `checkpoint_apply` |
| `state.rs` | rust | Shared app state | `AppState`, `AppState::from_config`, `ClusterCache` |
| `omarchy.rs` | rust | Environment probe + script runner | `OmarchyEnv`, `OmarchyCapability`, `probe`, `managed_theme_dir`, `run_script` |
| `scope_guard.rs` | rust | Managed-dir write enforcement | `ScopeGuard`, `managed_only`, `with_global_looknfeel`, `check_write` |
| `notify.rs` | rust | notify-send wrapper | `notify`, `NotifyUrgency` |
| `logging.rs` | rust | tracing rolling-file init | `init_logging` |
| `src/lib/types.ts` | ts | TS mirror of all DTOs | exported interfaces |

## Backend (`src-tauri/src/`)

### Palette engine — `palette/`

| Path | Kind | Purpose | Public API |
|---|---|---|---|
| `palette/mod.rs` | rust | Engine public API | `extract_palette`, `rederive_palette`, `extract_clusters`, `validate_resolved`, `validation_report`, re-exports |
| `palette/types.rs` | rust | Engine types | `Palette`, `Anchors`, `OverrideLocks`, `WeightedColor`, `PaletteError` |
| `palette/extract.rs` | rust | Downscale + kmeans (k=8, 128px) | `extract_clusters` |
| `palette/anchors.rs` | rust | bg/fg/accent selection (dark+light) | `select_anchors`, `detect_dark`, `relative_luminance` |
| `palette/ramp.rs` | rust | 16-color ANSI ramp derivation | `derive_ramp` |
| `palette/contrast.rs` | rust | WCAG ratio + OKLab enforcement | `contrast_ratio`, `wcag_luminance`, `enforce_contrast`, `enforce_all` |
| `palette/override_.rs` | rust | Lock-aware re-derivation | `apply_overrides`, `derive_palette` |
| `palette/mapping.rs` | rust | UI colors + EH extras assembly | `build_palette`, `shift_l` |
| `palette/resolved.rs` | rust | Canonical hex palette | `ResolvedPalette`, `to_colors_toml`, `from_colors_toml`, `color_at`, `get`, `with_overrides`; `Palette::resolve` |

### Theme templating + apply — `theme/`

| Path | Kind | Purpose | Public API |
|---|---|---|---|
| `theme/mod.rs` | rust | Re-exports | `apply`, `undo`, `RenderedFile` |
| `theme/templates.rs` | rust | Embedded templates + static assets | `TemplateSet`, `TEMPLATES`, `STATIC_ASSETS`, `StaticAsset` |
| `theme/expand.rs` | rust | Placeholder expansion | `build_sub_table`, `expand_template`, `expand_all`, `RenderedFile` |
| `theme/looknfeel.rs` | rust | hyprland.conf looknfeel region | `render_block` |
| `theme/apply.rs` | rust | The apply pipeline (ARCHITECTURE §2) | `apply`, `undo`, `ensure_managed_active`, `run_refresh`, `run_bg_set` |

### Other backend modules

| Path | Kind | Purpose | Public API |
|---|---|---|---|
| `backup.rs` | rust | Timestamped backups (last 10) | `BackupManager`, `BackupMeta`, `snapshot`, `restore_latest`, `restore`, `prune`, `list` |
| `wallpaper.rs` | rust | Scan dirs, list, rotation pick | `scan_dirs`, `list_in_category`, `rotation_next`, `is_supported` |
| `categories.rs` | rust | Category CRUD + rotation candidates | `tag_wallpaper`, `untag_wallpaper`, `add_category`, `remove_category`, `rename_category`, `delete_category`, `rotation_candidates` |
| `scheduler.rs` | rust | systemd timer management | `install_timer`, `remove_timer`, `update_timer_interval`, `timer_is_active`, `pause`, `resume`, `next_tick` |
| `startup.rs` | rust | Boot hygiene + first-run | `cleanup_stale_tmp`, `first_run_init`, `reconcile_on_startup` |
| `cli.rs` | rust | clap defs + stateless dispatch | `Cli`, `Command`, `StatusFormat`, `dispatch`, `cmd_toggle`, `cmd_next`, `cmd_apply`, `cmd_extract`, `cmd_rotate_tick`, `cmd_status`, `cmd_undo`, `cmd_quit` |

### IPC command wrappers — `commands/`

| Path | Kind | Purpose | Public API (commands) |
|---|---|---|---|
| `commands/window.rs` | rust | Window control | `toggle_window`, `hide_window` |
| `commands/wallpaper.rs` | rust | Browse/preview/apply wallpaper | `list_wallpapers`, `preview_wallpaper`, `apply_wallpaper` |
| `commands/palette.rs` | rust | Palette preview/override/extract | `get_preview_palette`, `override_palette_keys`, `extract_palette` |
| `commands/apply.rs` | rust | Apply + undo | `apply_theme`, `undo_last_apply` |
| `commands/looknfeel.rs` | rust | Look&feel get/set + global | `get_looknfeel`, `set_looknfeel`, `set_global_looknfeel` |
| `commands/categories.rs` | rust | Category commands | `list_categories`, `add_category`, `remove_category`, `tag_wallpaper`, `untag_wallpaper` |
| `commands/rotation.rs` | rust | Rotation commands | `get_rotation`, `set_rotation_interval`, `set_rotation_paused` |
| `commands/status.rs` | rust | Status | `get_status` |

### Templates (`src-tauri/assets/templates/*.tpl`) — 14 files, kind `template`

| Path | Purpose |
|---|---|
| `walker.css.tpl` | Launcher colors (frost/animations verbatim); `selected-text`/`text`/`base`/`border`/`foreground`/`background` |
| `waybar.css.tpl` | Status bar; bg/fg/accent + color0–15 |
| `alacritty.toml.tpl` | Terminal; all colors + cursor + selection (opacity verbatim) |
| `foot.ini.tpl` | Terminal; `*_strip` variants (alpha verbatim) |
| `ghostty.conf.tpl` | Terminal; bg/fg/cursor/selection + color0–15 (opacity verbatim) |
| `kitty.conf.tpl` | Terminal; all color keys (opacity verbatim) |
| `mako.ini.tpl` | Notifications; fg/bg/accent border (layout verbatim) |
| `btop.theme.tpl` | System monitor; bg/fg/accent + ANSI ramp (gradients verbatim) |
| `hyprlock.conf.tpl` | Lock screen; `_rgb` variants (outer=color5_rgb, check=color6_rgb) |
| `swayosd.css.tpl` | OSD; bg/fg/accent border + color3 progress (structure verbatim) |
| `hyprland.conf.tpl` | Theme-scoped decoration/border (gradients=color6/accent/color2_strip; rounding/blur/anim verbatim) |
| `gtk.css.tpl` | GTK; bg/fg + color0–15 |
| `vencord.theme.css.tpl` | Discord; full 16-color ramp + bg/fg |
| `cava-theme.tpl` | Audio viz; bg/accent + gradient from ramp |

### Static assets (`src-tauri/assets/static/*`) — 8 files, kind `asset`

| Path | Purpose |
|---|---|
| `hyprland.lua` | Lua mirror of hyprland.conf (no placeholders) |
| `vscode.json` | Extension id only, no hex |
| `icons.theme` | Icon theme name, no hex |
| `warp.yaml` | Warp terminal (inactive on host) — static v1 |
| `waybar-theme` | Shell var file, no hex |
| `wofi.css` | Wofi (inactive launcher) — static v1 |
| `aether.override.css` | App-specific — static v1 |
| `aether.zed.json` | App-specific — static v1 |

## Frontend (`src/`)

| Path | Kind | Purpose | Public API |
|---|---|---|---|
| `src/main.ts` | ts | Mount App, register `palette-applied`/`apply-error` listeners | — |
| `src/App.svelte` | ts | Root: frosted chrome, tab switch | — |
| `src/app.css` | css | Global frost theme (backdrop-filter blur, EH tokens) | — |
| `src/lib/ipc.ts` | ts | Typed `invoke` wrappers for every command (ARCHITECTURE §7) | one async fn per command |
| `src/lib/stores.ts` | ts | Svelte stores | `previewPalette`, `status`, `categories`, `looknfeel`, `rotation` |
| `src/lib/color.ts` | ts | Hex helpers + contrast badge (display only) | `contrastRatio`, `isDark`, `normalizeHex` |
| `src/components/TitleBar.svelte` | ts | Drag region, min/close, tabs | — |
| `src/components/WallpaperBrowser.svelte` | ts | Category filter + thumbnail grid | — |
| `src/components/WallpaperPreview.svelte` | ts | Large preview + Apply/Undo + contrast badge | — |
| `src/components/PaletteEditor.svelte` | ts | bg/fg/accent + ramp swatches, lock toggles | — |
| `src/components/SwatchPicker.svelte` | ts | Single swatch + color input + lock toggle | — |
| `src/components/LookFeelPanel.svelte` | ts | Sliders -> set_looknfeel | — |
| `src/components/GlobalWarnDialog.svelte` | ts | Confirm for global writes | — |
| `src/components/CategoryManager.svelte` | ts | Category CRUD + tag/untag | — |
| `src/components/RotationPanel.svelte` | ts | Interval/enable/pause | — |
| `src/components/StatusBar.svelte` | ts | Capability badge, active wallpaper, theme name | — |
| `src/components/Toast.svelte` | ts | Surface events | — |

## Integrate (`src-tauri/src/`) — OWNED BY INTEGRATE PHASE ONLY

| Path | Kind | Purpose | Public API |
|---|---|---|---|
| `main.rs` | rust | clap dispatch, Tauri builder, plugin+command+tray wiring, close intercept, SIGUSR1 | `main` |
| `lib.rs` | rust | `pub mod` re-exports for tests + CLI | module tree |
| `tray.rs` | rust | SNI tray menu + handlers | `build_tray`, `build_tray_menu`, `handle_tray_menu_event`, `handle_tray_icon_event` |
| `commands/mod.rs` | rust | Re-export every command for `generate_handler!` | `pub use` of all commands |

## Packaging

| Path | Kind | Purpose | Public API |
|---|---|---|---|
| `packaging/prism.desktop` | packaging | Desktop entry (NoDisplay, Exec=prism toggle) | — |
| `packaging/prism.service` | packaging | Daemon autostart user unit | — |
| `packaging/prism-rotate.service` | packaging | Oneshot `prism rotate-tick` | — |
| `packaging/prism-rotate.timer` | packaging | Rotation schedule (OnUnitActiveSec=1d) | — |
| `packaging/waybar-custom-prism.jsonc` | packaging | waybar `custom/prism` fallback snippet | — |
| `packaging/PKGBUILD` | packaging | Arch build/package | — |
| `packaging/install.sh` | packaging | Manual install + unit enable | — |

## Tests

| Path | Kind | Purpose | Public API |
|---|---|---|---|
| `tests/palette_test.rs` | rust | Contrast math, ramp coverage, locks, serialize roundtrip | — |
| `tests/template_test.rs` | rust | 3 placeholder forms, unknown-key passthrough, EH mappings | — |
| `tests/backup_test.rs` | rust | snapshot/restore/prune-to-10 | — |
| `tests/config_test.rs` | rust | load/save roundtrip, defaults, atomic write | — |
| `tests/integration/apply_dryrun.rs` | rust | Dry-run produces valid colors.toml, no desktop touch | — |
| `tests/fixtures/dark-photo.jpg` | asset | Dark wallpaper fixture | — |
| `tests/fixtures/light-sky.jpg` | asset | Light wallpaper fixture | — |
| `tests/fixtures/monochrome.jpg` | asset | Near-grayscale edge case | — |
| `tests/fixtures/event-horizon.colors.toml` | asset | Known-good palette fixture | — |
</content>
