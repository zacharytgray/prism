//! Omarchy environment probe + script runner (ARCHITECTURE §4.7).
//!
//! `OmarchyEnv::probe()` discovers the omarchy install and degrades gracefully into a
//! `OmarchyCapability` so the rest of Prism never crashes when scripts are missing.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// What omarchy can do on this machine. Probed once at startup, immutable thereafter.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum OmarchyCapability {
    /// Theme refresh + wallpaper set both available.
    Full,
    /// Theme refresh available, wallpaper backend (`omarchy-theme-bg-set`) missing.
    NoWallpaper,
    /// Some scripts present, partial functionality.
    Degraded,
    /// No omarchy scripts found; apply only works in dry-run.
    Absent,
}

/// Resolved omarchy paths + capability. Constructed by [`OmarchyEnv::probe`].
#[derive(Debug, Clone)]
pub struct OmarchyEnv {
    /// `$OMARCHY_PATH` (stock source, read-only), e.g. `~/.local/share/omarchy`.
    pub omarchy_path: PathBuf,
    /// Directory holding omarchy-* scripts, e.g. `~/.local/share/omarchy/bin`.
    pub bin_dir: PathBuf,
    /// `~/.config/omarchy/themes`.
    pub user_themes_dir: PathBuf,
    /// `~/.config/omarchy/current`.
    pub current_dir: PathBuf,
    /// Detected capability level.
    pub capability: OmarchyCapability,
}

impl OmarchyEnv {
    /// Discover the omarchy environment. Never panics; falls back to `Absent`.
    ///
    /// Resolution order for the stock source dir (`omarchy_path`):
    ///   1. `$OMARCHY_PATH` if set,
    ///   2. `~/.local/share/omarchy` (the documented default on this machine),
    ///   3. `/usr/share/omarchy` (package install).
    ///
    /// `bin_dir` is `<omarchy_path>/bin`. The user theme/current dirs are under
    /// `$XDG_CONFIG_HOME` (or `~/.config`). Capability is derived from which of the two key
    /// scripts (`omarchy-theme-refresh`, `omarchy-theme-bg-set`) are reachable — either inside
    /// `bin_dir` or on `PATH`.
    pub fn probe() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));

        let omarchy_path = std::env::var_os("OMARCHY_PATH")
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .or_else(|| {
                let candidate = home.join(".local/share/omarchy");
                candidate.is_dir().then_some(candidate)
            })
            .or_else(|| {
                let candidate = PathBuf::from("/usr/share/omarchy");
                candidate.is_dir().then_some(candidate)
            })
            // Even when nothing is found, keep the documented default so paths are well-formed.
            .unwrap_or_else(|| home.join(".local/share/omarchy"));

        let bin_dir = omarchy_path.join("bin");

        let config_dir = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
        let user_themes_dir = config_dir.join("omarchy").join("themes");
        let current_dir = config_dir.join("omarchy").join("current");

        let has_refresh = script_reachable(&bin_dir, "omarchy-theme-refresh");
        let has_set = script_reachable(&bin_dir, "omarchy-theme-set");
        let has_bg_set = script_reachable(&bin_dir, "omarchy-theme-bg-set");

        let capability = match (has_refresh || has_set, has_bg_set) {
            (true, true) => OmarchyCapability::Full,
            (true, false) => OmarchyCapability::NoWallpaper,
            // bg-set present but no refresh/set is a broken/partial install.
            (false, true) => OmarchyCapability::Degraded,
            (false, false) => OmarchyCapability::Absent,
        };

        OmarchyEnv {
            omarchy_path,
            bin_dir,
            user_themes_dir,
            current_dir,
            capability,
        }
    }

    /// `user_themes_dir / slug` — the managed theme directory for a given slug.
    pub fn managed_theme_dir(&self, slug: &str) -> PathBuf {
        self.user_themes_dir.join(slug)
    }

    /// Run an omarchy script by name with the given args, mapping failures into [`PrismError`].
    ///
    /// Prefers `<bin_dir>/<name>`; falls back to a bare command name resolved on `PATH`. A missing
    /// executable maps to [`PrismError::ScriptNotFound`]; a non-zero exit to
    /// [`PrismError::ScriptFailed`].
    pub fn run_script(&self, name: &'static str, args: &[&OsStr]) -> crate::Result<()> {
        let candidate = self.bin_dir.join(name);
        let program: PathBuf = if candidate.is_file() {
            candidate
        } else {
            PathBuf::from(name)
        };

        let status = std::process::Command::new(&program)
            .args(args)
            .status()
            .map_err(|source| crate::PrismError::ScriptNotFound { script: name, source })?;

        if status.success() {
            Ok(())
        } else {
            Err(crate::PrismError::ScriptFailed {
                script: name,
                code: status.code(),
            })
        }
    }
}

/// Is `name` runnable — either as `<bin_dir>/<name>` or as a bare command on `PATH`?
fn script_reachable(bin_dir: &Path, name: &str) -> bool {
    if bin_dir.join(name).is_file() {
        return true;
    }
    which::which(name).is_ok()
}
