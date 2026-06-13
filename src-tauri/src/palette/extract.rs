//! Image downscale + k-means quantization (ARCHITECTURE §5: k=8, 128×128 Lanczos3).
//!
//! Produces the weighted clusters consumed by anchor selection and ramp derivation.
//! Quantization runs in CIE Lab (perceptually meaningful distances) via `kmeans_colors`;
//! the resulting centroids are converted back to gamma-encoded `Srgb<f32>` for the rest of
//! the engine, and the per-cluster pixel fraction becomes the cluster weight.

use std::path::Path;

use image::imageops::FilterType;
use kmeans_colors::{get_kmeans_hamerly, Sort};
use palette::{cast::from_component_slice, FromColor, IntoColor, Lab, Srgb};

use super::types::{PaletteError, WeightedColor};

const QUANTIZE_SIZE: u32 = 128;
const K: usize = 8;
const MAX_ITER: usize = 20;
const CONVERGE: f32 = 5.0;
const SEED: u64 = 0xDEAD_BEEF;
/// Number of independent k-means runs; the lowest-score (best) result is kept. The seed is
/// salted per run so the search is deterministic but explores more of the space.
const RUNS: u64 = 3;

/// Downscale `image` to 128×128 and run k-means (k=8), returning weighted clusters
/// (sorted darkest→lightest, weights summing to ~1.0).
pub fn extract_clusters(image: &Path) -> crate::Result<Vec<WeightedColor>> {
    // Detect the format from the file's MAGIC BYTES, not its extension: wallpaper collections
    // routinely contain mislabeled files (e.g. a PNG saved as `.jpg`). `image::open` trusts the
    // extension and would fail such files with "decoding Jpeg ... illegal start bytes 8950".
    let img = image::ImageReader::open(image)
        .map_err(|e| PaletteError::ImageLoad(e.to_string()))?
        .with_guessed_format()
        .map_err(|e| PaletteError::ImageLoad(e.to_string()))?
        .decode()
        .map_err(|e| PaletteError::ImageLoad(e.to_string()))?;

    let small = img
        .resize(QUANTIZE_SIZE, QUANTIZE_SIZE, FilterType::Lanczos3)
        .to_rgb8();

    // Convert the RGB8 buffer into a slice of Lab colors for perceptual clustering.
    let lab: Vec<Lab> = from_component_slice::<Srgb<u8>>(small.as_raw())
        .iter()
        .map(|c| c.into_format::<f32>().into_color())
        .collect();

    if lab.is_empty() {
        return Err(PaletteError::EmptyClusters.into());
    }

    // Best-of-N k-means runs: keep the lowest score (tightest clusters).
    let mut best = get_kmeans_hamerly(K, MAX_ITER, CONVERGE, false, &lab, SEED);
    for run in 1..RUNS {
        let candidate = get_kmeans_hamerly(K, MAX_ITER, CONVERGE, false, &lab, SEED + run);
        if candidate.score < best.score {
            best = candidate;
        }
    }

    if best.centroids.is_empty() {
        return Err(PaletteError::EmptyClusters.into());
    }

    // `sort_indexed_colors` returns centroids with their pixel fraction (`percentage`).
    let sorted = Lab::sort_indexed_colors(&best.centroids, &best.indices);
    if sorted.is_empty() {
        return Err(PaletteError::EmptyClusters.into());
    }

    let clusters: Vec<WeightedColor> = sorted
        .into_iter()
        .filter(|cd| cd.percentage > 0.0)
        .map(|cd| {
            let srgb: Srgb<f32> = Srgb::from_color(cd.centroid);
            WeightedColor {
                color: clamp_srgb(srgb),
                weight: cd.percentage,
            }
        })
        .collect();

    if clusters.is_empty() {
        return Err(PaletteError::EmptyClusters.into());
    }

    Ok(clusters)
}

/// Clamp out-of-gamut Lab→sRGB conversions back into [0, 1].
fn clamp_srgb(c: Srgb<f32>) -> Srgb<f32> {
    Srgb::new(
        c.red.clamp(0.0, 1.0),
        c.green.clamp(0.0, 1.0),
        c.blue.clamp(0.0, 1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Build a tiny solid-color JPEG in a temp file and return its path.
    fn write_solid(dir: &std::path::Path, name: &str, rgb: [u8; 3]) -> std::path::PathBuf {
        let mut buf = image::RgbImage::new(64, 64);
        for p in buf.pixels_mut() {
            *p = image::Rgb(rgb);
        }
        let path = dir.join(name);
        let mut bytes: Vec<u8> = Vec::new();
        image::DynamicImage::ImageRgb8(buf)
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn tmpdir() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("prism-extract-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn weights_sum_to_one() {
        let d = tmpdir();
        let p = write_solid(&d, "blue.png", [20, 40, 120]);
        let clusters = extract_clusters(&p).unwrap();
        assert!(!clusters.is_empty());
        let sum: f32 = clusters.iter().map(|c| c.weight).sum();
        assert!((sum - 1.0).abs() < 1e-3, "weights summed to {sum}");
    }

    #[test]
    fn solid_image_dominant_color_matches() {
        let d = tmpdir();
        let p = write_solid(&d, "solid.png", [200, 30, 30]);
        let clusters = extract_clusters(&p).unwrap();
        let dominant = clusters
            .iter()
            .max_by(|a, b| a.weight.partial_cmp(&b.weight).unwrap())
            .unwrap();
        assert!(dominant.color.red > 0.6, "red {}", dominant.color.red);
        assert!(dominant.color.green < 0.4);
        assert!(dominant.color.blue < 0.4);
    }

    #[test]
    fn deterministic_across_runs() {
        let d = tmpdir();
        let p = write_solid(&d, "det.png", [90, 140, 60]);
        let a = extract_clusters(&p).unwrap();
        let b = extract_clusters(&p).unwrap();
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b.iter()) {
            assert!((x.color.red - y.color.red).abs() < 1e-5);
            assert!((x.color.green - y.color.green).abs() < 1e-5);
            assert!((x.color.blue - y.color.blue).abs() < 1e-5);
            assert!((x.weight - y.weight).abs() < 1e-5);
        }
    }

    #[test]
    fn missing_file_errors() {
        let r = extract_clusters(std::path::Path::new("/nonexistent/prism/zzz.png"));
        assert!(r.is_err());
    }
}
