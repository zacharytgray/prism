//! Thin `notify-send` wrapper (ARCHITECTURE foundations). Best-effort; never fails the caller.

/// Desktop-notification urgency level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyUrgency {
    Low,
    Normal,
    Critical,
}

impl NotifyUrgency {
    /// The `--urgency` value `notify-send` expects.
    fn as_str(self) -> &'static str {
        match self {
            NotifyUrgency::Low => "low",
            NotifyUrgency::Normal => "normal",
            NotifyUrgency::Critical => "critical",
        }
    }
}

/// Send a desktop notification via `notify-send`. Errors are swallowed (best-effort): a missing
/// `notify-send` binary, a non-zero exit, or any spawn error never propagates to the caller.
pub fn notify(urgency: NotifyUrgency, summary: &str, body: &str) {
    let result = std::process::Command::new("notify-send")
        .arg("--app-name=Prism")
        .arg("--urgency")
        .arg(urgency.as_str())
        .arg("--")
        .arg(summary)
        .arg(body)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();

    match result {
        Ok(mut child) => {
            // Reap the child so it does not linger as a zombie; ignore the status.
            let _ = child.wait();
        }
        Err(e) => {
            tracing::debug!("notify-send unavailable: {e}");
        }
    }
}
