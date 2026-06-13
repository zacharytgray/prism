//! Engine working types for the palette pipeline (ARCHITECTURE §4.2).
//!
//! These are pure-Rust, `Srgb<f32>`-based types used internally by the palette engine.
//! They are NEVER serialized; [`crate::palette::ResolvedPalette`] is the wire/storage form.

use palette::Srgb;

/// A quantizer cluster color with its relative weight (linear-light `Srgb<f32>`).
#[derive(Clone, Copy, Debug)]
pub struct WeightedColor {
    pub color: Srgb<f32>,
    pub weight: f32,
}

/// The three structural anchors chosen from the extracted clusters.
#[derive(Clone, Debug)]
pub struct Anchors {
    pub background: Srgb<f32>,
    pub foreground: Srgb<f32>,
    pub accent: Srgb<f32>,
    pub is_dark: bool,
}

/// User-supplied locked anchor colors (overrides auto-selection).
#[derive(Clone, Debug, Default)]
pub struct OverrideLocks {
    pub background: Option<Srgb<f32>>,
    pub foreground: Option<Srgb<f32>>,
    pub accent: Option<Srgb<f32>>,
}

/// The engine working palette (f32 colors), produced before resolution to hex.
#[derive(Clone, Debug)]
pub struct Palette {
    pub background: Srgb<f32>,
    pub foreground: Srgb<f32>,
    pub accent: Srgb<f32>,
    pub cursor: Srgb<f32>,
    pub selection_background: Srgb<f32>,
    pub selection_foreground: Srgb<f32>,
    pub active_border_color: Srgb<f32>,
    pub active_tab_background: Srgb<f32>,
    pub ansi: [Srgb<f32>; 16],
    pub is_dark: bool,
    pub locks: OverrideLocks,
}

/// Engine-internal error, folded into [`crate::PrismError`] via `From`.
#[derive(Debug, thiserror::Error)]
pub enum PaletteError {
    #[error("image load failed: {0}")]
    ImageLoad(String),
    #[error("quantization produced no clusters")]
    EmptyClusters,
    #[error("contrast unconvergeable after {0} iters")]
    ContrastUnconvergeable(u32),
    #[error("invalid hex `{0}`")]
    InvalidHex(String),
}

impl From<PaletteError> for crate::PrismError {
    fn from(e: PaletteError) -> Self {
        match e {
            PaletteError::InvalidHex(_) | PaletteError::EmptyClusters => {
                crate::PrismError::Validation(e.to_string())
            }
            other => crate::PrismError::Palette(other.to_string()),
        }
    }
}
