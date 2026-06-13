//! systemd user-timer management for wallpaper rotation (ARCHITECTURE §10, D7, D8).
//!
//! Units (per ARCHITECTURE — these override the older `prism.timer`/`prism.service` names in
//! `design-data-model.md §6`, which collide with the daemon unit):
//!   - `prism-rotate.service` — `Type=oneshot`, `ExecStart=<prism> rotate-tick`.
//!   - `prism-rotate.timer`   — `OnBootSec=5min`, `OnUnitActiveSec=1d`, `Persistent=true`.
//!
//! The *user-facing* interval unit is **days** (`schedule.interval_days`). The base timer fires
//! daily; the actual cadence is set by a drop-in
//! `prism-rotate.timer.d/override.conf` ( `[Timer]\nOnUnitActiveSec=<days>d` ). `rotate-tick`
//! additionally guards on `last_rotated_at`, so a too-early fire is a no-op.
//!
//! All systemd interaction is via `systemctl --user` (no D-Bus dependency). Every routine
//! degrades gracefully: a missing `systemctl` returns a [`PrismError`] rather than panicking.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use crate::config::{self, PrismConfig};
use crate::error::PrismError;

/// Rotation timer unit name.
pub const TIMER_UNIT: &str = "prism-rotate.timer";
/// Rotation service unit name.
pub const SERVICE_UNIT: &str = "prism-rotate.service";

/// `~/.config/systemd/user`.
fn unit_dir() -> crate::Result<PathBuf> {
    let base = dirs::config_dir()
        .ok_or_else(|| PrismError::Config("XDG config dir unavailable".into()))?;
    Ok(base.join("systemd/user"))
}

/// `~/.config/systemd/user/prism-rotate.timer.d`.
fn override_dir() -> crate::Result<PathBuf> {
    Ok(unit_dir()?.join(format!("{TIMER_UNIT}.d")))
}

/// Resolve the `prism` binary path for `ExecStart`. Prefers the currently running executable so
/// the installed unit always points at the real binary; falls back to the conventional
/// `%h/.local/bin/prism` install location when the path can't be determined.
fn exec_start() -> String {
    match std::env::current_exe() {
        Ok(path) => format!("{} rotate-tick", path.display()),
        Err(_) => "%h/.local/bin/prism rotate-tick".to_string(),
    }
}

/// Map an io error against a path into [`PrismError::Io`].
fn io_err(path: &std::path::Path, source: std::io::Error) -> PrismError {
    PrismError::Io {
        path: path.display().to_string(),
        source,
    }
}

/// Body of the `prism-rotate.service` unit.
fn service_unit() -> String {
    format!(
        "[Unit]\n\
         Description=Prism wallpaper rotation tick\n\
         After=graphical-session.target\n\
         \n\
         [Service]\n\
         Type=oneshot\n\
         ExecStart={exec}\n\
         Environment=XDG_RUNTIME_DIR=/run/user/%U\n",
        exec = exec_start()
    )
}

/// Body of the base `prism-rotate.timer` unit. The concrete cadence lives in the drop-in so the
/// interval can change without rewriting this file.
fn timer_unit() -> String {
    "[Unit]\n\
     Description=Prism wallpaper rotation timer\n\
     Requires=prism-rotate.service\n\
     \n\
     [Timer]\n\
     OnBootSec=5min\n\
     OnUnitActiveSec=1d\n\
     AccuracySec=1min\n\
     Persistent=true\n\
     \n\
     [Install]\n\
     WantedBy=timers.target\n"
        .to_string()
}

/// Body of the interval drop-in (`override.conf`). Days are clamped to a minimum of 1.
fn override_conf(interval_days: u32) -> String {
    let days = interval_days.max(1);
    format!(
        "[Timer]\n\
         OnUnitActiveSec={days}d\n"
    )
}

/// Run `systemctl --user <args...>`, mapping failure into a [`PrismError`].
fn systemctl(args: &[&str]) -> crate::Result<()> {
    let status = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .status()
        .map_err(|source| PrismError::ScriptNotFound {
            script: "systemctl",
            source,
        })?;
    if !status.success() {
        return Err(PrismError::ScriptFailed {
            script: "systemctl",
            code: status.code(),
        });
    }
    Ok(())
}

/// Run `systemctl --user <args...>` for best-effort calls; failure is swallowed.
fn systemctl_ok(args: &[&str]) {
    let _ = Command::new("systemctl").arg("--user").args(args).status();
}

/// Write both unit files + the interval drop-in, `daemon-reload`, and `enable --now` the timer.
///
/// `interval_days == 0` is treated as "disable rotation": the units are removed instead. This
/// keeps `set_rotation_interval(0)` (ARCHITECTURE §7) a single call.
pub fn install_timer(interval_days: u32) -> crate::Result<()> {
    if interval_days == 0 {
        return remove_timer();
    }

    let dir = unit_dir()?;
    fs::create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;

    let service_path = dir.join(SERVICE_UNIT);
    fs::write(&service_path, service_unit()).map_err(|e| io_err(&service_path, e))?;

    let timer_path = dir.join(TIMER_UNIT);
    fs::write(&timer_path, timer_unit()).map_err(|e| io_err(&timer_path, e))?;

    write_override(interval_days)?;

    systemctl(&["daemon-reload"])?;
    systemctl(&["enable", "--now", TIMER_UNIT])?;
    Ok(())
}

/// Stop + disable the timer, delete unit files + drop-in dir, `daemon-reload`.
///
/// Disable is best-effort (a not-loaded unit is fine); the file removals + reload are required.
pub fn remove_timer() -> crate::Result<()> {
    // Best-effort: the timer may not be loaded/enabled.
    systemctl_ok(&["disable", "--now", TIMER_UNIT]);

    let dir = unit_dir()?;
    for name in [TIMER_UNIT, SERVICE_UNIT] {
        let p = dir.join(name);
        if p.exists() {
            fs::remove_file(&p).map_err(|e| io_err(&p, e))?;
        }
    }
    let odir = override_dir()?;
    if odir.exists() {
        fs::remove_dir_all(&odir).map_err(|e| io_err(&odir, e))?;
    }

    systemctl(&["daemon-reload"])?;
    Ok(())
}

/// Write the interval drop-in (`prism-rotate.timer.d/override.conf`).
fn write_override(interval_days: u32) -> crate::Result<()> {
    let odir = override_dir()?;
    fs::create_dir_all(&odir).map_err(|e| io_err(&odir, e))?;
    let path = odir.join("override.conf");
    fs::write(&path, override_conf(interval_days)).map_err(|e| io_err(&path, e))
}

/// Change the rotation interval via the drop-in, then `daemon-reload` + restart the timer so the
/// new `OnUnitActiveSec` takes effect immediately.
///
/// If the units have never been installed, this installs them. `interval_days == 0` removes the
/// timer.
pub fn update_timer_interval(interval_days: u32) -> crate::Result<()> {
    if interval_days == 0 {
        return remove_timer();
    }

    // If the base unit isn't present yet, do a full install (which also writes the drop-in).
    let timer_path = unit_dir()?.join(TIMER_UNIT);
    if !timer_path.exists() {
        return install_timer(interval_days);
    }

    write_override(interval_days)?;
    systemctl(&["daemon-reload"])?;
    // Restart so the new active-window is recomputed from "now".
    systemctl(&["restart", TIMER_UNIT])?;
    Ok(())
}

/// Whether the rotation timer is currently active (loaded + running).
pub fn timer_is_active() -> bool {
    Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", TIMER_UNIT])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Pause rotation: stop the timer WITHOUT disabling it. The unit files stay in place so
/// [`resume`] can simply start it again.
pub fn pause() -> crate::Result<()> {
    systemctl(&["stop", TIMER_UNIT])
}

/// Resume rotation: start the timer again.
pub fn resume() -> crate::Result<()> {
    systemctl(&["start", TIMER_UNIT])
}

/// Next scheduled tick as an RFC3339 string, if the timer is active and has a future elapse.
///
/// Reads `NextElapseUSecRealtime` from `systemctl --user show`. The value is microseconds since
/// the UNIX epoch; `0`/empty means "no scheduled elapse" -> `None`.
pub fn next_tick() -> Option<String> {
    let out = Command::new("systemctl")
        .args([
            "--user",
            "show",
            TIMER_UNIT,
            "--property=NextElapseUSecRealtime",
            "--value",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let value = raw.trim();
    if value.is_empty() {
        return None;
    }
    // systemd renders this property as a raw integer (µs since epoch).
    let usecs: u64 = value.parse().ok()?;
    if usecs == 0 {
        return None;
    }
    let secs = (usecs / 1_000_000) as i64;
    let nanos = ((usecs % 1_000_000) * 1_000) as u32;
    chrono::DateTime::<chrono::Utc>::from_timestamp(secs, nanos).map(|dt| dt.to_rfc3339())
}

/// The rotate-tick logic entrypoint (ARCHITECTURE §10).
///
/// Safe to run head-less (the systemd `prism-rotate.service` runs `prism rotate-tick`, which the
/// CLI delegates here). Steps:
///   1. Load config. If rotation is disabled, no-op.
///   2. If fewer than `interval_days` have elapsed since `last_rotated_at`, no-op.
///   3. Pick the next wallpaper round-robin over `categories::rotation_candidates`.
///   4. Extract its palette (merging `color_locks`); contrast is validated inside the engine.
///   5. Run the full apply pipeline (`theme::apply::apply`).
///   6. Stamp `last_rotated_at` + persist config.
///
/// Returns the applied wallpaper path on success, or `None` when the tick was a deliberate no-op
/// (disabled / interval not elapsed / no candidates).
pub fn rotate_tick() -> crate::Result<Option<PathBuf>> {
    let mut cfg = config::load()?;

    if !cfg.schedule.enabled {
        return Ok(None);
    }
    if !interval_elapsed(
        &cfg.schedule.last_rotated_at,
        cfg.schedule.interval_days,
        now_utc(),
    ) {
        return Ok(None);
    }

    let candidates = crate::categories::rotation_candidates(&cfg)?;
    if candidates.is_empty() {
        return Ok(None);
    }

    let current = cfg.last_applied.as_ref().map(|l| l.wallpaper_path.as_path());
    let next = match crate::wallpaper::rotation_next(&candidates, current) {
        Some(p) => p,
        None => return Ok(None),
    };

    // Extract + merge locks. Contrast validation happens inside the engine + the apply pipeline.
    let palette = crate::palette::extract_palette(&next, &cfg.color_locks)?;

    let env = crate::omarchy::OmarchyEnv::probe();
    let theme_dir = env.managed_theme_dir(&cfg.managed_theme_slug);
    let backup_root = backups_root()?;
    let looknfeel = cfg.looknfeel.clone();

    let params = crate::theme::apply::ApplyParams {
        palette: &palette,
        wallpaper: Some(next.as_path()),
        looknfeel: &looknfeel,
        env: &env,
        theme_dir: &theme_dir,
        backup_root: &backup_root,
        dry_run: false,
    };
    let _result = crate::theme::apply::apply(params, &mut cfg)?;

    // Stamp the rotation time via a locked read-modify-write so we only touch `last_rotated_at`
    // (apply already persisted `last_applied`). Writing our whole stale `cfg` here would clobber
    // any field the GUI daemon changed concurrently (toggled rotation, edited a category, etc.).
    config::update(|c| {
        c.schedule.last_rotated_at = now_utc().to_rfc3339();
    })?;

    Ok(Some(next))
}

/// On startup: if rotation is enabled in config but the timer isn't active, (re)install it. The
/// scheduler-side helper that `startup::reconcile_on_startup` delegates to; exposed so the
/// integrator can call either entry point.
pub fn reconcile(cfg: &PrismConfig) -> crate::Result<()> {
    if cfg.schedule.enabled && !timer_is_active() {
        install_timer(cfg.schedule.interval_days)?;
    }
    Ok(())
}

/// `~/.config/prism/backups`.
fn backups_root() -> crate::Result<PathBuf> {
    let base = dirs::config_dir()
        .ok_or_else(|| PrismError::Config("XDG config dir unavailable".into()))?;
    Ok(base.join("prism/backups"))
}

/// Current UTC time. Wrapped so the elapsed-guard is unit-testable.
fn now_utc() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
}

/// True if at least `interval_days` have elapsed since `last_rotated_at` (RFC3339 UTC).
///
/// An empty / never-rotated / unparseable timestamp always returns `true` (rotate now). A future
/// timestamp (clock skew) also returns `true` to avoid a stuck schedule. `interval_days` is
/// clamped to a minimum of 1.
fn interval_elapsed(
    last_rotated_at: &str,
    interval_days: u32,
    now: chrono::DateTime<chrono::Utc>,
) -> bool {
    let last = match chrono::DateTime::parse_from_rfc3339(last_rotated_at) {
        Ok(dt) => dt.with_timezone(&chrono::Utc),
        Err(_) => return true,
    };
    let elapsed = now.signed_duration_since(last);
    if elapsed < chrono::Duration::zero() {
        return true; // clock went backwards; don't get stuck.
    }
    elapsed >= chrono::Duration::days(interval_days.max(1) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Utc};

    #[test]
    fn never_rotated_is_elapsed() {
        assert!(interval_elapsed("", 1, Utc::now()));
        assert!(interval_elapsed("not-a-timestamp", 3, Utc::now()));
    }

    #[test]
    fn elapsed_when_interval_passed() {
        let now = Utc::now();
        let two_days_ago = (now - Duration::days(2)).to_rfc3339();
        assert!(interval_elapsed(&two_days_ago, 1, now));
        assert!(interval_elapsed(&two_days_ago, 2, now));
    }

    #[test]
    fn not_elapsed_when_too_soon() {
        let now = Utc::now();
        let one_hour_ago = (now - Duration::hours(1)).to_rfc3339();
        assert!(!interval_elapsed(&one_hour_ago, 1, now));
        let almost_two_days = (now - Duration::days(1) - Duration::hours(23)).to_rfc3339();
        assert!(!interval_elapsed(&almost_two_days, 2, now));
    }

    #[test]
    fn exactly_interval_boundary_elapsed() {
        let now = Utc::now();
        let exactly = (now - Duration::days(1)).to_rfc3339();
        assert!(interval_elapsed(&exactly, 1, now));
    }

    #[test]
    fn future_timestamp_is_elapsed() {
        // Clock skew: a last_rotated_at in the future must not stall rotation.
        let now = Utc::now();
        let future = (now + Duration::days(5)).to_rfc3339();
        assert!(interval_elapsed(&future, 1, now));
    }

    #[test]
    fn zero_interval_treated_as_one_day() {
        let now = Utc::now();
        let twelve_hours_ago = (now - Duration::hours(12)).to_rfc3339();
        // interval_days=0 is clamped to 1 day -> 12h is not yet elapsed.
        assert!(!interval_elapsed(&twelve_hours_ago, 0, now));
        let two_days_ago = (now - Duration::days(2)).to_rfc3339();
        assert!(interval_elapsed(&two_days_ago, 0, now));
    }

    #[test]
    fn override_conf_clamps_zero_to_one_day() {
        assert_eq!(override_conf(0), "[Timer]\nOnUnitActiveSec=1d\n");
        assert_eq!(override_conf(5), "[Timer]\nOnUnitActiveSec=5d\n");
    }

    #[test]
    fn service_unit_has_oneshot_and_exec() {
        let s = service_unit();
        assert!(s.contains("Type=oneshot"));
        assert!(s.contains("rotate-tick"));
        assert!(s.contains("[Service]"));
    }

    #[test]
    fn timer_unit_has_install_section() {
        let t = timer_unit();
        assert!(t.contains("WantedBy=timers.target"));
        assert!(t.contains("Requires=prism-rotate.service"));
        assert!(t.contains("Persistent=true"));
    }
}
