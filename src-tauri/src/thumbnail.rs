//! Cached wallpaper thumbnails.
//!
//! The grid was loading 30+ full-resolution wallpapers (multi-MB each) directly as `<img>`
//! sources — slow to fetch/decode and the reason the Wallpaper tab "takes forever". Instead we
//! decode each source once, downscale to a small JPEG cached under
//! `~/.config/prism/thumbnails/`, and the UI loads those tiny files via the asset protocol.
//!
//! Cache key = hash(absolute path + mtime + target width), so edits/replacements regenerate and
//! stale thumbs never linger. Generation is best-effort: any failure falls back to the original
//! path so the UI still shows the wallpaper (just unoptimized).

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// Target thumbnail width in px. Height is bounded generously to preserve any aspect ratio.
const THUMB_W: u32 = 480;

/// `~/.config/prism/thumbnails/` (inside the asset-protocol scope).
pub fn cache_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("prism")
        .join("thumbnails")
}

/// Stable cache filename for `src` (path + mtime + width hashed).
fn thumb_name(src: &Path) -> String {
    let mtime = std::fs::metadata(src)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    src.hash(&mut h);
    mtime.hash(&mut h);
    THUMB_W.hash(&mut h);
    format!("{:016x}.jpg", h.finish())
}

/// Return a cached thumbnail path for `src`, generating it on a cache miss. On any failure
/// (decode/encode/io) returns `src` itself so the caller always has a usable image path.
pub fn ensure(src: &Path) -> PathBuf {
    let out = cache_dir().join(thumb_name(src));
    if out.exists() {
        return out;
    }
    match generate(src, &out) {
        Some(()) => out,
        None => src.to_path_buf(),
    }
}

/// Decode `src` (by content, not extension), downscale, and write a JPEG to `out`.
fn generate(src: &Path, out: &Path) -> Option<()> {
    let img = image::ImageReader::open(src)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    // `thumbnail` is a fast, aspect-preserving downscale (caps both dimensions).
    let thumb = img.thumbnail(THUMB_W, THUMB_W * 4);
    std::fs::create_dir_all(out.parent()?).ok()?;
    // Write to a temp sibling then rename so a concurrent reader never sees a half-written file.
    let tmp = out.with_extension("jpg.tmp");
    thumb
        .to_rgb8()
        .save_with_format(&tmp, image::ImageFormat::Jpeg)
        .ok()?;
    std::fs::rename(&tmp, out).ok()?;
    Some(())
}

/// Generate/resolve thumbnails for many sources in parallel (bounded thread fan-out), preserving
/// input order. First call for a set is the only slow one; subsequent calls hit the cache.
pub fn ensure_many(paths: &[PathBuf]) -> Vec<PathBuf> {
    if paths.is_empty() {
        return Vec::new();
    }
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8);
    let chunk_size = paths.len().div_ceil(workers).max(1);

    std::thread::scope(|scope| {
        let handles: Vec<_> = paths
            .chunks(chunk_size)
            .map(|chunk| scope.spawn(move || chunk.iter().map(|p| ensure(p)).collect::<Vec<_>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumb_name_is_stable_and_extensioned() {
        let p = Path::new("/tmp/does-not-exist-prism.png");
        let a = thumb_name(p);
        let b = thumb_name(p);
        assert_eq!(a, b);
        assert!(a.ends_with(".jpg"));
    }

    #[test]
    fn ensure_falls_back_to_source_on_bad_image() {
        // A non-image path must not panic; ensure() returns the source path on failure.
        let p = PathBuf::from("/tmp/prism-not-an-image.png");
        assert_eq!(ensure(&p), p);
    }

    #[test]
    fn ensure_many_preserves_order_and_length() {
        let paths: Vec<PathBuf> = (0..5)
            .map(|i| PathBuf::from(format!("/tmp/prism-missing-{i}.png")))
            .collect();
        let out = ensure_many(&paths);
        assert_eq!(out, paths); // all fall back to source, order preserved
    }
}
