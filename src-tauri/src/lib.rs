//! Prism library crate root.
//!
//! INTEGRATE: this file is owned by the Integrate phase. It declares the module tree and
//! re-exports the unified error model so the binary, the CLI, and the integration tests share
//! one surface. The Integrate phase may add a `run()` entry point here that builds the Tauri
//! app; for now it only wires modules together.

pub mod backup;
pub mod categories;
pub mod cli;
pub mod commands;
pub mod config;
pub mod dto;
pub mod error;
pub mod logging;
pub mod notify;
pub mod omarchy;
pub mod palette;
pub mod scheduler;
pub mod scope_guard;
pub mod startup;
pub mod state;
pub mod theme;
pub mod thumbnail;
pub mod tray;
pub mod wallhaven;
pub mod wallpaper;

pub use error::{PrismError, Result};
