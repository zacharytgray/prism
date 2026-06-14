# Prism

> ### The last Omarchy theme — and wallpaper manager — you'll ever need.

Because it isn't a theme. Prism turns **any wallpaper** into a complete, contrast-safe Omarchy
theme — foreground, background, and accent all WCAG-checked — and it's the wallpaper browser,
downloader, organizer, and scheduler that feeds it. Set it up once and stop hunting for themes.

For **Omarchy** (Arch Linux + Hyprland). Prism is a Tauri v2 desktop app (Rust backend +
Svelte/TypeScript frontend) plus a matching CLI, shipped as a single binary. It:

1. Browses and cycles wallpapers from **local folders or an online source (Wallhaven, keyless)**,
   and on **Apply** sets the wallpaper *and* recolors the managed Omarchy theme by extracting a
   color palette from it.
2. Lets you manually override the auto-picked background / foreground / accent colors, then
   re-derives the rest of the palette around your locks.
3. For the online source, exposes toggleable **categories** (Mountains, Landscape, City, Night Sky,
   …) biased toward real photography; cycling pulls a fresh random wallpaper from the enabled ones.
4. Optionally **rotates** wallpapers on a schedule (every N days), re-running the recolor flow
   each time.
5. Is a broader **theme editor**: app opacity, rounded corners, window borders, blur, gaps, and
   shadows — all edited visually with sliders.

The recolored look follows the **Event Horizon** theme conventions (frosted glass, walker styling,
animations) — only the color palette changes per wallpaper. The structural CSS, blur, rounding,
and animations are baked into the templates as static text and cannot be altered by a recolor.

---

## How recolor works

Recoloring is a pure, validated, atomic, theme-scoped operation:

1. **Extract.** Prism downscales the wallpaper (128×128, Lanczos3) and runs k-means (k=8) over it
   to find dominant colors.
2. **Anchor + ramp.** Those clusters are mapped to background / foreground / accent anchors
   (separate dark- and light-wallpaper paths), and a full 16-color ANSI ramp is derived from them.
3. **Enforce contrast.** Lightness is nudged in OKLab space until WCAG contrast holds:
   foreground/background ≥ 4.5:1 and accent/background ≥ 3.0:1. **If contrast cannot be met, the
   apply is aborted with zero files written.**
4. **Resolve.** The result becomes a `ResolvedPalette` — 24 `#rrggbb` keys plus Event Horizon's
   `active_border_color` and `active_tab_background`.
5. **Expand templates.** 14 `.tpl` config templates (walker, waybar, alacritty, foot, ghostty,
   kitty, mako, btop, hyprlock, swayosd, hyprland, gtk, vencord, cava) are expanded — each color
   placeholder (`{{ key }}`, `{{ key_strip }}`, `{{ key_rgb }}`) is substituted; 8 static assets
   are copied verbatim. Your look-and-feel sliders are written as a fenced region appended to the
   managed `hyprland.conf`.
6. **Atomic swap + backup.** The complete theme is built in `<slug>.prism-tmp/`, the live managed
   dir is snapshotted to `~/.config/prism/backups/<unix-ms>/`, then `rename`-swapped into place.
7. **Refresh.** Prism runs Omarchy's own `omarchy-theme-refresh` (and `omarchy-theme-bg-set` for
   the wallpaper), so it rides Omarchy upgrades instead of reimplementing the mechanics.

Manual overrides (locking bg/fg/accent in the editor) re-run steps 2–7 from cached clusters with
no disk re-read.

---

## Install

### Prerequisites

Rust 1.95+, Node 22+ / npm, and the WebKitGTK stack: `webkit2gtk-4.1`, `libsoup-3.0`,
`javascriptcoregtk-4.1`. Runtime helpers: ImageMagick, `swaybg`, and a working Omarchy install
(the `omarchy-theme-*` scripts on `PATH` or under `~/.local/share/omarchy/bin`).

### Quick install (recommended)

```sh
./packaging/install.sh
```

This builds the release binary via the **Tauri CLI** (`tauri build --no-bundle`, which also builds
the frontend) — *not* raw `cargo build`, which would leave the webview pointed at the dev URL — and
installs:

- the binary to `~/.local/bin/prism`,
- the systemd **user** units to `~/.config/systemd/user/` (`prism.service`,
  `prism-rotate.service`, `prism-rotate.timer`),
- the desktop entry to `~/.local/share/applications/prism.desktop`,
- the tray/app icon into `~/.local/share/icons/hicolor/…/apps/prism.png`,

then enables and starts the daemon and the rotation timer. Flags: `--no-build`, `--no-enable`,
`--uninstall`.

> **Note on unit names.** The long-lived GUI daemon is `prism.service`. Wallpaper rotation uses
> `prism-rotate.timer` + `prism-rotate.service` (a separate name, per `docs/ARCHITECTURE.md` D7,
> to avoid colliding with the daemon unit).

### Dev run

```sh
npm install
npm run tauri dev      # run the GUI daemon with hot reload
npm run tauri build    # produce a release bundle
```

### Arch package

A `packaging/PKGBUILD` is provided for `makepkg`-based installs (installs system-wide user units
under `/usr/lib/systemd/user`).

### waybar tray

Prism exposes a StatusNotifierItem tray icon, which Omarchy's waybar `tray` module shows
automatically. If you don't run the SNI tray, use the fallback custom module in
`packaging/waybar-custom-prism.jsonc` (polls `prism status --format=waybar`).

---

## Usage

The same binary is both the GUI daemon and a CLI. With no subcommand it launches the GUI
(single-instance: a second bare launch just focuses the existing window). The X button hides the
window to the tray; the process keeps running.

```
prism                       launch GUI daemon (single-instance)
prism toggle                show/hide the window (via the daemon's Unix control socket)
prism next                  next wallpaper (local round-robin, or random from enabled online categories) + recolor + apply
prism apply <IMAGE>         set wallpaper, extract + apply its palette   [--dry-run]
prism extract <IMAGE>       print extracted palette JSON + WCAG validation (no writes) [--dry-run]
prism rotate-tick           systemd-timer entry: rotate only if the interval elapsed
prism status [--format=json|waybar]   print status (JSON default, or a waybar JSON line)
prism undo                  restore the previous managed theme from the latest backup + refresh
prism quit                  stop the daemon (SIGTERM)
```

`--dry-run` on `apply`/`extract` writes the rendered theme to `~/.local/share/prism/dry-run/`
(plus a validation report) and touches nothing live.

### Tray menu

Show/Hide Window · Next Wallpaper · Re-extract Colors · Pause/Resume Rotation · Quit Prism.
Labels reflect live state. Left-clicking the tray icon also toggles the window.

### Keybinding

The installer does not add a Hyprland keybinding. To toggle the window with a shortcut, add to
`~/.config/hypr/bindings.conf` (this repo's host uses `SUPER+SHIFT+T`):

```
bindd = SUPER SHIFT, T, Prism theme, exec, $HOME/.local/bin/prism toggle
```

---

## Configuration

Prism's own config is XDG-correct at `~/.config/prism/config.toml`:

- `managed_theme_slug` (default `"prism"`) — the Omarchy theme dir Prism owns
  (`~/.config/omarchy/themes/prism/`).
- `wallpaper_dirs` — directories scanned for local wallpapers (cached thumbnails are generated
  under `~/.config/prism/thumbnails/` so the grid loads fast).
- `categories` — named sets of *local* wallpaper paths.
- `online` — the Wallhaven source: `enabled` (use it for cycling/rotation) and `categories`
  (each `{ name, query, enabled, light }`; `light` adds a brightness filter). No API key needed.
- `schedule` — `enabled`, `interval_days`, `category_filter`, `last_rotated_at`.
- `color_locks` — manual `colors.toml-key → #rrggbb` overrides applied on every extract.
- `looknfeel` — rounding / opacity / blur / gaps / shadows / borders.
- `last_applied` — idempotency + status checkpoint (not used for undo).

Timestamped backups live at `~/.config/prism/backups/<unix-ms>/` (last 10 retained). Logs roll at
`~/.local/share/prism/prism.log`.

---

## Scope & safety

Prism is designed to be **reversible, scoped, idempotent, and safe**:

- **Theme-scoped.** Every automatic write targets only `~/.config/omarchy/themes/<slug>/`, enforced
  at runtime by a scope guard. Switching to any other Omarchy theme fully restores your desktop.
- **Validated before writing.** WCAG contrast is checked before a single file is written; a failing
  palette aborts the apply with no changes.
- **Atomic.** Applies build a temp dir and `rename`-swap it in; a crash mid-apply never corrupts the
  live theme (stale `*.prism-tmp` dirs are cleaned on next start).
- **Backed up.** Each apply snapshots the prior managed theme; `prism undo` (or the editor's Undo)
  restores the newest backup and refreshes.
- **Never silently global.** Prism does **not** edit `~/.config/hypr/*` or `~/.config/walker/*`
  automatically. The only global path (`set_global_looknfeel` → `~/.config/hypr/looknfeel.conf`)
  requires explicit confirmation and is logged `[GLOBAL-WRITE]`.
- **Degrades gracefully.** If the Omarchy scripts are missing, Prism reports a reduced capability
  instead of crashing.

---

## Uninstall

```sh
./packaging/install.sh --uninstall
```

This stops + disables the units, sends `prism quit`, and removes the binary, units, desktop entry,
and icons. **Your configuration and backups under `~/.config/prism/` are preserved** — delete that
directory manually if you want a clean slate. The managed theme dir
`~/.config/omarchy/themes/prism/` is also left in place; remove it and switch themes in Omarchy to
fully revert.

---

## Architecture

The binding design lives in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), the complete file list
in [`docs/MANIFEST.md`](docs/MANIFEST.md), and ground-truth environment notes in
[`docs/CONTEXT.md`](docs/CONTEXT.md).
