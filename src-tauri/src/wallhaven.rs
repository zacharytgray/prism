//! Wallhaven online wallpaper source (keyless public API).
//!
//! We hit `https://wallhaven.cc/api/v1/search` for SFW, high-resolution, wide-ratio results and
//! download chosen images into `~/.config/prism/wallpapers/<category>/` so they flow through the
//! exact same recolor/apply pipeline as local wallpapers. Networking goes through `curl` (already
//! a system dependency and used elsewhere) to avoid pulling a heavy TLS stack into the build.
//!
//! No API key is required for search; results are filtered to `purity=100` (SFW),
//! `atleast=1920x1080`, and 16:9/21:9 ratios so they look right on the ultrawide.

use std::path::PathBuf;
use std::process::Command;

use serde::Serialize;

use crate::{config::OnlineCategory, PrismError};

/// Tags excluded from EVERY search to bias toward real photography. Wallhaven's "general" category
/// is flooded with digital/anime/fantasy art — female-character renders, concept art, CGI — which
/// the keyword alone doesn't constrain. Excluding the art *mediums* (`-tag` = NOT in Wallhaven's
/// `q` syntax) surfaces photographic wallpapers instead. Verified: turns "landscape"/"city"/etc.
/// from digital-art dumps into real photos (with photographer/location tags). Also drops the
/// occasional game screenshot.
const WALLHAVEN_EXCLUDE: &str = "-artwork -illustration -anime -fantasy -render -cgi -painting \
-drawing -digital -manga -3d -concept -vector -gaming";

/// One Wallhaven search hit, trimmed to what the UI + downloader need.
#[derive(Debug, Clone, Serialize)]
pub struct WallhavenResult {
    pub id: String,
    /// Full-resolution image URL (downloaded on apply).
    pub url: String,
    /// Small thumbnail URL (shown in the browse grid).
    pub thumb: String,
    pub resolution: String,
    /// File extension without the dot ("jpg"/"png"), derived from `file_type`.
    pub ext: String,
}

/// Where downloaded online wallpapers are cached, namespaced by category.
pub fn download_dir(category: &str) -> PathBuf {
    // Slugify: lowercase, every run of non-alphanumerics becomes a single dash.
    let slug = category
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("prism")
        .join("wallpapers")
        .join(slug)
}

/// Run `curl` and capture stdout as bytes. `args` are passed verbatim after the common flags.
///
/// `--retry 2 --retry-delay 1 --retry-max-time 6` makes curl auto-retry transient HTTP errors
/// **including 429 Too Many Requests** (Wallhaven rate-limits ~45 req/min), honoring `Retry-After`,
/// but **caps the total retry window at 6s** so a rate-limited request fails fast instead of
/// blocking the UI for minutes. Prism avoids hammering the API in the first place: the browse grid
/// only fetches on first entry + explicit Refresh (rate-limited by a cooldown), never on a poll.
fn curl(args: &[&str]) -> crate::Result<Vec<u8>> {
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "20",
            "--retry",
            "2",
            "--retry-delay",
            "1",
            "--retry-max-time",
            "6",
        ])
        .args(args)
        .output()
        .map_err(|e| PrismError::Other(format!("curl spawn failed: {e}")))?;
    if !out.status.success() {
        let code = out.status.code().unwrap_or(-1);
        let hint = if code == 22 {
            " (Wallhaven rate limit or HTTP error — wait a moment and retry)"
        } else {
            ""
        };
        return Err(PrismError::Other(format!(
            "curl failed ({}){}: {}",
            out.status,
            hint,
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(out.stdout)
}

/// Search Wallhaven for `query`, returning up to one page of trimmed results.
///
/// `sorting` is typically `"random"` (rotation/surprise) or `"toplist"` (browse). The query is
/// URL-encoded via curl's `--data-urlencode` + `--get` so spaces/specials are safe.
pub fn search(query: &str, sorting: &str, page: u32) -> crate::Result<Vec<WallhavenResult>> {
    search_opts(query, sorting, page, false)
}

/// Like [`search`], but `light` biases results toward white (`colors=ffffff`) for Light categories.
pub fn search_opts(
    query: &str,
    sorting: &str,
    page: u32,
    light: bool,
) -> crate::Result<Vec<WallhavenResult>> {
    let page_s = page.max(1).to_string();
    // Quality filters:
    //  - categories=100  -> GENERAL only (no anime, no "people"/screenshot/rice posts)
    //  - purity=100      -> SFW only
    //  - atleast=2560x1440 -> crisp on both the 3440x1440 ultrawide and the portrait panel
    //  - ratios          -> wide formats only, so they're not letterboxed/over-cropped
    //  - favorites/toplist sorting -> community-curated; sinks low-effort AI art that floods random
    let q = format!("q={query} {WALLHAVEN_EXCLUDE}");
    let sort = format!("sorting={sorting}");
    let pg = format!("page={page_s}");
    let mut args = vec![
        "--get",
        "https://wallhaven.cc/api/v1/search",
        "--data-urlencode",
        &q,
        "--data-urlencode",
        "categories=100",
        "--data-urlencode",
        "purity=100",
        "--data-urlencode",
        "atleast=2560x1440",
        "--data-urlencode",
        "ratios=16x9,16x10,21x9,32x9",
        "--data-urlencode",
        &sort,
        "--data-urlencode",
        "topRange=1y",
        "--data-urlencode",
        &pg,
    ];
    if light {
        // Bias toward white-dominant wallpapers (the brightness filter does the rest).
        args.push("--data-urlencode");
        args.push("colors=ffffff");
    }
    let body = curl(&args)?;

    let json: serde_json::Value = serde_json::from_slice(&body)
        .map_err(|e| PrismError::Other(format!("wallhaven: bad JSON: {e}")))?;
    let data = json
        .get("data")
        .and_then(|d| d.as_array())
        .ok_or_else(|| PrismError::Other("wallhaven: no `data` array in response".into()))?;

    let results = data
        .iter()
        .filter_map(|item| {
            let url = item.get("path")?.as_str()?.to_string();
            let thumb = item
                .get("thumbs")
                .and_then(|t| t.get("small").or_else(|| t.get("large")))
                .and_then(|s| s.as_str())
                .unwrap_or(&url)
                .to_string();
            let id = item.get("id").and_then(|i| i.as_str()).unwrap_or("").to_string();
            let resolution = item
                .get("resolution")
                .and_then(|r| r.as_str())
                .unwrap_or("")
                .to_string();
            let ext = match item.get("file_type").and_then(|f| f.as_str()) {
                Some("image/png") => "png",
                _ => "jpg",
            }
            .to_string();
            Some(WallhavenResult { id, url, thumb, resolution, ext })
        })
        .collect();
    Ok(results)
}

/// Page size Wallhaven returns per search request.
const WALLHAVEN_PAGE_SIZE: u32 = 24;
/// How deep the random starting page may go for browse freshness.
const BROWSE_PAGE_CAP: u32 = 30;

/// Browse a category for up to `count` results, biased toward fresh variety.
///
/// `seed` rotates the starting page so each Refresh surfaces a different slice of the deep
/// `favorites` pool instead of the same top page (`seed == 0` → page 1, the canonical top results,
/// used for the first load). Fetches as many consecutive pages as needed to reach `count`, backing
/// off toward page 1 if a deep page comes back empty (sparse categories). Bounded so one browse is
/// at most a handful of API calls.
pub fn browse(query: &str, light: bool, count: u32, seed: u32) -> crate::Result<Vec<WallhavenResult>> {
    let count = count.max(1);
    let pages_needed = count.div_ceil(WALLHAVEN_PAGE_SIZE);
    // seed == 0 → start at page 1 (top results). Otherwise pick a deep page for freshness.
    let mut start = if seed == 0 { 1 } else { 1 + (seed % BROWSE_PAGE_CAP) };

    // If the chosen deep start yields nothing (sparse category), halve toward page 1 and retry once.
    let mut out: Vec<WallhavenResult> = Vec::new();
    let mut backoff = 0;
    while out.is_empty() && backoff < 6 {
        for i in 0..pages_needed {
            let mut page_results = search_opts(query, "favorites", start + i, light)?;
            if page_results.is_empty() {
                break;
            }
            out.append(&mut page_results);
            if out.len() as u32 >= count {
                break;
            }
        }
        if out.is_empty() {
            if start == 1 {
                break;
            }
            start = (start / 2).max(1);
            backoff += 1;
        }
    }

    // De-duplicate by id (consecutive pages of `favorites` can overlap slightly) and cap to count.
    let mut seen = std::collections::HashSet::new();
    out.retain(|r| r.id.is_empty() || seen.insert(r.id.clone()));
    out.truncate(count as usize);
    Ok(out)
}

/// Download `result` into `category`'s cache dir, returning the local path. Skips the network if
/// the file is already cached.
pub fn download(result: &WallhavenResult, category: &str) -> crate::Result<PathBuf> {
    let dir = download_dir(category);
    std::fs::create_dir_all(&dir).map_err(|e| PrismError::Io {
        path: dir.display().to_string(),
        source: e,
    })?;
    let name = if result.id.is_empty() {
        format!("wallhaven.{}", result.ext)
    } else {
        format!("wallhaven-{}.{}", result.id, result.ext)
    };
    let dest = dir.join(name);
    if dest.exists() {
        return Ok(dest);
    }
    // Download to a temp sibling then rename so a partial download is never treated as cached.
    let tmp = dest.with_extension(format!("{}.part", result.ext));
    curl(&["-o", &tmp.to_string_lossy(), &result.url])?;
    std::fs::rename(&tmp, &dest).map_err(|e| PrismError::Io {
        path: dest.display().to_string(),
        source: e,
    })?;
    Ok(dest)
}

/// Local cache path a result WOULD occupy (whether or not it's downloaded yet).
fn cache_path(result: &WallhavenResult, category: &str) -> PathBuf {
    let name = if result.id.is_empty() {
        format!("wallhaven.{}", result.ext)
    } else {
        format!("wallhaven-{}.{}", result.id, result.ext)
    };
    download_dir(category).join(name)
}

/// Mean perceptual luminance (0=black..1=white) of a result's thumbnail, or `None` on fetch/decode
/// failure. Used to keep "Light" categories actually light. Thumbnails are tiny, so this is cheap.
fn thumb_luminance(thumb_url: &str) -> Option<f32> {
    let bytes = curl(&[thumb_url]).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.thumbnail(48, 48).to_rgb8();
    let (mut sum, mut n) = (0f32, 0f32);
    for p in img.pixels() {
        let [r, g, b] = p.0;
        sum += 0.2126 * (r as f32 / 255.0) + 0.7152 * (g as f32 / 255.0) + 0.0722 * (b as f32 / 255.0);
        n += 1.0;
    }
    (n > 0.0).then(|| sum / n)
}

/// Min mean-luminance a wallpaper must have to count as "light".
const LIGHT_MIN_LUMINANCE: f32 = 0.55;

/// Pick a random wallpaper from the enabled categories, download it, and return the local path.
///
/// Used by `Next Wallpaper` / scheduled rotation when the online source is active. For variety it
/// draws from a deep, community-curated pool (`favorites`, a random page across the real depth) and
/// **prefers wallpapers not already downloaded**, so cycling keeps surfacing new options instead of
/// the same top 24. Light categories additionally reject dark candidates by thumbnail luminance.
pub fn random_from_enabled(categories: &[OnlineCategory]) -> crate::Result<PathBuf> {
    let enabled: Vec<&OnlineCategory> = categories.iter().filter(|c| c.enabled).collect();
    if enabled.is_empty() {
        return Err(PrismError::Other(
            "no online categories enabled — tick at least one in the Wallpaper tab".into(),
        ));
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as usize)
        .unwrap_or(0);
    let cat = enabled[nanos % enabled.len()];

    // Deep pool for variety: `favorites` runs to ~hundreds of pages for popular queries. Pick a
    // random page; if a sparse category (e.g. "texture") returns an empty deep page, halve toward
    // page 1 (which always has results) until non-empty.
    const PAGE_CAP: u32 = 40;
    let mut page = 1 + (nanos / 3) as u32 % PAGE_CAP;
    let mut results = search_opts(&cat.query, "favorites", page, cat.light)?;
    let mut tries = 0;
    while results.is_empty() && page > 1 && tries < 6 {
        page = (page / 2).max(1);
        results = search_opts(&cat.query, "favorites", page, cat.light)?;
        tries += 1;
    }
    if results.is_empty() {
        return Err(PrismError::Other(format!(
            "wallhaven returned no results for category `{}` (query `{}`)",
            cat.name, cat.query
        )));
    }

    // Prefer results we haven't downloaded before → fresh options until the page is exhausted.
    let fresh: Vec<&WallhavenResult> = results
        .iter()
        .filter(|r| !cache_path(r, &cat.name).exists())
        .collect();
    let pool: Vec<&WallhavenResult> = if fresh.is_empty() {
        results.iter().collect()
    } else {
        fresh
    };

    // Rotate the starting offset by the clock so repeated calls explore different items.
    let start = (nanos / 7) % pool.len();
    let pick = if cat.light {
        // Light category: scan from the offset for the first genuinely bright thumbnail; if none of
        // a sampled window clears the bar, take the brightest seen.
        let mut best: Option<(&WallhavenResult, f32)> = None;
        let mut chosen: Option<&WallhavenResult> = None;
        for i in 0..pool.len().min(6) {
            let r = pool[(start + i) % pool.len()];
            if let Some(l) = thumb_luminance(&r.thumb) {
                if l >= LIGHT_MIN_LUMINANCE {
                    chosen = Some(r);
                    break;
                }
                if best.map_or(true, |(_, bl)| l > bl) {
                    best = Some((r, l));
                }
            }
        }
        chosen.or(best.map(|(r, _)| r)).unwrap_or(pool[start])
    } else {
        pool[start]
    };
    download(pick, &cat.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_dir_slugifies_category() {
        let d = download_dir("Space / Cosmic");
        assert!(d.ends_with("wallpapers/space-cosmic"), "got {}", d.display());
    }

    #[test]
    fn random_from_enabled_errors_when_none_enabled() {
        let cats = vec![OnlineCategory {
            name: "X".into(),
            query: "x".into(),
            enabled: false,
            light: false,
        }];
        assert!(random_from_enabled(&cats).is_err());
    }
}
