//! IPC command modules (ARCHITECTURE §7). One file per domain; this module re-exports every
//! command so the integrator can reference them in `tauri::generate_handler![]`.
//!
//! INTEGRATE: this file's re-export surface is owned by the Integrate phase. The `pub use`
//! list below is the deterministic command set from ARCHITECTURE §7; keep it in sync if the
//! command surface changes.

pub mod apply;
pub mod categories;
pub mod looknfeel;
pub mod online;
pub mod palette;
pub mod rotation;
pub mod status;
pub mod wallpaper;
pub mod window;

pub use apply::{apply_theme, undo_last_apply};
pub use categories::{add_category, list_categories, remove_category, tag_wallpaper, untag_wallpaper};
pub use looknfeel::{get_looknfeel, set_global_looknfeel, set_looknfeel};
pub use online::{
    download_online, list_online_categories, online_source_enabled, search_online,
    set_online_category, set_online_source,
};
pub use palette::{extract_palette, get_preview_palette, override_palette_keys};
pub use rotation::{get_rotation, set_rotation_interval, set_rotation_paused};
pub use status::get_status;
pub use wallpaper::{apply_wallpaper, get_thumbnails, list_wallpapers, preview_wallpaper};
pub use window::{hide_window, toggle_window};
