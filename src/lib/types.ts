// TS mirror of the Rust DTOs in src-tauri/src/dto.rs (ARCHITECTURE §4.6).
// Keep field names byte-for-byte in sync with the Rust structs.

/** Top-level navigation sections (left sidebar). */
export type Section = "wallpaper" | "colors" | "looknfeel" | "rotation" | "sources";

export interface PaletteDto {
  background: string;
  foreground: string;
  accent: string;
  cursor: string;
  selection_background: string;
  selection_foreground: string;
  active_border_color: string;
  active_tab_background: string;
  color0: string;
  color1: string;
  color2: string;
  color3: string;
  color4: string;
  color5: string;
  color6: string;
  color7: string;
  color8: string;
  color9: string;
  color10: string;
  color11: string;
  color12: string;
  color13: string;
  color14: string;
  color15: string;
  contrast_ok: boolean;
  is_dark: boolean;
}

export interface LookAndFeelDto {
  rounding: number;
  active_opacity: number;
  inactive_opacity: number;
  blur_enabled: boolean;
  blur_size: number;
  blur_passes: number;
  shadow_enabled: boolean;
  shadow_range: number;
  gaps_in: number;
  gaps_out: number;
  border_size: number;
}

export interface CategoryDto {
  name: string;
  paths: string[];
  count: number;
}

export interface RotationDto {
  enabled: boolean;
  interval_days: number;
  paused: boolean;
  category_filter: string;
  last_rotated_at: string | null;
  next_tick: string | null;
}

export interface StatusDto {
  active_wallpaper: string | null;
  managed_theme: string;
  capability: string;
  rotation: RotationDto;
  palette: PaletteDto | null;
}

export interface ApplyResult {
  wallpaper_path: string | null;
  backup_dir: string | null;
  skipped: boolean;
  dry_run: boolean;
}

export interface OnlineCategory {
  name: string;
  query: string;
  enabled: boolean;
  light: boolean;
}

export interface WallhavenResult {
  id: string;
  url: string;
  thumb: string;
  resolution: string;
  ext: string;
}

export interface ValidationReport {
  fg_bg_ratio: number;
  accent_bg_ratio: number;
  fg_bg_ok: boolean;
  accent_bg_ok: boolean;
  all_keys_present: boolean;
}
