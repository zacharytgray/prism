//! Timestamped backups of the managed theme dir (ARCHITECTURE §9). Retain the newest 10.
//!
//! Backups live at `~/.config/prism/backups/<unix-ms>/` and are the undo source. Each backup is a
//! recursive copy of the managed theme dir plus a `meta.toml`. Restore mirrors the apply pipeline's
//! atomic swap (remove + rename, with a recursive-copy fallback for cross-filesystem cases).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::PrismError;

/// Metadata stored alongside each backup snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupMeta {
    /// Unix-ms timestamp (matches the directory name).
    pub timestamp: u64,
    pub theme_slug: String,
    pub wallpaper: Option<String>,
}

/// Name of the metadata file inside each backup dir.
const META_FILENAME: &str = "meta.toml";

/// Manages snapshot/restore/prune of the managed theme dir.
#[derive(Debug, Clone)]
pub struct BackupManager {
    pub backup_root: PathBuf,
    pub max_backups: usize,
}

impl BackupManager {
    /// Create a manager rooted at `backup_root`, retaining `max_backups` snapshots.
    pub fn new(backup_root: PathBuf, max_backups: usize) -> Self {
        BackupManager {
            backup_root,
            max_backups,
        }
    }

    /// Snapshot `managed_dir` into `<root>/<unix-ms>/` (+ `meta.toml`). Returns the backup dir.
    ///
    /// The `meta.toml` is NOT copied back on restore (it is backup bookkeeping, not part of the
    /// theme), so restore filters it out.
    pub fn snapshot(&self, managed_dir: &Path, meta: BackupMeta) -> crate::Result<PathBuf> {
        create_dir_all(&self.backup_root)?;

        // Use the meta timestamp as the directory name so the dir name and meta agree.
        let dest = self.backup_root.join(meta.timestamp.to_string());
        // Extremely unlikely collision (two snapshots in the same ms); clear it to keep the
        // snapshot a faithful copy of the source.
        if dest.exists() {
            remove_dir_all(&dest)?;
        }

        copy_dir_recursive(managed_dir, &dest)?;

        // Write meta.toml last so a partially-written backup is detectable (no meta = incomplete).
        let meta_str = toml::to_string_pretty(&meta)
            .map_err(|e| PrismError::Config(format!("backup meta serialize: {e}")))?;
        let meta_path = dest.join(META_FILENAME);
        fs::write(&meta_path, meta_str).map_err(|e| io_err(&meta_path, e))?;

        Ok(dest)
    }

    /// Restore the newest backup over `managed_dir`.
    pub fn restore_latest(&self, managed_dir: &Path) -> crate::Result<()> {
        let newest = self
            .list()?
            .into_iter()
            .next()
            .ok_or(PrismError::NoBackup)?;
        self.restore(&newest, managed_dir)
    }

    /// Restore a specific backup dir over `managed_dir`.
    ///
    /// Mirrors the apply pipeline's atomic swap: remove the live dir, then re-populate from the
    /// backup. The `meta.toml` bookkeeping file is excluded from the restored theme.
    pub fn restore(&self, backup_dir: &Path, managed_dir: &Path) -> crate::Result<()> {
        if !backup_dir.is_dir() {
            return Err(PrismError::NoBackup);
        }

        if managed_dir.exists() {
            remove_dir_all(managed_dir)?;
        } else if let Some(parent) = managed_dir.parent() {
            create_dir_all(parent)?;
        }

        copy_dir_recursive_filtered(backup_dir, managed_dir, &[META_FILENAME])?;
        Ok(())
    }

    /// FIFO-prune to `max_backups`, keeping the newest. A `max_backups` of 0 is treated as "keep
    /// at least 1" so undo always has something to restore.
    pub fn prune(&self) -> crate::Result<()> {
        let keep = self.max_backups.max(1);
        let backups = self.list()?; // newest first
        for old in backups.into_iter().skip(keep) {
            remove_dir_all(&old)?;
        }
        Ok(())
    }

    /// List backup dirs, newest first. A backup dir is any immediate child of `backup_root` whose
    /// name parses as a numeric unix-ms timestamp. Non-conforming entries are ignored.
    pub fn list(&self) -> crate::Result<Vec<PathBuf>> {
        if !self.backup_root.is_dir() {
            return Ok(Vec::new());
        }

        let mut entries: Vec<(u64, PathBuf)> = Vec::new();
        for entry in fs::read_dir(&self.backup_root).map_err(|e| io_err(&self.backup_root, e))? {
            let entry = entry.map_err(|e| io_err(&self.backup_root, e))?;
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if let Some(ts) = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.parse::<u64>().ok())
            {
                entries.push((ts, path));
            }
        }
        // Newest first.
        entries.sort_by(|a, b| b.0.cmp(&a.0));
        Ok(entries.into_iter().map(|(_, p)| p).collect())
    }
}

// ─── Filesystem helpers ─────────────────────────────────────────────────────────

fn io_err(path: &Path, source: std::io::Error) -> PrismError {
    PrismError::Io {
        path: path.display().to_string(),
        source,
    }
}

fn create_dir_all(path: &Path) -> crate::Result<()> {
    fs::create_dir_all(path).map_err(|e| io_err(path, e))
}

fn remove_dir_all(path: &Path) -> crate::Result<()> {
    fs::remove_dir_all(path).map_err(|e| io_err(path, e))
}

/// Recursively copy `src` into `dst`.
fn copy_dir_recursive(src: &Path, dst: &Path) -> crate::Result<()> {
    copy_dir_recursive_filtered(src, dst, &[])
}

/// Recursively copy `src` into `dst`, skipping any top-level entries whose file name is in
/// `skip_names`.
fn copy_dir_recursive_filtered(src: &Path, dst: &Path, skip_names: &[&str]) -> crate::Result<()> {
    create_dir_all(dst)?;
    for entry in fs::read_dir(src).map_err(|e| io_err(src, e))? {
        let entry = entry.map_err(|e| io_err(src, e))?;
        let name = entry.file_name();
        if skip_names.iter().any(|s| std::ffi::OsStr::new(s) == name) {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        let ft = entry.file_type().map_err(|e| io_err(&from, e))?;
        if ft.is_dir() {
            // Nested dirs are copied in full (no name filtering below the top level).
            copy_dir_recursive(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| io_err(&from, e))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_root(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "prism-backup-{}-{}-{}",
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

    fn make_managed(dir: &Path, marker: &str) {
        fs::create_dir_all(dir.join("backgrounds")).unwrap();
        fs::write(dir.join("colors.toml"), format!("# {marker}\n")).unwrap();
        fs::write(dir.join("hyprland.conf"), marker).unwrap();
        fs::write(dir.join("backgrounds/note.txt"), "nested").unwrap();
    }

    fn meta(ts: u64) -> BackupMeta {
        BackupMeta {
            timestamp: ts,
            theme_slug: "prism".to_string(),
            wallpaper: Some("/tmp/wp.jpg".to_string()),
        }
    }

    #[test]
    fn snapshot_then_restore_roundtrip() {
        let root = unique_root("rt");
        let managed = root.join("themes").join("prism");
        let backups = root.join("backups");
        make_managed(&managed, "original");

        let mgr = BackupManager::new(backups.clone(), 10);
        let snap = mgr.snapshot(&managed, meta(1000)).unwrap();
        assert!(snap.join("colors.toml").is_file());
        assert!(snap.join(META_FILENAME).is_file());
        assert!(snap.join("backgrounds/note.txt").is_file());

        // Mutate the live dir, then restore.
        fs::write(managed.join("hyprland.conf"), "MUTATED").unwrap();
        fs::write(managed.join("new-file.txt"), "should disappear").unwrap();

        mgr.restore_latest(&managed).unwrap();

        // Restored content matches the snapshot.
        assert_eq!(
            fs::read_to_string(managed.join("hyprland.conf")).unwrap(),
            "original"
        );
        // The file added after the snapshot is gone.
        assert!(!managed.join("new-file.txt").exists());
        // Nested content survived.
        assert_eq!(
            fs::read_to_string(managed.join("backgrounds/note.txt")).unwrap(),
            "nested"
        );
        // meta.toml is NOT restored into the theme dir.
        assert!(!managed.join(META_FILENAME).exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn list_is_newest_first_and_ignores_non_numeric() {
        let root = unique_root("list");
        let managed = root.join("prism");
        let backups = root.join("backups");
        make_managed(&managed, "x");

        let mgr = BackupManager::new(backups.clone(), 10);
        mgr.snapshot(&managed, meta(100)).unwrap();
        mgr.snapshot(&managed, meta(300)).unwrap();
        mgr.snapshot(&managed, meta(200)).unwrap();
        // A stray non-numeric dir must be ignored.
        fs::create_dir_all(backups.join("not-a-timestamp")).unwrap();

        let listed = mgr.list().unwrap();
        let names: Vec<String> = listed
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["300", "200", "100"]);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn prune_keeps_newest_max_backups_fifo() {
        let root = unique_root("prune");
        let managed = root.join("prism");
        let backups = root.join("backups");
        make_managed(&managed, "x");

        let mgr = BackupManager::new(backups.clone(), 3);
        for ts in [10u64, 20, 30, 40, 50] {
            mgr.snapshot(&managed, meta(ts)).unwrap();
        }
        mgr.prune().unwrap();

        let names: Vec<String> = mgr
            .list()
            .unwrap()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        // Newest 3 kept; oldest two pruned.
        assert_eq!(names, vec!["50", "40", "30"]);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn restore_latest_errors_with_no_backup() {
        let root = unique_root("empty");
        let managed = root.join("prism");
        let mgr = BackupManager::new(root.join("backups"), 10);
        assert!(matches!(
            mgr.restore_latest(&managed),
            Err(PrismError::NoBackup)
        ));
        let _ = fs::remove_dir_all(&root);
    }
}
