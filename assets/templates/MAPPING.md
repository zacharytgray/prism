# Prism Template Mapping

This document records how every literal hex color in the Event Horizon source files maps to
Omarchy `colors.toml` placeholder keys. For each templated file, every hex value is listed,
the key it maps to, the placeholder form used, and any derivation notes.

Event Horizon `colors.toml` palette (ground truth):

| Key | Value |
|---|---|
| `background` | `#1c1e26` |
| `foreground` | `#fadad1` |
| `accent` | `#26bbd9` |
| `cursor` | `#fadad1` |
| `selection_foreground` | `#1c1e26` |
| `selection_background` | `#26bbd9` |
| `active_border_color` | `#3fc4de` |
| `active_tab_background` | `#26bbd9` |
| `color0` | `#1c1e26` |
| `color1` | `#e95678` |
| `color2` | `#29d398` |
| `color3` | `#fab795` |
| `color4` | `#26bbd9` |
| `color5` | `#ee64ac` |
| `color6` | `#59e3e3` |
| `color7` | `#fadad1` |
| `color8` | `#6c6f93` |
| `color9` | `#ec6a88` |
| `color10` | `#3fdaa4` |
| `color11` | `#fbc3a7` |
| `color12` | `#3fc4de` |
| `color13` | `#f075b5` |
| `color14` | `#6be4e6` |
| `color15` | `#fadad1` |

---

## walker.css.tpl

Target output: `walker.css`

| Literal hex | `colors.toml` key | Placeholder used | Notes |
|---|---|---|---|
| `#26bbd9` | `accent` | `{{ accent }}` | `@define-color selected-text` and `@define-color border` |
| `#fadad1` | `foreground` | `{{ foreground }}` | `@define-color text` and `@define-color foreground` |
| `#1c1e26` | `background` | `{{ background }}` | `@define-color base` and `@define-color background` |

All structural CSS (transitions, cubic-bezier, border-radius, transform, alpha()) is verbatim.

---

## waybar.css.tpl

Target output: `waybar.css`

| Literal hex | `colors.toml` key | Placeholder used | Notes |
|---|---|---|---|
| `#1c1e26` | `background` | `{{ background }}` | `@define-color background` and `base00` |
| `#fadad1` | `foreground` | `{{ foreground }}` | `@define-color foreground` and `base07` |
| `#26bbd9` | `accent` | `{{ accent }}` | `@define-color accent` |
| `#1c1e26` | `color0` | `{{ color0 }}` | `base00` |
| `#e95678` | `color1` | `{{ color1 }}` | `base01` |
| `#29d398` | `color2` | `{{ color2 }}` | `base02` |
| `#fab795` | `color3` | `{{ color3 }}` | `base03` |
| `#26bbd9` | `color4` | `{{ color4 }}` | `base04` |
| `#ee64ac` | `color5` | `{{ color5 }}` | `base05` |
| `#59e3e3` | `color6` | `{{ color6 }}` | `base06` |
| `#fadad1` | `color7` | `{{ color7 }}` | `base07` |
| `#6c6f93` | `color8` | `{{ color8 }}` | `base08` |
| `#ec6a88` | `color9` | `{{ color9 }}` | `base09` |
| `#3fdaa4` | `color10` | `{{ color10 }}` | `base0A` |
| `#fbc3a7` | `color11` | `{{ color11 }}` | `base0B` |
| `#3fc4de` | `color12` | `{{ color12 }}` | `base0C` |
| `#f075b5` | `color13` | `{{ color13 }}` | `base0D` |
| `#6be4e6` | `color14` | `{{ color14 }}` | `base0E` |

Note: `base0F` (color15) was absent in the original EH waybar.css; omitted.

---

## alacritty.toml.tpl

Target output: `alacritty.toml`

| Literal hex | `colors.toml` key | Placeholder used | Notes |
|---|---|---|---|
| `#1c1e26` | `background` | `{{ background }}` | `[colors.primary] background` |
| `#fadad1` | `foreground` | `{{ foreground }}` | `[colors.primary] foreground` |
| `#1c1e26` | `color0` | `{{ color0 }}` | `[colors.normal] black` |
| `#e95678` | `color1` | `{{ color1 }}` | `[colors.normal] red` |
| `#29d398` | `color2` | `{{ color2 }}` | `[colors.normal] green` |
| `#fab795` | `color3` | `{{ color3 }}` | `[colors.normal] yellow` |
| `#26bbd9` | `color4` | `{{ color4 }}` | `[colors.normal] blue` |
| `#ee64ac` | `color5` | `{{ color5 }}` | `[colors.normal] magenta` |
| `#59e3e3` | `color6` | `{{ color6 }}` | `[colors.normal] cyan` |
| `#fadad1` | `color7` | `{{ color7 }}` | `[colors.normal] white` |
| `#6c6f93` | `color8` | `{{ color8 }}` | `[colors.bright] black` |
| `#ec6a88` | `color9` | `{{ color9 }}` | `[colors.bright] red` |
| `#3fdaa4` | `color10` | `{{ color10 }}` | `[colors.bright] green` |
| `#fbc3a7` | `color11` | `{{ color11 }}` | `[colors.bright] yellow` |
| `#3fc4de` | `color12` | `{{ color12 }}` | `[colors.bright] blue` |
| `#f075b5` | `color13` | `{{ color13 }}` | `[colors.bright] magenta` |
| `#6be4e6` | `color14` | `{{ color14 }}` | `[colors.bright] cyan` |
| `#fadad1` | `color15` | `{{ color15 }}` | `[colors.bright] white` |
| `#1c1e26` | `background` | `{{ background }}` | `[colors.cursor] text` |
| `#fadad1` | `cursor` | `{{ cursor }}` | `[colors.cursor] cursor` |

`[window] opacity = 0.45` and `transparent_background_colors = true` are verbatim (structural).

---

## foot.ini.tpl

Target output: `foot.ini`

Uses `_strip` variants (no `#` prefix) as required by foot's config format.

| Literal hex | `colors.toml` key | Placeholder used | Notes |
|---|---|---|---|
| `fadad1` | `foreground` | `{{ foreground_strip }}` | `foreground` |
| `1c1e26` | `background` | `{{ background_strip }}` | `background` |
| `1c1e26` | `background` | `{{ background_strip }}` | `cursor` fg part |
| `fadad1` | `cursor` | `{{ cursor_strip }}` | `cursor` bg part |
| `1c1e26` | `color0` | `{{ color0_strip }}` | `regular0` |
| `e95678` | `color1` | `{{ color1_strip }}` | `regular1` |
| `29d398` | `color2` | `{{ color2_strip }}` | `regular2` |
| `fab795` | `color3` | `{{ color3_strip }}` | `regular3` |
| `26bbd9` | `color4` | `{{ color4_strip }}` | `regular4` |
| `ee64ac` | `color5` | `{{ color5_strip }}` | `regular5` |
| `59e3e3` | `color6` | `{{ color6_strip }}` | `regular6` |
| `fadad1` | `color7` | `{{ color7_strip }}` | `regular7` |
| `6c6f93` | `color8` | `{{ color8_strip }}` | `bright0` |
| `ec6a88` | `color9` | `{{ color9_strip }}` | `bright1` |
| `3fdaa4` | `color10` | `{{ color10_strip }}` | `bright2` |
| `fbc3a7` | `color11` | `{{ color11_strip }}` | `bright3` |
| `3fc4de` | `color12` | `{{ color12_strip }}` | `bright4` |
| `f075b5` | `color13` | `{{ color13_strip }}` | `bright5` |
| `6be4e6` | `color14` | `{{ color14_strip }}` | `bright6` |
| `fadad1` | `color15` | `{{ color15_strip }}` | `bright7` |

`alpha = 0.45` and `alpha-mode = all` are verbatim (structural).

---

## ghostty.conf.tpl

Target output: `ghostty.conf`

| Literal hex | `colors.toml` key | Placeholder used | Notes |
|---|---|---|---|
| `#1c1e26` | `background` | `{{ background }}` | `background` |
| `#fadad1` | `foreground` | `{{ foreground }}` | `foreground` |
| `#1c1e26` | `color0` | `{{ color0 }}` | `palette = 0` |
| `#e95678` | `color1` | `{{ color1 }}` | `palette = 1` |
| `#29d398` | `color2` | `{{ color2 }}` | `palette = 2` |
| `#fab795` | `color3` | `{{ color3 }}` | `palette = 3` |
| `#26bbd9` | `color4` | `{{ color4 }}` | `palette = 4` |
| `#ee64ac` | `color5` | `{{ color5 }}` | `palette = 5` |
| `#59e3e3` | `color6` | `{{ color6 }}` | `palette = 6` |
| `#fadad1` | `color7` | `{{ color7 }}` | `palette = 7` |
| `#6c6f93` | `color8` | `{{ color8 }}` | `palette = 8` |
| `#ec6a88` | `color9` | `{{ color9 }}` | `palette = 9` |
| `#3fdaa4` | `color10` | `{{ color10 }}` | `palette = 10` |
| `#fbc3a7` | `color11` | `{{ color11 }}` | `palette = 11` |
| `#3fc4de` | `color12` | `{{ color12 }}` | `palette = 12` |
| `#f075b5` | `color13` | `{{ color13 }}` | `palette = 13` |
| `#6be4e6` | `color14` | `{{ color14 }}` | `palette = 14` |
| `#fadad1` | `color15` | `{{ color15 }}` | `palette = 15` |

`background-opacity = 0.45` is verbatim (structural).

---

## kitty.conf.tpl

Target output: `kitty.conf`

| Literal hex | `colors.toml` key | Placeholder used | Notes |
|---|---|---|---|
| `#1c1e26` | `background` | `{{ background }}` | `background` |
| `#fadad1` | `foreground` | `{{ foreground }}` | `foreground` |
| `#1c1e26` | `color0` | `{{ color0 }}` | `color0` |
| `#6c6f93` | `color8` | `{{ color8 }}` | `color8` |
| `#e95678` | `color1` | `{{ color1 }}` | `color1` |
| `#ec6a88` | `color9` | `{{ color9 }}` | `color9` |
| `#29d398` | `color2` | `{{ color2 }}` | `color2` |
| `#3fdaa4` | `color10` | `{{ color10 }}` | `color10` |
| `#fab795` | `color3` | `{{ color3 }}` | `color3` |
| `#fbc3a7` | `color11` | `{{ color11 }}` | `color11` |
| `#26bbd9` | `color4` | `{{ color4 }}` | `color4` |
| `#3fc4de` | `color12` | `{{ color12 }}` | `color12` |
| `#ee64ac` | `color5` | `{{ color5 }}` | `color5` |
| `#f075b5` | `color13` | `{{ color13 }}` | `color13` |
| `#59e3e3` | `color6` | `{{ color6 }}` | `color6` |
| `#6be4e6` | `color14` | `{{ color14 }}` | `color14` |
| `#fadad1` | `color7` | `{{ color7 }}` | `color7` |
| `#fadad1` | `color15` | `{{ color15 }}` | `color15` |

`background_opacity 0.45` is verbatim (structural).

---

## mako.ini.tpl

Target output: `mako.ini`

| Literal hex | `colors.toml` key | Placeholder used | Notes |
|---|---|---|---|
| `#fadad1` | `foreground` | `{{ foreground }}` | `text-color` |
| `#ee64ac` | `accent` | `{{ accent }}` | `border-color` — **derived mapping**: EH used `color5` (#ee64ac = magenta) but design-theme-templating.md §1.3 explicitly maps this to `{{ accent }}` so every new palette uses its accent as border |
| `#1c1e26` | `background` | `{{ background }}` | `background-color` |

All layout/style values (width, height, padding, border-size, border-radius, font, anchor, etc.) are verbatim.

---

## btop.theme.tpl

Target output: `btop.theme`

| Literal hex | `colors.toml` key | Placeholder used | Notes |
|---|---|---|---|
| `#1c1e26` | `background` | `{{ background }}` | `main_bg` |
| `#fadad1` | `foreground` | `{{ foreground }}` | `main_fg` |
| `#ee64ac` | `color5` | `{{ color5 }}` | `title` — EH used magenta slot; preserved as color5 (design doc §1.3 "preserves magenta slot") |
| `#26bbd9` | `accent` | `{{ accent }}` | `hi_fg` |
| `#6c6f93` | `color8` | `{{ color8 }}` | `selected_bg`, `inactive_fg`, `div_line` |
| `#1c1e26` | `background` | `{{ background }}` | `selected_fg` |
| `#fab795` | `color3` | `{{ color3 }}` | `proc_misc`, `temp_start`, `cached_start`, `used_start`, `upload_start` |
| `#26bbd9` | `accent` | `{{ accent }}` | `cpu_box`, `free_start`, `cpu_mid`, `available_end`, `download_mid` |
| `#29d398` | `color2` | `{{ color2 }}` | `mem_box`, `cpu_end`, `available_start`, `download_end` |
| `#59e3e3` | `color6` | `{{ color6 }}` | `net_box`, `cpu_start`, `free_mid`, `download_start` |
| `#ee64ac` | `color5` | `{{ color5 }}` | `proc_box`, `used_end`, `upload_end` |
| `#e95678` | `color1` | `{{ color1 }}` | `temp_mid` |
| `#ec6a88` | `color9` | `{{ color9 }}` | `temp_end`, `cached_end`, `used_mid`, `upload_mid` |
| `#6be4e6` | `color14` | `{{ color14 }}` | `free_end` |
| `#f075b5` | `color13` | `{{ color13 }}` | `cached_mid` |
| `#3fdaa4` | `color10` | `{{ color10 }}` | `available_mid` |

---

## hyprlock.conf.tpl

Target output: `hyprlock.conf`

Uses `_rgb` variants (decimal r,g,b) as required by hyprlock's `rgba()` syntax.

| Literal value | `colors.toml` key | Placeholder used | Notes |
|---|---|---|---|
| `rgba(28, 30, 38, 1)` | `background` | `rgba({{ background_rgb }}, 1)` | `$color` |
| `rgba(28, 30, 38, 0.66)` | `background` | `rgba({{ background_rgb }}, 0.66)` | `$inner_color` — alpha 0.66 is structural |
| `rgba(238, 100, 172, 1)` | `color5` | `rgba({{ color5_rgb }}, 1)` | `$outer_color` — EH used magenta (color5); design doc §1.3 |
| `rgba(250, 218, 209, 1)` | `foreground` | `rgba({{ foreground_rgb }}, 1)` | `$font_color` |
| `rgba(250, 218, 209, 0.7)` | `foreground` | `rgba({{ foreground_rgb }}, 0.7)` | `$placeholder_color` — alpha 0.7 is structural |
| `rgba(89, 227, 227, 1)` | `color6` | `rgba({{ color6_rgb }}, 1)` | `$check_color` — EH used cyan (color6); design doc §1.3 |

---

## swayosd.css.tpl

Target output: `swayosd.css`

| Literal hex | `colors.toml` key | Placeholder used | Notes |
|---|---|---|---|
| `#1c1e26` | `background` | `{{ background }}` | `@define-color background-color` |
| `#26bbd9` | `accent` | `{{ accent }}` | `@define-color border-color` |
| `#fadad1` | `foreground` | `{{ foreground }}` | `@define-color label` and `@define-color image` |
| `#fab795` | `color3` | `{{ color3 }}` | `@define-color progress` — design doc §1.3: "swayosd @progress -> color3 (yellow slot)" |

All structural CSS (border-radius, border-width, padding, box-shadow, background-clip) is verbatim.

---

## hyprland.conf.tpl

Target output: `hyprland.conf`

Uses `_strip` variants (no `#`) as required by Hyprland's `rgb()` / `rgba()` syntax.

| Literal value | `colors.toml` key | Placeholder used | Notes |
|---|---|---|---|
| `rgb(59e3e3)` | `color6` | `rgb({{ color6_strip }})` | active border gradient color 1 & 2 (repeated) |
| `rgb(26bbd9)` | `accent` | `rgb({{ accent_strip }})` | active border gradient color 3 & 4 (repeated) |
| `rgb(29d398)` | `color2` | `rgb({{ color2_strip }})` | active border gradient color 5 & 6 (repeated) |
| `rgba(59e3e355)` | `color6` | `rgba({{ color6_strip }}55)` | inactive border — alpha literal `55` (33%) preserved as structural |

All `decoration {}`, `animations {}`, blur, shadow, rounding, gaps, bezier curves, animation speeds are verbatim.

---

## gtk.css.tpl

Target output: `gtk.css`

| Literal hex | `colors.toml` key | Placeholder used | Notes |
|---|---|---|---|
| `#1c1e26` | `background` | `{{ background }}` | `@define-color background` |
| `#fadad1` | `foreground` | `{{ foreground }}` | `@define-color foreground` |
| `#1c1e26` | `color0` | `{{ color0 }}` | `@define-color black` |
| `#e95678` | `color1` | `{{ color1 }}` | `@define-color red` |
| `#29d398` | `color2` | `{{ color2 }}` | `@define-color green` |
| `#fab795` | `color3` | `{{ color3 }}` | `@define-color yellow` |
| `#26bbd9` | `color4` | `{{ color4 }}` | `@define-color blue` |
| `#ee64ac` | `color5` | `{{ color5 }}` | `@define-color magenta` |
| `#59e3e3` | `color6` | `{{ color6 }}` | `@define-color cyan` |
| `#fadad1` | `color7` | `{{ color7 }}` | `@define-color white` |
| `#6c6f93` | `color8` | `{{ color8 }}` | `@define-color bright_black` |
| `#ec6a88` | `color9` | `{{ color9 }}` | `@define-color bright_red` |
| `#3fdaa4` | `color10` | `{{ color10 }}` | `@define-color bright_green` |
| `#fbc3a7` | `color11` | `{{ color11 }}` | `@define-color bright_yellow` |
| `#3fc4de` | `color12` | `{{ color12 }}` | `@define-color bright_blue` |
| `#f075b5` | `color13` | `{{ color13 }}` | `@define-color bright_magenta` |
| `#6be4e6` | `color14` | `{{ color14 }}` | `@define-color bright_cyan` |
| `#fadad1` | `color15` | `{{ color15 }}` | `@define-color bright_white` |

All downstream `@define-color` rules that reference named colors via `@blue`, `@red`, etc. are verbatim (they resolve to the palette-keyed values at CSS parse time).

---

## vencord.theme.css.tpl

Target output: `vencord.theme.css`

| Literal hex | `colors.toml` key | Placeholder used | Notes |
|---|---|---|---|
| `#1c1e26` | `color0` / `background` | `{{ color0 }}` | `--color00` |
| `#e95678` | `color1` | `{{ color1 }}` | `--color01` |
| `#29d398` | `color2` | `{{ color2 }}` | `--color02` |
| `#fab795` | `color3` | `{{ color3 }}` | `--color03` |
| `#26bbd9` | `color4` | `{{ color4 }}` | `--color04` |
| `#ee64ac` | `color5` | `{{ color5 }}` | `--color05` |
| `#3fdaa4` | `color10` | `{{ color10 }}` | `--color06`, `--color10`, `--color14` (EH used color10 for all three) |
| `#fadad1` | `color7` | `{{ color7 }}` | `--color07` |
| `#6c6f93` | `color8` | `{{ color8 }}` | `--color08` |
| `#ec6a88` | `color9` | `{{ color9 }}` | `--color09` |
| `#fbc3a7` | `color11` | `{{ color11 }}` | `--color11` |
| `#3fc4de` | `color12` | `{{ color12 }}` | `--color12` |
| `#f075b5` | `color13` | `{{ color13 }}` | `--color13` |
| `#fadad1` | `color15` | `{{ color15 }}` | `--color15` |
| `#1c1e26` | `background` | `{{ background }}` | `--eh-1` |
| `#6c6f93` | `color8` | `{{ color8 }}` | `--eh-4` |
| `#59e3e3` | `color6` | `{{ color6 }}` | username color literal |

**Derived keys (no direct colors.toml mapping) — kept as static hex literals:**

| Literal hex | Derived key name | Value | How to compute |
|---|---|---|---|
| `#16161c` | `eh_surface_0` | Darker than background | background with L reduced ~8% in OKLab |
| `#232530` | `eh_surface_2` | Mid surface | background with L raised ~5% in OKLab |
| `#2e303e` | `eh_surface_3` | Upper mid surface | background with L raised ~12% in OKLab |

These three values are left as static literals in v1 because they are EH-specific tonal surface
variants that don't correspond to any standard palette key and would require new placeholder keys
(`{{ eh_surface_0 }}` etc.) outside the Omarchy spec. They remain as literal hex in the template,
meaning vencord surface backgrounds will always be EH-brand colors regardless of palette recolor.
This is acceptable for v1 since vencord is an optional add-on and the primary colors (`--color00`
through `--color15`, `background`, `color8`) DO change with the palette.

---

## cava-theme.tpl

Target output: `cava-theme`

| Literal hex | `colors.toml` key | Placeholder used | Notes |
|---|---|---|---|
| `#0b0f1a` | — | `{{ background }}` | EH background was a custom very-dark variant; mapped to `background` for recolor (design doc §1.3) |
| `#3aa0ff` | `accent` | `{{ accent }}` | EH used a blue not in the palette; design doc §1.3 maps cava foreground to accent |
| gradient_color_1..6 | `accent`/`color4`/`color5`/`color13`/`color9`/`color3` | `{{ accent }}`/`{{ color4 }}`/`{{ color5 }}`/`{{ color13 }}`/`{{ color9 }}`/`{{ color3 }}` | EH used custom gradient values; remapped to ramp colors for palette-aware gradient |

**Note on cava background:** EH's `#0b0f1a` is darker than the theme background. Mapped to `{{ background }}` for simplicity; the terminal opacity on cava is handled by the terminal container, not cava itself.

All `[general]`, `[input]`, `[output]`, `[smoothing]`, `[eq]` sections are verbatim.

---

## Static Assets (no template expansion)

These files are copied byte-for-byte to the managed theme dir on every apply. They contain no
`{{ }}` placeholders.

| File | Reason for static treatment |
|---|---|
| `hyprland.lua` | Lua mirror of hyprland.conf; structural config, colors are EH-brand; omarchy reads this only if the Hyprland Lua plugin is active |
| `vscode.json` | Extension id only (`mcagampan.dark-horizon`), no hex |
| `icons.theme` | Icon theme name (`Yaru-magenta`), no hex |
| `warp.yaml` | Warp terminal inactive on host; static EH palette for v1 |
| `waybar-theme` | Shell variable file referencing waybar theme name; no palette hex |
| `wofi.css` | Wofi not the active launcher; static EH colors for v1 |
| `aether.override.css` | App-specific Aether GTK override; static EH palette for v1 |
| `aether.zed.json` | Zed editor theme; static EH palette for v1 |

---

## Colors That Did Not Map Cleanly

The following literal hex values appear in EH source files and required non-obvious mapping
decisions or were left as static literals:

| Hex | File | Context | Decision | Rationale |
|---|---|---|---|---|
| `#ee64ac` | `mako.ini` `border-color` | Notification border | `{{ accent }}` | design-theme-templating.md §1.3: override original magenta; accent drives border |
| `#0b0f1a` | `cava-theme` `background` | Cava background | `{{ background }}` | Custom very-dark; closest palette key is background |
| `#3aa0ff` | `cava-theme` `foreground` | Cava bar color | `{{ accent }}` | design-theme-templating.md §1.3: cava foreground -> accent |
| `#16161c` | `vencord.theme.css` `--eh-0` | Darkest surface | Static literal | No palette key; derived by darkening background ~8% OKLab L |
| `#232530` | `vencord.theme.css` `--eh-2` | Mid surface | Static literal | No palette key; derived by lightening background ~5% OKLab L |
| `#2e303e` | `vencord.theme.css` `--eh-3` | Upper mid surface | Static literal | No palette key; derived by lightening background ~12% OKLab L |
| `rgba(59e3e355)` alpha | `hyprland.conf` `$inactiveBorderColor` | Inactive border alpha | `rgba({{ color6_strip }}55)` with literal `55` | Alpha `55` (33% opacity) is structural EH design choice; hex only changes |
| `rgba(..., 0.66)` alpha | `hyprlock.conf` `$inner_color` | Lock screen inner | `rgba({{ background_rgb }}, 0.66)` with literal `0.66` | Alpha is structural |
| `rgba(..., 0.7)` alpha | `hyprlock.conf` `$placeholder_color` | Lock screen placeholder | `rgba({{ foreground_rgb }}, 0.7)` with literal `0.7` | Alpha is structural |
