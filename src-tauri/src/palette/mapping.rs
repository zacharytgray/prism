//! UI-color + Event-Horizon-extras assembly (ARCHITECTURE §5).
//!
//! Builds the full working [`Palette`] (cursor, selection, active_border, active_tab) from the
//! contrast-enforced anchors and the derived ANSI ramp. Mirrors the Event Horizon conventions:
//! cursor = foreground, selection_background = accent, selection_foreground = background,
//! active_border_color = accent +0.07 L*, active_tab_background = accent.

use palette::{IntoColor, Oklab, Srgb};

use super::types::{Anchors, OverrideLocks, Palette};

/// Assemble a complete [`Palette`] from anchors, the derived ramp, and active locks.
pub fn build_palette(anchors: &Anchors, ramp: [Srgb<f32>; 16], locks: &OverrideLocks) -> Palette {
    let bg = anchors.background;
    let fg = anchors.foreground;
    let ac = anchors.accent;

    Palette {
        background: bg,
        foreground: fg,
        accent: ac,
        cursor: fg,
        selection_background: ac,
        selection_foreground: bg,
        active_border_color: shift_l(ac, 0.07),
        active_tab_background: ac,
        ansi: ramp,
        is_dark: anchors.is_dark,
        locks: locks.clone(),
    }
}

/// Shift a color's OKLab lightness by `delta` (clamped to the valid [0, 1] range).
pub fn shift_l(color: Srgb<f32>, delta: f32) -> Srgb<f32> {
    let lab: Oklab<f32> = color.into_linear().into_color();
    let shifted = Oklab {
        l: (lab.l + delta).clamp(0.0, 1.0),
        a: lab.a,
        b: lab.b,
    };
    let lin: palette::LinSrgb<f32> = shifted.into_color();
    lin.into_encoding()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn srgb(r: u8, g: u8, b: u8) -> Srgb<f32> {
        Srgb::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
    }

    fn anchors() -> Anchors {
        Anchors {
            background: srgb(28, 30, 38),
            foreground: srgb(250, 218, 209),
            accent: srgb(38, 187, 217),
            is_dark: true,
        }
    }

    #[test]
    fn mirrors_event_horizon_conventions() {
        let a = anchors();
        let ramp = super::super::ramp::derive_ramp(&a);
        let p = build_palette(&a, ramp, &OverrideLocks::default());
        assert_eq!(p.cursor, a.foreground);
        assert_eq!(p.selection_background, a.accent);
        assert_eq!(p.selection_foreground, a.background);
        assert_eq!(p.active_tab_background, a.accent);
    }

    #[test]
    fn active_border_is_lighter_accent() {
        let a = anchors();
        let ramp = super::super::ramp::derive_ramp(&a);
        let p = build_palette(&a, ramp, &OverrideLocks::default());
        let border_l = {
            let lab: Oklab<f32> = p.active_border_color.into_linear().into_color();
            lab.l
        };
        let accent_l = {
            let lab: Oklab<f32> = a.accent.into_linear().into_color();
            lab.l
        };
        assert!(border_l > accent_l, "border {border_l} not lighter than accent {accent_l}");
    }

    #[test]
    fn shift_l_clamps() {
        let white = srgb(255, 255, 255);
        let out = shift_l(white, 0.5);
        // already at max L*, must stay in gamut.
        assert!(out.red <= 1.0 && out.green <= 1.0 && out.blue <= 1.0);
    }
}
