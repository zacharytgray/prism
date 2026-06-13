//! Managed-dir write enforcement (ARCHITECTURE §9). Every write that Prism performs
//! automatically must target an allowed directory; the global look&feel path is widened only
//! by explicit, confirmed action.

use std::path::{Component, Path, PathBuf};

use crate::PrismError;

/// Guards writes to a fixed allow-list of allowed prefixes (directories) plus, optionally, a set
/// of exact allowed files (the global look&feel path).
#[derive(Debug, Clone)]
pub struct ScopeGuard {
    /// Directory prefixes a write target may live under.
    allowed: Vec<PathBuf>,
    /// Exact files that are permitted regardless of their parent directory (e.g. the global
    /// `~/.config/hypr/looknfeel.conf`).
    allowed_files: Vec<PathBuf>,
}

impl ScopeGuard {
    /// Allow only the managed theme directory and its tmp sibling (`<dir>.prism-tmp`).
    ///
    /// The tmp sibling is where a new theme is staged before the atomic swap, so it must be
    /// writable too. Paths are lexically normalized (the targets generally do not exist yet, so
    /// `canonicalize` cannot be used) so the `starts_with` check is robust to `.`/`..` segments.
    pub fn managed_only(managed_dir: &Path) -> Self {
        let mut allowed = vec![normalize(managed_dir)];
        // The sibling tmp build dir: `<managed_dir>.prism-tmp`.
        allowed.push(normalize(&managed_dir.with_extension("prism-tmp")));
        ScopeGuard {
            allowed,
            allowed_files: Vec::new(),
        }
    }

    /// Allow the managed theme directory and one explicit per-run tmp build directory.
    ///
    /// Used by the apply pipeline, which builds into a uniquely-named sibling tmp
    /// (`<dir>.prism-tmp.<pid>.<ms>`) so concurrent runs never collide. Only that exact tmp dir
    /// (and its descendants) is permitted, in addition to the managed dir.
    pub fn managed_with_tmp(managed_dir: &Path, tmp_dir: &Path) -> Self {
        let mut guard = Self::managed_only(managed_dir);
        guard.allowed.push(normalize(tmp_dir));
        guard
    }

    /// Widen the guard to also permit the explicit global `~/.config/hypr/looknfeel.conf` path.
    ///
    /// Only that exact file is permitted (not its parent directory), so the widened guard cannot
    /// be used to write arbitrary files under `~/.config/hypr/`.
    pub fn with_global_looknfeel(managed_dir: &Path, hypr_conf: &Path) -> Self {
        let mut guard = Self::managed_only(managed_dir);
        // Permit the global look&feel file itself and the sibling temp file used for the atomic
        // write (`looknfeel.conf.prism-tmp`).
        guard.allowed_files.push(normalize(hypr_conf));
        guard
            .allowed_files
            .push(normalize(&hypr_conf.with_extension("conf.prism-tmp")));
        guard
    }

    /// Reject any write whose target does not live under an allowed prefix (or match an allowed
    /// exact file). Returns [`PrismError::ScopeViolation`].
    ///
    /// The target is lexically normalized before comparison; it need not exist on disk yet. The
    /// internal atomic-write temp form (`.<name>.prism-wtmp`) of an allowed final path is also
    /// accepted, since that is how Prism writes every managed file.
    pub fn check_write(&self, target: &Path) -> crate::Result<()> {
        let norm = normalize(target);

        // Exact allowed files (global look&feel + its temp).
        if self.allowed_files.iter().any(|f| f == &norm) {
            return Ok(());
        }

        // Under an allowed directory prefix.
        if self.allowed.iter().any(|prefix| norm.starts_with(prefix)) {
            return Ok(());
        }

        // A violation always returns an error so the apply pipeline can abort cleanly with zero
        // writes. Log it loudly in debug builds to catch wiring bugs during development.
        #[cfg(debug_assertions)]
        tracing::error!(
            target = %target.display(),
            "scope guard rejected write outside managed dir"
        );
        Err(PrismError::ScopeViolation(target.display().to_string()))
    }
}

/// Lexically normalize a path (resolve `.` / `..` segments without touching the filesystem).
/// Used because write targets frequently do not exist yet, so `canonicalize` is unavailable.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                // Pop the last normal component if there is one; keep root/prefix anchors.
                if matches!(out.components().last(), Some(Component::Normal(_))) {
                    out.pop();
                } else {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_only_accepts_managed_and_tmp() {
        let managed = Path::new("/home/u/.config/omarchy/themes/prism");
        let g = ScopeGuard::managed_only(managed);

        assert!(g.check_write(&managed.join("colors.toml")).is_ok());
        assert!(g.check_write(&managed.join("backgrounds")).is_ok());
        // The sibling tmp build dir and files within it.
        let tmp = Path::new("/home/u/.config/omarchy/themes/prism.prism-tmp");
        assert!(g.check_write(&tmp.join("hyprland.conf")).is_ok());
        assert!(g.check_write(tmp).is_ok());
    }

    #[test]
    fn managed_only_rejects_global_hypr() {
        let managed = Path::new("/home/u/.config/omarchy/themes/prism");
        let g = ScopeGuard::managed_only(managed);
        assert!(matches!(
            g.check_write(Path::new("/home/u/.config/hypr/looknfeel.conf")),
            Err(PrismError::ScopeViolation(_))
        ));
        assert!(matches!(
            g.check_write(Path::new("/home/u/.config/hypr/anything")),
            Err(PrismError::ScopeViolation(_))
        ));
    }

    #[test]
    fn managed_only_rejects_sibling_outside_dir() {
        let managed = Path::new("/home/u/.config/omarchy/themes/prism");
        let g = ScopeGuard::managed_only(managed);
        // A different theme dir must be rejected.
        assert!(matches!(
            g.check_write(Path::new("/home/u/.config/omarchy/themes/nord/colors.toml")),
            Err(PrismError::ScopeViolation(_))
        ));
        // Escaping via `..` must be rejected after normalization.
        assert!(matches!(
            g.check_write(Path::new(
                "/home/u/.config/omarchy/themes/prism/../nord/colors.toml"
            )),
            Err(PrismError::ScopeViolation(_))
        ));
    }

    #[test]
    fn with_global_looknfeel_accepts_only_that_file() {
        let managed = Path::new("/home/u/.config/omarchy/themes/prism");
        let hypr = Path::new("/home/u/.config/hypr/looknfeel.conf");
        let g = ScopeGuard::with_global_looknfeel(managed, hypr);

        assert!(g.check_write(hypr).is_ok());
        // The atomic temp sibling is allowed.
        assert!(g
            .check_write(Path::new("/home/u/.config/hypr/looknfeel.conf.prism-tmp"))
            .is_ok());
        // The managed dir is still allowed.
        assert!(g.check_write(&managed.join("colors.toml")).is_ok());
        // But a different file in ~/.config/hypr is NOT.
        assert!(matches!(
            g.check_write(Path::new("/home/u/.config/hypr/hyprland.conf")),
            Err(PrismError::ScopeViolation(_))
        ));
    }
}
