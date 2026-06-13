# Prism — build context brief (READ FIRST)

Prism is a wallpaper-driven dynamic theming app + visual theme editor for **Omarchy**
(Arch Linux + Hyprland desktop). Working title "Universal Theme"; codename **Prism**.
Project root: `~/Code/Github/prism`. Host machine: `friday` (Omarchy 3.8.2, Hyprland 0.55+).

## What the user wants
A tray app + visual editor that:
1. Browses/cycles wallpapers in a preview, and on **Apply** sets the wallpaper AND recolors the
   *currently selected theme* by extracting a color palette from that wallpaper.
2. Lets the user manually override the auto-picked main/accent colors if they're bad.
3. Persists selectable **categories** of wallpapers.
4. Optionally **rotates** wallpapers on a schedule (every X days), re-running the recolor flow
   after each change.
5. Is a broader **theme editor**: app opacity, rounded corners, window borders, blur, gaps,
   shadows — edited visually. The wallpaper picker lives inside this editor.
The recolored look must follow the **Event Horizon** theme conventions: frosted glass, the same
walker menu styling, animations — only the *color palette* changes per wallpaper.

## LOCKED ARCHITECTURE (do not relitigate)
- **Tauri v2 app** — Rust backend + web frontend (TypeScript + Vite). Native build confirmed
  (webkit2gtk-4.1, libsoup-3.0, javascriptcoregtk-4.1 all present). Binary/app/codename: `prism`.
- **System tray** via Tauri's tray-icon (StatusNotifierItem) — waybar's `tray` module displays it.
  ALSO ship a CLI (`prism <subcommand>`) so it can drive a waybar `custom/` module as a fallback
  (precedent: the user's `custom/friday` module). CLI subcommands at minimum:
  `toggle` (show/hide window), `next` (next wallpaper + recolor), `apply <img>`, `extract <img>`,
  `rotate-tick` (used by the systemd timer), `status`.
- **The app owns a template set derived from the Event Horizon theme.** Event Horizon is currently
  HAND-BAKED (literal hex in every app file, NO `{{ }}` placeholders). We convert its app configs
  into `.tpl` templates where every color becomes an Omarchy placeholder, keeping all structural
  CSS (frost, animations, rounding) verbatim. On recolor, Prism's Rust backend expands these
  templates with the extracted palette and writes the results into a **dedicated managed theme dir**
  `~/.config/omarchy/themes/<managed-slug>/`, then runs `omarchy-theme-refresh`.
  This keeps everything **theme-scoped and reversible** — Prism NEVER edits global config silently.
- **Palette engine (the core)**: Rust. Extract dominant colors from a wallpaper (median-cut or
  k-means over a downscaled image — use a pure-Rust crate like `image` + `color_thief`/`kmeans_colors`),
  then map to anchors (background/foreground/accent) and a full 16-color ANSI ramp, ENFORCING WCAG
  contrast (fg/bg >= 4.5:1, accent/bg >= 3.0:1) by adjusting lightness in a perceptual space
  (OKLab/HSL). Support dark and light wallpapers. Allow manual override of main(bg/fg) + accent,
  re-deriving the ramp around the override.

## OMARCHY THEMING MODEL (ground truth — verified on this machine)
- A theme is a directory: user themes in `~/.config/omarchy/themes/<slug>/`, stock (read-only) in
  `~/.local/share/omarchy/themes/`. Slug = lowercased, dashes for spaces.
- **`colors.toml` is the single source of truth.** Required keys (all `#rrggbb`):
  `accent cursor foreground background selection_foreground selection_background color0..color15`
  (0-7 normal ANSI, 8-15 bright). Event Horizon also defines extras: `active_border_color`,
  `active_tab_background`.
- **Template engine**: `omarchy-theme-set-templates` reads `colors.toml` and expands `*.tpl` files
  from `~/.config/omarchy/themed/` (user) then `$OMARCHY_PATH/default/themed/` (built-in, at
  `~/.local/share/omarchy/default/themed/`). Placeholders:
  - `{{ key }}` -> `#7aa2f7`
  - `{{ key_strip }}` -> `7aa2f7` (no `#`; foot, hyprland borders, keyboard.rgb)
  - `{{ key_rgb }}` -> `122,162,247` (decimal; chromium)
  IMPORTANT: the engine only fills a template if the theme does NOT already ship that file (a
  hand-authored file in the theme dir WINS). The 17 templated targets: alacritty, foot, kitty,
  ghostty, waybar.css, walker.css, mako.ini, btop.theme, hyprlock.conf, swayosd.css,
  chromium.theme, helix.toml, hyprland.conf, gum.env.conf, obsidian.css, keyboard.rgb,
  share-picker css.
- **`omarchy-theme-set <Name>`** (script at `~/.local/share/omarchy/bin/`): slugifies, copies
  stock+user theme files into `~/.config/omarchy/current/next-theme/`, runs theme-set-templates,
  atomic-swaps into `~/.config/omarchy/current/theme/`, writes `current/theme.name`, sets wallpaper
  via `omarchy-theme-bg-next`, then restarts waybar/swayosd/terminal/hyprctl/btop/mako/etc. and
  sets app themes (foot/gnome/browser/vscode/obsidian/keyboard). Honors env
  `OMARCHY_THEME_SKIP_BACKGROUND=1`.
- **`omarchy-theme-refresh`**: re-runs `omarchy-theme-set "$(cat current/theme.name)"` with
  background skipped — i.e. regenerate current theme from its files/templates. This is how Prism
  applies a recolor: write the managed theme's `colors.toml` + expanded files, then refresh.
- **Wallpaper**: `~/.config/omarchy/current/background` is a symlink to the active image.
  `omarchy-theme-bg-set <path>` repoints it and relaunches `swaybg -i <link> -m fill`.
  `omarchy-theme-bg-next` cycles through `current/theme/backgrounds/` + `~/.config/omarchy/backgrounds/<theme>/`.
  Backend wallpaper backend is `swaybg` (no swww/hyprpaper). Default wide res 3440x1440 (DP-1).
- **Look & feel** (rounding/blur/opacity/gaps/shadows/borders): theme-scoped via
  `~/.config/omarchy/themes/<slug>/hyprland.conf` (sourced AFTER global hypr config, so it can
  override `decoration {}`, `general {}`, `group {}`). Vocabulary: `decoration { rounding,
  active_opacity, inactive_opacity, blur { enabled size passes } shadow {...} }`,
  `general { col.active_border col.inactive_border gaps_in gaps_out border_size }`. Border colors
  use `rgb(<hex-no-#>)` / `rgba(<8hex>)`. THIS is where the editor's opacity/rounding/border/blur
  sliders write. Global baseline lives in `~/.config/hypr/looknfeel.conf` — only touch if the user
  asks for a cross-theme persistent change, and FLAG it.
- **Walker** (launcher) styling: COLORS are theme-scoped (generated `walker.css` /
  `@define-color`s, imported by the walker theme). LAYOUT/shape is GLOBAL — active walker theme at
  `~/.config/walker/themes/<name>/` (`layout.xml` + `style.css`), selected by
  `~/.config/walker/config.toml` `theme = "..."`. This machine uses a custom `omarchy-frost`
  walker theme whose `style.css` `@import`s `current/theme/walker.css` and sets transparency +
  rounding; actual blur is a Hyprland `layerrule = blur on, match:namespace walker`. So the frost
  follows theme switches already. Prism should treat walker frost as EXISTING global setup; only
  offer to (re)install it as an explicit, flagged action.

## EVENT HORIZON REFERENCE (the look to preserve)
Path: `~/.config/omarchy/themes/event-horizon/`. Palette (`colors.toml`):
`accent=#26bbd9 bg=#1c1e26 fg=#fadad1`, ANSI ramp present, plus `active_border_color=#3fc4de`,
`active_tab_background=#26bbd9`, `selection_background=#26bbd9`, `selection_foreground=#1c1e26`,
`cursor=#fadad1`. App files to templatize (replace literal hex with `{{ key }}`): `walker.css`
(frosted, animated `child:selected` etc.), `waybar.css`, `alacritty.toml`, `foot.ini`,
`ghostty.conf`, `kitty.conf`, `mako.ini`, `btop.theme`, `hyprlock.conf`, `swayosd.css`,
`hyprland.conf`, `hyprland.lua`, `gtk.css`, `cava-theme`, plus app-specific
(`vscode.json`, `chromium.theme`, `neovim.lua`, `vencord.theme.css`, `warp.yaml`, `aether.*`,
`icons.theme`). Keep `backgrounds/`, `preview*.png`, `README.md`, `.git/` out of the template set.
Map each literal hex to the matching `colors.toml` key; colors with no key become new derived keys.

## ENVIRONMENT FACTS
- Tools present: `magick`/`convert` (ImageMagick), `swaybg`, `grim`, `slurp`, `waybar`, `hyprctl`,
  `jq`, `curl`, `notify-send`, `systemctl`, `npm`, `node v26`, `cargo`/`rustc 1.95`, `python3`.
  ABSENT: matugen, pywal, swww, hyprpaper, pnpm, bun, go, gtk4(dev only via webkit). Use npm.
- `$OMARCHY_PATH` = `~/.local/share/omarchy` (stock source — READ ONLY, never write there).
- Displays: `DP-1` (3440x1440 ultrawide, primary), `HDMI-A-1` (portrait, rotated). Capture DP-1.
- waybar runs a `tray` module inside `group/tray-expander` (modules-right) -> SNI tray works.
- Apps launched under uwsm: omarchy uses `setsid uwsm-app -- <cmd>` for swaybg. Prism's own
  process launching should follow Hyprland/uwsm norms where relevant.
- Reusable reference scripts (study, don't depend on at runtime) live in the omarchy-theme-creator
  skill at `~/.claude/skills/omarchy-theme-creator/` — `scripts/` (scaffold-theme, gen-wallpaper,
  palette-check, apply-and-shoot) and `references/` (color-theory, looknfeel, theme-anatomy,
  wallpapers). The WCAG contrast formula is in `scripts/palette-check.sh`.

## DESIGN PRINCIPLES / MAINTENANCE CONSTRAINTS
- **Reversible & scoped**: all automatic changes go into the managed theme dir. Switching to any
  other Omarchy theme must fully restore. Never silently edit `~/.config/hypr/*` or
  `~/.config/walker/*` — those are "outside-theme"; the editor may offer them but must label them
  persistent/global and require explicit opt-in.
- **Idempotent**: re-applying the same wallpaper yields the same theme. Writes are atomic
  (write temp + rename) where corruption would break the desktop.
- **Safe**: validate generated `colors.toml` (contrast) before applying; keep a backup of the
  previous managed `colors.toml` to allow undo. Don't break if omarchy scripts are missing —
  degrade gracefully.
- **Config/state**: Prism's own config (categories, wallpaper dirs, schedule interval, manual
  color locks, managed-theme slug) in `~/.config/prism/config.toml`; XDG-correct. State that must
  survive restarts is persisted; nothing critical lives only in memory.
- **Self-contained & maintainable**: prefer the existing omarchy CLI scripts for the mechanics
  (bg-set, theme-refresh) over reimplementing them, so Prism rides omarchy upgrades.
