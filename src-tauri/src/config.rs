//! Prism's own config schema + atomic I/O + PID helpers (ARCHITECTURE §4.4).
//!
//! Config lives at `~/.config/prism/config.toml` (XDG-correct). Mutations are followed by an
//! atomic `save` (write temp + rename). The daemon PID lives at `~/.config/prism/prism.pid`.

use std::collections::HashMap;
use std::io::Write as IoWrite;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::palette::ResolvedPalette;
use crate::{PrismError, Result};

/// Top-level Prism configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PrismConfig {
    /// Managed theme slug (default `"prism"`). Theme dir = `user_themes_dir/<slug>`.
    pub managed_theme_slug: String,
    /// Directories scanned for wallpapers.
    #[serde(with = "path_vec")]
    pub wallpaper_dirs: Vec<PathBuf>,
    /// Last successful apply (idempotency + status; NOT the undo source).
    pub last_applied: Option<LastApplied>,
    /// Manual color locks: `colors.toml` key -> `#rrggbb`.
    pub color_locks: HashMap<String, String>,
    /// Theme-scoped look & feel knobs.
    pub looknfeel: LookNFeel,
    /// User-defined wallpaper categories.
    pub categories: Vec<Category>,
    /// Rotation schedule.
    pub schedule: Schedule,
    /// Emit a notify-send on successful apply.
    pub notify_on_success: bool,
    /// Wallhaven online wallpaper source (keyless API). When `online.enabled`, cycling/rotation
    /// pulls a random wallpaper from the enabled online categories instead of local dirs.
    #[serde(default)]
    pub online: OnlineSource,
}

/// Wallhaven online wallpaper source configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OnlineSource {
    /// When true, "Next Wallpaper" / scheduled rotation fetch a random wallpaper from the enabled
    /// online categories (instead of scanning local `wallpaper_dirs`).
    pub enabled: bool,
    /// The toggleable categories (each = a name + Wallhaven search query).
    pub categories: Vec<OnlineCategory>,
    /// How many wallpapers to load per category on a browse/refresh. Wallhaven serves 24 per page,
    /// so larger counts fetch multiple pages. Clamped to [`MIN_PER_PAGE`, `MAX_PER_PAGE`].
    #[serde(default = "default_per_page")]
    pub per_page: u32,
}

/// Default per-category browse count (one Wallhaven page).
fn default_per_page() -> u32 {
    24
}

impl OnlineSource {
    /// Smallest allowed per-category browse count.
    pub const MIN_PER_PAGE: u32 = 12;
    /// Largest allowed per-category browse count (4 Wallhaven pages — keeps request volume sane).
    pub const MAX_PER_PAGE: u32 = 96;

    /// Clamp a requested per-category count into the supported range.
    pub fn clamp_per_page(n: u32) -> u32 {
        n.clamp(Self::MIN_PER_PAGE, Self::MAX_PER_PAGE)
    }
}

impl Default for OnlineSource {
    fn default() -> Self {
        OnlineSource {
            enabled: false,
            categories: OnlineCategory::defaults(),
            per_page: default_per_page(),
        }
    }
}

/// A named online wallpaper category backed by a Wallhaven search query.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OnlineCategory {
    pub name: String,
    /// Wallhaven `q=` search query for this category.
    pub query: String,
    /// Whether this category participates in browsing + random rotation.
    pub enabled: bool,
    /// "Light" category: bias the search toward white (`colors=ffffff`) AND reject candidates
    /// whose thumbnail isn't actually bright — Wallhaven content queries alone return many dark
    /// "white"/"snow" results, so a luminance check is what makes a Light category truly light.
    #[serde(default)]
    pub light: bool,
}

impl OnlineCategory {
    /// The starter category set (checkboxes). Space is enabled by default (Event-Horizon vibe);
    /// the rest are off until the user ticks them.
    pub fn defaults() -> Vec<OnlineCategory> {
        // PHOTOGRAPHIC subjects with single-keyword queries (Wallhaven ANDs multi-word queries →
        // ~0 results). Art-medium tags are excluded globally (see wallhaven::WALLHAVEN_EXCLUDE), so
        // these surface real photos rather than digital/anime/fantasy art. Categories that are
        // inherently digital art (cyberpunk, minimal/abstract, textures) were dropped in favor of
        // photographic ones. (name, query, enabled, light)
        const DEFAULTS: &[(&str, &str, bool, bool)] = &[
            ("Mountains", "mountains", true, false),
            ("Landscape", "landscape", true, false),
            ("Forest", "forest", false, false),
            ("Ocean / Coast", "ocean", false, false),
            ("Desert", "desert", false, false),
            ("City", "city", false, false),
            ("Skyline", "skyline", false, false),
            ("Sunrise / Sunset", "sunset", false, false),
            ("Night Sky", "milky way", false, false),
            ("Clouds / Sky", "clouds", false, false),
            ("Snow / Winter", "winter", false, false),
            ("Light", "snow", false, true),
        ];
        DEFAULTS
            .iter()
            .map(|(name, query, enabled, light)| OnlineCategory {
                name: (*name).to_string(),
                query: (*query).to_string(),
                enabled: *enabled,
                light: *light,
            })
            .collect()
    }
}

impl Default for PrismConfig {
    fn default() -> Self {
        // Default wallpaper_dirs, ordered so the list is non-empty out of the box:
        //  1. the installed Omarchy themes' backgrounds (always populated — ~dozens of images),
        //  2. ~/.config/omarchy/backgrounds (user's per-theme background drops),
        //  3. ~/Pictures/Wallpapers (the user's own collection),
        //  4. Prism's own download cache (where Wallhaven images land).
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/root"));
        let mut wallpaper_dirs = Vec::new();
        wallpaper_dirs.push(home.join(".config/omarchy/themes"));
        wallpaper_dirs.push(home.join(".config/omarchy/backgrounds"));
        wallpaper_dirs.push(
            dirs::picture_dir()
                .unwrap_or_else(|| home.join("Pictures"))
                .join("Wallpapers"),
        );
        wallpaper_dirs.push(home.join(".config/prism/wallpapers"));
        PrismConfig {
            managed_theme_slug: "prism".to_string(),
            wallpaper_dirs,
            last_applied: None,
            color_locks: HashMap::new(),
            looknfeel: LookNFeel::default(),
            categories: Vec::new(),
            schedule: Schedule::default(),
            notify_on_success: true,
            online: OnlineSource::default(),
        }
    }
}

/// Checkpoint of the last successful apply.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LastApplied {
    #[serde(with = "path_str")]
    pub wallpaper_path: PathBuf,
    pub palette: ResolvedPalette,
}

/// Theme-scoped look & feel knobs (written into the managed `hyprland.conf` region).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LookNFeel {
    pub rounding: u32,
    pub active_opacity: f32,
    pub inactive_opacity: f32,
    pub blur_enabled: bool,
    pub blur_size: u32,
    pub blur_passes: u32,
    pub shadow_enabled: bool,
    /// Shadow size/range in px (Hyprland `decoration { shadow { range } }`). 0 ≈ off.
    #[serde(default = "default_shadow_range")]
    pub shadow_range: u32,
    pub gaps_in: u32,
    pub gaps_out: u32,
    pub border_size: u32,
}

/// Default shadow range (px) for configs written before the field existed.
fn default_shadow_range() -> u32 {
    16
}

impl Default for LookNFeel {
    fn default() -> Self {
        LookNFeel {
            rounding: 12,
            active_opacity: 0.92,
            inactive_opacity: 0.85,
            blur_enabled: true,
            blur_size: 8,
            blur_passes: 3,
            shadow_enabled: true,
            shadow_range: 16,
            gaps_in: 4,
            gaps_out: 8,
            border_size: 2,
        }
    }
}

/// A named wallpaper category.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Category {
    pub name: String,
    #[serde(with = "path_vec")]
    pub paths: Vec<PathBuf>,
}

/// Rotation schedule. Timer fires daily; `rotate-tick` decides via `last_rotated_at`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Schedule {
    pub enabled: bool,
    pub interval_days: u32,
    /// Category name to draw from; `""` = all scanned dirs.
    pub category_filter: String,
    /// RFC3339 UTC of last rotation; `""` = never.
    pub last_rotated_at: String,
}

impl Default for Schedule {
    fn default() -> Self {
        Schedule {
            enabled: false,
            interval_days: 1,
            category_filter: String::new(),
            last_rotated_at: String::new(),
        }
    }
}

// ─── Path helpers ─────────────────────────────────────────────────────────────

/// Return `~/.config/prism/config.toml` (XDG-correct).
///
/// Panics only when `$HOME` / `XDG_CONFIG_HOME` is unset, which is a fatal environment
/// misconfiguration. Prism cannot operate without a config directory.
pub fn config_path() -> PathBuf {
    dirs::config_dir()
        .expect("XDG_CONFIG_HOME / HOME must be set for Prism to operate")
        .join("prism")
        .join("config.toml")
}

/// Return `~/.config/prism/`.
fn prism_config_dir() -> PathBuf {
    dirs::config_dir()
        .expect("XDG_CONFIG_HOME / HOME must be set for Prism to operate")
        .join("prism")
}

/// Return `~/.config/prism/prism.pid`.
fn pid_path() -> PathBuf {
    prism_config_dir().join("prism.pid")
}

/// Return the daemon control-socket path: `$XDG_RUNTIME_DIR/prism.sock`, falling back to
/// `~/.config/prism/prism.sock` when no runtime dir is available.
///
/// `prism toggle` connects here to drive the running daemon. This replaces SIGUSR1-based
/// signalling, which is unusable in a webkit process: JavaScriptCore installs its own SIGUSR1
/// handler for VM internals, and chaining into it from a foreign signal segfaults.
pub fn socket_path() -> PathBuf {
    dirs::runtime_dir()
        .unwrap_or_else(prism_config_dir)
        .join("prism.sock")
}

/// Remove the control socket file if present (best-effort; used on clean exit).
pub fn remove_socket() {
    let _ = std::fs::remove_file(socket_path());
}

// ─── I/O ──────────────────────────────────────────────────────────────────────

/// Load config from disk. Returns [`PrismConfig::default`] if the file is absent.
/// Propagates parse errors — caller must handle (show error, don't overwrite).
pub fn load() -> Result<PrismConfig> {
    let path = config_path();
    if !path.exists() {
        return Ok(PrismConfig::default());
    }
    let raw = std::fs::read_to_string(&path).map_err(|e| PrismError::Io {
        path: path.display().to_string(),
        source: e,
    })?;
    let cfg: PrismConfig = toml::from_str(&raw)
        .map_err(|e| PrismError::Config(format!("config.toml parse error: {e}")))?;
    Ok(cfg)
}

/// Atomically persist config.
///
/// Cross-process safe: the whole read-modify-write runs under an exclusive `flock` on
/// `~/.config/prism/.config.lock`, so a concurrent writer (e.g. the systemd `prism rotate-tick`
/// process vs. the GUI daemon) cannot interleave. To avoid lost updates of the one field that is
/// legitimately written by BOTH processes — `schedule.last_rotated_at` — `save` reloads the
/// on-disk config under the lock and keeps the NEWER of the in-memory vs. on-disk timestamp.
/// Every other field is owned by whichever process is writing.
///
/// Steps (all under the lock):
/// 1. Reload the on-disk config; if its `last_rotated_at` is newer, carry it into `cfg`.
/// 2. Serialize to a pretty TOML string.
/// 3. Write to `.config.toml.tmp` in the same directory.
/// 4. `rename()` tmp -> `config.toml` (atomic on same filesystem).
pub fn save(cfg: &PrismConfig) -> Result<()> {
    let path = config_path();
    let dir = path.parent().expect("config path has parent");

    std::fs::create_dir_all(dir).map_err(|e| PrismError::Io {
        path: dir.display().to_string(),
        source: e,
    })?;

    // Hold the cross-process write lock for the entire read-modify-write.
    let _lock = ConfigLock::acquire(dir)?;

    // Merge: never clobber a newer rotation timestamp written by the other process.
    let mut cfg = cfg.clone();
    if path.exists() {
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(on_disk) = toml::from_str::<PrismConfig>(&raw) {
                if rotated_at_is_newer(&on_disk.schedule.last_rotated_at, &cfg.schedule.last_rotated_at) {
                    cfg.schedule.last_rotated_at = on_disk.schedule.last_rotated_at;
                }
            }
        }
    }

    let toml_str = toml::to_string_pretty(&cfg)
        .map_err(|e| PrismError::Config(format!("config serialize error: {e}")))?;

    let tmp_path = dir.join(".config.toml.tmp");
    let mut tmp_file = std::fs::File::create(&tmp_path).map_err(|e| PrismError::Io {
        path: tmp_path.display().to_string(),
        source: e,
    })?;
    tmp_file
        .write_all(toml_str.as_bytes())
        .map_err(|e| PrismError::Io {
            path: tmp_path.display().to_string(),
            source: e,
        })?;
    tmp_file.flush().map_err(|e| PrismError::Io {
        path: tmp_path.display().to_string(),
        source: e,
    })?;
    drop(tmp_file); // close fd before rename

    std::fs::rename(&tmp_path, &path).map_err(|e| PrismError::Io {
        path: path.display().to_string(),
        source: e,
    })?;
    Ok(())
}

/// Atomically update config under the cross-process lock with a read-modify-write closure.
///
/// Loads the current on-disk config (or defaults), applies `mutate`, and persists — all while
/// holding the config write lock. This is the lost-update-safe way for a process to change a
/// subset of fields (e.g. `rotate-tick` stamping `last_rotated_at`) without overwriting fields
/// another process changed. Returns the persisted config.
pub fn update<F>(mutate: F) -> Result<PrismConfig>
where
    F: FnOnce(&mut PrismConfig),
{
    let path = config_path();
    let dir = path.parent().expect("config path has parent");
    std::fs::create_dir_all(dir).map_err(|e| PrismError::Io {
        path: dir.display().to_string(),
        source: e,
    })?;

    let _lock = ConfigLock::acquire(dir)?;

    // Read the freshest on-disk state inside the lock.
    let mut cfg = if path.exists() {
        let raw = std::fs::read_to_string(&path).map_err(|e| PrismError::Io {
            path: path.display().to_string(),
            source: e,
        })?;
        toml::from_str(&raw).map_err(|e| PrismError::Config(format!("config.toml parse error: {e}")))?
    } else {
        PrismConfig::default()
    };

    mutate(&mut cfg);

    // Persist directly here (we already hold the lock; calling `save` would re-lock — flock is
    // per-fd so re-acquiring in the same thread/process would deadlock on a blocking LOCK_EX).
    let toml_str = toml::to_string_pretty(&cfg)
        .map_err(|e| PrismError::Config(format!("config serialize error: {e}")))?;
    let tmp_path = dir.join(".config.toml.tmp");
    {
        let mut tmp_file = std::fs::File::create(&tmp_path).map_err(|e| PrismError::Io {
            path: tmp_path.display().to_string(),
            source: e,
        })?;
        tmp_file
            .write_all(toml_str.as_bytes())
            .map_err(|e| PrismError::Io {
                path: tmp_path.display().to_string(),
                source: e,
            })?;
        tmp_file.flush().map_err(|e| PrismError::Io {
            path: tmp_path.display().to_string(),
            source: e,
        })?;
    }
    std::fs::rename(&tmp_path, &path).map_err(|e| PrismError::Io {
        path: path.display().to_string(),
        source: e,
    })?;

    Ok(cfg)
}

/// True if RFC3339 timestamp `a` is strictly newer than `b`. Empty/unparseable `a` is never newer;
/// an empty/unparseable `b` is always older than any parseable `a`.
fn rotated_at_is_newer(a: &str, b: &str) -> bool {
    let pa = chrono::DateTime::parse_from_rfc3339(a).ok();
    let pb = chrono::DateTime::parse_from_rfc3339(b).ok();
    match (pa, pb) {
        (Some(_), None) => true,
        (Some(da), Some(db)) => da > db,
        _ => false,
    }
}

/// Cross-process advisory lock guarding config read-modify-write. Released on drop / process exit.
struct ConfigLock {
    fd: std::os::unix::io::RawFd,
}

impl ConfigLock {
    fn acquire(dir: &std::path::Path) -> Result<Self> {
        use std::os::unix::ffi::OsStrExt;

        let path = dir.join(".config.lock");
        let c_path = std::ffi::CString::new(path.as_os_str().as_bytes())
            .map_err(|_| PrismError::Config("config lock path contains NUL".into()))?;
        // SAFETY: c_path is a valid NUL-terminated string; flags/mode are standard.
        let fd = unsafe {
            libc::open(
                c_path.as_ptr(),
                libc::O_RDWR | libc::O_CREAT | libc::O_CLOEXEC,
                0o600,
            )
        };
        if fd < 0 {
            return Err(PrismError::Io {
                path: path.display().to_string(),
                source: std::io::Error::last_os_error(),
            });
        }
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
            return Err(PrismError::Io {
                path: path.display().to_string(),
                source: err,
            });
        }
        Ok(ConfigLock { fd })
    }
}

impl Drop for ConfigLock {
    fn drop(&mut self) {
        // SAFETY: fd is a valid descriptor owned by this guard; closing releases the flock.
        unsafe {
            libc::flock(self.fd, libc::LOCK_UN);
            libc::close(self.fd);
        }
    }
}

// ─── PID helpers ──────────────────────────────────────────────────────────────

/// Write the daemon PID file (`~/.config/prism/prism.pid`).
pub fn write_pid(pid: u32) -> Result<()> {
    let path = pid_path();
    let dir = path.parent().expect("pid path has parent");
    std::fs::create_dir_all(dir).map_err(|e| PrismError::Io {
        path: dir.display().to_string(),
        source: e,
    })?;
    std::fs::write(&path, pid.to_string()).map_err(|e| PrismError::Io {
        path: path.display().to_string(),
        source: e,
    })?;
    Ok(())
}

/// Read the daemon PID file. Returns `None` if absent or not parseable.
pub fn read_pid() -> Option<u32> {
    let path = pid_path();
    let raw = std::fs::read_to_string(&path).ok()?;
    raw.trim().parse::<u32>().ok()
}

/// Remove the daemon PID file (clean shutdown). Silently succeeds if absent.
pub fn remove_pid() -> Result<()> {
    let path = pid_path();
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| PrismError::Io {
            path: path.display().to_string(),
            source: e,
        })?;
    }
    Ok(())
}

// ─── Apply checkpoint ─────────────────────────────────────────────────────────

/// Record a successful apply in `cfg.last_applied`. The caller is responsible for calling
/// [`save`] afterward to persist it. This keeps the mutation + I/O boundary explicit.
pub fn checkpoint_apply(cfg: &mut PrismConfig, wallpaper: PathBuf, palette: ResolvedPalette) {
    cfg.last_applied = Some(LastApplied {
        wallpaper_path: wallpaper,
        palette,
    });
}

// ─── Serde helpers ────────────────────────────────────────────────────────────

/// Serialize/deserialize `Vec<PathBuf>` as `Vec<String>` of UTF-8 paths.
mod path_vec {
    use std::path::PathBuf;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S>(paths: &[PathBuf], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let as_strings: Vec<String> = paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        as_strings.serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Vec<PathBuf>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let as_strings = Vec::<String>::deserialize(deserializer)?;
        Ok(as_strings.into_iter().map(PathBuf::from).collect())
    }
}

/// Serialize/deserialize a single `PathBuf` as a `String`.
mod path_str {
    use std::path::PathBuf;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S>(path: &PathBuf, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        path.to_string_lossy().into_owned().serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<PathBuf, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        Ok(PathBuf::from(s))
    }
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_page_clamps_into_range() {
        assert_eq!(OnlineSource::clamp_per_page(0), OnlineSource::MIN_PER_PAGE);
        assert_eq!(OnlineSource::clamp_per_page(5), OnlineSource::MIN_PER_PAGE);
        assert_eq!(OnlineSource::clamp_per_page(48), 48);
        assert_eq!(OnlineSource::clamp_per_page(1000), OnlineSource::MAX_PER_PAGE);
    }

    #[test]
    fn online_source_defaults_to_one_page() {
        assert_eq!(OnlineSource::default().per_page, 24);
    }

    // A minimal ResolvedPalette for test fixtures (all fields set to the same gray color).
    fn dummy_palette() -> ResolvedPalette {
        let c = "#aabbcc".to_string();
        ResolvedPalette {
            background: c.clone(),
            foreground: c.clone(),
            accent: c.clone(),
            cursor: c.clone(),
            selection_background: c.clone(),
            selection_foreground: c.clone(),
            active_border_color: c.clone(),
            active_tab_background: c.clone(),
            color0: c.clone(),
            color1: c.clone(),
            color2: c.clone(),
            color3: c.clone(),
            color4: c.clone(),
            color5: c.clone(),
            color6: c.clone(),
            color7: c.clone(),
            color8: c.clone(),
            color9: c.clone(),
            color10: c.clone(),
            color11: c.clone(),
            color12: c.clone(),
            color13: c.clone(),
            color14: c.clone(),
            color15: c.clone(),
        }
    }

    #[test]
    fn default_config_has_sane_values() {
        let cfg = PrismConfig::default();
        assert_eq!(cfg.managed_theme_slug, "prism");
        assert!(cfg.notify_on_success);
        assert!(!cfg.schedule.enabled);
        assert_eq!(cfg.schedule.interval_days, 1);
        assert!(cfg.last_applied.is_none());
        assert!(cfg.color_locks.is_empty());
        assert!(cfg.categories.is_empty());
        // wallpaper_dirs seeded with the default sources (themes, backgrounds, Pictures, cache).
        assert_eq!(cfg.wallpaper_dirs.len(), 4);
    }

    #[test]
    fn looknfeel_defaults() {
        let lnf = LookNFeel::default();
        assert_eq!(lnf.rounding, 12);
        assert!((lnf.active_opacity - 0.92).abs() < f32::EPSILON);
        assert!((lnf.inactive_opacity - 0.85).abs() < f32::EPSILON);
        assert!(lnf.blur_enabled);
        assert_eq!(lnf.blur_size, 8);
        assert_eq!(lnf.blur_passes, 3);
        assert!(lnf.shadow_enabled);
        assert_eq!(lnf.gaps_in, 4);
        assert_eq!(lnf.gaps_out, 8);
        assert_eq!(lnf.border_size, 2);
    }

    #[test]
    fn schedule_defaults() {
        let s = Schedule::default();
        assert!(!s.enabled);
        assert_eq!(s.interval_days, 1);
        assert!(s.category_filter.is_empty());
        assert!(s.last_rotated_at.is_empty());
    }

    #[test]
    fn toml_roundtrip_minimal_config() {
        let cfg = PrismConfig::default();
        let serialized =
            toml::to_string_pretty(&cfg).expect("serialize should succeed");
        let deserialized: PrismConfig =
            toml::from_str(&serialized).expect("deserialize should succeed");

        assert_eq!(deserialized.managed_theme_slug, cfg.managed_theme_slug);
        assert_eq!(deserialized.notify_on_success, cfg.notify_on_success);
        assert_eq!(deserialized.looknfeel.rounding, cfg.looknfeel.rounding);
        assert_eq!(deserialized.schedule.enabled, cfg.schedule.enabled);
        assert_eq!(deserialized.schedule.interval_days, cfg.schedule.interval_days);
        assert!(deserialized.last_applied.is_none());
        assert!(deserialized.color_locks.is_empty());
    }

    #[test]
    fn toml_roundtrip_with_last_applied() {
        let mut cfg = PrismConfig::default();
        cfg.last_applied = Some(LastApplied {
            wallpaper_path: PathBuf::from("/home/user/wallpaper.jpg"),
            palette: dummy_palette(),
        });

        let serialized =
            toml::to_string_pretty(&cfg).expect("serialize should succeed");
        let deserialized: PrismConfig =
            toml::from_str(&serialized).expect("deserialize should succeed");

        let la = deserialized.last_applied.expect("last_applied should be present");
        assert_eq!(la.wallpaper_path, PathBuf::from("/home/user/wallpaper.jpg"));
        assert_eq!(la.palette.background, "#aabbcc");
        assert_eq!(la.palette.color15, "#aabbcc");
    }

    #[test]
    fn toml_roundtrip_with_categories_and_locks() {
        let mut cfg = PrismConfig::default();
        cfg.categories.push(Category {
            name: "Dark".to_string(),
            paths: vec![
                PathBuf::from("/home/user/dark1.jpg"),
                PathBuf::from("/home/user/dark2.jpg"),
            ],
        });
        cfg.color_locks.insert("accent".to_string(), "#ff0000".to_string());
        cfg.color_locks.insert("background".to_string(), "#000000".to_string());

        let serialized =
            toml::to_string_pretty(&cfg).expect("serialize should succeed");
        let deserialized: PrismConfig =
            toml::from_str(&serialized).expect("deserialize should succeed");

        assert_eq!(deserialized.categories.len(), 1);
        assert_eq!(deserialized.categories[0].name, "Dark");
        assert_eq!(deserialized.categories[0].paths.len(), 2);
        assert_eq!(deserialized.categories[0].paths[0], PathBuf::from("/home/user/dark1.jpg"));

        assert_eq!(deserialized.color_locks.get("accent").map(|s| s.as_str()), Some("#ff0000"));
        assert_eq!(deserialized.color_locks.get("background").map(|s| s.as_str()), Some("#000000"));
    }

    #[test]
    fn toml_roundtrip_with_schedule() {
        let mut cfg = PrismConfig::default();
        cfg.schedule = Schedule {
            enabled: true,
            interval_days: 3,
            category_filter: "Nature".to_string(),
            last_rotated_at: "2026-06-12T00:00:00Z".to_string(),
        };

        let serialized =
            toml::to_string_pretty(&cfg).expect("serialize should succeed");
        let deserialized: PrismConfig =
            toml::from_str(&serialized).expect("deserialize should succeed");

        assert!(deserialized.schedule.enabled);
        assert_eq!(deserialized.schedule.interval_days, 3);
        assert_eq!(deserialized.schedule.category_filter, "Nature");
        assert_eq!(deserialized.schedule.last_rotated_at, "2026-06-12T00:00:00Z");
    }

    #[test]
    fn toml_roundtrip_with_wallpaper_dirs() {
        let mut cfg = PrismConfig::default();
        cfg.wallpaper_dirs = vec![
            PathBuf::from("/home/user/walls1"),
            PathBuf::from("/home/user/walls2"),
        ];

        let serialized =
            toml::to_string_pretty(&cfg).expect("serialize should succeed");
        let deserialized: PrismConfig =
            toml::from_str(&serialized).expect("deserialize should succeed");

        assert_eq!(deserialized.wallpaper_dirs.len(), 2);
        assert_eq!(deserialized.wallpaper_dirs[0], PathBuf::from("/home/user/walls1"));
        assert_eq!(deserialized.wallpaper_dirs[1], PathBuf::from("/home/user/walls2"));
    }

    #[test]
    fn checkpoint_apply_sets_last_applied() {
        let mut cfg = PrismConfig::default();
        assert!(cfg.last_applied.is_none());

        let wallpaper = PathBuf::from("/home/user/walls/photo.jpg");
        let palette = dummy_palette();
        checkpoint_apply(&mut cfg, wallpaper.clone(), palette.clone());

        let la = cfg.last_applied.expect("last_applied should be set");
        assert_eq!(la.wallpaper_path, wallpaper);
        assert_eq!(la.palette, palette);
    }

    #[test]
    fn checkpoint_apply_overwrites_previous() {
        let mut cfg = PrismConfig::default();
        let p1 = PathBuf::from("/home/user/first.jpg");
        let p2 = PathBuf::from("/home/user/second.jpg");
        let palette = dummy_palette();

        checkpoint_apply(&mut cfg, p1.clone(), palette.clone());
        checkpoint_apply(&mut cfg, p2.clone(), palette.clone());

        let la = cfg.last_applied.expect("last_applied should be set");
        assert_eq!(la.wallpaper_path, p2);
    }

    #[test]
    fn save_and_load_roundtrip() {
        // Serialize to TOML and back without touching the filesystem at the config_path().
        let mut cfg = PrismConfig::default();
        cfg.managed_theme_slug = "test-slug".to_string();
        cfg.notify_on_success = false;
        cfg.categories.push(Category {
            name: "MyWalls".to_string(),
            paths: vec![PathBuf::from("/tmp/wall.jpg")],
        });
        checkpoint_apply(
            &mut cfg,
            PathBuf::from("/tmp/wall.jpg"),
            dummy_palette(),
        );

        // Roundtrip through TOML string (mirrors the save/load I/O path exactly).
        let serialized = toml::to_string_pretty(&cfg).expect("serialize");
        let loaded: PrismConfig = toml::from_str(&serialized).expect("deserialize");

        assert_eq!(loaded.managed_theme_slug, "test-slug");
        assert!(!loaded.notify_on_success);
        assert_eq!(loaded.categories.len(), 1);
        assert_eq!(loaded.categories[0].name, "MyWalls");
        let la = loaded.last_applied.expect("last_applied present");
        assert_eq!(la.wallpaper_path, PathBuf::from("/tmp/wall.jpg"));
        assert_eq!(la.palette.background, "#aabbcc");
    }

    #[test]
    fn absent_config_returns_default() {
        // Point to a path that doesn't exist — simulate first run without touching real FS.
        // We test via the toml layer directly since load() depends on XDG dirs.
        let raw = "";
        // Empty TOML parses fine because all fields have #[serde(default)].
        let cfg: PrismConfig = toml::from_str(raw).expect("empty TOML should parse via defaults");
        assert_eq!(cfg.managed_theme_slug, "prism");
        assert!(cfg.last_applied.is_none());
    }

    #[test]
    fn partial_config_uses_defaults_for_missing_fields() {
        let partial = r#"
managed_theme_slug = "custom"
notify_on_success = false
"#;
        let cfg: PrismConfig = toml::from_str(partial).expect("partial TOML parses");
        assert_eq!(cfg.managed_theme_slug, "custom");
        assert!(!cfg.notify_on_success);
        // Fields not present in TOML fall back to defaults.
        assert_eq!(cfg.looknfeel.rounding, 12);
        assert!(!cfg.schedule.enabled);
        assert_eq!(cfg.schedule.interval_days, 1);
        assert!(cfg.last_applied.is_none());
    }

    #[test]
    fn pid_roundtrip_in_tmp_dir() {
        // We test the PID serialization logic independently since write_pid/read_pid
        // depend on XDG config dir. Simulate the same logic with a well-known tmp path.
        let pid_file = std::env::temp_dir().join(format!("prism-test-pid-{}", std::process::id()));

        let pid: u32 = 12345;
        std::fs::write(&pid_file, pid.to_string()).unwrap();

        let raw = std::fs::read_to_string(&pid_file).unwrap();
        let parsed: u32 = raw.trim().parse().expect("parse pid");
        assert_eq!(parsed, pid);

        // Clean up.
        let _ = std::fs::remove_file(&pid_file);
    }
}
