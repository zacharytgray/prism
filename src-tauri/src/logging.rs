//! Tracing initialization: rolling file log at `~/.local/share/prism/prism.log`
//! (ARCHITECTURE foundations).

use std::path::PathBuf;

use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::EnvFilter;

use crate::PrismError;

/// Initialize the global tracing subscriber. Returns a guard that must be kept alive for the
/// lifetime of the process so the non-blocking file writer flushes.
///
/// Logs roll daily into `~/.local/share/prism/` (file prefix `prism.log`). The level is taken
/// from `RUST_LOG` (or `PRISM_LOG`), defaulting to `info`. Logging is best-effort: if the log
/// directory can't be created the daily appender will still construct (writes simply fail), and a
/// double-init (e.g. a CLI subcommand after a daemon in-process) is tolerated.
pub fn init_logging() -> crate::Result<tracing_appender::non_blocking::WorkerGuard> {
    let dir = log_dir()?;
    // Best-effort: create the log directory; tolerate failure so logging never blocks startup.
    let _ = std::fs::create_dir_all(&dir);

    let file_appender = tracing_appender::rolling::daily(&dir, "prism.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    let filter = EnvFilter::try_from_env("PRISM_LOG")
        .or_else(|_| EnvFilter::try_from_default_env())
        .unwrap_or_else(|_| EnvFilter::new("info"));

    let file_layer = tracing_subscriber::fmt::layer()
        .with_writer(non_blocking)
        .with_ansi(false)
        .with_target(true);

    // `try_init` rather than `init` so a second call (CLI path / tests) does not panic.
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(file_layer)
        .try_init();

    Ok(guard)
}

/// `~/.local/share/prism/`.
fn log_dir() -> crate::Result<PathBuf> {
    let base = dirs::data_local_dir()
        .ok_or_else(|| PrismError::Config("XDG data dir unavailable".into()))?;
    Ok(base.join("prism"))
}
