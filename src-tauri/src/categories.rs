//! Category CRUD + rotation candidates (ARCHITECTURE §7, MANIFEST).
//!
//! All functions operate on the **in-memory** [`PrismConfig`]; the caller is responsible
//! for persisting changes via [`crate::config::save`] when required (IPC wrappers do this).
//!
//! Paths stored in categories are **canonicalized** absolute paths so that two references to
//! the same file via different symlink chains compare equal. Paths that do not exist on disk
//! at the time of tagging are stored as-is (the user may have a removable drive mounted
//! intermittently).

use std::path::{Path, PathBuf};

use crate::config::{Category, PrismConfig};

/// Add a canonical wallpaper path to a category, creating the category if it doesn't exist.
///
/// If the path is already present in the category it is not duplicated.
/// The path is canonicalized when possible; if canonicalization fails the original path is used.
pub fn tag_wallpaper(cfg: &mut PrismConfig, category: &str, path: &Path) -> crate::Result<()> {
    let canonical = canonicalize_best_effort(path);

    match cfg.categories.iter_mut().find(|c| c.name == category) {
        Some(cat) => {
            if !cat.paths.contains(&canonical) {
                cat.paths.push(canonical);
            }
        }
        None => {
            cfg.categories.push(Category {
                name: category.to_owned(),
                paths: vec![canonical],
            });
        }
    }
    Ok(())
}

/// Remove a wallpaper path from a category.
///
/// No-op if the category or path doesn't exist.
pub fn untag_wallpaper(cfg: &mut PrismConfig, category: &str, path: &Path) -> crate::Result<()> {
    let canonical = canonicalize_best_effort(path);
    if let Some(cat) = cfg.categories.iter_mut().find(|c| c.name == category) {
        cat.paths.retain(|p| p != &canonical);
    }
    Ok(())
}

/// Create a new category with the given `name` and initial `paths`, or merge `paths` into an
/// existing category of the same name (deduplicating). Returns the resulting [`Category`].
pub fn add_category(
    cfg: &mut PrismConfig,
    name: &str,
    paths: Vec<PathBuf>,
) -> crate::Result<Category> {
    let canonical_paths: Vec<PathBuf> =
        paths.iter().map(|p| canonicalize_best_effort(p)).collect();

    match cfg.categories.iter_mut().find(|c| c.name == name) {
        Some(cat) => {
            for p in canonical_paths {
                if !cat.paths.contains(&p) {
                    cat.paths.push(p);
                }
            }
            Ok(cat.clone())
        }
        None => {
            // Deduplicate the provided paths before creating.
            let mut deduped: Vec<PathBuf> = Vec::new();
            for p in canonical_paths {
                if !deduped.contains(&p) {
                    deduped.push(p);
                }
            }
            let cat = Category {
                name: name.to_owned(),
                paths: deduped,
            };
            cfg.categories.push(cat.clone());
            Ok(cat)
        }
    }
}

/// Remove a category by name. No-op if not found.
pub fn remove_category(cfg: &mut PrismConfig, name: &str) -> crate::Result<()> {
    cfg.categories.retain(|c| c.name != name);
    Ok(())
}

/// Rename an existing category. No-op if `from` is not found.
pub fn rename_category(cfg: &mut PrismConfig, from: &str, to: &str) -> crate::Result<()> {
    if let Some(cat) = cfg.categories.iter_mut().find(|c| c.name == from) {
        cat.name = to.to_owned();
    }
    Ok(())
}

/// Alias of [`remove_category`] retained for the manifest API surface.
pub fn delete_category(cfg: &mut PrismConfig, name: &str) -> crate::Result<()> {
    remove_category(cfg, name)
}

/// Resolve the wallpaper candidate set for rotation given the schedule's category filter.
///
/// - Empty `category_filter` → scan all `wallpaper_dirs` on disk.
/// - Named filter → return the matching category's paths that currently exist on disk.
///
/// This function does **not** modify config; it delegates disk scanning to [`crate::wallpaper`].
pub fn rotation_candidates(cfg: &PrismConfig) -> crate::Result<Vec<PathBuf>> {
    crate::wallpaper::rotation_candidates(cfg)
}

// ─── Private helpers ─────────────────────────────────────────────────────────

/// Try to canonicalize `path`; fall back to the original if canonicalization fails
/// (e.g., file doesn't exist yet).
fn canonicalize_best_effort(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

// ─── Unit tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir_for(label: &str) -> PathBuf {
        let d = std::env::temp_dir()
            .join(format!("prism-cat-{}-{}", label, std::process::id()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn touch(path: &Path) {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).unwrap();
        }
        fs::write(path, b"").unwrap();
    }

    fn empty_cfg() -> PrismConfig {
        PrismConfig::default()
    }

    // ── tag_wallpaper ─────────────────────────────────────────────────────

    #[test]
    fn tag_creates_category_when_absent() {
        let base = temp_dir_for("tag_create");
        let img = base.join("a.jpg");
        touch(&img);

        let mut cfg = empty_cfg();
        tag_wallpaper(&mut cfg, "Dark", &img).unwrap();

        assert_eq!(cfg.categories.len(), 1);
        assert_eq!(cfg.categories[0].name, "Dark");
        assert_eq!(cfg.categories[0].paths.len(), 1);
    }

    #[test]
    fn tag_appends_to_existing_category() {
        let base = temp_dir_for("tag_append");
        let img1 = base.join("a.jpg");
        let img2 = base.join("b.jpg");
        touch(&img1);
        touch(&img2);

        let mut cfg = empty_cfg();
        tag_wallpaper(&mut cfg, "Dark", &img1).unwrap();
        tag_wallpaper(&mut cfg, "Dark", &img2).unwrap();

        assert_eq!(cfg.categories.len(), 1);
        assert_eq!(cfg.categories[0].paths.len(), 2);
    }

    #[test]
    fn tag_does_not_duplicate() {
        let base = temp_dir_for("tag_dedup");
        let img = base.join("a.jpg");
        touch(&img);

        let mut cfg = empty_cfg();
        tag_wallpaper(&mut cfg, "Dark", &img).unwrap();
        tag_wallpaper(&mut cfg, "Dark", &img).unwrap();

        assert_eq!(cfg.categories[0].paths.len(), 1);
    }

    #[test]
    fn tag_wallpaper_can_belong_to_multiple_categories() {
        let base = temp_dir_for("tag_multi");
        let img = base.join("a.jpg");
        touch(&img);

        let mut cfg = empty_cfg();
        tag_wallpaper(&mut cfg, "Dark", &img).unwrap();
        tag_wallpaper(&mut cfg, "Nature", &img).unwrap();

        assert_eq!(cfg.categories.len(), 2);
        for cat in &cfg.categories {
            assert_eq!(cat.paths.len(), 1);
        }
    }

    // ── untag_wallpaper ───────────────────────────────────────────────────

    #[test]
    fn untag_removes_path() {
        let base = temp_dir_for("untag");
        let img = base.join("a.jpg");
        touch(&img);

        let mut cfg = empty_cfg();
        tag_wallpaper(&mut cfg, "Dark", &img).unwrap();
        untag_wallpaper(&mut cfg, "Dark", &img).unwrap();

        assert_eq!(cfg.categories[0].paths.len(), 0);
    }

    #[test]
    fn untag_noop_when_category_missing() {
        let mut cfg = empty_cfg();
        let result = untag_wallpaper(&mut cfg, "NoSuchCat", Path::new("/a/x.jpg"));
        assert!(result.is_ok());
    }

    #[test]
    fn untag_noop_when_path_not_in_category() {
        let base = temp_dir_for("untag_missing_path");
        let img = base.join("a.jpg");
        touch(&img);

        let mut cfg = empty_cfg();
        tag_wallpaper(&mut cfg, "Dark", &img).unwrap();
        // untag a different path
        untag_wallpaper(&mut cfg, "Dark", Path::new("/totally/different.jpg")).unwrap();
        assert_eq!(cfg.categories[0].paths.len(), 1);
    }

    // ── add_category ──────────────────────────────────────────────────────

    #[test]
    fn add_category_creates_new() {
        let base = temp_dir_for("add_new");
        let img1 = base.join("a.jpg");
        let img2 = base.join("b.jpg");
        touch(&img1);
        touch(&img2);

        let mut cfg = empty_cfg();
        let cat = add_category(&mut cfg, "Nature", vec![img1.clone(), img2.clone()]).unwrap();
        assert_eq!(cat.name, "Nature");
        assert_eq!(cat.paths.len(), 2);
        assert_eq!(cfg.categories.len(), 1);
    }

    #[test]
    fn add_category_merges_into_existing() {
        let base = temp_dir_for("add_merge");
        let img1 = base.join("a.jpg");
        let img2 = base.join("b.jpg");
        let img3 = base.join("c.jpg");
        touch(&img1);
        touch(&img2);
        touch(&img3);

        let mut cfg = empty_cfg();
        add_category(&mut cfg, "Nature", vec![img1.clone(), img2.clone()]).unwrap();
        let merged = add_category(&mut cfg, "Nature", vec![img3.clone()]).unwrap();

        assert_eq!(merged.paths.len(), 3);
        assert_eq!(cfg.categories.len(), 1);
    }

    #[test]
    fn add_category_deduplicates_initial_paths() {
        let base = temp_dir_for("add_dedup");
        let img = base.join("a.jpg");
        touch(&img);

        let mut cfg = empty_cfg();
        let cat = add_category(&mut cfg, "Dark", vec![img.clone(), img.clone()]).unwrap();
        assert_eq!(cat.paths.len(), 1);
    }

    #[test]
    fn add_category_merge_does_not_duplicate() {
        let base = temp_dir_for("add_merge_dedup");
        let img = base.join("a.jpg");
        touch(&img);

        let mut cfg = empty_cfg();
        add_category(&mut cfg, "Dark", vec![img.clone()]).unwrap();
        add_category(&mut cfg, "Dark", vec![img.clone()]).unwrap();
        assert_eq!(cfg.categories[0].paths.len(), 1);
    }

    // ── remove_category / delete_category ─────────────────────────────────

    #[test]
    fn remove_category_deletes_it() {
        let mut cfg = empty_cfg();
        cfg.categories.push(Category {
            name: "ToRemove".into(),
            paths: vec![],
        });
        remove_category(&mut cfg, "ToRemove").unwrap();
        assert!(cfg.categories.is_empty());
    }

    #[test]
    fn remove_category_noop_when_absent() {
        let mut cfg = empty_cfg();
        let result = remove_category(&mut cfg, "Ghost");
        assert!(result.is_ok());
    }

    #[test]
    fn delete_category_is_alias_of_remove() {
        let mut cfg = empty_cfg();
        cfg.categories.push(Category {
            name: "X".into(),
            paths: vec![],
        });
        delete_category(&mut cfg, "X").unwrap();
        assert!(cfg.categories.is_empty());
    }

    // ── rename_category ───────────────────────────────────────────────────

    #[test]
    fn rename_category_changes_name() {
        let mut cfg = empty_cfg();
        cfg.categories.push(Category {
            name: "OldName".into(),
            paths: vec![PathBuf::from("/a/x.jpg")],
        });
        rename_category(&mut cfg, "OldName", "NewName").unwrap();
        assert_eq!(cfg.categories[0].name, "NewName");
        assert_eq!(cfg.categories[0].paths.len(), 1);
    }

    #[test]
    fn rename_category_noop_when_not_found() {
        let mut cfg = empty_cfg();
        let result = rename_category(&mut cfg, "DoesNotExist", "NewName");
        assert!(result.is_ok());
        assert!(cfg.categories.is_empty());
    }

    // ── rotation_candidates ───────────────────────────────────────────────
    // These tests exercise the integration between categories and the wallpaper scanner.
    // Full edge cases are in wallpaper.rs tests; we just verify the routing logic here.

    #[test]
    fn rotation_candidates_empty_filter_delegates_to_scan() {
        let base = temp_dir_for("rot_cand_delegated");
        fs::write(base.join("w.png"), b"").unwrap();

        let cfg = PrismConfig {
            wallpaper_dirs: vec![base.clone()],
            schedule: crate::config::Schedule {
                category_filter: String::new(),
                enabled: true,
                interval_days: 1,
                last_rotated_at: String::new(),
            },
            ..Default::default()
        };
        let result = rotation_candidates(&cfg).unwrap();
        assert!(!result.is_empty());
    }

    #[test]
    fn rotation_candidates_named_filter_uses_category() {
        let base = temp_dir_for("rot_cand_named");
        let img = base.join("x.jpg");
        touch(&img);

        let cfg = PrismConfig {
            wallpaper_dirs: vec![],
            categories: vec![Category {
                name: "MySet".into(),
                paths: vec![img.clone()],
            }],
            schedule: crate::config::Schedule {
                category_filter: "MySet".into(),
                enabled: true,
                interval_days: 1,
                last_rotated_at: String::new(),
            },
            ..Default::default()
        };
        let result = rotation_candidates(&cfg).unwrap();
        assert_eq!(result.len(), 1);
        assert!(result[0] == img);
    }
}
