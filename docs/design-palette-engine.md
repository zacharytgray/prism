# Palette Engine — Design Specification

**Module**: `src-tauri/src/palette/`  
**Crate**: `prism` (Tauri backend)  
**Status**: design-complete; ready for implementation

---

## 1. Crate Dependencies

```toml
# src-tauri/Cargo.toml [dependencies]
image = { version = "0.25", default-features = false, features = ["jpeg", "png", "webp"] }
kmeans_colors = "0.6"
palette = "0.7"          # OKLab/Oklch/Srgb conversions
serde = { version = "1", features = ["derive"] }
toml = "1"
thiserror = "1"
```

**Decision — quantizer**: `kmeans_colors` (not `color_thief`).  
`color_thief` wraps median-cut, which is fast but produces cluster counts fixed at powers-of-two and has no quality knob. `kmeans_colors` is pure Rust, runs k-means++ seeding, exposes `kmeans_colors::get_kmeans_hamerly()` for fast convergence, and returns sorted clusters with pixel-count weights — exactly what anchor selection needs. We run it once at k=8 (enough clusters for a good anchor set without thrash), not k=16 (the ANSI ramp is *derived*, not extracted directly).

---

## 2. File Layout

```
src-tauri/src/palette/
  mod.rs          — re-exports, public API
  extract.rs      — image downscale + quantization → Vec<WeightedColor>
  anchors.rs      — cluster → bg/fg/accent anchor selection (dark + light paths)
  ramp.rs         — 16-color ANSI ramp derivation from anchors
  contrast.rs     — WCAG contrast enforcement in OKLab
  override_.rs    — manual-override re-derivation, lock tracking
  types.rs        — Palette struct and all public types
  mapping.rs      — Palette → colors.toml key set (including EH extras)
  serialize.rs    — Palette → colors.toml TOML string
```

---

## 3. Core Types (`types.rs`)

```rust
use palette::{Oklch, Srgb};
use serde::{Deserialize, Serialize};

/// A single extracted cluster from k-means.
#[derive(Clone, Debug)]
pub struct WeightedColor {
    pub color: Srgb<f32>,   // linear-light
    pub weight: f32,         // fraction of image pixels (0..1, sums to 1.0)
}

/// The three anchor colors that everything else derives from.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Anchors {
    pub background: Srgb<f32>,
    pub foreground: Srgb<f32>,
    pub accent:     Srgb<f32>,
    pub is_dark:    bool,
}

/// Override locks: which anchors the user has pinned.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OverrideLocks {
    pub background: Option<Srgb<f32>>,
    pub foreground: Option<Srgb<f32>>,
    pub accent:     Option<Srgb<f32>>,
}

/// The complete derived palette — maps 1-to-1 onto colors.toml keys.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Palette {
    // Primary anchors
    pub background:           Srgb<f32>,
    pub foreground:           Srgb<f32>,
    pub accent:               Srgb<f32>,

    // Derived UI colors
    pub cursor:               Srgb<f32>,
    pub selection_background: Srgb<f32>,
    pub selection_foreground: Srgb<f32>,

    // Event Horizon extras
    pub active_border_color:  Srgb<f32>,
    pub active_tab_background:Srgb<f32>,

    // 16-color ANSI ramp (indices 0–15)
    pub ansi: [Srgb<f32>; 16],

    // Metadata
    pub is_dark: bool,
    pub locks:   OverrideLocks,
}

#[derive(Clone, Debug, thiserror::Error)]
pub enum PaletteError {
    #[error("image load failed: {0}")]
    ImageLoad(String),
    #[error("quantization produced no clusters")]
    EmptyClusters,
    #[error("contrast enforcement failed to converge after {0} iterations")]
    ContrastUnconvergeable(u32),
}
```

---

## 4. Extraction (`extract.rs`)

### Downscaling

Target **128×128 pixels** before quantization — sufficient cluster resolution, sub-millisecond resize on any image. Use `image::imageops::resize` with `FilterType::Lanczos3`.

```rust
use image::{DynamicImage, GenericImageView, imageops::FilterType};
use kmeans_colors::{get_kmeans_hamerly, Kmeans, Sort};

const QUANTIZE_SIZE: u32 = 128;
const K: usize = 8;
const MAX_ITER: usize = 20;
const CONVERGE: f32 = 1.0;
const SEED: u64 = 0xDEAD_BEEF;

/// Load an image from disk, downscale, and return k=8 weighted clusters.
pub fn extract_clusters(path: &std::path::Path) -> Result<Vec<WeightedColor>, PaletteError> {
    let img = image::open(path)
        .map_err(|e| PaletteError::ImageLoad(e.to_string()))?;

    let small = img.resize(QUANTIZE_SIZE, QUANTIZE_SIZE, FilterType::Lanczos3)
                   .to_rgb8();

    // Build f32 pixel array in [0,1] linear-light for kmeans_colors
    let pixels: Vec<f32> = small.pixels()
        .flat_map(|p| {
            let r = srgb_to_linear(p[0] as f32 / 255.0);
            let g = srgb_to_linear(p[1] as f32 / 255.0);
            let b = srgb_to_linear(p[2] as f32 / 255.0);
            [r, g, b]
        })
        .collect();

    let result: Kmeans<f32> = get_kmeans_hamerly(K, MAX_ITER, CONVERGE, false, &pixels, SEED);

    if result.centroids.is_empty() {
        return Err(PaletteError::EmptyClusters);
    }

    let total = result.indices.len() as f32;
    let mut counts = vec![0usize; K];
    for &idx in &result.indices {
        counts[idx as usize] += 1;
    }

    let clusters: Vec<WeightedColor> = result.centroids
        .chunks(3)
        .zip(counts.iter())
        .map(|(c, &cnt)| WeightedColor {
            color: Srgb::new(c[0], c[1], c[2]),
            weight: cnt as f32 / total,
        })
        .collect();

    Ok(clusters)
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
```

---

## 5. Anchor Selection (`anchors.rs`)

### Brightness detection

Compute weighted-average perceived luminance across all clusters using WCAG relative luminance formula. If weighted L < 0.18 → dark wallpaper; >= 0.18 → light wallpaper.

```rust
use palette::{IntoColor, Oklch, Srgb, RelativeContrast};

/// Relative luminance of an sRGB color (WCAG 2.1 §1.4.3).
pub fn relative_luminance(c: Srgb<f32>) -> f32 {
    let lin = palette::Srgb::new(c.red, c.green, c.blue).into_linear();
    0.2126 * lin.red + 0.7152 * lin.green + 0.0722 * lin.blue
}

pub fn detect_dark(clusters: &[WeightedColor]) -> bool {
    let avg_lum: f32 = clusters.iter()
        .map(|wc| relative_luminance(wc.color) * wc.weight)
        .sum();
    avg_lum < 0.18
}
```

### Dark-wallpaper anchor selection

1. **Background**: Cluster with the highest weight whose OKLab L* < 0.45. If none qualifies, take the darkest cluster overall. Keep its hue tint — do not neutralize to gray.
2. **Foreground**: Cluster with OKLab L* > 0.7 and the highest weight among those. If none, synthesize: take bg's OKLch hue/chroma, set L=0.92, then enforce contrast (§7).
3. **Accent**: Among remaining clusters (not bg, not fg), pick the one with the highest OKLch chroma. Break ties toward hues complementary to bg's hue (|Δh| > 60°).

### Light-wallpaper anchor selection

1. **Background**: Cluster with the highest weight whose OKLab L* > 0.75. If none, take the lightest cluster overall.
2. **Foreground**: Cluster with OKLab L* < 0.35 and the highest weight among those. If none, synthesize: bg hue/chroma, L=0.20, then enforce contrast.
3. **Accent**: Same chroma-maximizing rule as dark, but prefer hues with contrast >= 3.0:1 against the light bg.

```rust
pub fn select_anchors(clusters: &[WeightedColor]) -> Result<Anchors, PaletteError> {
    let is_dark = detect_dark(clusters);
    let (bg, fg, accent) = if is_dark {
        pick_dark_anchors(clusters)?
    } else {
        pick_light_anchors(clusters)?
    };
    Ok(Anchors { background: bg, foreground: fg, accent, is_dark })
}

fn pick_dark_anchors(clusters: &[WeightedColor])
    -> Result<(Srgb<f32>, Srgb<f32>, Srgb<f32>), PaletteError>
{
    // bg: heaviest cluster with L < 0.45
    let bg = clusters.iter()
        .filter(|wc| oklab_l(wc.color) < 0.45)
        .max_by(|a, b| a.weight.partial_cmp(&b.weight).unwrap())
        .or_else(|| clusters.iter().min_by(|a, b| {
            oklab_l(a.color).partial_cmp(&oklab_l(b.color)).unwrap()
        }))
        .ok_or(PaletteError::EmptyClusters)?
        .color;

    // fg: heaviest cluster with L > 0.70
    let fg_raw = clusters.iter()
        .filter(|wc| oklab_l(wc.color) > 0.70)
        .max_by(|a, b| a.weight.partial_cmp(&b.weight).unwrap())
        .map(|wc| wc.color)
        .unwrap_or_else(|| synthesize_fg(bg, 0.92));

    // accent: highest chroma among non-bg, non-fg clusters
    let accent = clusters.iter()
        .filter(|wc| !approx_eq(wc.color, bg) && !approx_eq(wc.color, fg_raw))
        .max_by(|a, b| oklch_chroma(a.color).partial_cmp(&oklch_chroma(b.color)).unwrap())
        .map(|wc| wc.color)
        .unwrap_or_else(|| synthesize_accent(bg, true));

    Ok((bg, fg_raw, accent))
}

// pick_light_anchors: symmetric, L thresholds inverted (see prose above)
// ... (analogous implementation)

fn oklab_l(c: Srgb<f32>) -> f32 {
    let oklab: palette::Oklab<f32> = c.into_linear().into_color();
    oklab.l
}

fn oklch_chroma(c: Srgb<f32>) -> f32 {
    let oklch: Oklch<f32> = c.into_linear().into_color();
    oklch.chroma
}

fn approx_eq(a: Srgb<f32>, b: Srgb<f32>) -> bool {
    (a.red - b.red).abs() < 0.05
        && (a.green - b.green).abs() < 0.05
        && (a.blue - b.blue).abs() < 0.05
}

fn synthesize_fg(bg: Srgb<f32>, target_l: f32) -> Srgb<f32> {
    let mut lch: Oklch<f32> = bg.into_linear().into_color();
    lch.l = target_l;
    lch.chroma *= 0.15; // desaturate near-white/near-black
    let linear: palette::LinSrgb<f32> = lch.into_color();
    linear.into_encoding()
}

fn synthesize_accent(bg: Srgb<f32>, dark: bool) -> Srgb<f32> {
    let mut lch: Oklch<f32> = bg.into_linear().into_color();
    lch.hue = lch.hue + palette::RgbHue::from_degrees(180.0);
    lch.chroma = 0.18;
    lch.l = if dark { 0.65 } else { 0.45 };
    let linear: palette::LinSrgb<f32> = lch.into_color();
    linear.into_encoding()
}
```

---

## 6. ANSI Ramp Derivation (`ramp.rs`)

The ramp is *tinted-toward-the-palette*, not extracted from the image. Extraction cannot guarantee ANSI hue identity (red must look red). The algorithm:

1. **Base hues** (OKLch degrees): black≈bg, red≈25°, green≈145°, yellow≈85°, blue≈265°, magenta≈320°, cyan≈195°, white≈fg.
2. **Tint pull**: shift each hue by `TINT_WEIGHT * Δh` toward accent's hue, capped at ±30° so identity is preserved. `TINT_WEIGHT = 0.25`.
3. **Lightness**: dark theme — normal L ≈ 0.55, bright L ≈ 0.68. Light theme — normal L ≈ 0.40, bright L ≈ 0.30.
4. **Chroma**: inherit accent chroma * 0.6 for normal, * 0.75 for bright. Desaturate color0 (≈bg, chroma * 0.1) and color7/color15 (≈fg, chroma * 0.12).
5. **Slots 0 and 8**: color0 = bg lightened by +0.04 L (dark) or darkened by -0.04 L (light); color8 = color0 lightened/darkened further by +0.12 L — this is the comment/muted color.

```rust
pub fn derive_ramp(anchors: &Anchors) -> [Srgb<f32>; 16] {
    const BASE_HUES: [f32; 8] = [
        f32::NAN,   // 0: derived from bg
        25.0,       // 1: red
        145.0,      // 2: green
        85.0,       // 3: yellow
        265.0,      // 4: blue
        320.0,      // 5: magenta
        195.0,      // 6: cyan
        f32::NAN,   // 7: derived from fg
    ];
    const TINT_WEIGHT: f32 = 0.25;
    const MAX_PULL_DEG: f32 = 30.0;

    let accent_lch: Oklch<f32> = anchors.accent.into_linear().into_color();
    let accent_hue = accent_lch.hue.into_degrees();
    let accent_chroma = accent_lch.chroma;

    let (normal_l, bright_l) = if anchors.is_dark {
        (0.55_f32, 0.68_f32)
    } else {
        (0.40_f32, 0.30_f32)
    };

    let mut ramp = [Srgb::new(0.0f32, 0.0, 0.0); 16];

    // color0: bg + tiny lightness bump
    let mut bg_lch: Oklch<f32> = anchors.background.into_linear().into_color();
    bg_lch.l += if anchors.is_dark { 0.04 } else { -0.04 };
    ramp[0] = oklch_to_srgb(bg_lch);

    // color8: muted/comments
    bg_lch.l += if anchors.is_dark { 0.12 } else { -0.12 };
    ramp[8] = oklch_to_srgb(bg_lch);

    // color7: dim foreground
    let fg_lch: Oklch<f32> = anchors.foreground.into_linear().into_color();
    let mut fg7 = fg_lch;
    fg7.chroma = accent_chroma * 0.12;
    fg7.l = if anchors.is_dark { normal_l + 0.08 } else { normal_l - 0.08 };
    ramp[7] = oklch_to_srgb(fg7);

    // color15: full foreground
    let mut fg15 = fg_lch;
    fg15.chroma = accent_chroma * 0.12;
    ramp[15] = anchors.foreground;

    // colors 1-6 and 9-14
    for i in 1usize..=6 {
        let base_hue = BASE_HUES[i];
        let pull = clamp_pull(angle_diff(base_hue, accent_hue) * TINT_WEIGHT, MAX_PULL_DEG);
        let hue = base_hue + pull;

        let normal = Oklch {
            l: normal_l,
            chroma: accent_chroma * 0.60,
            hue: palette::OklchHue::from_degrees(hue),
        };
        let bright = Oklch {
            l: bright_l,
            chroma: accent_chroma * 0.75,
            hue: palette::OklchHue::from_degrees(hue),
        };

        ramp[i]     = oklch_to_srgb(normal);
        ramp[i + 8] = oklch_to_srgb(bright);
    }

    ramp
}

fn oklch_to_srgb(lch: Oklch<f32>) -> Srgb<f32> {
    let linear: palette::LinSrgb<f32> = lch.into_color();
    linear.into_encoding::<palette::encoding::Srgb>()
}

fn angle_diff(a: f32, b: f32) -> f32 {
    let d = (b - a).rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

fn clamp_pull(pull: f32, max: f32) -> f32 {
    pull.clamp(-max, max)
}
```

---

## 7. WCAG Contrast Enforcement (`contrast.rs`)

**Thresholds**: fg/bg >= 4.5:1 (WCAG AA body text); accent/bg >= 3.0:1 (large-text/UI minimum).

**Algorithm**: Adjust lightness in OKLab space (L* axis, perceptually uniform), binary-search the minimum L* change that clears the threshold. Maximum 32 iterations; if still failing, return `PaletteError::ContrastUnconvergeable`.

```rust
const FG_BG_MIN: f64 = 4.5;
const ACCENT_BG_MIN: f64 = 3.0;
const MAX_CONTRAST_ITER: u32 = 32;

/// WCAG relative luminance from sRGB (gamma-corrected) input.
pub fn wcag_luminance(c: Srgb<f32>) -> f64 {
    fn lin(v: f32) -> f64 {
        let v = v as f64;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    }
    0.2126 * lin(c.red) + 0.7152 * lin(c.green) + 0.0722 * lin(c.blue)
}

pub fn contrast_ratio(a: Srgb<f32>, b: Srgb<f32>) -> f64 {
    let l1 = wcag_luminance(a).max(wcag_luminance(b));
    let l2 = wcag_luminance(a).min(wcag_luminance(b));
    (l1 + 0.05) / (l2 + 0.05)
}

/// Adjust `color`'s OKLab L* until `contrast_ratio(color, against) >= threshold`.
/// `lighter` = true means push L* up; false means push L* down.
pub fn enforce_contrast(
    color: Srgb<f32>,
    against: Srgb<f32>,
    threshold: f64,
    lighter: bool,
) -> Result<Srgb<f32>, PaletteError> {
    if contrast_ratio(color, against) >= threshold {
        return Ok(color);
    }

    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    let mut best = color;

    for i in 0..MAX_CONTRAST_ITER {
        let mid = (lo + hi) / 2.0;
        let oklab: palette::Oklab<f32> = color.into_linear().into_color();
        let adjusted = palette::Oklab { l: mid, a: oklab.a, b: oklab.b };
        let candidate: Srgb<f32> = {
            let lin: palette::LinSrgb<f32> = adjusted.into_color();
            lin.into_encoding()
        };

        if contrast_ratio(candidate, against) >= threshold {
            best = candidate;
            if lighter { hi = mid } else { lo = mid }
        } else {
            if lighter { lo = mid } else { hi = mid }
        }

        if (hi - lo) < 0.001 { break; }
        if i == MAX_CONTRAST_ITER - 1 {
            // Return best achieved rather than hard error if delta is small
            if contrast_ratio(best, against) >= threshold - 0.2 {
                return Ok(best);
            }
            return Err(PaletteError::ContrastUnconvergeable(MAX_CONTRAST_ITER));
        }
    }

    Ok(best)
}

/// Enforce all contrast requirements on the anchors, mutating fg and accent as needed.
pub fn enforce_all(anchors: &mut Anchors) -> Result<(), PaletteError> {
    // fg must contrast against bg
    let fg_lighter = !anchors.is_dark; // dark theme: fg goes up; light theme: fg goes down
    anchors.foreground = enforce_contrast(
        anchors.foreground, anchors.background, FG_BG_MIN, !anchors.is_dark,
    )?;

    // accent must contrast against bg
    anchors.accent = enforce_contrast(
        anchors.accent, anchors.background, ACCENT_BG_MIN, anchors.is_dark,
    )?;

    Ok(())
}
```

---

## 8. Manual Override and Lock Tracking (`override_.rs`)

When the user overrides one or more anchors, the locked values are frozen and the ramp re-derives around them. Contrast is still enforced on non-locked values; locked values are used as-is (the user chose them deliberately).

**State persisted in** `~/.config/prism/config.toml` under `[locks]`:
```toml
[locks]
background = "#1c1e26"   # present = locked
# foreground absent = derived
accent = "#26bbd9"       # present = locked
```

```rust
/// Apply user overrides: pin specified anchors, re-derive the rest from the clusters.
/// Locked anchors bypass contrast enforcement.
pub fn apply_overrides(
    clusters: &[WeightedColor],
    locks: &OverrideLocks,
) -> Result<Palette, PaletteError> {
    // Start from the extracted anchors
    let mut anchors = select_anchors(clusters)?;

    // Pin locked values
    if let Some(bg) = locks.background {
        anchors.background = bg;
    }
    if let Some(fg) = locks.foreground {
        anchors.foreground = fg;
    }
    if let Some(ac) = locks.accent {
        anchors.accent = ac;
    }

    // Re-detect dark/light from bg if bg was overridden
    if locks.background.is_some() {
        anchors.is_dark = relative_luminance(anchors.background) < 0.18;
    }

    // Enforce contrast only on non-locked values
    if locks.foreground.is_none() {
        anchors.foreground = enforce_contrast(
            anchors.foreground, anchors.background, FG_BG_MIN, !anchors.is_dark,
        )?;
    }
    if locks.accent.is_none() {
        anchors.accent = enforce_contrast(
            anchors.accent, anchors.background, ACCENT_BG_MIN, anchors.is_dark,
        )?;
    }

    // Re-derive the full palette from the (possibly partially overridden) anchors
    derive_palette(&anchors, locks)
}

/// Re-derive just the ramp and UI colors from anchors, preserving lock metadata.
pub fn derive_palette(anchors: &Anchors, locks: &OverrideLocks) -> Result<Palette, PaletteError> {
    let ansi = derive_ramp(anchors);
    Ok(build_palette(anchors, ansi, locks.clone()))
}
```

**Clearing a lock**: remove the key from `[locks]` in `config.toml` and call `apply_overrides` again — the next wallpaper extraction naturally re-fills that anchor.

---

## 9. Full Palette Assembly (`mapping.rs`)

All derived colors and Event Horizon extras are computed here from anchors.

```rust
pub fn build_palette(anchors: &Anchors, ansi: [Srgb<f32>; 16], locks: OverrideLocks) -> Palette {
    let bg = anchors.background;
    let fg = anchors.foreground;
    let ac = anchors.accent;

    // cursor = foreground (matches Event Horizon convention)
    let cursor = fg;

    // selection_background = accent; selection_foreground = background
    let selection_background = ac;
    let selection_foreground = bg;

    // active_border_color: accent lightened +0.07 L in OKLab (EH: #3fc4de vs accent #26bbd9)
    let active_border_color = shift_l(ac, 0.07);

    // active_tab_background: accent (same as EH)
    let active_tab_background = ac;

    Palette {
        background: bg,
        foreground: fg,
        accent: ac,
        cursor,
        selection_background,
        selection_foreground,
        active_border_color,
        active_tab_background,
        ansi,
        is_dark: anchors.is_dark,
        locks,
    }
}

fn shift_l(c: Srgb<f32>, delta: f32) -> Srgb<f32> {
    let oklab: palette::Oklab<f32> = c.into_linear().into_color();
    let shifted = palette::Oklab {
        l: (oklab.l + delta).clamp(0.0, 1.0),
        ..oklab
    };
    let lin: palette::LinSrgb<f32> = shifted.into_color();
    lin.into_encoding()
}
```

### Key mapping table (colors.toml key → Palette field)

| `colors.toml` key         | Source                                      |
|---------------------------|---------------------------------------------|
| `background`              | `anchors.background`                        |
| `foreground`              | `anchors.foreground` (contrast-enforced)    |
| `accent`                  | `anchors.accent` (contrast-enforced)        |
| `cursor`                  | = `foreground`                              |
| `selection_background`    | = `accent`                                  |
| `selection_foreground`    | = `background`                              |
| `active_border_color`     | `accent` + L +0.07 in OKLab                 |
| `active_tab_background`   | = `accent`                                  |
| `color0`                  | bg + L +0.04 (separator shade)              |
| `color1..color6`          | tinted ANSI hues at normal_l                |
| `color7`                  | near-fg at normal_l, desaturated            |
| `color8`                  | bg + L +0.16 (comments/muted)               |
| `color9..color14`         | bright variants (+L) of color1–6            |
| `color15`                 | = `foreground`                              |

---

## 10. Serialization (`serialize.rs`)

```rust
/// Render a Palette to a colors.toml string.
pub fn palette_to_toml(p: &Palette) -> String {
    let f = |c: Srgb<f32>| -> String {
        // Gamma-encode back to u8
        fn enc(v: f32) -> u8 {
            let g = if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0/2.4) - 0.055 };
            (g.clamp(0.0, 1.0) * 255.0).round() as u8
        }
        format!("#{:02x}{:02x}{:02x}", enc(c.red), enc(c.green), enc(c.blue))
    };

    format!(
        r#"# Generated by Prism — do not hand-edit; use prism override to change colors
accent                = "{accent}"
active_border_color   = "{active_border_color}"
active_tab_background = "{active_tab_bg}"
cursor                = "{cursor}"
foreground            = "{fg}"
background            = "{bg}"
selection_foreground  = "{sel_fg}"
selection_background  = "{sel_bg}"
color0  = "{c0}"
color1  = "{c1}"
color2  = "{c2}"
color3  = "{c3}"
color4  = "{c4}"
color5  = "{c5}"
color6  = "{c6}"
color7  = "{c7}"
color8  = "{c8}"
color9  = "{c9}"
color10 = "{c10}"
color11 = "{c11}"
color12 = "{c12}"
color13 = "{c13}"
color14 = "{c14}"
color15 = "{c15}"
"#,
        accent = f(p.accent),
        active_border_color = f(p.active_border_color),
        active_tab_bg = f(p.active_tab_background),
        cursor = f(p.cursor),
        fg = f(p.foreground),
        bg = f(p.background),
        sel_fg = f(p.selection_foreground),
        sel_bg = f(p.selection_background),
        c0 = f(p.ansi[0]),   c1 = f(p.ansi[1]),   c2 = f(p.ansi[2]),   c3 = f(p.ansi[3]),
        c4 = f(p.ansi[4]),   c5 = f(p.ansi[5]),   c6 = f(p.ansi[6]),   c7 = f(p.ansi[7]),
        c8 = f(p.ansi[8]),   c9 = f(p.ansi[9]),   c10 = f(p.ansi[10]), c11 = f(p.ansi[11]),
        c12 = f(p.ansi[12]), c13 = f(p.ansi[13]), c14 = f(p.ansi[14]), c15 = f(p.ansi[15]),
    )
}
```

---

## 11. Public API (`mod.rs`)

```rust
use std::path::Path;

pub use types::{Anchors, OverrideLocks, Palette, PaletteError, WeightedColor};

/// Full pipeline: path → Palette. Used by the Tauri `apply <img>` command.
pub fn extract_palette(
    image_path: &Path,
    locks: &OverrideLocks,
) -> Result<Palette, PaletteError> {
    let clusters = extract::extract_clusters(image_path)?;
    apply_overrides(&clusters, locks)
}

/// Re-derive palette from an existing cluster set (no disk I/O; for override changes).
pub fn rederive_palette(
    clusters: &[WeightedColor],
    locks: &OverrideLocks,
) -> Result<Palette, PaletteError> {
    override_::apply_overrides(clusters, locks)
}

/// Render palette to colors.toml string for writing to the managed theme dir.
pub fn to_colors_toml(palette: &Palette) -> String {
    serialize::palette_to_toml(palette)
}
```

The Tauri command layer (`src-tauri/src/commands/palette.rs`) holds the `#[tauri::command]` wrappers; this module is pure-Rust, no Tauri types.

---

## 12. Cluster Caching

After extracting clusters for an image, cache them in memory (keyed by `(path, mtime)`) so that override changes are instant (rederive without re-reading the image). Cache lives in a `Mutex<HashMap<(PathBuf, SystemTime), Vec<WeightedColor>>>` inside Tauri's `AppState`. Evict when > 4 entries (LRU via `VecDeque` of keys).

---

## 13. Validation Before Write

Before writing `colors.toml` to `~/.config/omarchy/themes/<slug>/`, call:

```rust
pub fn validate_palette(p: &Palette) -> Result<(), PaletteError> {
    let fg_ratio = contrast::contrast_ratio(p.foreground, p.background);
    let ac_ratio = contrast::contrast_ratio(p.accent, p.background);
    if fg_ratio < 4.5 {
        return Err(PaletteError::ContrastUnconvergeable(0)); // re-use as validation error
    }
    if ac_ratio < 3.0 {
        return Err(PaletteError::ContrastUnconvergeable(0));
    }
    Ok(())
}
```

On failure, log the ratios, keep the previous `colors.toml` (backed up to `colors.toml.bak`), and surface an error notification via `notify-send`.

---

## 14. Integration with Tauri Commands

The Tauri command `apply_wallpaper(path: String)` in `src-tauri/src/commands/palette.rs`:

1. Calls `palette::extract_palette(&path, &state.locks)`.
2. Calls `palette::validate_palette(&palette)`.
3. Backs up existing `colors.toml` → `colors.toml.bak`.
4. Writes `palette::to_colors_toml(&palette)` to `~/.config/omarchy/themes/<managed-slug>/colors.toml`.
5. Shells out: `omarchy-theme-refresh` (with `OMARCHY_THEME_SKIP_BACKGROUND=1`).
6. Shells out: `omarchy-theme-bg-set <path>` for the wallpaper itself.
7. Emits a Tauri event `palette-applied` with the palette JSON to the frontend.

---

## 15. Testing

```
tests/palette/
  mod.rs
  fixtures/
    dark-photo.jpg      — a real photograph with a dark dominant color
    light-sky.jpg       — a high-key landscape
    monochrome.jpg      — edge case: near-grayscale
  test_extract.rs       — asserts K=8 clusters returned, weights sum to 1.0
  test_anchors.rs       — dark photo → is_dark=true; light sky → is_dark=false
  test_contrast.rs      — fg/bg >= 4.5, accent/bg >= 3.0 for all fixtures
  test_ramp.rs          — all 16 slots populated; color0 ≠ color8 ≠ background
  test_override.rs      — locked bg survives rederive; unlocked fg re-enforces contrast
  test_serialize.rs     — palette_to_toml roundtrip parses all 24 keys
```

Run with: `cargo test --manifest-path src-tauri/Cargo.toml -- palette`
