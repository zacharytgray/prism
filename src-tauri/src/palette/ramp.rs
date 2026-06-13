//! 16-color ANSI ramp derivation (ARCHITECTURE §5: tint pull 0.25, hue cap ±30°).
//!
//! The ramp is *tinted toward the palette*, not extracted from the image — extraction cannot
//! guarantee ANSI hue identity (red must read as red). Each canonical hue is pulled a capped
//! amount toward the accent hue; lightness/chroma follow the dark/light theme convention.

use palette::{IntoColor, Oklab, OklabHue, Oklch, Srgb};

use super::types::Anchors;

const TINT_WEIGHT: f32 = 0.25;
const MAX_PULL_DEG: f32 = 30.0;

/// Canonical OKLch hues (degrees) for ANSI slots 1..=6. Slots 0/7 derive from bg/fg.
const BASE_HUES: [f32; 7] = [
    f32::NAN, // 0: from bg
    25.0,     // 1: red
    145.0,    // 2: green
    85.0,     // 3: yellow
    265.0,    // 4: blue
    320.0,    // 5: magenta
    195.0,    // 6: cyan
];

fn oklch_to_srgb(lch: Oklch<f32>) -> Srgb<f32> {
    let lin: palette::LinSrgb<f32> = lch.into_color();
    lin.into_encoding()
}

fn srgb_to_oklch(c: Srgb<f32>) -> Oklch<f32> {
    c.into_linear().into_color()
}

/// Signed minimal angular difference `b - a` in degrees, in (-180, 180].
fn angle_diff(a: f32, b: f32) -> f32 {
    let d = (b - a).rem_euclid(360.0);
    if d > 180.0 {
        d - 360.0
    } else {
        d
    }
}

/// Derive the full 16-color ANSI ramp (color0..color15) from the chosen anchors.
pub fn derive_ramp(anchors: &Anchors) -> [Srgb<f32>; 16] {
    let accent_lch = srgb_to_oklch(anchors.accent);
    let accent_hue = accent_lch.hue.into_positive_degrees();
    let accent_chroma = accent_lch.chroma;

    let (normal_l, bright_l) = if anchors.is_dark {
        (0.55_f32, 0.68_f32)
    } else {
        (0.40_f32, 0.30_f32)
    };

    let mut ramp = [Srgb::new(0.0_f32, 0.0, 0.0); 16];

    // color0: background nudged slightly (separator shade).
    let mut bg_lab: Oklab<f32> = anchors.background.into_linear().into_color();
    bg_lab.l = (bg_lab.l + if anchors.is_dark { 0.04 } else { -0.04 }).clamp(0.0, 1.0);
    ramp[0] = {
        let lin: palette::LinSrgb<f32> = bg_lab.into_color();
        lin.into_encoding()
    };

    // color8: muted / comments — further from bg.
    bg_lab.l = (bg_lab.l + if anchors.is_dark { 0.12 } else { -0.12 }).clamp(0.0, 1.0);
    ramp[8] = {
        let lin: palette::LinSrgb<f32> = bg_lab.into_color();
        lin.into_encoding()
    };

    // color7: dimmed foreground (slightly desaturated, pulled toward normal_l).
    let fg_lch = srgb_to_oklch(anchors.foreground);
    let c7 = Oklch {
        l: if anchors.is_dark {
            (normal_l + 0.20).clamp(0.0, 1.0)
        } else {
            (normal_l + 0.05).clamp(0.0, 1.0)
        },
        chroma: accent_chroma * 0.12,
        hue: fg_lch.hue,
    };
    ramp[7] = oklch_to_srgb(c7);

    // color15: the full foreground.
    ramp[15] = anchors.foreground;

    // colors 1..=6 (normal) and 9..=14 (bright).
    for i in 1usize..=6 {
        let base_hue = BASE_HUES[i];
        let pull = (angle_diff(base_hue, accent_hue) * TINT_WEIGHT).clamp(-MAX_PULL_DEG, MAX_PULL_DEG);
        let hue = base_hue + pull;

        let normal = Oklch {
            l: normal_l,
            chroma: (accent_chroma * 0.60).max(0.04),
            hue: OklabHue::from_degrees(hue),
        };
        let bright = Oklch {
            l: bright_l,
            chroma: (accent_chroma * 0.75).max(0.05),
            hue: OklabHue::from_degrees(hue),
        };

        ramp[i] = oklch_to_srgb(normal);
        ramp[i + 8] = oklch_to_srgb(bright);
    }

    ramp
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anchors(dark: bool) -> Anchors {
        Anchors {
            background: if dark {
                Srgb::new(28.0 / 255.0, 30.0 / 255.0, 38.0 / 255.0)
            } else {
                Srgb::new(240.0 / 255.0, 242.0 / 255.0, 248.0 / 255.0)
            },
            foreground: if dark {
                Srgb::new(250.0 / 255.0, 218.0 / 255.0, 209.0 / 255.0)
            } else {
                Srgb::new(28.0 / 255.0, 30.0 / 255.0, 38.0 / 255.0)
            },
            accent: Srgb::new(38.0 / 255.0, 187.0 / 255.0, 217.0 / 255.0),
            is_dark: dark,
        }
    }

    fn lum(c: Srgb<f32>) -> f32 {
        super::super::contrast::wcag_luminance(c)
    }

    #[test]
    fn all_sixteen_slots_filled_and_distinct_structure() {
        let r = derive_ramp(&anchors(true));
        // color0 (bg shade) != color8 (muted) != background.
        assert!(lum(r[0]) != lum(r[8]));
        assert!(r[0] != anchors(true).background);
        // color15 is the foreground.
        assert_eq!(r[15], anchors(true).foreground);
    }

    #[test]
    fn hue_identity_preserved_red_is_reddish() {
        let r = derive_ramp(&anchors(true));
        // color1 (red) should be more red than green/blue.
        assert!(r[1].red > r[1].green, "red slot not reddish: {:?}", r[1]);
        assert!(r[1].red > r[1].blue);
        // color2 (green) greener.
        assert!(r[2].green > r[2].red);
        // color4 (blue) bluer.
        assert!(r[4].blue > r[4].red);
    }

    #[test]
    fn bright_variants_differ_from_normal() {
        let r = derive_ramp(&anchors(true));
        for i in 1..=6 {
            assert!(lum(r[i]) != lum(r[i + 8]), "slot {i} bright == normal");
        }
    }

    #[test]
    fn deterministic() {
        let a = anchors(false);
        assert_eq!(derive_ramp(&a), derive_ramp(&a));
    }
}
