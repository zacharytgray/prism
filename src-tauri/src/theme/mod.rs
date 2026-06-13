//! Theme templating + apply (ARCHITECTURE §2, §8). Re-exports the apply pipeline and the
//! rendered-file type used across the backend.

pub mod apply;
pub mod expand;
pub mod looknfeel;
pub mod templates;

pub use apply::{
    apply, ensure_managed_active, run_bg_set, run_refresh, undo, ApplyParams,
};
pub use expand::{expand_all, RenderedFile};
pub use looknfeel::render_block;
