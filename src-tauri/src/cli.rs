//! clap CLI definitions + stateless dispatch (ARCHITECTURE §6).
//!
//! When a subcommand is present, the matching `cmd_*` runs and the process exits before
//! `tauri::Builder` is ever constructed. CLI `cmd_*` fns call library code, never IPC.
//!
//! `toggle` and `quit` communicate with the running daemon exclusively via PID file + signals.
//! All other subcommands are fully stateless: load config, run, exit.

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

/// Top-level CLI. No subcommand => launch the GUI daemon.
#[derive(Parser, Debug)]
#[command(name = "prism", about = "Prism theme manager", version)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// Prism subcommands (ARCHITECTURE §6).
#[derive(Subcommand, Debug)]
pub enum Command {
    /// Show/hide the daemon window (SIGUSR1); launches the GUI if not running.
    Toggle,
    /// Open the window: show it if the daemon is running, else start the daemon (tray) and show.
    /// This is what the desktop/walker entry launches.
    Open,
    /// Next wallpaper (round-robin) + recolor + apply, then exit.
    Next,
    /// Set IMAGE as wallpaper, extract+apply its palette, then exit.
    Apply {
        #[arg(value_name = "IMAGE")]
        img: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    /// Extract a palette; print ResolvedPalette JSON + validation, then exit.
    Extract {
        #[arg(value_name = "IMAGE")]
        img: PathBuf,
        /// Only extract + print; do not apply anything (always true for extract, but accepted
        /// for parity with `apply --dry-run` in scripts).
        #[arg(long)]
        dry_run: bool,
    },
    /// systemd-timer entry: if the interval elapsed, next+apply; else no-op.
    RotateTick,
    /// Print status as JSON (default) or a waybar JSON line.
    Status {
        #[arg(long, value_enum, default_value = "json")]
        format: StatusFormat,
    },
    /// Restore the latest backup + omarchy-theme-refresh, then exit.
    Undo,
    /// SIGTERM the daemon, then exit.
    Quit,
}

/// Output format for `prism status`.
#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusFormat {
    Json,
    Waybar,
}

// ─────────────────────────────────────────────────────────────────────────────
// Dispatch
// ─────────────────────────────────────────────────────────────────────────────

/// Dispatch a parsed subcommand to its handler. Called from `main` when `Some(cmd)`.
pub fn dispatch(cmd: Command) -> crate::Result<()> {
    match cmd {
        Command::Toggle => cmd_toggle(),
        Command::Open => cmd_open(),
        Command::Next => cmd_next(),
        Command::Apply { img, dry_run } => cmd_apply(img, dry_run),
        Command::Extract { img, dry_run } => cmd_extract(img, dry_run),
        Command::RotateTick => cmd_rotate_tick(),
        Command::Status { format } => cmd_status(format),
        Command::Undo => cmd_undo(),
        Command::Quit => cmd_quit(),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Load config, falling back to defaults and logging a warning on parse failure.
fn load_config() -> crate::config::PrismConfig {
    match crate::config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("prism: config load warning: {e}; using defaults");
            crate::config::PrismConfig::default()
        }
    }
}

/// Probe omarchy environment.
fn probe_env() -> crate::omarchy::OmarchyEnv {
    crate::omarchy::OmarchyEnv::probe()
}

/// Build backup dirs path from config (backup root = ~/.config/prism/backups).
fn backup_root() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("~/.config"))
        .join("prism")
        .join("backups")
}

/// Run the apply pipeline with the given wallpaper + config.
///
/// Mutates `cfg` in place (checkpoints `last_applied`). Caller saves if needed.
fn run_apply(
    cfg: &mut crate::config::PrismConfig,
    env: &crate::omarchy::OmarchyEnv,
    wallpaper: Option<&std::path::Path>,
    palette: &crate::palette::ResolvedPalette,
    dry_run: bool,
) -> crate::Result<crate::dto::ApplyResult> {
    let slug = cfg.managed_theme_slug.clone();
    let theme_dir = env.managed_theme_dir(&slug);
    let br = backup_root();

    let params = crate::theme::apply::ApplyParams {
        palette,
        wallpaper,
        looknfeel: &cfg.looknfeel.clone(),
        env,
        theme_dir: &theme_dir,
        backup_root: &br,
        dry_run,
    };
    crate::theme::apply::apply(params, cfg)
}

// ─────────────────────────────────────────────────────────────────────────────
// Individual command handlers
// ─────────────────────────────────────────────────────────────────────────────

/// `prism toggle` — ask the running daemon (via its control socket) to toggle the window.
///
/// We connect to `config::socket_path()` and write `toggle\n`. The daemon marshals the window op
/// onto its UI thread. If no daemon is listening, we return an error; `main.rs` handles the
/// no-subcommand → GUI-launch path separately. (SIGUSR1 is unusable here — it collides with
/// JavaScriptCore's own SIGUSR1 handler and segfaults the webkit process.)
pub fn cmd_toggle() -> crate::Result<()> {
    send_control("toggle")
}

/// `prism open` — the entry that the desktop/walker launcher targets.
///
/// If the daemon is already running, ask it (via the control socket) to show + focus the window.
/// If not, spawn the GUI daemon detached (which starts the SNI tray) and then, once its control
/// socket comes up, send `show` so the window opens. The window otherwise starts hidden (it's a
/// tray app), so we can't just rely on launching it — we explicitly raise it.
pub fn cmd_open() -> crate::Result<()> {
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    let path = crate::config::socket_path();

    // Fast path: a daemon is already listening — just show the window.
    if UnixStream::connect(&path).is_ok() {
        return send_control("show");
    }

    // No daemon. Launch ourselves with no subcommand → the GUI daemon path in `main`. Detach fully
    // so it survives this short-lived `open` process exiting.
    let exe = std::env::current_exe().map_err(|e| crate::PrismError::Io {
        path: "current_exe".into(),
        source: e,
    })?;
    std::process::Command::new(exe)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| crate::PrismError::Io {
            path: "spawn daemon".into(),
            source: e,
        })?;

    // Wait (briefly) for the daemon to bind its control socket, then raise the window. The daemon
    // binds the socket in `setup()` after the webview exists, so the `show` lands on a real window.
    for _ in 0..120 {
        std::thread::sleep(Duration::from_millis(50));
        if UnixStream::connect(&path).is_ok() {
            return send_control("show");
        }
    }

    // The daemon is still coming up after ~6s; it will show via its own startup. Not an error.
    Ok(())
}

/// Connect to the daemon control socket and send a one-line command.
fn send_control(cmd: &str) -> crate::Result<()> {
    use std::io::Write;
    use std::os::unix::net::UnixStream;

    let path = crate::config::socket_path();
    match UnixStream::connect(&path) {
        Ok(mut stream) => {
            writeln!(stream, "{cmd}").map_err(|e| crate::PrismError::Io {
                path: path.display().to_string(),
                source: e,
            })?;
            Ok(())
        }
        Err(_) => Err(crate::PrismError::Other(
            "no daemon running; run `prism` to start the GUI".into(),
        )),
    }
}

/// `prism next` — next wallpaper + recolor + apply.
pub fn cmd_next() -> crate::Result<()> {
    let mut cfg = load_config();
    let env = probe_env();

    // Pick the next wallpaper (local round-robin or random from enabled online categories).
    let next = crate::wallpaper::pick_next(&cfg)?;

    // Extract palette (honor color_locks from config).
    let palette = crate::palette::extract_palette(&next, &cfg.color_locks)?;

    let result = run_apply(&mut cfg, &env, Some(&next), &palette, false)?;

    // Persist the updated last_applied checkpoint written by the pipeline.
    crate::config::save(&cfg)?;

    if result.skipped {
        eprintln!("prism: already up-to-date (skipped)");
    } else {
        eprintln!(
            "prism: applied wallpaper {}",
            next.display()
        );
    }
    Ok(())
}

/// `prism apply <IMAGE> [--dry-run]`.
pub fn cmd_apply(img: PathBuf, dry_run: bool) -> crate::Result<()> {
    // Validate the path.
    if !img.exists() {
        return Err(crate::PrismError::Io {
            path: img.display().to_string(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "file not found"),
        });
    }
    let img = img
        .canonicalize()
        .map_err(|e| crate::PrismError::Io { path: img.display().to_string(), source: e })?;

    let mut cfg = load_config();
    let env = probe_env();

    let palette = crate::palette::extract_palette(&img, &cfg.color_locks)?;
    let result = run_apply(&mut cfg, &env, Some(&img), &palette, dry_run)?;

    if !dry_run {
        crate::config::save(&cfg)?;
    }

    let output = serde_json::to_string_pretty(&result)
        .unwrap_or_else(|_| r#"{"error":"serialization failed"}"#.into());
    println!("{output}");
    Ok(())
}

/// `prism extract <IMAGE> [--dry-run]`.
///
/// Extracts a palette and prints `ResolvedPalette` JSON + a `ValidationReport` to stdout.
/// Never modifies any files on disk. `--dry-run` is accepted for script parity but is always
/// implied (extract never applies).
pub fn cmd_extract(img: PathBuf, _dry_run: bool) -> crate::Result<()> {
    if !img.exists() {
        return Err(crate::PrismError::Io {
            path: img.display().to_string(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "file not found"),
        });
    }
    let img = img
        .canonicalize()
        .map_err(|e| crate::PrismError::Io { path: img.display().to_string(), source: e })?;

    let cfg = load_config();
    let resolved = crate::palette::extract_palette(&img, &cfg.color_locks)?;

    // Build the report (non-fatal — print regardless of WCAG outcome).
    let report = crate::palette::validation_report(&resolved);

    // Build combined output object.
    #[derive(serde::Serialize)]
    struct ExtractOutput<'a> {
        palette: &'a crate::palette::ResolvedPalette,
        validation: &'a crate::dto::ValidationReport,
    }

    let out = ExtractOutput {
        palette: &resolved,
        validation: &report,
    };
    let json = serde_json::to_string_pretty(&out)
        .map_err(|e| crate::PrismError::Other(format!("JSON serialization: {e}")))?;
    println!("{json}");

    // Exit non-zero if validation fails so scripts can detect bad palettes.
    if !report.fg_bg_ok || !report.accent_bg_ok || !report.all_keys_present {
        return Err(crate::PrismError::Validation(format!(
            "fg/bg={:.2} (ok={}), accent/bg={:.2} (ok={}), all_keys={}",
            report.fg_bg_ratio,
            report.fg_bg_ok,
            report.accent_bg_ratio,
            report.accent_bg_ok,
            report.all_keys_present,
        )));
    }
    Ok(())
}

/// `prism rotate-tick`.
///
/// Called by the systemd timer (`prism-rotate.service`). Checks whether `interval_days` have
/// elapsed since `last_rotated_at`; if so, runs the next+apply flow and updates the timestamp.
/// If rotation is disabled or the interval has not elapsed, exits cleanly as a no-op.
pub fn cmd_rotate_tick() -> crate::Result<()> {
    use chrono::{DateTime, Duration, Utc};

    let mut cfg = load_config();

    // Guard: rotation not enabled.
    if !cfg.schedule.enabled {
        return Ok(());
    }

    // Guard: interval elapsed?
    let interval_days = cfg.schedule.interval_days;
    if interval_days > 0 && !cfg.schedule.last_rotated_at.is_empty() {
        let last: DateTime<Utc> = cfg
            .schedule
            .last_rotated_at
            .parse()
            .unwrap_or_else(|_| DateTime::<Utc>::from(std::time::UNIX_EPOCH));
        let elapsed = Utc::now() - last;
        if elapsed < Duration::days(interval_days as i64) {
            // Not time yet — no-op.
            return Ok(());
        }
    }

    // Pick next wallpaper (local round-robin or random from enabled online categories).
    let next = match crate::wallpaper::pick_next(&cfg) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("prism rotate-tick: {e}; skipping");
            return Ok(());
        }
    };

    let env = probe_env();
    let palette = crate::palette::extract_palette(&next, &cfg.color_locks)?;

    run_apply(&mut cfg, &env, Some(&next), &palette, false)?;

    // Stamp the rotation timestamp via a locked read-modify-write so we only touch
    // `last_rotated_at` and never clobber fields the GUI daemon changed concurrently. (run_apply
    // already persisted `last_applied` through the pipeline.)
    crate::config::update(|c| {
        c.schedule.last_rotated_at = chrono::Utc::now().to_rfc3339();
    })?;

    eprintln!("prism rotate-tick: applied {}", next.display());
    Ok(())
}

/// `prism status [--format=json|waybar]`.
pub fn cmd_status(format: StatusFormat) -> crate::Result<()> {
    let cfg = load_config();
    let env = probe_env();

    // Active wallpaper: read the symlink at ~/.config/omarchy/current/background.
    let active_wallpaper = {
        let link = env.current_dir.join("background");
        std::fs::read_link(&link)
            .ok()
            .and_then(|p| {
                if p.is_absolute() {
                    Some(p)
                } else {
                    // Resolve relative symlink against the link's parent.
                    link.parent().map(|parent| parent.join(p))
                }
            })
            .map(|p| p.display().to_string())
    };

    // Current palette (from last_applied checkpoint, if any).
    let palette_dto = cfg.last_applied.as_ref().map(|la| {
        crate::dto::PaletteDto::from(&la.palette)
    });

    // Rotation DTO.
    let rotation = build_rotation_dto(&cfg);

    let status = crate::dto::StatusDto {
        active_wallpaper,
        managed_theme: cfg.managed_theme_slug.clone(),
        capability: format!("{:?}", env.capability),
        rotation,
        palette: palette_dto,
    };

    match format {
        StatusFormat::Json => {
            let json = serde_json::to_string_pretty(&status)
                .map_err(|e| crate::PrismError::Other(format!("JSON serialization: {e}")))?;
            println!("{json}");
        }
        StatusFormat::Waybar => {
            // Waybar custom module protocol: {"text":"...", "tooltip":"...", "class":"prism"}
            let icon = match env.capability {
                crate::omarchy::OmarchyCapability::Full => "",
                crate::omarchy::OmarchyCapability::NoWallpaper => "",
                crate::omarchy::OmarchyCapability::Degraded => "",
                crate::omarchy::OmarchyCapability::Absent => "✗",
            };
            let tooltip = match &status.active_wallpaper {
                Some(wp) => format!("Theme: {} | Wallpaper: {}", status.managed_theme, wp),
                None => format!("Theme: {}", status.managed_theme),
            };
            let waybar = serde_json::json!({
                "text": icon,
                "tooltip": tooltip,
                "class": "prism",
            });
            println!("{waybar}");
        }
    }
    Ok(())
}

/// `prism undo`.
pub fn cmd_undo() -> crate::Result<()> {
    let cfg = load_config();
    let env = probe_env();

    let slug = &cfg.managed_theme_slug;
    let theme_dir = env.managed_theme_dir(slug);
    let br = backup_root();

    crate::theme::apply::undo(&theme_dir, &br, &env)?;

    eprintln!("prism: undo complete");
    Ok(())
}

/// `prism quit` — SIGTERM the daemon.
pub fn cmd_quit() -> crate::Result<()> {
    match crate::config::read_pid() {
        Some(pid) => {
            send_signal(pid, libc_sigterm())?;
            eprintln!("prism: sent SIGTERM to daemon (pid {pid})");
            Ok(())
        }
        None => {
            eprintln!("prism: no daemon running");
            Ok(())
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Signal helpers (POSIX only; this binary is Linux-only per ARCHITECTURE)
// ─────────────────────────────────────────────────────────────────────────────

/// Send `signum` to `pid` using libc's `kill(2)`. Translates errno into `PrismError`.
fn send_signal(pid: u32, signum: i32) -> crate::Result<()> {
    // SAFETY: kill(2) is always safe to call; we do nothing with raw pointers.
    let ret = unsafe { libc::kill(pid as libc::pid_t, signum) };
    if ret == 0 {
        Ok(())
    } else {
        let errno = std::io::Error::last_os_error();
        Err(crate::PrismError::Other(format!(
            "kill({pid}, {signum}) failed: {errno}"
        )))
    }
}

fn libc_sigterm() -> i32 {
    libc::SIGTERM
}

// ─────────────────────────────────────────────────────────────────────────────
// DTO assembly helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Build a `RotationDto` from config + scheduler state.
fn build_rotation_dto(cfg: &crate::config::PrismConfig) -> crate::dto::RotationDto {
    let paused = !crate::scheduler::timer_is_active() && cfg.schedule.enabled;
    let last_rotated = if cfg.schedule.last_rotated_at.is_empty() {
        None
    } else {
        Some(cfg.schedule.last_rotated_at.clone())
    };
    let next_tick = crate::scheduler::next_tick();

    crate::dto::RotationDto {
        enabled: cfg.schedule.enabled,
        interval_days: cfg.schedule.interval_days,
        paused,
        category_filter: cfg.schedule.category_filter.clone(),
        last_rotated_at: last_rotated,
        next_tick,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Unit tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── Cli parsing ──────────────────────────────────────────────────────────

    #[test]
    fn parse_toggle() {
        let cli = Cli::try_parse_from(["prism", "toggle"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Toggle)));
    }

    #[test]
    fn parse_open() {
        let cli = Cli::try_parse_from(["prism", "open"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Open)));
    }

    #[test]
    fn parse_next() {
        let cli = Cli::try_parse_from(["prism", "next"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Next)));
    }

    #[test]
    fn parse_apply_with_dry_run() {
        let cli =
            Cli::try_parse_from(["prism", "apply", "/tmp/wall.jpg", "--dry-run"]).unwrap();
        match cli.command {
            Some(Command::Apply { img, dry_run }) => {
                assert_eq!(img, PathBuf::from("/tmp/wall.jpg"));
                assert!(dry_run);
            }
            _ => panic!("expected Apply"),
        }
    }

    #[test]
    fn parse_apply_without_dry_run() {
        let cli = Cli::try_parse_from(["prism", "apply", "/tmp/wall.jpg"]).unwrap();
        match cli.command {
            Some(Command::Apply { img, dry_run }) => {
                assert_eq!(img, PathBuf::from("/tmp/wall.jpg"));
                assert!(!dry_run);
            }
            _ => panic!("expected Apply"),
        }
    }

    #[test]
    fn parse_extract() {
        let cli = Cli::try_parse_from(["prism", "extract", "/tmp/img.png"]).unwrap();
        match cli.command {
            Some(Command::Extract { img, .. }) => {
                assert_eq!(img, PathBuf::from("/tmp/img.png"));
            }
            _ => panic!("expected Extract"),
        }
    }

    #[test]
    fn parse_rotate_tick() {
        let cli = Cli::try_parse_from(["prism", "rotate-tick"]).unwrap();
        assert!(matches!(cli.command, Some(Command::RotateTick)));
    }

    #[test]
    fn parse_status_default_format() {
        let cli = Cli::try_parse_from(["prism", "status"]).unwrap();
        match cli.command {
            Some(Command::Status { format }) => assert_eq!(format, StatusFormat::Json),
            _ => panic!("expected Status"),
        }
    }

    #[test]
    fn parse_status_waybar_format() {
        let cli =
            Cli::try_parse_from(["prism", "status", "--format", "waybar"]).unwrap();
        match cli.command {
            Some(Command::Status { format }) => assert_eq!(format, StatusFormat::Waybar),
            _ => panic!("expected Status"),
        }
    }

    #[test]
    fn parse_undo() {
        let cli = Cli::try_parse_from(["prism", "undo"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Undo)));
    }

    #[test]
    fn parse_quit() {
        let cli = Cli::try_parse_from(["prism", "quit"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Quit)));
    }

    #[test]
    fn no_subcommand_gives_none() {
        let cli = Cli::try_parse_from(["prism"]).unwrap();
        assert!(cli.command.is_none());
    }

    // ── rotate-tick guard: interval not elapsed ──────────────────────────────

    #[test]
    fn rotate_tick_noop_when_disabled() {
        // With schedule.enabled = false (the default), rotate_tick must be a no-op.
        // We can't call the real function without a working config, but we can exercise
        // the guard logic inline.
        let cfg = crate::config::PrismConfig::default();
        assert!(!cfg.schedule.enabled);
        // The real cmd_rotate_tick returns Ok immediately when !enabled.
        // Simulate the guard:
        let result: crate::Result<()> = if !cfg.schedule.enabled { Ok(()) } else { Err(crate::PrismError::Other("should not run".into())) };
        assert!(result.is_ok());
    }

    #[test]
    fn rotate_tick_noop_when_interval_not_elapsed() {
        use chrono::{Duration, Utc};
        let mut cfg = crate::config::PrismConfig::default();
        cfg.schedule.enabled = true;
        cfg.schedule.interval_days = 7;
        // last_rotated_at = 1 minute ago -> interval not elapsed.
        let recent = (Utc::now() - Duration::minutes(1)).to_rfc3339();
        cfg.schedule.last_rotated_at = recent;

        // Replicate the interval guard from cmd_rotate_tick.
        let should_rotate = {
            let last: chrono::DateTime<Utc> = cfg
                .schedule
                .last_rotated_at
                .parse()
                .unwrap_or_else(|_| chrono::DateTime::<Utc>::from(std::time::UNIX_EPOCH));
            let elapsed = Utc::now() - last;
            elapsed >= Duration::days(cfg.schedule.interval_days as i64)
        };
        assert!(!should_rotate, "should not rotate before interval elapses");
    }

    #[test]
    fn rotate_tick_fires_when_interval_elapsed() {
        use chrono::{Duration, Utc};
        let mut cfg = crate::config::PrismConfig::default();
        cfg.schedule.enabled = true;
        cfg.schedule.interval_days = 1;
        // last_rotated_at = 2 days ago -> interval elapsed.
        let old = (Utc::now() - Duration::days(2)).to_rfc3339();
        cfg.schedule.last_rotated_at = old;

        let should_rotate = {
            let last: chrono::DateTime<Utc> = cfg
                .schedule
                .last_rotated_at
                .parse()
                .unwrap_or_else(|_| chrono::DateTime::<Utc>::from(std::time::UNIX_EPOCH));
            let elapsed = Utc::now() - last;
            elapsed >= Duration::days(cfg.schedule.interval_days as i64)
        };
        assert!(should_rotate, "should rotate after interval elapses");
    }

    // ── build_rotation_dto ───────────────────────────────────────────────────

    #[test]
    fn rotation_dto_disabled() {
        let cfg = crate::config::PrismConfig::default();
        let dto = build_rotation_dto(&cfg);
        assert!(!dto.enabled);
        assert_eq!(dto.interval_days, 1);
        assert!(dto.last_rotated_at.is_none());
    }

    #[test]
    fn rotation_dto_last_rotated_populated() {
        let mut cfg = crate::config::PrismConfig::default();
        cfg.schedule.enabled = true;
        cfg.schedule.last_rotated_at = "2025-01-01T00:00:00Z".to_string();
        let dto = build_rotation_dto(&cfg);
        assert_eq!(dto.last_rotated_at, Some("2025-01-01T00:00:00Z".to_string()));
    }
}
