//! Lock-aware re-derivation (ARCHITECTURE §5).
//!
//! `background`/`foreground`/`accent` locks re-derive the ramp around them; other keys are
//! applied as post-derivation overrides on the resolved palette (see [`ResolvedPalette::with_overrides`]).

use std::collections::HashMap;

use super::anchors::{relative_luminance, select_anchors};
use super::contrast::enforce_all;
use super::mapping::build_palette;
use super::ramp::derive_ramp;
use super::resolved::parse_hex;
use super::types::{Anchors, OverrideLocks, Palette, WeightedColor};

/// The three anchor keys that, when locked, re-derive the entire ramp around them.
pub const ANCHOR_KEYS: [&str; 3] = ["background", "foreground", "accent"];

/// All recognized non-anchor `colors.toml` keys that may be supplied as post-derivation
/// overrides. Anchor keys are handled separately (they trigger re-derivation).
pub const NON_ANCHOR_KEYS: [&str; 21] = [
    "cursor",
    "selection_background",
    "selection_foreground",
    "active_border_color",
    "active_tab_background",
    "color0",
    "color1",
    "color2",
    "color3",
    "color4",
    "color5",
    "color6",
    "color7",
    "color8",
    "color9",
    "color10",
    "color11",
    "color12",
    "color13",
    "color14",
    "color15",
];

/// Merge hex locks (colors.toml keys -> `#rrggbb`) into anchor [`OverrideLocks`].
///
/// Only the three anchor keys (`background`/`foreground`/`accent`) are parsed here. Unknown
/// keys (not anchor and not a recognized non-anchor key) produce a validation error; valid
/// non-anchor keys are ignored at this stage (they are applied later via `with_overrides`).
/// The `anchors` argument is unused for selection but kept for API symmetry / future hints.
pub fn apply_overrides(
    anchors: &Anchors,
    locks: &HashMap<String, String>,
) -> crate::Result<OverrideLocks> {
    let _ = anchors;
    let mut out = OverrideLocks::default();
    for (key, value) in locks {
        match key.as_str() {
            "background" => out.background = Some(parse_hex(value)?),
            "foreground" => out.foreground = Some(parse_hex(value)?),
            "accent" => out.accent = Some(parse_hex(value)?),
            k if NON_ANCHOR_KEYS.contains(&k) => {
                // Validate the hex now so bad input fails fast, but it is applied later.
                parse_hex(value)?;
            }
            other => {
                return Err(crate::PrismError::Validation(format!(
                    "unknown color lock key `{other}`"
                )))
            }
        }
    }
    Ok(out)
}

/// Derive a full working [`Palette`] from clusters + anchor locks.
///
/// 1. Auto-select anchors from the clusters.
/// 2. Pin any locked anchor values (locked colors are used as-is, bypassing contrast).
/// 3. Re-detect dark/light if the background was overridden.
/// 4. Enforce contrast on the non-locked anchors only.
/// 5. Derive the ANSI ramp + UI extras from the final anchors.
pub fn derive_palette(clusters: &[WeightedColor], locks: &OverrideLocks) -> crate::Result<Palette> {
    let mut anchors = select_anchors(clusters)?;

    if let Some(bg) = locks.background {
        anchors.background = bg;
    }
    if let Some(fg) = locks.foreground {
        anchors.foreground = fg;
    }
    if let Some(ac) = locks.accent {
        anchors.accent = ac;
    }

    // Re-detect dark/light from the (possibly overridden) background.
    if locks.background.is_some() {
        anchors.is_dark = relative_luminance(anchors.background) < 0.18;
    }

    // Build the working palette, carrying locks so enforce_all can skip locked anchors.
    let ramp = derive_ramp(&anchors);
    let mut palette = build_palette(&anchors, ramp, locks);

    // Enforce contrast on non-locked anchors; if fg/accent move, re-derive the ramp + extras.
    let before = (palette.foreground, palette.accent);
    enforce_all(&mut palette)?;
    if palette.foreground != before.0 || palette.accent != before.1 {
        let enforced = Anchors {
            background: palette.background,
            foreground: palette.foreground,
            accent: palette.accent,
            is_dark: anchors.is_dark,
        };
        let ramp = derive_ramp(&enforced);
        palette = build_palette(&enforced, ramp, locks);
    }

    Ok(palette)
}

#[cfg(test)]
mod tests {
    use super::*;
    use palette::Srgb;

    fn wc(r: u8, g: u8, b: u8, w: f32) -> WeightedColor {
        WeightedColor {
            color: Srgb::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0),
            weight: w,
        }
    }

    fn dark_clusters() -> Vec<WeightedColor> {
        vec![
            wc(28, 30, 38, 0.6),
            wc(240, 230, 225, 0.2),
            wc(38, 187, 217, 0.2),
        ]
    }

    #[test]
    fn parses_anchor_locks() {
        let mut m = HashMap::new();
        m.insert("background".into(), "#101010".into());
        m.insert("accent".into(), "#ff00aa".into());
        let a = Anchors {
            background: Srgb::new(0.1, 0.1, 0.1),
            foreground: Srgb::new(0.9, 0.9, 0.9),
            accent: Srgb::new(0.2, 0.7, 0.8),
            is_dark: true,
        };
        let locks = apply_overrides(&a, &m).unwrap();
        assert!(locks.background.is_some());
        assert!(locks.accent.is_some());
        assert!(locks.foreground.is_none());
    }

    #[test]
    fn unknown_key_errors() {
        let mut m = HashMap::new();
        m.insert("bogus".into(), "#000000".into());
        let a = Anchors {
            background: Srgb::new(0.1, 0.1, 0.1),
            foreground: Srgb::new(0.9, 0.9, 0.9),
            accent: Srgb::new(0.2, 0.7, 0.8),
            is_dark: true,
        };
        assert!(apply_overrides(&a, &m).is_err());
    }

    #[test]
    fn locked_background_survives_rederive() {
        let locks = OverrideLocks {
            background: Some(Srgb::new(0.0, 0.0, 0.0)),
            ..Default::default()
        };
        let p = derive_palette(&dark_clusters(), &locks).unwrap();
        assert!(p.background.red < 0.01 && p.background.green < 0.01 && p.background.blue < 0.01);
    }

    #[test]
    fn locked_anchor_bypasses_contrast() {
        // Lock a low-contrast fg; it must be used verbatim (user chose it).
        let locks = OverrideLocks {
            foreground: Some(Srgb::new(30.0 / 255.0, 32.0 / 255.0, 40.0 / 255.0)),
            ..Default::default()
        };
        let p = derive_palette(&dark_clusters(), &locks).unwrap();
        assert!((p.foreground.red - 30.0 / 255.0).abs() < 1e-4);
    }

    #[test]
    fn unlocked_fg_meets_contrast() {
        let p = derive_palette(&dark_clusters(), &OverrideLocks::default()).unwrap();
        let ratio = super::super::contrast::contrast_ratio(p.foreground, p.background);
        assert!(ratio >= 4.5 - 1e-3, "fg/bg ratio {ratio}");
    }

    #[test]
    fn deterministic_rederive() {
        let a = derive_palette(&dark_clusters(), &OverrideLocks::default()).unwrap();
        let b = derive_palette(&dark_clusters(), &OverrideLocks::default()).unwrap();
        assert_eq!(a.resolve(), b.resolve());
    }
}
