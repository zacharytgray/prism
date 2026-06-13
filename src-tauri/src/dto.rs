//! IPC / CLI wire types (ARCHITECTURE §4.6). These are the only types crossing the Tauri
//! `invoke` boundary and the CLI JSON surface. `From` conversions adapt the internal types.

use serde::{Deserialize, Serialize};

use crate::palette::ResolvedPalette;

/// [`ResolvedPalette`] flattened (24 `#rrggbb` fields) plus two derived booleans.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaletteDto {
    pub background: String,
    pub foreground: String,
    pub accent: String,
    pub cursor: String,
    pub selection_background: String,
    pub selection_foreground: String,
    pub active_border_color: String,
    pub active_tab_background: String,
    pub color0: String,
    pub color1: String,
    pub color2: String,
    pub color3: String,
    pub color4: String,
    pub color5: String,
    pub color6: String,
    pub color7: String,
    pub color8: String,
    pub color9: String,
    pub color10: String,
    pub color11: String,
    pub color12: String,
    pub color13: String,
    pub color14: String,
    pub color15: String,
    /// `fg/bg >= 4.5 && accent/bg >= 3.0`.
    pub contrast_ok: bool,
    pub is_dark: bool,
}

impl From<&ResolvedPalette> for PaletteDto {
    fn from(p: &ResolvedPalette) -> Self {
        // contrast_ok mirrors the WCAG gates used at apply time (fg/bg >= 4.5 && accent/bg >= 3.0).
        let report = crate::palette::validation_report(p);
        let contrast_ok = report.fg_bg_ok && report.accent_bg_ok;

        // is_dark from the background's WCAG relative luminance (< 0.5 => dark). Falls back to
        // `true` (dark) if the background hex somehow fails to parse — the EH base is dark.
        let is_dark = crate::palette::resolved::parse_hex(&p.background)
            .map(|bg| crate::palette::contrast::wcag_luminance(bg) < 0.5)
            .unwrap_or(true);

        PaletteDto {
            background: p.background.clone(),
            foreground: p.foreground.clone(),
            accent: p.accent.clone(),
            cursor: p.cursor.clone(),
            selection_background: p.selection_background.clone(),
            selection_foreground: p.selection_foreground.clone(),
            active_border_color: p.active_border_color.clone(),
            active_tab_background: p.active_tab_background.clone(),
            color0: p.color0.clone(),
            color1: p.color1.clone(),
            color2: p.color2.clone(),
            color3: p.color3.clone(),
            color4: p.color4.clone(),
            color5: p.color5.clone(),
            color6: p.color6.clone(),
            color7: p.color7.clone(),
            color8: p.color8.clone(),
            color9: p.color9.clone(),
            color10: p.color10.clone(),
            color11: p.color11.clone(),
            color12: p.color12.clone(),
            color13: p.color13.clone(),
            color14: p.color14.clone(),
            color15: p.color15.clone(),
            contrast_ok,
            is_dark,
        }
    }
}

/// Mirror of `config::LookNFeel` for the IPC boundary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LookAndFeelDto {
    pub rounding: u32,
    pub active_opacity: f32,
    pub inactive_opacity: f32,
    pub blur_enabled: bool,
    pub blur_size: u32,
    pub blur_passes: u32,
    pub shadow_enabled: bool,
    #[serde(default)]
    pub shadow_range: u32,
    pub gaps_in: u32,
    pub gaps_out: u32,
    pub border_size: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryDto {
    pub name: String,
    pub paths: Vec<String>,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RotationDto {
    pub enabled: bool,
    pub interval_days: u32,
    pub paused: bool,
    pub category_filter: String,
    pub last_rotated_at: Option<String>,
    pub next_tick: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusDto {
    pub active_wallpaper: Option<String>,
    pub managed_theme: String,
    pub capability: String,
    pub rotation: RotationDto,
    pub palette: Option<PaletteDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyResult {
    pub wallpaper_path: Option<String>,
    pub backup_dir: Option<String>,
    pub skipped: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationReport {
    pub fg_bg_ratio: f32,
    pub accent_bg_ratio: f32,
    pub fg_bg_ok: bool,
    pub accent_bg_ok: bool,
    pub all_keys_present: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eh_palette() -> ResolvedPalette {
        let toml = r##"
accent = "#26bbd9"
active_border_color = "#3fc4de"
active_tab_background = "#26bbd9"
cursor = "#fadad1"
foreground = "#fadad1"
background = "#1c1e26"
selection_foreground = "#1c1e26"
selection_background = "#26bbd9"
color0 = "#1c1e26"
color1 = "#e95678"
color2 = "#29d398"
color3 = "#fab795"
color4 = "#26bbd9"
color5 = "#ee64ac"
color6 = "#59e3e3"
color7 = "#fadad1"
color8 = "#6c6f93"
color9 = "#ec6a88"
color10 = "#3fdaa4"
color11 = "#fbc3a7"
color12 = "#3fc4de"
color13 = "#f075b5"
color14 = "#6be4e6"
color15 = "#fadad1"
"##;
        ResolvedPalette::from_colors_toml(toml).unwrap()
    }

    #[test]
    fn palette_dto_copies_all_fields_and_derives_flags() {
        let p = eh_palette();
        let dto = PaletteDto::from(&p);

        // All 24 hex fields copied verbatim.
        assert_eq!(dto.background, p.background);
        assert_eq!(dto.foreground, p.foreground);
        assert_eq!(dto.accent, p.accent);
        assert_eq!(dto.color15, p.color15);

        // Event Horizon is a high-contrast dark theme.
        assert!(dto.contrast_ok, "EH palette should pass contrast gates");
        assert!(dto.is_dark, "EH background is dark");
    }

    #[test]
    fn palette_dto_flags_low_contrast() {
        // fg == bg => contrast fails.
        let mut p = eh_palette();
        p.foreground = p.background.clone();
        let dto = PaletteDto::from(&p);
        assert!(!dto.contrast_ok);
    }

    #[test]
    fn palette_dto_detects_light_background() {
        let mut p = eh_palette();
        p.background = "#f5f5f5".to_string();
        let dto = PaletteDto::from(&p);
        assert!(!dto.is_dark);
    }
}
