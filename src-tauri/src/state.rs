//! Shared application state (ARCHITECTURE §4.5). Held in Tauri's managed state.
//!
//! Any mutation of `config` MUST be followed by `config::save`.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

use crate::config::PrismConfig;
use crate::omarchy::OmarchyEnv;
use crate::palette::{ResolvedPalette, WeightedColor};

/// Bounded LRU cache of extracted clusters keyed by `(path, mtime)`, capacity 4.
#[derive(Debug, Default)]
pub struct ClusterCache {
    entries: VecDeque<ClusterCacheEntry>,
}

#[derive(Debug)]
struct ClusterCacheEntry {
    path: PathBuf,
    mtime: Option<SystemTime>,
    clusters: Vec<WeightedColor>,
}

impl ClusterCache {
    /// Maximum number of cached entries.
    pub const CAP: usize = 4;

    /// Look up cached clusters for a path if its mtime matches.
    pub fn get(&self, path: &PathBuf, mtime: Option<SystemTime>) -> Option<&[WeightedColor]> {
        self.entries
            .iter()
            .find(|e| e.path == *path && e.mtime == mtime)
            .map(|e| e.clusters.as_slice())
    }

    /// Insert clusters, evicting the oldest entry when at capacity.
    pub fn put(&mut self, path: PathBuf, mtime: Option<SystemTime>, clusters: Vec<WeightedColor>) {
        self.entries.retain(|e| e.path != path);
        if self.entries.len() >= Self::CAP {
            self.entries.pop_front();
        }
        self.entries.push_back(ClusterCacheEntry {
            path,
            mtime,
            clusters,
        });
    }
}

/// The shared, long-lived daemon state.
pub struct AppState {
    pub config: Mutex<PrismConfig>,
    /// Immutable after probe.
    pub omarchy: OmarchyEnv,
    pub rotation_paused: Mutex<bool>,
    pub managed_theme_slug: Mutex<String>,
    pub preview_wallpaper: Mutex<Option<PathBuf>>,
    pub preview_palette: Mutex<Option<ResolvedPalette>>,
    pub cluster_cache: Mutex<ClusterCache>,
}

impl AppState {
    /// Construct state from a loaded config + probed omarchy environment.
    pub fn from_config(cfg: PrismConfig, omarchy: OmarchyEnv) -> Self {
        let slug = cfg.managed_theme_slug.clone();
        AppState {
            config: Mutex::new(cfg),
            omarchy,
            rotation_paused: Mutex::new(false),
            managed_theme_slug: Mutex::new(slug),
            preview_wallpaper: Mutex::new(None),
            preview_palette: Mutex::new(None),
            cluster_cache: Mutex::new(ClusterCache::default()),
        }
    }
}
