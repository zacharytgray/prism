//! Pure-Rust palette engine (ARCHITECTURE §5). No Tauri/serde-wire types except
//! [`ResolvedPalette`]. Public entry points for extraction, re-derivation, and validation.
//!
//! Pipeline: image -> [`extract_clusters`] -> [`override_::apply_overrides`] (parse anchor
//! locks) -> [`override_::derive_palette`] (anchors + ramp + contrast) -> [`Palette::resolve`]
//! -> [`ResolvedPalette::with_overrides`] (non-anchor post-overrides) -> validated palette.

pub mod anchors;
pub mod contrast;
pub mod extract;
pub mod mapping;
pub mod override_;
pub mod ramp;
pub mod resolved;
pub mod types;

pub use resolved::ResolvedPalette;
pub use types::{Anchors, OverrideLocks, Palette, PaletteError, WeightedColor};

use std::collections::HashMap;
use std::path::Path;

use crate::dto::ValidationReport;

/// Full pipeline: image on disk -> [`ResolvedPalette`]. Locks come from `config.color_locks`.
pub fn extract_palette(image: &Path, locks: &HashMap<String, String>) -> crate::Result<ResolvedPalette> {
    let clusters = extract::extract_clusters(image)?;
    rederive_palette(&clusters, locks)
}

/// Re-derive from cached clusters (no disk I/O) when only locks/overrides change.
///
/// Anchor locks (`background`/`foreground`/`accent`) re-shape the ramp; any other recognized
/// `colors.toml` key is applied as a post-derivation override. The result is validated for
/// WCAG contrast + key/hex completeness before being returned.
pub fn rederive_palette(
    clusters: &[WeightedColor],
    locks: &HashMap<String, String>,
) -> crate::Result<ResolvedPalette> {
    // 1. Auto-select anchors (needed for apply_overrides' API + as a derivation base).
    let anchors = anchors::select_anchors(clusters)?;
    // 2. Parse + validate the anchor locks (errors on unknown keys / bad hex).
    let anchor_locks = override_::apply_overrides(&anchors, locks)?;
    // 3. Derive the full working palette around the (possibly locked) anchors.
    let palette = override_::derive_palette(clusters, &anchor_locks)?;
    // 4. Resolve to hex, then layer any non-anchor post-derivation overrides.
    let resolved = palette.resolve().with_overrides(locks);
    // 5. Validate before handing back. Lock-aware: a locked anchor bypasses contrast enforcement
    //    (step 3 honors the user's pinned color verbatim), so its contrast must not hard-fail here
    //    — otherwise a pinned low-contrast accent would abort every extract/preview/apply.
    validate_resolved_with_locks(&resolved, locks)?;
    Ok(resolved)
}

/// Extract just the quantizer clusters (for caching). Used by extract + override flows.
pub fn extract_clusters(image: &Path) -> crate::Result<Vec<WeightedColor>> {
    extract::extract_clusters(image)
}

/// Validate a resolved palette: all 24 keys present + valid hex, and the two WCAG contrast
/// constraints (fg/bg >= 4.5, accent/bg >= 3.0).
///
/// Strict form (no locks) — every contrast shortfall is fatal. Kept for callers/tests that derive
/// fully-automatic palettes; production paths that honor user locks use
/// [`validate_resolved_with_locks`].
pub fn validate_resolved(p: &ResolvedPalette) -> crate::Result<()> {
    validate_resolved_with_locks(p, &HashMap::new())
}

/// Lock-aware validation. Missing/invalid keys are always fatal. A contrast shortfall on an anchor
/// the user has **locked** (`foreground`/`accent` present in `locks`) is downgraded to non-fatal:
/// the user pinned that exact color, [`contrast::enforce_all`] deliberately left it untouched, and
/// the UI's contrast badge already surfaces the low ratio — so aborting here would wrongly block
/// every extract/preview/apply. A shortfall on an *unlocked* anchor stays fatal (it would mean the
/// derivation engine emitted an out-of-spec color). Locking the background doesn't relax anything:
/// fg/accent are still enforced against it.
pub fn validate_resolved_with_locks(
    p: &ResolvedPalette,
    locks: &HashMap<String, String>,
) -> crate::Result<()> {
    let report = validation_report(p);
    if !report.all_keys_present {
        return Err(crate::PrismError::Validation(
            "one or more colors.toml keys are missing or not valid #rrggbb".into(),
        ));
    }
    if !report.fg_bg_ok && !locks.contains_key("foreground") {
        return Err(crate::PrismError::Validation(format!(
            "foreground/background contrast {:.2} < 4.5",
            report.fg_bg_ratio
        )));
    }
    if !report.accent_bg_ok && !locks.contains_key("accent") {
        return Err(crate::PrismError::Validation(format!(
            "accent/background contrast {:.2} < 3.0",
            report.accent_bg_ratio
        )));
    }
    Ok(())
}

/// Produce a non-fatal contrast/keys report for the dry-run + UI badge.
pub fn validation_report(p: &ResolvedPalette) -> ValidationReport {
    let bg = resolved::parse_hex(&p.background).ok();
    let fg = resolved::parse_hex(&p.foreground).ok();
    let accent = resolved::parse_hex(&p.accent).ok();

    // All keys present + valid hex.
    let all_keys_present = resolved::KEYS
        .iter()
        .all(|k| p.get(k).and_then(|v| resolved::parse_hex(v).ok()).is_some());

    let (fg_bg_ratio, fg_bg_ok) = match (fg, bg) {
        (Some(f), Some(b)) => {
            let r = contrast::contrast_ratio(f, b);
            (r, r >= contrast::FG_BG_MIN)
        }
        _ => (0.0, false),
    };
    let (accent_bg_ratio, accent_bg_ok) = match (accent, bg) {
        (Some(a), Some(b)) => {
            let r = contrast::contrast_ratio(a, b);
            (r, r >= contrast::ACCENT_BG_MIN)
        }
        _ => (0.0, false),
    };

    ValidationReport {
        fg_bg_ratio,
        accent_bg_ratio,
        fg_bg_ok,
        accent_bg_ok,
        all_keys_present,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn write_img(name: &str, gradient_dark: bool) -> std::path::PathBuf {
        // A two-tone image: a dominant base + a vivid accent stripe, so anchor selection has
        // real structure to work with.
        let (base, accent) = if gradient_dark {
            ([24u8, 26, 34], [220u8, 60, 120])
        } else {
            ([238u8, 240, 246], [30u8, 90, 170])
        };
        let mut img = image::RgbImage::new(96, 96);
        for (x, _y, px) in img.enumerate_pixels_mut() {
            *px = if x < 76 { image::Rgb(base) } else { image::Rgb(accent) };
        }
        let dir = std::env::temp_dir().join(format!("prism-engine-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn dark_image_yields_valid_dark_palette() {
        let p = write_img("dark.png", true);
        let resolved = extract_palette(&p, &HashMap::new()).unwrap();
        validate_resolved(&resolved).unwrap();
        let rep = validation_report(&resolved);
        assert!(rep.fg_bg_ok && rep.accent_bg_ok && rep.all_keys_present);
    }

    fn write_mono(name: &str) -> std::path::PathBuf {
        // Near-grayscale gradient: forces the synthesized-accent path (no colorful cluster).
        let mut img = image::RgbImage::new(96, 96);
        for (x, _y, px) in img.enumerate_pixels_mut() {
            let v = (16 + (x as u32 * 2).min(220)) as u8;
            *px = image::Rgb([v, v, v]);
        }
        let dir = std::env::temp_dir().join(format!("prism-engine-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn monochrome_image_synthesizes_valid_palette() {
        let p = write_mono("mono.png");
        let resolved = extract_palette(&p, &HashMap::new()).unwrap();
        // Even with no colorful cluster, contrast + keys must hold (synthesized accent).
        validate_resolved(&resolved).unwrap();
    }

    #[test]
    fn light_image_yields_valid_palette() {
        let p = write_img("light.png", false);
        let resolved = extract_palette(&p, &HashMap::new()).unwrap();
        validate_resolved(&resolved).unwrap();
    }

    #[test]
    fn deterministic_full_pipeline() {
        let p = write_img("det.png", true);
        let a = extract_palette(&p, &HashMap::new()).unwrap();
        let b = extract_palette(&p, &HashMap::new()).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn anchor_lock_respected_and_still_valid() {
        let p = write_img("lock.png", true);
        let clusters = extract_clusters(&p).unwrap();
        let mut locks = HashMap::new();
        locks.insert("background".to_string(), "#0a0a12".to_string());
        locks.insert("accent".to_string(), "#ffaa00".to_string());
        let resolved = rederive_palette(&clusters, &locks).unwrap();
        assert_eq!(resolved.background, "#0a0a12");
        assert_eq!(resolved.accent, "#ffaa00");
        // selection_background mirrors accent in mapping -> equals the locked accent.
        assert_eq!(resolved.selection_background, "#ffaa00");
        validate_resolved(&resolved).unwrap();
    }

    #[test]
    fn non_anchor_override_applied() {
        let p = write_img("nonanchor.png", true);
        let clusters = extract_clusters(&p).unwrap();
        let mut locks = HashMap::new();
        locks.insert("cursor".to_string(), "#abcdef".to_string());
        let resolved = rederive_palette(&clusters, &locks).unwrap();
        assert_eq!(resolved.cursor, "#abcdef");
    }

    #[test]
    fn unknown_lock_key_rejected() {
        let p = write_img("badkey.png", true);
        let clusters = extract_clusters(&p).unwrap();
        let mut locks = HashMap::new();
        locks.insert("totally_bogus".to_string(), "#000000".to_string());
        assert!(rederive_palette(&clusters, &locks).is_err());
    }

    #[test]
    fn validate_rejects_low_contrast() {
        // Hand-craft a palette where fg == bg (zero contrast).
        let toml = r##"
accent = "#26bbd9"
active_border_color = "#3fc4de"
active_tab_background = "#26bbd9"
cursor = "#1c1e26"
foreground = "#1c1e26"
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
        let p = ResolvedPalette::from_colors_toml(toml).unwrap();
        assert!(validate_resolved(&p).is_err());
    }

    #[test]
    fn locked_anchor_downgrades_contrast_failure() {
        // A user-pinned accent that's too low-contrast against the background must NOT abort the
        // pipeline (regression: a locked `#e968a4` accent on a dark bg yielded 2.94 < 3.0 and the
        // hard validation aborted every preview/apply). With the accent locked it should pass; a
        // matching strict (unlocked) validation should still reject it.
        let toml = r##"
accent = "#e968a4"
active_border_color = "#ee7fb3"
active_tab_background = "#e968a4"
cursor = "#e8e8ea"
foreground = "#e8e8ea"
background = "#4a4a4a"
selection_foreground = "#4a4a4a"
selection_background = "#e968a4"
color0 = "#4a4a4a"
color1 = "#e95678"
color2 = "#29d398"
color3 = "#fab795"
color4 = "#26bbd9"
color5 = "#ee64ac"
color6 = "#59e3e3"
color7 = "#e8e8ea"
color8 = "#6c6f93"
color9 = "#ec6a88"
color10 = "#3fdaa4"
color11 = "#fbc3a7"
color12 = "#3fc4de"
color13 = "#f075b5"
color14 = "#6be4e6"
color15 = "#e8e8ea"
"##;
        let p = ResolvedPalette::from_colors_toml(toml).unwrap();
        // Sanity: this accent genuinely fails the strict contrast gate.
        assert!(
            !validation_report(&p).accent_bg_ok,
            "test fixture must have a sub-3.0 accent/bg ratio"
        );
        assert!(validate_resolved(&p).is_err());

        let mut locks = HashMap::new();
        locks.insert("accent".to_string(), "#e968a4".to_string());
        // Locked accent → the contrast shortfall is non-fatal.
        validate_resolved_with_locks(&p, &locks).unwrap();

        // But a different unlocked anchor failure (foreground) is still fatal even with accent locked.
        let fg_fail = ResolvedPalette {
            foreground: p.background.clone(),
            ..p.clone()
        };
        assert!(validate_resolved_with_locks(&fg_fail, &locks).is_err());
    }

    #[test]
    fn event_horizon_seed_validates() {
        // The shipped seed palette must pass validation (regression guard for the defaults).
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
        let p = ResolvedPalette::from_colors_toml(toml).unwrap();
        validate_resolved(&p).unwrap();
    }
}
