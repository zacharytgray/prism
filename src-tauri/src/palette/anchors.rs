//! Anchor selection: clusters -> background / foreground / accent (ARCHITECTURE §5).
//!
//! Dark + light paths; dark threshold weighted WCAG luminance < 0.18. Anchors keep their
//! hue tint (never neutralized to gray) so the theme echoes the wallpaper. Contrast is NOT
//! enforced here — `contrast::enforce_all` runs afterward on the (possibly locked) anchors.

use palette::{IntoColor, Oklab, Oklch, Srgb};

use super::contrast::wcag_luminance;
use super::types::{Anchors, PaletteError, WeightedColor};

/// Weighted-luminance threshold below which a wallpaper is treated as dark.
const DARK_THRESHOLD: f32 = 0.18;

/// WCAG relative luminance of a color (0.0..=1.0). Re-exported convenience wrapper over
/// [`wcag_luminance`] for the public engine surface.
pub fn relative_luminance(color: Srgb<f32>) -> f32 {
    wcag_luminance(color)
}

/// OKLab lightness L* of an sRGB color.
fn oklab_l(c: Srgb<f32>) -> f32 {
    let lab: Oklab<f32> = c.into_linear().into_color();
    lab.l
}

/// OKLch chroma of an sRGB color (colorfulness).
fn oklch_chroma(c: Srgb<f32>) -> f32 {
    let lch: Oklch<f32> = c.into_linear().into_color();
    lch.chroma
}

/// OKLch hue (degrees, 0..360) of an sRGB color.
fn oklch_hue(c: Srgb<f32>) -> f32 {
    let lch: Oklch<f32> = c.into_linear().into_color();
    lch.hue.into_positive_degrees()
}

fn approx_eq(a: Srgb<f32>, b: Srgb<f32>) -> bool {
    (a.red - b.red).abs() < 0.04 && (a.green - b.green).abs() < 0.04 && (a.blue - b.blue).abs() < 0.04
}

/// Build an sRGB color from OKLch components.
fn oklch_to_srgb(lch: Oklch<f32>) -> Srgb<f32> {
    let lin: palette::LinSrgb<f32> = lch.into_color();
    lin.into_encoding()
}

/// Synthesize a foreground from `bg`'s hue at a target L*, lightly desaturated.
fn synthesize_fg(bg: Srgb<f32>, target_l: f32) -> Srgb<f32> {
    let mut lch: Oklch<f32> = bg.into_linear().into_color();
    lch.l = target_l;
    lch.chroma *= 0.15;
    oklch_to_srgb(lch)
}

/// Synthesize an accent ~complementary to `bg` with healthy chroma.
fn synthesize_accent(bg: Srgb<f32>, dark: bool) -> Srgb<f32> {
    let mut lch: Oklch<f32> = bg.into_linear().into_color();
    lch.hue = lch.hue + 180.0;
    lch.chroma = 0.18;
    lch.l = if dark { 0.65 } else { 0.45 };
    oklch_to_srgb(lch)
}

/// Decide whether the wallpaper is "dark": weighted mean WCAG luminance below threshold.
pub fn detect_dark(clusters: &[WeightedColor]) -> bool {
    let total_w: f32 = clusters.iter().map(|c| c.weight).sum();
    if total_w <= 0.0 {
        return true;
    }
    let avg: f32 = clusters
        .iter()
        .map(|c| relative_luminance(c.color) * c.weight)
        .sum::<f32>()
        / total_w;
    avg < DARK_THRESHOLD
}

/// Choose bg/fg/accent anchors from weighted clusters (dark and light wallpapers).
pub fn select_anchors(clusters: &[WeightedColor]) -> crate::Result<Anchors> {
    if clusters.is_empty() {
        return Err(PaletteError::EmptyClusters.into());
    }
    let is_dark = detect_dark(clusters);
    let (background, foreground, accent) = if is_dark {
        pick_dark(clusters)?
    } else {
        pick_light(clusters)?
    };
    Ok(Anchors {
        background,
        foreground,
        accent,
        is_dark,
    })
}

/// Pick the accent: the most colorful cluster that is neither bg nor fg, breaking ties toward
/// hues away from the background's hue. Falls back to a synthesized complementary accent.
fn pick_accent(
    clusters: &[WeightedColor],
    bg: Srgb<f32>,
    fg: Srgb<f32>,
    dark: bool,
) -> Srgb<f32> {
    let bg_hue = oklch_hue(bg);
    let scored = clusters
        .iter()
        .filter(|wc| !approx_eq(wc.color, bg) && !approx_eq(wc.color, fg))
        .map(|wc| {
            let chroma = oklch_chroma(wc.color);
            // Reward chroma; gently reward hue separation from the background.
            let hue_sep = {
                let d = (oklch_hue(wc.color) - bg_hue).rem_euclid(360.0);
                let d = if d > 180.0 { 360.0 - d } else { d };
                d / 180.0
            };
            (wc.color, chroma * (1.0 + 0.25 * hue_sep))
        })
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap());

    match scored {
        // Require a minimally colorful accent; otherwise synthesize one.
        Some((c, score)) if score > 0.02 => c,
        _ => synthesize_accent(bg, dark),
    }
}

fn pick_dark(clusters: &[WeightedColor]) -> crate::Result<(Srgb<f32>, Srgb<f32>, Srgb<f32>)> {
    // bg: heaviest cluster with L* < 0.45, else the darkest overall.
    let bg = clusters
        .iter()
        .filter(|wc| oklab_l(wc.color) < 0.45)
        .max_by(|a, b| a.weight.partial_cmp(&b.weight).unwrap())
        .or_else(|| {
            clusters
                .iter()
                .min_by(|a, b| oklab_l(a.color).partial_cmp(&oklab_l(b.color)).unwrap())
        })
        .ok_or(PaletteError::EmptyClusters)?
        .color;

    // fg: heaviest cluster with L* > 0.70, else synthesize a near-white from bg's hue.
    let fg = clusters
        .iter()
        .filter(|wc| oklab_l(wc.color) > 0.70)
        .max_by(|a, b| a.weight.partial_cmp(&b.weight).unwrap())
        .map(|wc| wc.color)
        .unwrap_or_else(|| synthesize_fg(bg, 0.92));

    let accent = pick_accent(clusters, bg, fg, true);
    Ok((bg, fg, accent))
}

fn pick_light(clusters: &[WeightedColor]) -> crate::Result<(Srgb<f32>, Srgb<f32>, Srgb<f32>)> {
    // bg: heaviest cluster with L* > 0.75, else the lightest overall.
    let bg = clusters
        .iter()
        .filter(|wc| oklab_l(wc.color) > 0.75)
        .max_by(|a, b| a.weight.partial_cmp(&b.weight).unwrap())
        .or_else(|| {
            clusters
                .iter()
                .max_by(|a, b| oklab_l(a.color).partial_cmp(&oklab_l(b.color)).unwrap())
        })
        .ok_or(PaletteError::EmptyClusters)?
        .color;

    // fg: heaviest cluster with L* < 0.35, else synthesize a near-black from bg's hue.
    let fg = clusters
        .iter()
        .filter(|wc| oklab_l(wc.color) < 0.35)
        .max_by(|a, b| a.weight.partial_cmp(&b.weight).unwrap())
        .map(|wc| wc.color)
        .unwrap_or_else(|| synthesize_fg(bg, 0.20));

    let accent = pick_accent(clusters, bg, fg, false);
    Ok((bg, fg, accent))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wc(r: u8, g: u8, b: u8, w: f32) -> WeightedColor {
        WeightedColor {
            color: Srgb::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0),
            weight: w,
        }
    }

    #[test]
    fn detects_dark_wallpaper() {
        let clusters = vec![
            wc(28, 30, 38, 0.6),
            wc(40, 44, 60, 0.25),
            wc(38, 187, 217, 0.15),
        ];
        assert!(detect_dark(&clusters));
        let a = select_anchors(&clusters).unwrap();
        assert!(a.is_dark);
        // bg should be dark, fg should be lighter than bg.
        assert!(oklab_l(a.background) < 0.45);
    }

    #[test]
    fn detects_light_wallpaper() {
        let clusters = vec![
            wc(238, 240, 245, 0.65),
            wc(200, 210, 225, 0.2),
            wc(30, 80, 160, 0.15),
        ];
        assert!(!detect_dark(&clusters));
        let a = select_anchors(&clusters).unwrap();
        assert!(!a.is_dark);
        assert!(oklab_l(a.background) > 0.75);
    }

    #[test]
    fn accent_is_the_colorful_cluster() {
        let clusters = vec![
            wc(28, 30, 38, 0.7),  // dark bg
            wc(240, 230, 225, 0.2), // near-white fg
            wc(220, 40, 120, 0.1),  // vivid magenta -> accent
        ];
        let a = select_anchors(&clusters).unwrap();
        assert!(oklch_chroma(a.accent) > 0.05, "accent not colorful");
        // Accent should be the magenta-ish cluster.
        assert!(a.accent.red > 0.5 && a.accent.blue > 0.2);
    }

    #[test]
    fn synthesizes_fg_when_no_light_cluster_dark() {
        let clusters = vec![wc(20, 22, 30, 0.8), wc(35, 38, 50, 0.2)];
        let a = select_anchors(&clusters).unwrap();
        // synthesized fg must be much lighter than bg
        assert!(oklab_l(a.foreground) > oklab_l(a.background) + 0.4);
    }

    #[test]
    fn empty_clusters_error() {
        assert!(select_anchors(&[]).is_err());
    }

    #[test]
    fn monochrome_still_produces_distinct_anchors() {
        // Near-grayscale image: anchors must still differ in lightness.
        let clusters = vec![
            wc(30, 30, 30, 0.5),
            wc(120, 120, 120, 0.3),
            wc(210, 210, 210, 0.2),
        ];
        let a = select_anchors(&clusters).unwrap();
        assert!((oklab_l(a.foreground) - oklab_l(a.background)).abs() > 0.2);
    }
}
