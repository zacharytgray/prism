//! WCAG contrast ratio + OKLab lightness enforcement (ARCHITECTURE §5).
//!
//! Targets: fg/bg >= 4.5:1, accent/bg >= 3.0:1. Enforcement nudges lightness in OKLab
//! (perceptually uniform L* axis) via a directional search, preserving hue and chroma.

use palette::{IntoColor, Oklab, Srgb};

use super::types::PaletteError;

/// WCAG AA threshold for body-text foreground against background.
pub const FG_BG_MIN: f32 = 4.5;
/// WCAG minimum for large-text / UI accent against background.
pub const ACCENT_BG_MIN: f32 = 3.0;

const MAX_CONTRAST_ITER: u32 = 48;

/// WCAG relative luminance (0.0..=1.0) of a single gamma-encoded sRGB color
/// (WCAG 2.1 §1.4.3 / the sRGB linearization curve).
pub fn wcag_luminance(color: Srgb<f32>) -> f32 {
    fn lin(v: f32) -> f32 {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * lin(color.red) + 0.7152 * lin(color.green) + 0.0722 * lin(color.blue)
}

/// WCAG contrast ratio between two colors (1.0..=21.0).
pub fn contrast_ratio(a: Srgb<f32>, b: Srgb<f32>) -> f32 {
    let la = wcag_luminance(a);
    let lb = wcag_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Safety margin (in ratio units) the enforcement search must clear ABOVE the hard threshold.
///
/// Enforcement runs in continuous f32 sRGB, but the palette is shipped as 8-bit `#rrggbb` and
/// `validation_report` recomputes the ratio from that quantized hex. A search that converges to
/// *exactly* the threshold (the minimal-change boundary) routinely drops just under 3.0 after
/// rounding — e.g. 2.998, which the validator rejects with "3.00 < 3.0" and aborts the apply.
/// Requiring the QUANTIZED color to clear `min + MARGIN` makes the shipped palette reliably pass.
const QUANTIZE_MARGIN: f32 = 0.05;

/// Round an sRGB color to the 8-bit grid actually shipped in `#rrggbb` (mirrors
/// `resolved::enc_channel` + `parse_hex`), so contrast checks reflect the final colors.
fn quantize8(c: Srgb<f32>) -> Srgb<f32> {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() / 255.0;
    Srgb::new(q(c.red), q(c.green), q(c.blue))
}

/// True when `c`, once quantized to 8-bit and measured against the quantized `bg`, clears
/// `min_ratio` with the quantization safety margin. This is the predicate the search must satisfy.
fn clears(c: Srgb<f32>, bg: Srgb<f32>, min_ratio: f32) -> bool {
    contrast_ratio(quantize8(c), quantize8(bg)) >= min_ratio + QUANTIZE_MARGIN
}

/// Build an sRGB color from OKLab components.
fn oklab_to_srgb(lab: Oklab<f32>) -> Srgb<f32> {
    let lin: palette::LinSrgb<f32> = lab.into_color();
    lin.into_encoding()
}

/// Decompose an sRGB color into OKLab.
fn srgb_to_oklab(c: Srgb<f32>) -> Oklab<f32> {
    c.into_linear().into_color()
}

/// Adjust `fg` lightness in OKLab until it meets `min_ratio` against `bg`.
///
/// The search direction is chosen automatically: it tries to move L* away from `bg`'s
/// luminance (toward whichever of black/white is further from `bg`). It performs a
/// monotone scan plus binary refinement and returns the closest color that satisfies the
/// threshold. Errors only if even pure black/white against `bg` cannot reach `min_ratio`
/// (i.e. the background luminance itself makes the target unreachable).
pub fn enforce_contrast(fg: Srgb<f32>, bg: Srgb<f32>, min_ratio: f32) -> crate::Result<Srgb<f32>> {
    if clears(fg, bg, min_ratio) {
        return Ok(fg);
    }

    let bg_lum = wcag_luminance(bg);
    // Move toward the extreme (L*=0 or L*=1) that yields more contrast against bg.
    let lighten = bg_lum < 0.5;

    let lab = srgb_to_oklab(fg);
    let start_l = lab.l;
    let target_l = if lighten { 1.0_f32 } else { 0.0_f32 };

    // Verify the extreme is even capable of clearing the threshold; if not, this bg simply
    // cannot host this requirement (e.g. mid-gray bg with a 4.5 demand).
    let extreme = oklab_to_srgb(Oklab {
        l: target_l,
        a: lab.a,
        b: lab.b,
    });
    if !clears(extreme, bg, min_ratio) {
        // Fall back: also try the opposite extreme (pure desaturated) before giving up.
        let other = if lighten { 0.0 } else { 1.0 };
        let other_c = oklab_to_srgb(Oklab {
            l: other,
            a: lab.a,
            b: lab.b,
        });
        if clears(other_c, bg, min_ratio) {
            return Ok(binary_search_l(lab, other, start_l, bg, min_ratio));
        }
        return Err(PaletteError::ContrastUnconvergeable(MAX_CONTRAST_ITER).into());
    }

    Ok(binary_search_l(lab, target_l, start_l, bg, min_ratio))
}

/// Binary-search the L* value (between `start_l` and `bound_l`) closest to `start_l` that
/// still clears the threshold. Assumes `bound_l` clears it and contrast is monotone in L*
/// along that direction.
fn binary_search_l(
    base: Oklab<f32>,
    bound_l: f32,
    start_l: f32,
    bg: Srgb<f32>,
    min_ratio: f32,
) -> Srgb<f32> {
    let mut lo = start_l; // does NOT satisfy
    let mut hi = bound_l; // DOES satisfy
    let mut best = oklab_to_srgb(Oklab {
        l: bound_l,
        a: base.a,
        b: base.b,
    });

    for _ in 0..MAX_CONTRAST_ITER {
        let mid = 0.5 * (lo + hi);
        let cand = oklab_to_srgb(Oklab {
            l: mid,
            a: base.a,
            b: base.b,
        });
        if clears(cand, bg, min_ratio) {
            best = cand;
            hi = mid; // tighten toward start (minimal change)
        } else {
            lo = mid;
        }
        if (hi - lo).abs() < 0.0005 {
            break;
        }
    }
    best
}

/// Enforce all contrast constraints across a working palette in place.
///
/// `foreground` is pushed to >= [`FG_BG_MIN`] against `background`; `accent` to
/// >= [`ACCENT_BG_MIN`]. The ANSI ramp's foreground-bearing slots (color7/color15) and the
/// derived UI colors that mirror fg/accent are NOT touched here — they are produced from the
/// already-enforced anchors during ramp/mapping. Locked anchors must be skipped by the caller.
pub fn enforce_all(palette: &mut super::types::Palette) -> crate::Result<()> {
    if palette.locks.foreground.is_none() {
        palette.foreground = enforce_contrast(palette.foreground, palette.background, FG_BG_MIN)?;
    }
    if palette.locks.accent.is_none() {
        palette.accent = enforce_contrast(palette.accent, palette.background, ACCENT_BG_MIN)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(r: u8, g: u8, b: u8) -> Srgb<f32> {
        Srgb::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
    }

    #[test]
    fn black_white_is_21() {
        let r = contrast_ratio(s(0, 0, 0), s(255, 255, 255));
        assert!((r - 21.0).abs() < 0.05, "black/white ratio was {r}");
    }

    #[test]
    fn same_color_is_one() {
        assert!((contrast_ratio(s(40, 40, 60), s(40, 40, 60)) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn enforce_lifts_low_contrast_fg_on_dark_bg() {
        let bg = s(28, 30, 38); // #1c1e26
        let fg = s(40, 42, 50); // barely-visible dark gray
        assert!(contrast_ratio(fg, bg) < FG_BG_MIN);
        let fixed = enforce_contrast(fg, bg, FG_BG_MIN).unwrap();
        assert!(
            contrast_ratio(fixed, bg) >= FG_BG_MIN - 1e-3,
            "got {}",
            contrast_ratio(fixed, bg)
        );
    }

    #[test]
    fn enforce_darkens_low_contrast_fg_on_light_bg() {
        let bg = s(240, 244, 250);
        let fg = s(200, 205, 210);
        assert!(contrast_ratio(fg, bg) < FG_BG_MIN);
        let fixed = enforce_contrast(fg, bg, FG_BG_MIN).unwrap();
        assert!(contrast_ratio(fixed, bg) >= FG_BG_MIN - 1e-3);
        // Should have moved darker, not lighter.
        assert!(wcag_luminance(fixed) < wcag_luminance(fg));
    }

    #[test]
    fn already_passing_is_unchanged() {
        let bg = s(28, 30, 38);
        let fg = s(250, 218, 209); // #fadad1, high contrast
        let out = enforce_contrast(fg, bg, FG_BG_MIN).unwrap();
        assert_eq!(out, fg);
    }

    #[test]
    fn accent_threshold_is_lower() {
        let bg = s(28, 30, 38);
        let accent = s(38, 187, 217); // #26bbd9
        let out = enforce_contrast(accent, bg, ACCENT_BG_MIN).unwrap();
        assert!(contrast_ratio(out, bg) >= ACCENT_BG_MIN - 1e-3);
    }

    /// Regression: the SHIPPED (8-bit quantized) color must clear the threshold, not just the
    /// continuous f32 color. Previously the search converged to ~3.000 in float, which rounded
    /// down to 2.99 in `#rrggbb` and made `validate_resolved` abort ("accent/background 3.00 < 3.0").
    #[test]
    fn enforced_accent_clears_threshold_after_8bit_quantization() {
        // Sweep many near-boundary accents against several dark backgrounds; every enforced
        // result must clear ACCENT_BG_MIN once quantized to the shipped 8-bit grid.
        let bgs = [s(15, 16, 18), s(28, 30, 38), s(10, 12, 20), s(33, 33, 40)];
        for bg in bgs {
            for r in (40u16..120).step_by(7) {
                for g in (40u16..120).step_by(11) {
                    let accent = s(r as u8, g as u8, (r + 8) as u8);
                    let out = enforce_contrast(accent, bg, ACCENT_BG_MIN).unwrap();
                    let ratio_q = contrast_ratio(quantize8(out), quantize8(bg));
                    assert!(
                        ratio_q >= ACCENT_BG_MIN,
                        "quantized accent/bg {ratio_q:.4} < {ACCENT_BG_MIN} (bg={bg:?})"
                    );
                }
            }
        }
    }
}
