//! Unified error model for Prism. ONE error enum crosses every boundary (ARCHITECTURE §7).
//!
//! IPC commands map `PrismError -> e.to_string()` and return `Result<T, String>`.
//! The CLI maps to `eprintln! + exit(1)`. Engine-internal `palette::PaletteError` and the
//! apply error path fold into `PrismError` via `From`.

use crate::omarchy::OmarchyCapability;

/// Crate-wide result alias.
pub type Result<T> = std::result::Result<T, PrismError>;

#[derive(Debug, thiserror::Error)]
pub enum PrismError {
    #[error("palette: {0}")]
    Palette(String),

    #[error("validation failed: {0}")]
    Validation(String),

    #[error("io error on {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("omarchy script `{script}` not found: {source}")]
    ScriptNotFound {
        script: &'static str,
        #[source]
        source: std::io::Error,
    },

    #[error("omarchy script `{script}` exited {code:?}")]
    ScriptFailed {
        script: &'static str,
        code: Option<i32>,
    },

    #[error("nothing to undo: no backup available")]
    NoBackup,

    #[error("write to {0} denied by scope guard")]
    ScopeViolation(String),

    #[error("config error: {0}")]
    Config(String),

    #[error("operation requires explicit confirmation")]
    NotConfirmed,

    #[error("omarchy environment unavailable (capability: {0:?})")]
    OmarchyAbsent(OmarchyCapability),

    #[error("{0}")]
    Other(String),
}
