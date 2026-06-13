//! Wallpaper discovery + rotation pick (ARCHITECTURE §10, MANIFEST).
//!
//! Provides:
//! - [`is_supported`]           — extension filter for image files
//! - [`scan_dirs`]              — recursive scan across configured source directories
//! - [`list_in_category`]       — list existing paths from a named category
//! - [`rotation_next`]          — round-robin pick after the current wallpaper
//! - [`rotation_candidates`]    — resolve the candidate set for the scheduler

use std::path::{Path, PathBuf};

use crate::config::{Category, PrismConfig};

/// Supported wallpaper file extensions (lowercase).
const SUPPORTED_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "avif"];

/// Returns `true` if `path` has a supported image extension (case-insensitive).
pub fn is_supported(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUPPORTED_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Filenames that are images but are NOT wallpapers — Omarchy theme dirs ship preview/lock
/// screenshots and branding alongside the real `backgrounds/`. Excluded from recursive scans so
/// the wallpaper list isn't polluted when a themes/ tree is a configured source.
fn is_excluded_image(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        name.as_str(),
        "preview.png" | "preview-unlock.png" | "unlock.png" | "icon.png" | "logo.png"
    )
}

/// Recursively scan every directory in `dirs`, returning **sorted** absolute paths of
/// supported image files that currently exist on disk.
///
/// Directories that cannot be read are silently skipped (e.g. unmounted drives, missing dirs).
/// Symbolic links are followed.
pub fn scan_dirs(dirs: &[PathBuf]) -> crate::Result<Vec<PathBuf>> {
    let mut found: Vec<PathBuf> = Vec::new();

    for dir in dirs {
        scan_dir_recursive(dir, &mut found);
    }

    found.sort();
    found.dedup();
    Ok(found)
}

/// Walk a single directory tree, appending supported images to `out`.
fn scan_dir_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    let read_dir = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return, // directory absent or unreadable — skip silently
    };

    for entry in read_dir.flatten() {
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => continue,
        };

        if file_type.is_dir() {
            // Don't descend into VCS / hidden metadata dirs (theme repos carry a .git tree).
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == ".git" || name == "node_modules" {
                continue;
            }
            scan_dir_recursive(&path, out);
        } else if (file_type.is_file() || file_type.is_symlink()) && !is_excluded_image(&path) {
            // Follow symlinks: check the actual path.
            let resolved = if file_type.is_symlink() {
                match std::fs::canonicalize(&path) {
                    Ok(p) => p,
                    Err(_) => continue,
                }
            } else {
                match std::fs::canonicalize(&path) {
                    Ok(p) => p,
                    Err(_) => path.clone(),
                }
            };
            if is_supported(&resolved) && resolved.exists() {
                out.push(resolved);
            }
        }
    }
}

/// Return the subset of `category.paths` whose files currently exist on disk, sorted.
///
/// Paths that no longer exist are silently skipped (removable media / deleted files).
pub fn list_in_category(category: &Category) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = category
        .paths
        .iter()
        .filter(|p| p.exists() && is_supported(p))
        .cloned()
        .collect();
    paths.sort();
    paths
}

/// Pick the next wallpaper (round-robin) after `current` among `candidates`.
///
/// - If `current` is found in `candidates`, returns the entry at `(idx + 1) % len`.
/// - If `current` is `None` or not found, returns `candidates[0]`.
/// - Returns `None` only when `candidates` is empty.
pub fn rotation_next(candidates: &[PathBuf], current: Option<&Path>) -> Option<PathBuf> {
    if candidates.is_empty() {
        return None;
    }
    let next_idx = match current.and_then(|c| candidates.iter().position(|p| p == c)) {
        Some(idx) => (idx + 1) % candidates.len(),
        None => 0,
    };
    Some(candidates[next_idx].clone())
}

/// Resolve the wallpaper candidate set for rotation, honoring `schedule.category_filter`.
///
/// - If `category_filter` is empty, scans all `wallpaper_dirs` and returns every discovered image.
/// - Otherwise, returns the paths from the matching category (filtered to files that exist).
/// - Paths that do not exist on disk are always excluded.
pub fn rotation_candidates(cfg: &PrismConfig) -> crate::Result<Vec<PathBuf>> {
    if cfg.schedule.category_filter.is_empty() {
        scan_dirs(&cfg.wallpaper_dirs)
    } else {
        let filter = &cfg.schedule.category_filter;
        let paths = cfg
            .categories
            .iter()
            .find(|c| &c.name == filter)
            .map(|c| {
                c.paths
                    .iter()
                    .filter(|p| p.exists() && is_supported(p))
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Ok(paths)
    }
}

/// Pick the next wallpaper to apply, honoring the configured source.
///
/// - Online source active (`cfg.online.enabled`): fetch a random wallpaper from the enabled
///   Wallhaven categories (downloaded to the local cache).
/// - Otherwise: round-robin the local `rotation_candidates` after `last_applied`.
///
/// Shared by `prism next`, `rotate-tick`, and the tray "Next Wallpaper" action.
pub fn pick_next(cfg: &PrismConfig) -> crate::Result<PathBuf> {
    if cfg.online.enabled {
        return crate::wallhaven::random_from_enabled(&cfg.online.categories);
    }
    let candidates = rotation_candidates(cfg)?;
    if candidates.is_empty() {
        return Err(crate::PrismError::Other(
            "no wallpaper candidates found; add a directory or enable an online category".into(),
        ));
    }
    let current = cfg.last_applied.as_ref().map(|la| la.wallpaper_path.clone());
    rotation_next(&candidates, current.as_deref())
        .ok_or_else(|| crate::PrismError::Other("rotation_next returned None".into()))
}

// ─── Unit tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir() -> PathBuf {
        let d = std::env::temp_dir()
            .join(format!("prism-wallpaper-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"").unwrap();
    }

    // ── is_supported ──────────────────────────────────────────────────────

    #[test]
    fn supported_extensions_accepted() {
        for ext in &["png", "jpg", "jpeg", "webp", "avif", "PNG", "JPG", "JPEG"] {
            let p = PathBuf::from(format!("test.{ext}"));
            assert!(is_supported(&p), "expected {ext} to be supported");
        }
    }

    #[test]
    fn unsupported_extensions_rejected() {
        for ext in &["gif", "bmp", "tiff", "mp4", "txt", ""] {
            let p = PathBuf::from(format!("test.{ext}"));
            assert!(!is_supported(&p), "expected {ext} to be rejected");
        }
    }

    #[test]
    fn path_without_extension_rejected() {
        assert!(!is_supported(Path::new("wallpaper")));
    }

    // ── scan_dirs ──────────────────────────────────────────────────────────

    #[test]
    fn scan_empty_dir_returns_empty() {
        let base = temp_dir().join("scan_empty");
        fs::create_dir_all(&base).unwrap();
        let result = scan_dirs(&[base]).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn scan_missing_dir_returns_empty() {
        let missing = PathBuf::from("/tmp/prism-definitely-does-not-exist-xyzzy-99");
        let result = scan_dirs(&[missing]).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn scan_finds_images_recursively() {
        let base = temp_dir().join("scan_recursive");
        let sub = base.join("sub");
        fs::create_dir_all(&sub).unwrap();
        touch(&base.join("a.png"));
        touch(&base.join("b.jpg"));
        touch(&sub.join("c.jpeg"));
        touch(&base.join("ignored.txt"));

        let result = scan_dirs(&[base.clone()]).unwrap();
        // Canonicalized paths — resolve what we expect.
        let canon_a = fs::canonicalize(base.join("a.png")).unwrap();
        let canon_b = fs::canonicalize(base.join("b.jpg")).unwrap();
        let canon_c = fs::canonicalize(sub.join("c.jpeg")).unwrap();

        assert!(result.contains(&canon_a), "missing a.png");
        assert!(result.contains(&canon_b), "missing b.jpg");
        assert!(result.contains(&canon_c), "missing c.jpeg in subdirectory");
        assert!(!result.iter().any(|p| p.extension().and_then(|e| e.to_str()) == Some("txt")));
    }

    #[test]
    fn scan_result_is_sorted_and_deduplicated() {
        let base = temp_dir().join("scan_dedup");
        fs::create_dir_all(&base).unwrap();
        touch(&base.join("z.png"));
        touch(&base.join("a.png"));
        touch(&base.join("m.jpg"));

        // Pass the same dir twice to exercise deduplication.
        let result = scan_dirs(&[base.clone(), base.clone()]).unwrap();
        assert_eq!(result, {
            let mut s = result.clone();
            s.sort();
            s.dedup();
            s
        });
    }

    #[test]
    fn scan_multiple_dirs_merged() {
        let base = temp_dir().join("scan_multi");
        let dir1 = base.join("d1");
        let dir2 = base.join("d2");
        fs::create_dir_all(&dir1).unwrap();
        fs::create_dir_all(&dir2).unwrap();
        touch(&dir1.join("one.webp"));
        touch(&dir2.join("two.avif"));

        let result = scan_dirs(&[dir1.clone(), dir2.clone()]).unwrap();
        let c1 = fs::canonicalize(dir1.join("one.webp")).unwrap();
        let c2 = fs::canonicalize(dir2.join("two.avif")).unwrap();
        assert!(result.contains(&c1));
        assert!(result.contains(&c2));
    }

    // ── list_in_category ──────────────────────────────────────────────────

    #[test]
    fn list_in_category_filters_nonexistent() {
        let base = temp_dir().join("cat_filter");
        fs::create_dir_all(&base).unwrap();
        let real = base.join("real.jpg");
        touch(&real);

        let cat = Category {
            name: "test".into(),
            paths: vec![
                real.clone(),
                PathBuf::from("/nonexistent/ghost.jpg"),
            ],
        };
        let result = list_in_category(&cat);
        assert_eq!(result.len(), 1);
        assert!(result[0] == real);
    }

    #[test]
    fn list_in_category_filters_unsupported_ext() {
        let base = temp_dir().join("cat_ext");
        fs::create_dir_all(&base).unwrap();
        let good = base.join("good.png");
        let bad = base.join("bad.gif");
        touch(&good);
        touch(&bad);

        let cat = Category {
            name: "x".into(),
            paths: vec![good.clone(), bad.clone()],
        };
        let result = list_in_category(&cat);
        assert_eq!(result.len(), 1);
        assert!(result[0] == good);
    }

    #[test]
    fn list_in_category_empty() {
        let cat = Category {
            name: "empty".into(),
            paths: vec![],
        };
        assert!(list_in_category(&cat).is_empty());
    }

    // ── rotation_next ─────────────────────────────────────────────────────

    #[test]
    fn rotation_next_empty_returns_none() {
        assert_eq!(rotation_next(&[], None), None);
    }

    #[test]
    fn rotation_next_no_current_returns_first() {
        let candidates = vec![
            PathBuf::from("/a/1.png"),
            PathBuf::from("/a/2.png"),
            PathBuf::from("/a/3.png"),
        ];
        assert_eq!(rotation_next(&candidates, None), Some(PathBuf::from("/a/1.png")));
    }

    #[test]
    fn rotation_next_wraps_around() {
        let candidates = vec![
            PathBuf::from("/a/1.png"),
            PathBuf::from("/a/2.png"),
            PathBuf::from("/a/3.png"),
        ];
        let last = Path::new("/a/3.png");
        assert_eq!(rotation_next(&candidates, Some(last)), Some(PathBuf::from("/a/1.png")));
    }

    #[test]
    fn rotation_next_advances_by_one() {
        let candidates = vec![
            PathBuf::from("/a/1.png"),
            PathBuf::from("/a/2.png"),
            PathBuf::from("/a/3.png"),
        ];
        let current = Path::new("/a/1.png");
        assert_eq!(rotation_next(&candidates, Some(current)), Some(PathBuf::from("/a/2.png")));
    }

    #[test]
    fn rotation_next_unknown_current_returns_first() {
        let candidates = vec![
            PathBuf::from("/a/1.png"),
            PathBuf::from("/a/2.png"),
        ];
        let unknown = Path::new("/a/unknown.png");
        assert_eq!(rotation_next(&candidates, Some(unknown)), Some(PathBuf::from("/a/1.png")));
    }

    #[test]
    fn rotation_next_single_candidate_always_returns_it() {
        let candidates = vec![PathBuf::from("/a/only.png")];
        let only = Path::new("/a/only.png");
        assert_eq!(rotation_next(&candidates, Some(only)), Some(PathBuf::from("/a/only.png")));
        assert_eq!(rotation_next(&candidates, None), Some(PathBuf::from("/a/only.png")));
    }

    // ── rotation_candidates ───────────────────────────────────────────────

    #[test]
    fn rotation_candidates_empty_filter_scans_dirs() {
        let base = temp_dir().join("rot_cand_scan");
        fs::create_dir_all(&base).unwrap();
        touch(&base.join("w1.png"));
        touch(&base.join("w2.jpg"));

        let cfg = PrismConfig {
            wallpaper_dirs: vec![base.clone()],
            schedule: crate::config::Schedule {
                enabled: true,
                interval_days: 1,
                category_filter: String::new(),
                last_rotated_at: String::new(),
            },
            ..Default::default()
        };
        let result = rotation_candidates(&cfg).unwrap();
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn rotation_candidates_category_filter_uses_category_paths() {
        let base = temp_dir().join("rot_cand_cat");
        fs::create_dir_all(&base).unwrap();
        let p1 = base.join("c1.png");
        let p2 = base.join("c2.png");
        let p3 = base.join("other.png");
        touch(&p1);
        touch(&p2);
        touch(&p3);

        let cfg = PrismConfig {
            wallpaper_dirs: vec![base.clone()],
            categories: vec![
                crate::config::Category {
                    name: "Nature".into(),
                    paths: vec![p1.clone(), p2.clone()],
                },
            ],
            schedule: crate::config::Schedule {
                enabled: true,
                interval_days: 1,
                category_filter: "Nature".into(),
                last_rotated_at: String::new(),
            },
            ..Default::default()
        };
        let result = rotation_candidates(&cfg).unwrap();
        assert_eq!(result.len(), 2);
        assert!(result.contains(&p1));
        assert!(result.contains(&p2));
        assert!(!result.contains(&p3));
    }

    #[test]
    fn rotation_candidates_unknown_category_returns_empty() {
        let cfg = PrismConfig {
            wallpaper_dirs: vec![],
            categories: vec![],
            schedule: crate::config::Schedule {
                enabled: true,
                interval_days: 1,
                category_filter: "Nonexistent".into(),
                last_rotated_at: String::new(),
            },
            ..Default::default()
        };
        let result = rotation_candidates(&cfg).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn rotation_candidates_filters_missing_files_from_category() {
        let base = temp_dir().join("rot_cand_missing");
        fs::create_dir_all(&base).unwrap();
        let real = base.join("real.jpg");
        touch(&real);

        let cfg = PrismConfig {
            wallpaper_dirs: vec![],
            categories: vec![crate::config::Category {
                name: "Test".into(),
                paths: vec![real.clone(), PathBuf::from("/nope/ghost.jpg")],
            }],
            schedule: crate::config::Schedule {
                enabled: true,
                interval_days: 1,
                category_filter: "Test".into(),
                last_rotated_at: String::new(),
            },
            ..Default::default()
        };
        let result = rotation_candidates(&cfg).unwrap();
        assert_eq!(result.len(), 1);
        assert!(result.contains(&real));
    }
}
