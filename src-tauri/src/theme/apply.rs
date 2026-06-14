//! The apply pipeline (ARCHITECTURE §2) — the single most important contract.
//!
//! All apply entry points (IPC `apply_theme`/`apply_wallpaper`, CLI `apply`/`next`/`rotate-tick`/
//! `undo`) funnel through [`apply`]. Pure blocking Rust; async callers run it on a blocking task.
//!
//! Pipeline (ARCHITECTURE §2):
//!   0  idempotency check (skip if wallpaper + palette + looknfeel unchanged)
//!   1  validate (WCAG contrast + 24 keys present)            -> fail aborts with ZERO writes
//!   2  capability check (Absent only proceeds in dry-run)
//!   3  expand templates + static assets + looknfeel region
//!   4a dry-run: write to ~/.local/share/prism/dry-run/, return
//!   4  build <slug>.prism-tmp/ (scope-guarded, atomic per file)
//!   5  snapshot live dir -> ~/.config/prism/backups/<unix-ms>/ (+ prune to 10)
//!   6  atomic swap (remove live dir, rename tmp -> live; copy+delete fallback)
//!   7  ensure managed theme active (one-time `omarchy-theme-set <slug>` bootstrap)
//!   8  `omarchy-theme-refresh` (restore-on-failure + Err)
//!   9  `omarchy-theme-bg-set <abs>` if a wallpaper is supplied and capability allows
//!  10  persist `config.last_applied`
//!  11  notify + (event emission handled by the IPC layer) -> return ApplyResult

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::backup::{BackupManager, BackupMeta};
use crate::config::{LookNFeel, PrismConfig};
use crate::dto::ApplyResult;
use crate::notify::{notify, NotifyUrgency};
use crate::omarchy::{OmarchyCapability, OmarchyEnv};
use crate::palette::{validate_resolved_with_locks, ResolvedPalette};
use crate::scope_guard::ScopeGuard;
use crate::theme::expand::expand_all;
use crate::theme::looknfeel::inject_into;
use crate::theme::templates::STATIC_ASSETS;
use crate::PrismError;

/// Marker file written into the managed dir so tooling can recognize a Prism-managed theme.
const MARKER_FILENAME: &str = ".prism-marker";
const MARKER_CONTENT: &str = "This theme directory is managed by Prism. Do not hand-edit.\n";

/// Number of timestamped backups to retain.
const MAX_BACKUPS: usize = 10;

/// Suffix used for the sibling temp build directory swapped into the live theme dir.
const TMP_SUFFIX: &str = "prism-tmp";

/// Inputs to the apply pipeline.
pub struct ApplyParams<'a> {
    pub palette: &'a ResolvedPalette,
    pub wallpaper: Option<&'a Path>,
    pub looknfeel: &'a LookNFeel,
    pub env: &'a OmarchyEnv,
    /// Managed theme dir, e.g. `~/.config/omarchy/themes/prism`.
    pub theme_dir: &'a Path,
    /// Backup root, e.g. `~/.config/prism/backups`.
    pub backup_root: &'a Path,
    pub dry_run: bool,
}

/// Run the full apply pipeline (validate -> expand -> tmp build -> backup -> swap -> refresh ->
/// wallpaper -> persist -> notify). `cfg` is updated with the new `last_applied` checkpoint.
pub fn apply(params: ApplyParams<'_>, cfg: &mut PrismConfig) -> crate::Result<ApplyResult> {
    let ApplyParams {
        palette,
        wallpaper,
        looknfeel,
        env,
        theme_dir,
        backup_root,
        dry_run,
    } = params;

    // ── Cross-process mutual exclusion ──────────────────────────────────────────────
    // Tray actions, IPC applies, and the systemd `prism rotate-tick` process can all reach this
    // function concurrently. They share the managed theme dir + tmp build, so a single advisory
    // lock serializes the whole destructive section. Dry-run touches only a private scratch dir,
    // so it does not need the lock. The guard is held until `apply` returns (RAII unlock).
    let _apply_lock = if dry_run {
        None
    } else {
        Some(ApplyLock::acquire()?)
    };

    // ── 0. Idempotency ────────────────────────────────────────────────────────────
    if !dry_run && is_idempotent(cfg, palette, wallpaper, looknfeel) {
        return Ok(ApplyResult {
            wallpaper_path: wallpaper.map(path_to_string),
            backup_dir: None,
            skipped: true,
            dry_run: false,
        });
    }

    // ── 1. Validate ─────────────────────────────────────────────────────────────── (nothing written before this)
    // Lock-aware: a user-pinned anchor (color_locks) bypasses contrast enforcement upstream, so its
    // contrast shortfall must stay non-fatal here too — otherwise applying a pinned low-contrast
    // color would be impossible.
    if let Err(e) = validate_resolved_with_locks(palette, &cfg.color_locks) {
        notify(
            NotifyUrgency::Critical,
            "Prism: theme not applied",
            &format!("Palette failed validation — {e}"),
        );
        return Err(e);
    }

    // ── 2. Capability check ─────────────────────────────────────────────────────────
    if env.capability == OmarchyCapability::Absent && !dry_run {
        return Err(PrismError::OmarchyAbsent(env.capability.clone()));
    }

    // ── 3. Expand templates + static assets + looknfeel region ───────────────────────
    let rendered = expand_all(palette);
    let colors_toml = palette.to_colors_toml();

    // ── 4a. Dry-run branch ────────────────────────────────────────────────────────────
    if dry_run {
        let dir = dry_run_dir()?;
        write_theme_payload(&dir, &colors_toml, &rendered, looknfeel, None)?;
        // Validation summary alongside the rendered files.
        let report = crate::palette::validation_report(palette);
        let summary = format!(
            "fg/bg ratio = {:.2} (ok={})\naccent/bg ratio = {:.2} (ok={})\nall keys present = {}\n",
            report.fg_bg_ratio,
            report.fg_bg_ok,
            report.accent_bg_ratio,
            report.accent_bg_ok,
            report.all_keys_present,
        );
        write_atomic(&dir.join("VALIDATION.txt"), summary.as_bytes(), None)?;
        return Ok(ApplyResult {
            wallpaper_path: wallpaper.map(path_to_string),
            backup_dir: None,
            skipped: false,
            dry_run: true,
        });
    }

    // ── 4. Build tmp dir ───────────────────────────────────────────────────────────────
    // The tmp dir is unique per run (pid + unix-ms) so leftover-cleanup of a crashed run never
    // races a concurrent live build, and the cross-process lock above guarantees only one apply
    // is in flight at a time anyway. The scope guard is widened to permit exactly this tmp dir.
    let tmp_dir = tmp_dir_for(theme_dir);
    let guard = ScopeGuard::managed_with_tmp(theme_dir, &tmp_dir);
    // Clean any leftover from an interrupted previous run of this exact path before building.
    if tmp_dir.exists() {
        remove_dir_all(&tmp_dir)?;
    }
    write_theme_payload(&tmp_dir, &colors_toml, &rendered, looknfeel, Some(&guard))?;

    // Seed backgrounds/ with the applied wallpaper. Omarchy's graphical theme picker
    // (elephant/omarchy_themes.lua) only lists a theme that has a preview.png/jpg OR at least one
    // image in backgrounds/ — without this the managed "Prism" theme is invisible there (though
    // `omarchy theme list` shows it). It also means selecting "Prism" from Omarchy restores this
    // wallpaper. Best-effort: a copy failure must not abort an otherwise-valid recolor.
    if let Some(wp) = wallpaper {
        let bg_dir = tmp_dir.join("backgrounds");
        let _ = std::fs::create_dir_all(&bg_dir);
        if let Some(fname) = wp.file_name() {
            let _ = std::fs::copy(wp, bg_dir.join(fname));
        }
    }

    // ── 5. Backup live dir ────────────────────────────────────────────────────────────
    let backup_mgr = BackupManager::new(backup_root.to_path_buf(), MAX_BACKUPS);
    let mut backup_path: Option<PathBuf> = None;
    if theme_dir.exists() {
        let meta = BackupMeta {
            timestamp: unix_ms(),
            theme_slug: cfg.managed_theme_slug.clone(),
            wallpaper: cfg
                .last_applied
                .as_ref()
                .map(|la| la.wallpaper_path.to_string_lossy().into_owned()),
        };
        match backup_mgr.snapshot(theme_dir, meta) {
            Ok(p) => backup_path = Some(p),
            Err(e) => {
                // A failed backup must not leave a half-built tmp lying around.
                let _ = remove_dir_all(&tmp_dir);
                return Err(e);
            }
        }
        // Prune is best-effort; a prune failure should not abort an otherwise-valid apply.
        let _ = backup_mgr.prune();
    }

    // ── 6. Atomic swap ────────────────────────────────────────────────────────────────
    // swap_into_place removes the live dir before renaming tmp into place. If BOTH the rename and
    // its copy fallback fail (e.g. ENOSPC mid-copy, EACCES), the live dir is already gone, so this
    // is the one destructive step that needs the same restore-on-failure handling as refresh /
    // activation below. Recover from the backup taken at step 5, then surface the error.
    if let Err(e) = swap_into_place(&tmp_dir, theme_dir) {
        recover_after_failure(&backup_mgr, theme_dir, env, &backup_path);
        notify(
            NotifyUrgency::Critical,
            "Prism: theme swap failed",
            &format!("Could not install the new theme — restored previous theme. {e}"),
        );
        // Best-effort cleanup of any partial tmp left behind by the failed swap.
        let _ = remove_dir_all(&tmp_dir);
        return Err(e);
    }

    // ── 7. Ensure managed theme is active (one-time bootstrap) ────────────────────────
    if let Err(e) = ensure_managed_active(&cfg.managed_theme_slug, env) {
        // Bootstrap is non-fatal for the file write but means the live desktop may not switch.
        // Restore the previous theme dir if we have a backup, then surface the error.
        recover_after_failure(&backup_mgr, theme_dir, env, &backup_path);
        notify(
            NotifyUrgency::Critical,
            "Prism: theme activation failed",
            &format!("Could not set managed theme active — {e}"),
        );
        return Err(e);
    }

    // ── 8. Refresh ────────────────────────────────────────────────────────────────────
    if let Err(e) = run_refresh(env) {
        recover_after_failure(&backup_mgr, theme_dir, env, &backup_path);
        notify(
            NotifyUrgency::Critical,
            "Prism: theme refresh failed",
            &format!("omarchy-theme-refresh failed — restored previous theme. {e}"),
        );
        return Err(e);
    }

    // ── 9. Wallpaper ────────────────────────────────────────────────────────────────────
    if let Some(wp) = wallpaper {
        if capability_has_bg_set(&env.capability) {
            // A wallpaper failure should not roll back a successful recolor; warn and continue.
            if let Err(e) = run_bg_set(wp, env) {
                notify(
                    NotifyUrgency::Normal,
                    "Prism: wallpaper not set",
                    &format!("Theme applied but wallpaper could not be set — {e}"),
                );
            }
        }
    }

    // ── 10. Persist state ───────────────────────────────────────────────────────────────
    if let Some(wp) = wallpaper {
        crate::config::checkpoint_apply(cfg, wp.to_path_buf(), palette.clone());
    } else if let Some(la) = cfg.last_applied.as_mut() {
        // Recolor without a wallpaper change: keep the existing wallpaper path, update palette.
        la.palette = palette.clone();
    }
    // Always reflect the looknfeel we just wrote.
    cfg.looknfeel = looknfeel.clone();
    if let Err(e) = crate::config::save(cfg) {
        // The theme is applied; only the checkpoint failed. Warn but report success.
        notify(
            NotifyUrgency::Normal,
            "Prism: config not saved",
            &format!("Theme applied but config could not be persisted — {e}"),
        );
    }

    // ── 11. Notify ─────────────────────────────────────────────────────────────────────
    if cfg.notify_on_success {
        notify(NotifyUrgency::Low, "Prism", "Theme applied");
    }

    Ok(ApplyResult {
        wallpaper_path: wallpaper.map(path_to_string),
        backup_dir: backup_path.map(path_to_string_owned),
        skipped: false,
        dry_run: false,
    })
}

/// Undo: restore the newest backup over the managed dir + `omarchy-theme-refresh`.
///
/// Wallpaper is NOT reverted (separate explicit action). Errors with [`PrismError::NoBackup`] if
/// there is no backup to restore.
pub fn undo(theme_dir: &Path, backup_root: &Path, env: &OmarchyEnv) -> crate::Result<()> {
    let backup_mgr = BackupManager::new(backup_root.to_path_buf(), MAX_BACKUPS);
    if backup_mgr.list()?.is_empty() {
        return Err(PrismError::NoBackup);
    }
    backup_mgr.restore_latest(theme_dir)?;
    run_refresh(env)?;
    if let Ok(cfg) = crate::config::load() {
        if cfg.notify_on_success {
            notify(NotifyUrgency::Low, "Prism", "Reverted to previous theme");
        }
    }
    Ok(())
}

/// Ensure the managed theme is the active omarchy theme (one-time bootstrap via
/// `omarchy-theme-set <slug>` when `current/theme.name` differs).
pub fn ensure_managed_active(slug: &str, env: &OmarchyEnv) -> crate::Result<()> {
    let theme_name_path = env.current_dir.join("theme.name");
    let current = fs::read_to_string(&theme_name_path)
        .unwrap_or_default()
        .trim()
        .to_string();
    if current == slug {
        return Ok(()); // already active — no-op
    }
    run_script(env, "omarchy-theme-set", &[OsStr::new(slug)], None)
}

/// Run `omarchy-theme-refresh`.
///
/// `omarchy-theme-refresh` itself sets `OMARCHY_THEME_SKIP_BACKGROUND=1` internally; we set it on
/// our invocation too so the behavior is explicit and robust to upstream changes.
pub fn run_refresh(env: &OmarchyEnv) -> crate::Result<()> {
    run_script(
        env,
        "omarchy-theme-refresh",
        &[],
        Some(&[("OMARCHY_THEME_SKIP_BACKGROUND", "1")]),
    )
}

/// Run `omarchy-theme-bg-set <abs-path>` to repoint the wallpaper.
pub fn run_bg_set(wallpaper: &Path, env: &OmarchyEnv) -> crate::Result<()> {
    let abs = fs::canonicalize(wallpaper).unwrap_or_else(|_| wallpaper.to_path_buf());
    run_script(env, "omarchy-theme-bg-set", &[abs.as_os_str()], None)
}

// ───────────────────────────────────────────────────────────────────────────────────────
// Internal helpers
// ───────────────────────────────────────────────────────────────────────────────────────

/// Idempotency test (ARCHITECTURE §2 step 0): same wallpaper, same palette, same looknfeel.
fn is_idempotent(
    cfg: &PrismConfig,
    palette: &ResolvedPalette,
    wallpaper: Option<&Path>,
    looknfeel: &LookNFeel,
) -> bool {
    let Some(last) = cfg.last_applied.as_ref() else {
        return false;
    };
    let wallpaper_same = match wallpaper {
        Some(wp) => wp == last.wallpaper_path.as_path(),
        None => true, // no wallpaper change requested
    };
    wallpaper_same && &last.palette == palette && looknfeel_eq(&cfg.looknfeel, looknfeel)
}

/// `LookNFeel` is not `PartialEq` in the shared contract; compare field-by-field (f32 exact is
/// acceptable here — values originate from the same persisted source).
fn looknfeel_eq(a: &LookNFeel, b: &LookNFeel) -> bool {
    a.rounding == b.rounding
        && a.active_opacity.to_bits() == b.active_opacity.to_bits()
        && a.inactive_opacity.to_bits() == b.inactive_opacity.to_bits()
        && a.blur_enabled == b.blur_enabled
        && a.blur_size == b.blur_size
        && a.blur_passes == b.blur_passes
        && a.shadow_enabled == b.shadow_enabled
        && a.gaps_in == b.gaps_in
        && a.gaps_out == b.gaps_out
        && a.border_size == b.border_size
}

/// Write the full managed-theme payload (colors.toml + 14 rendered + 8 static + looknfeel-spliced
/// hyprland.conf + marker + backgrounds/) into `dir`.
///
/// `guard`, when `Some`, scope-checks every write target. The dry-run path passes `None`.
fn write_theme_payload(
    dir: &Path,
    colors_toml: &str,
    rendered: &[crate::theme::expand::RenderedFile],
    looknfeel: &LookNFeel,
    guard: Option<&ScopeGuard>,
) -> crate::Result<()> {
    create_dir_all(dir)?;

    // colors.toml
    write_atomic(&dir.join("colors.toml"), colors_toml.as_bytes(), guard)?;

    // 14 expanded templates; hyprland.conf additionally gets the looknfeel region spliced in.
    for f in rendered {
        let content = if f.filename == "hyprland.conf" {
            inject_into(&f.content, looknfeel)
        } else {
            f.content.clone()
        };
        write_atomic(&dir.join(f.filename), content.as_bytes(), guard)?;
    }

    // 8 static assets (byte-for-byte).
    for a in STATIC_ASSETS {
        write_atomic(&dir.join(a.filename), a.bytes, guard)?;
    }

    // Marker + empty backgrounds/ dir.
    write_atomic(&dir.join(MARKER_FILENAME), MARKER_CONTENT.as_bytes(), guard)?;
    let backgrounds = dir.join("backgrounds");
    if let Some(g) = guard {
        g.check_write(&backgrounds)?;
    }
    create_dir_all(&backgrounds)?;

    Ok(())
}

/// Atomic single-file write: write to a sibling `.<name>.prism-wtmp` then `rename` over the final
/// path (atomic within one filesystem). Scope-checks the final path when a guard is supplied.
fn write_atomic(final_path: &Path, content: &[u8], guard: Option<&ScopeGuard>) -> crate::Result<()> {
    if let Some(g) = guard {
        g.check_write(final_path)?;
    }
    let parent = final_path
        .parent()
        .ok_or_else(|| PrismError::Other(format!("no parent dir for {}", final_path.display())))?;
    let file_name = final_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| PrismError::Other(format!("bad file name {}", final_path.display())))?;
    let tmp_path = parent.join(format!(".{file_name}.prism-wtmp"));

    fs::write(&tmp_path, content).map_err(|e| io_err(&tmp_path, e))?;
    fs::rename(&tmp_path, final_path).map_err(|e| {
        // Clean up the temp on rename failure.
        let _ = fs::remove_file(&tmp_path);
        io_err(final_path, e)
    })?;
    Ok(())
}

/// Swap `tmp_dir` into `theme_dir` atomically: remove the live dir, `rename` the tmp into place.
/// Falls back to copy+delete (with a warning) if `rename` fails (e.g. cross-filesystem).
fn swap_into_place(tmp_dir: &Path, theme_dir: &Path) -> crate::Result<()> {
    // Best-effort removal of the live dir; a missing dir is fine (first apply).
    if theme_dir.exists() {
        remove_dir_all(theme_dir)?;
    } else if let Some(parent) = theme_dir.parent() {
        create_dir_all(parent)?;
    }

    match fs::rename(tmp_dir, theme_dir) {
        Ok(()) => Ok(()),
        Err(rename_err) => {
            tracing::warn!(
                error = %rename_err,
                "rename swap failed; falling back to recursive copy (cross-filesystem?)"
            );
            copy_dir_recursive(tmp_dir, theme_dir)?;
            remove_dir_all(tmp_dir)?;
            Ok(())
        }
    }
}

/// Best-effort recovery after a refresh/activation failure: restore the latest backup and re-run
/// refresh. All steps are best-effort — the goal is to leave the desktop in a usable state.
fn recover_after_failure(
    backup_mgr: &BackupManager,
    theme_dir: &Path,
    env: &OmarchyEnv,
    backup_path: &Option<PathBuf>,
) {
    if backup_path.is_some() {
        if let Err(e) = backup_mgr.restore_latest(theme_dir) {
            tracing::error!(error = %e, "failed to restore backup during recovery");
            return;
        }
        if let Err(e) = run_refresh(env) {
            tracing::error!(error = %e, "refresh failed during recovery");
        }
    }
}

/// Run an omarchy script. Prefers `env.bin_dir/<name>`; falls back to a bare command name on PATH.
/// Maps a missing executable to [`PrismError::ScriptNotFound`] and a non-zero exit to
/// [`PrismError::ScriptFailed`]. `extra_env` sets process environment variables.
fn run_script(
    env: &OmarchyEnv,
    name: &'static str,
    args: &[&OsStr],
    extra_env: Option<&[(&str, &str)]>,
) -> crate::Result<()> {
    let candidate = env.bin_dir.join(name);
    let program: PathBuf = if candidate.is_file() {
        candidate
    } else {
        PathBuf::from(name)
    };

    let mut cmd = Command::new(&program);
    cmd.args(args);
    if let Some(vars) = extra_env {
        for (k, v) in vars {
            cmd.env(k, v);
        }
    }

    let status = cmd
        .status()
        .map_err(|source| PrismError::ScriptNotFound { script: name, source })?;

    if status.success() {
        Ok(())
    } else {
        Err(PrismError::ScriptFailed {
            script: name,
            code: status.code(),
        })
    }
}

/// Does the probed capability include `omarchy-theme-bg-set`?
fn capability_has_bg_set(cap: &OmarchyCapability) -> bool {
    matches!(cap, OmarchyCapability::Full | OmarchyCapability::Degraded)
}

/// `<theme_dir>.prism-tmp.<pid>.<unix-ms>` — a per-run sibling of the managed dir on the same
/// filesystem.
///
/// The name is unique per run (pid + timestamp) so a stale tmp left by a crashed/killed run can
/// never be mistaken for, or clobber, a concurrent live build. `startup::cleanup_stale_tmp`
/// sweeps any sibling whose name begins with `<theme_name>.prism-tmp`.
fn tmp_dir_for(theme_dir: &Path) -> PathBuf {
    let base = theme_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("theme");
    let name = format!("{base}.{TMP_SUFFIX}.{}.{}", std::process::id(), unix_ms());
    match theme_dir.parent() {
        Some(parent) => parent.join(name),
        None => PathBuf::from(name),
    }
}

/// `~/.local/share/prism/dry-run/` (cleaned + recreated on each dry-run).
fn dry_run_dir() -> crate::Result<PathBuf> {
    let base = dirs::data_local_dir()
        .ok_or_else(|| PrismError::Other("could not resolve XDG data dir".into()))?;
    let dir = base.join("prism").join("dry-run");
    if dir.exists() {
        remove_dir_all(&dir)?;
    }
    create_dir_all(&dir)?;
    Ok(dir)
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Cross-process advisory lock around the destructive apply section.
///
/// Holds an exclusive `flock(2)` on `~/.config/prism/apply.lock` for the lifetime of the guard.
/// A second `apply` (tray action, IPC, or the systemd `rotate-tick` process) blocks on
/// [`acquire`](ApplyLock::acquire) until the first releases, so the shared tmp build + atomic swap
/// can never interleave. The lock is released automatically when the guard drops (or the process
/// dies — `flock` locks are released on fd close / process exit, so a crash never deadlocks).
struct ApplyLock {
    fd: std::os::unix::io::RawFd,
}

impl ApplyLock {
    /// Acquire the lock, blocking until it is available.
    fn acquire() -> crate::Result<Self> {
        use std::os::unix::ffi::OsStrExt;

        let path = lock_path()?;
        if let Some(parent) = path.parent() {
            create_dir_all(parent)?;
        }

        // Open (creating if needed) the lock file; we never write to it, it is just a lock handle.
        let c_path = std::ffi::CString::new(path.as_os_str().as_bytes())
            .map_err(|_| PrismError::Other("lock path contains NUL".into()))?;
        // SAFETY: c_path is a valid NUL-terminated C string; flags/mode are standard.
        let fd = unsafe {
            libc::open(
                c_path.as_ptr(),
                libc::O_RDWR | libc::O_CREAT | libc::O_CLOEXEC,
                0o600,
            )
        };
        if fd < 0 {
            return Err(io_err(&path, std::io::Error::last_os_error()));
        }

        // Blocking exclusive lock. EINTR is retried.
        loop {
            // SAFETY: fd is a valid open descriptor owned by this guard.
            let rc = unsafe { libc::flock(fd, libc::LOCK_EX) };
            if rc == 0 {
                break;
            }
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            // SAFETY: closing the fd we just opened on the error path.
            unsafe { libc::close(fd) };
            return Err(io_err(&path, err));
        }

        Ok(ApplyLock { fd })
    }
}

impl Drop for ApplyLock {
    fn drop(&mut self) {
        // SAFETY: fd is a valid descriptor owned by this guard; closing releases the flock.
        unsafe {
            libc::flock(self.fd, libc::LOCK_UN);
            libc::close(self.fd);
        }
    }
}

/// `~/.config/prism/apply.lock`.
fn lock_path() -> crate::Result<PathBuf> {
    let base = dirs::config_dir()
        .ok_or_else(|| PrismError::Config("XDG config dir unavailable".into()))?;
    Ok(base.join("prism").join("apply.lock"))
}

fn path_to_string(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn path_to_string_owned(p: PathBuf) -> String {
    p.to_string_lossy().into_owned()
}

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

/// Recursively copy `src` into `dst` (used as the cross-filesystem swap fallback).
fn copy_dir_recursive(src: &Path, dst: &Path) -> crate::Result<()> {
    create_dir_all(dst)?;
    for entry in fs::read_dir(src).map_err(|e| io_err(src, e))? {
        let entry = entry.map_err(|e| io_err(src, e))?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let ft = entry.file_type().map_err(|e| io_err(&from, e))?;
        if ft.is_dir() {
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

    fn eh_palette() -> ResolvedPalette {
        let toml = r##"
accent = "#26bbd9"
active_border_color = "#3fc4de"
active_tab_background = "#26bbd9"
cursor = "#fadad1"
foreground = "#fadad1"
background = "#1c1e26"
selection_foreground = "#1c1e26"
selection_background = "#26bbd9"
color0 = "#1c1e26"
color1 = "#e95678"
color2 = "#29d398"
color3 = "#fab795"
color4 = "#26bbd9"
color5 = "#ee64ac"
color6 = "#59e3e3"
color7 = "#fadad1"
color8 = "#6c6f93"
color9 = "#ec6a88"
color10 = "#3fdaa4"
color11 = "#fbc3a7"
color12 = "#3fc4de"
color13 = "#f075b5"
color14 = "#6be4e6"
color15 = "#fadad1"
"##;
        ResolvedPalette::from_colors_toml(toml).unwrap()
    }

    fn unique_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "prism-apply-{}-{}-{}",
            tag,
            std::process::id(),
            unix_ms()
        ));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn tmp_dir_is_sibling_with_prism_tmp_prefix() {
        let live = Path::new("/home/u/.config/omarchy/themes/prism");
        let tmp = tmp_dir_for(live);
        // Same parent => same filesystem => rename is atomic.
        assert_eq!(tmp.parent(), live.parent());
        // Name is unique-per-run but recognizable: `prism.prism-tmp.<pid>.<ms>`.
        let name = tmp.file_name().unwrap().to_str().unwrap();
        assert!(
            name.starts_with("prism.prism-tmp."),
            "tmp name `{name}` must carry the prism-tmp prefix for cleanup"
        );
        // Two calls produce distinct dirs (timestamp differs or at least is well-formed).
        assert!(name.matches('.').count() >= 3, "name `{name}` lacks pid/ms suffix");
    }

    #[test]
    fn write_theme_payload_emits_all_managed_files() {
        let dir = unique_dir("payload");
        let p = eh_palette();
        let rendered = expand_all(&p);
        write_theme_payload(&dir, &p.to_colors_toml(), &rendered, &LookNFeel::default(), None)
            .unwrap();

        // colors.toml + 14 templates + 8 static + marker.
        assert!(dir.join("colors.toml").is_file());
        assert!(dir.join("walker.css").is_file());
        assert!(dir.join("hyprland.conf").is_file());
        assert!(dir.join("hyprland.lua").is_file());
        assert!(dir.join("vscode.json").is_file());
        assert!(dir.join(MARKER_FILENAME).is_file());
        assert!(dir.join("backgrounds").is_dir());

        // hyprland.conf must carry the spliced looknfeel region with default knobs.
        let hypr = fs::read_to_string(dir.join("hyprland.conf")).unwrap();
        assert!(hypr.contains("rounding = 12"));
        assert!(hypr.contains(crate::theme::looknfeel::FENCE_OPEN));
        // colors.toml round-trips.
        let cs = fs::read_to_string(dir.join("colors.toml")).unwrap();
        let back = ResolvedPalette::from_colors_toml(&cs).unwrap();
        assert_eq!(back, p);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_atomic_replaces_existing() {
        let dir = unique_dir("atomic");
        create_dir_all(&dir).unwrap();
        let f = dir.join("a.txt");
        write_atomic(&f, b"first", None).unwrap();
        write_atomic(&f, b"second", None).unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "second");
        // No temp file left behind.
        assert!(!dir.join(".a.txt.prism-wtmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn swap_into_place_replaces_live_dir() {
        let base = unique_dir("swap");
        create_dir_all(&base).unwrap();
        let live = base.join("prism");
        let tmp = base.join("prism.prism-tmp");

        // Existing live dir with old content.
        create_dir_all(&live).unwrap();
        fs::write(live.join("old.txt"), b"old").unwrap();

        // Tmp with new content.
        create_dir_all(&tmp).unwrap();
        fs::write(tmp.join("new.txt"), b"new").unwrap();

        swap_into_place(&tmp, &live).unwrap();

        assert!(live.join("new.txt").is_file());
        assert!(!live.join("old.txt").exists());
        assert!(!tmp.exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn copy_dir_recursive_copies_nested() {
        let base = unique_dir("copy");
        let src = base.join("src");
        let dst = base.join("dst");
        create_dir_all(&src.join("sub")).unwrap();
        fs::write(src.join("a.txt"), b"a").unwrap();
        fs::write(src.join("sub").join("b.txt"), b"b").unwrap();

        copy_dir_recursive(&src, &dst).unwrap();
        assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "a");
        assert_eq!(fs::read_to_string(dst.join("sub").join("b.txt")).unwrap(), "b");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn idempotency_detects_unchanged_apply() {
        let p = eh_palette();
        let lf = LookNFeel::default();
        let mut cfg = PrismConfig::default();
        cfg.looknfeel = lf.clone();
        cfg.last_applied = Some(crate::config::LastApplied {
            wallpaper_path: PathBuf::from("/tmp/wp.jpg"),
            palette: p.clone(),
        });

        // Same wallpaper + palette + looknfeel -> idempotent.
        assert!(is_idempotent(&cfg, &p, Some(Path::new("/tmp/wp.jpg")), &lf));
        // Different wallpaper -> not idempotent.
        assert!(!is_idempotent(&cfg, &p, Some(Path::new("/tmp/other.jpg")), &lf));
        // Different looknfeel -> not idempotent.
        let mut lf2 = lf.clone();
        lf2.rounding = 99;
        assert!(!is_idempotent(&cfg, &p, Some(Path::new("/tmp/wp.jpg")), &lf2));
        // No last_applied -> not idempotent.
        cfg.last_applied = None;
        assert!(!is_idempotent(&cfg, &p, Some(Path::new("/tmp/wp.jpg")), &lf));
    }

    #[test]
    fn capability_bg_set_gate() {
        assert!(capability_has_bg_set(&OmarchyCapability::Full));
        assert!(capability_has_bg_set(&OmarchyCapability::Degraded));
        assert!(!capability_has_bg_set(&OmarchyCapability::NoWallpaper));
        assert!(!capability_has_bg_set(&OmarchyCapability::Absent));
    }

    #[test]
    fn dry_run_writes_payload_and_does_not_touch_theme_dir() {
        let theme_dir = unique_dir("dryrun-theme");
        let backup_root = unique_dir("dryrun-backups");
        let env = OmarchyEnv {
            omarchy_path: PathBuf::from("/nonexistent"),
            bin_dir: PathBuf::from("/nonexistent/bin"),
            user_themes_dir: theme_dir.parent().unwrap().to_path_buf(),
            current_dir: PathBuf::from("/nonexistent/current"),
            capability: OmarchyCapability::Absent,
        };
        let p = eh_palette();
        let lf = LookNFeel::default();
        let mut cfg = PrismConfig::default();

        let res = apply(
            ApplyParams {
                palette: &p,
                wallpaper: None,
                looknfeel: &lf,
                env: &env,
                theme_dir: &theme_dir,
                backup_root: &backup_root,
                dry_run: true,
            },
            &mut cfg,
        )
        .unwrap();

        assert!(res.dry_run);
        assert!(!res.skipped);
        // The managed theme dir must NOT have been created by a dry-run.
        assert!(!theme_dir.exists());

        // The dry-run output dir must contain rendered files + VALIDATION.txt.
        let out = dirs::data_local_dir()
            .unwrap()
            .join("prism")
            .join("dry-run");
        assert!(out.join("colors.toml").is_file());
        assert!(out.join("VALIDATION.txt").is_file());
        assert!(out.join("hyprland.conf").is_file());

        let _ = fs::remove_dir_all(&theme_dir);
        let _ = fs::remove_dir_all(&backup_root);
    }

    #[test]
    fn validation_failure_writes_nothing() {
        // fg == bg => zero contrast => validation fails before any write.
        let mut p = eh_palette();
        p.foreground = p.background.clone();
        let theme_dir = unique_dir("badpal-theme");
        let backup_root = unique_dir("badpal-backups");
        let env = OmarchyEnv {
            omarchy_path: PathBuf::from("/nonexistent"),
            bin_dir: PathBuf::from("/nonexistent/bin"),
            user_themes_dir: theme_dir.parent().unwrap().to_path_buf(),
            current_dir: PathBuf::from("/nonexistent/current"),
            capability: OmarchyCapability::Full,
        };
        let lf = LookNFeel::default();
        let mut cfg = PrismConfig::default();

        let res = apply(
            ApplyParams {
                palette: &p,
                wallpaper: None,
                looknfeel: &lf,
                env: &env,
                theme_dir: &theme_dir,
                backup_root: &backup_root,
                dry_run: false,
            },
            &mut cfg,
        );
        assert!(matches!(res, Err(PrismError::Validation(_))));
        assert!(!theme_dir.exists());
        assert!(!tmp_dir_for(&theme_dir).exists());
    }

    #[test]
    fn absent_capability_non_dry_run_errors_without_writes() {
        let p = eh_palette();
        let theme_dir = unique_dir("absent-theme");
        let backup_root = unique_dir("absent-backups");
        let env = OmarchyEnv {
            omarchy_path: PathBuf::from("/nonexistent"),
            bin_dir: PathBuf::from("/nonexistent/bin"),
            user_themes_dir: theme_dir.parent().unwrap().to_path_buf(),
            current_dir: PathBuf::from("/nonexistent/current"),
            capability: OmarchyCapability::Absent,
        };
        let lf = LookNFeel::default();
        let mut cfg = PrismConfig::default();
        let res = apply(
            ApplyParams {
                palette: &p,
                wallpaper: None,
                looknfeel: &lf,
                env: &env,
                theme_dir: &theme_dir,
                backup_root: &backup_root,
                dry_run: false,
            },
            &mut cfg,
        );
        assert!(matches!(res, Err(PrismError::OmarchyAbsent(_))));
        assert!(!theme_dir.exists());
    }

}
