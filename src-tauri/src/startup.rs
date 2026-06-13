//! Boot hygiene + first-run seeding (ARCHITECTURE §2 crash-safety, §10 reconcile).

use std::fs;
use std::path::Path;

use crate::config::PrismConfig;
use crate::omarchy::OmarchyEnv;
use crate::palette::ResolvedPalette;
use crate::theme::expand::expand_all;
use crate::theme::looknfeel::inject_into;
use crate::theme::templates::STATIC_ASSETS;
use crate::PrismError;

/// Event Horizon seed palette, embedded so first-run seeding works without any external file.
const SEED_COLORS_TOML: &str = include_str!("../assets/colors.toml.default");

/// Marker file written into the managed dir so we can recognize a Prism-managed theme and skip
/// re-seeding it.
const MARKER_FILENAME: &str = ".prism-marker";
const MARKER_CONTENT: &str = "This theme directory is managed by Prism. Do not hand-edit.\n";

/// Remove any stale `*.prism-tmp*` dirs left by a crash mid-apply.
///
/// The apply pipeline stages a new theme into a sibling `<slug>.prism-tmp.<pid>.<ms>` directory
/// before the atomic swap; a crash between build and swap leaves that dir behind. Any sibling of
/// the managed theme whose name contains the `.prism-tmp` marker is leftover scratch and is safe
/// to remove (the cross-process apply lock guarantees no live build is in flight at boot).
pub fn cleanup_stale_tmp(themes_dir: &Path) -> crate::Result<()> {
    if !themes_dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(themes_dir).map_err(|e| io_err(themes_dir, e))? {
        let entry = entry.map_err(|e| io_err(themes_dir, e))?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let is_tmp = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.contains(".prism-tmp"))
            .unwrap_or(false);
        if is_tmp {
            // Best-effort: a failure to remove one stale dir should not block boot.
            if let Err(e) = fs::remove_dir_all(&path) {
                tracing::warn!(path = %path.display(), error = %e, "failed to remove stale tmp dir");
            }
        }
    }
    Ok(())
}

/// First run: seed the managed theme dir from the bundled Event Horizon defaults.
///
/// No-op if the managed dir already carries Prism's marker (i.e. it has been seeded or applied
/// before). Seeds `colors.toml` from the embedded EH palette, the 14 expanded templates (with the
/// config's look & feel spliced into `hyprland.conf`), the 8 static assets, an empty
/// `backgrounds/`, and the marker. This gives the GUI a valid managed theme to edit before the
/// first wallpaper-driven recolor.
pub fn first_run_init(env: &OmarchyEnv, cfg: &PrismConfig) -> crate::Result<()> {
    let theme_dir = env.managed_theme_dir(&cfg.managed_theme_slug);
    let marker = theme_dir.join(MARKER_FILENAME);
    if marker.exists() {
        return Ok(()); // already seeded — leave the user's managed theme untouched
    }

    let palette = ResolvedPalette::from_colors_toml(SEED_COLORS_TOML)?;
    let rendered = expand_all(&palette);

    create_dir_all(&theme_dir)?;

    // colors.toml (canonical serialization of the seed).
    write_file(&theme_dir.join("colors.toml"), palette.to_colors_toml().as_bytes())?;

    // 14 expanded templates; hyprland.conf gets the look & feel region spliced in.
    for f in &rendered {
        let content = if f.filename == "hyprland.conf" {
            inject_into(&f.content, &cfg.looknfeel)
        } else {
            f.content.clone()
        };
        write_file(&theme_dir.join(f.filename), content.as_bytes())?;
    }

    // 8 static assets.
    for a in STATIC_ASSETS {
        write_file(&theme_dir.join(a.filename), a.bytes)?;
    }

    // Empty backgrounds/ dir + marker.
    create_dir_all(&theme_dir.join("backgrounds"))?;
    write_file(&marker, MARKER_CONTENT.as_bytes())?;

    Ok(())
}

/// On startup: if rotation is enabled but the timer isn't active, reinstall it.
///
/// Delegates to [`crate::scheduler::reconcile`], which is a no-op when rotation is disabled or the
/// timer is already running. A missing `systemctl` degrades to an error that the caller logs.
pub fn reconcile_on_startup(cfg: &PrismConfig) -> crate::Result<()> {
    crate::scheduler::reconcile(cfg)
}

// ─── helpers ────────────────────────────────────────────────────────────────────

fn io_err(path: &Path, source: std::io::Error) -> PrismError {
    PrismError::Io {
        path: path.display().to_string(),
        source,
    }
}

fn create_dir_all(path: &Path) -> crate::Result<()> {
    fs::create_dir_all(path).map_err(|e| io_err(path, e))
}

fn write_file(path: &Path, bytes: &[u8]) -> crate::Result<()> {
    fs::write(path, bytes).map_err(|e| io_err(path, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn unique_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "prism-startup-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn env_rooted_at(themes_dir: &Path) -> OmarchyEnv {
        OmarchyEnv {
            omarchy_path: PathBuf::from("/nonexistent"),
            bin_dir: PathBuf::from("/nonexistent/bin"),
            user_themes_dir: themes_dir.to_path_buf(),
            current_dir: PathBuf::from("/nonexistent/current"),
            capability: crate::omarchy::OmarchyCapability::Absent,
        }
    }

    #[test]
    fn cleanup_removes_only_tmp_siblings() {
        let themes = unique_dir("cleanup");
        let live = themes.join("prism");
        let tmp1 = themes.join("prism.prism-tmp.123.456");
        let tmp2 = themes.join("prism.prism-tmp.999.000");
        let other = themes.join("nord");
        for d in [&live, &tmp1, &tmp2, &other] {
            fs::create_dir_all(d).unwrap();
            fs::write(d.join("x"), b"x").unwrap();
        }

        cleanup_stale_tmp(&themes).unwrap();

        assert!(live.is_dir(), "live theme preserved");
        assert!(other.is_dir(), "unrelated theme preserved");
        assert!(!tmp1.exists(), "stale tmp removed");
        assert!(!tmp2.exists(), "stale tmp removed");

        let _ = fs::remove_dir_all(&themes);
    }

    #[test]
    fn cleanup_on_missing_dir_is_ok() {
        let themes = unique_dir("missing");
        assert!(cleanup_stale_tmp(&themes).is_ok());
    }

    #[test]
    fn first_run_seeds_managed_dir_and_is_idempotent() {
        let themes = unique_dir("seed");
        let env = env_rooted_at(&themes);
        let cfg = PrismConfig::default();

        first_run_init(&env, &cfg).unwrap();

        let theme_dir = themes.join(&cfg.managed_theme_slug);
        assert!(theme_dir.join("colors.toml").is_file());
        assert!(theme_dir.join("hyprland.conf").is_file());
        assert!(theme_dir.join("walker.css").is_file());
        assert!(theme_dir.join("hyprland.lua").is_file());
        assert!(theme_dir.join(MARKER_FILENAME).is_file());
        assert!(theme_dir.join("backgrounds").is_dir());

        // colors.toml parses back to a valid palette.
        let cs = fs::read_to_string(theme_dir.join("colors.toml")).unwrap();
        let p = ResolvedPalette::from_colors_toml(&cs).unwrap();
        assert_eq!(p.background, "#1c1e26");

        // hyprland.conf carries the spliced look & feel region.
        let hypr = fs::read_to_string(theme_dir.join("hyprland.conf")).unwrap();
        assert!(hypr.contains("rounding = 12"));

        // Second run must NOT overwrite (marker present) — mutate a file and confirm it survives.
        fs::write(theme_dir.join("colors.toml"), b"# user-edited\n").unwrap();
        first_run_init(&env, &cfg).unwrap();
        assert_eq!(
            fs::read_to_string(theme_dir.join("colors.toml")).unwrap(),
            "# user-edited\n"
        );

        let _ = fs::remove_dir_all(&themes);
    }
}
