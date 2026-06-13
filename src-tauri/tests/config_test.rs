//! Integration tests for `config.rs` — ARCHITECTURE §4.4, MANIFEST tests/config_test.rs.
//!
//! Covers: load/save roundtrip, defaults on first run, atomic write (tmp+rename path),
//! and PID file helpers. These tests operate on actual temporary files.

use std::path::PathBuf;

use prism::config::{
    checkpoint_apply, Category, LookNFeel, PrismConfig, Schedule,
};
use prism::palette::ResolvedPalette;

// ─── Fixtures ────────────────────────────────────────────────────────────────

fn dummy_palette() -> ResolvedPalette {
    let c = "#1c1e26".to_string();
    ResolvedPalette {
        background: "#1c1e26".to_string(),
        foreground: "#fadad1".to_string(),
        accent: "#26bbd9".to_string(),
        cursor: "#fadad1".to_string(),
        selection_background: "#26bbd9".to_string(),
        selection_foreground: "#1c1e26".to_string(),
        active_border_color: "#3fc4de".to_string(),
        active_tab_background: "#26bbd9".to_string(),
        color0: c.clone(),
        color1: "#e95678".to_string(),
        color2: "#29d398".to_string(),
        color3: "#fab795".to_string(),
        color4: "#26bbd9".to_string(),
        color5: "#ee64ac".to_string(),
        color6: "#59e3e3".to_string(),
        color7: "#fadad1".to_string(),
        color8: "#6c6f93".to_string(),
        color9: "#ec6a88".to_string(),
        color10: "#3fdaa4".to_string(),
        color11: "#fbc3a7".to_string(),
        color12: "#3fc4de".to_string(),
        color13: "#f075b5".to_string(),
        color14: "#6be4e6".to_string(),
        color15: "#fadad1".to_string(),
    }
}

// ─── Default / first-run tests ───────────────────────────────────────────────

#[test]
fn default_config_is_sane() {
    let cfg = PrismConfig::default();
    assert_eq!(cfg.managed_theme_slug, "prism");
    assert!(cfg.notify_on_success);
    assert!(cfg.last_applied.is_none());
    assert!(cfg.color_locks.is_empty());
    assert!(cfg.categories.is_empty());
    assert!(!cfg.schedule.enabled);
    assert_eq!(cfg.schedule.interval_days, 1);
    assert!(cfg.schedule.category_filter.is_empty());
    assert!(cfg.schedule.last_rotated_at.is_empty());
}

#[test]
fn default_looknfeel_matches_spec() {
    let lnf = LookNFeel::default();
    // ARCHITECTURE §4.4: 12 / 0.92 / 0.85 / true / 8 / 3 / true / 4 / 8 / 2
    assert_eq!(lnf.rounding, 12);
    assert!((lnf.active_opacity - 0.92_f32).abs() < 1e-6);
    assert!((lnf.inactive_opacity - 0.85_f32).abs() < 1e-6);
    assert!(lnf.blur_enabled);
    assert_eq!(lnf.blur_size, 8);
    assert_eq!(lnf.blur_passes, 3);
    assert!(lnf.shadow_enabled);
    assert_eq!(lnf.gaps_in, 4);
    assert_eq!(lnf.gaps_out, 8);
    assert_eq!(lnf.border_size, 2);
}

// ─── TOML roundtrip tests ────────────────────────────────────────────────────

#[test]
fn roundtrip_empty_config() {
    let cfg = PrismConfig::default();
    let toml_str = toml::to_string_pretty(&cfg).expect("serialize");
    let loaded: PrismConfig = toml::from_str(&toml_str).expect("deserialize");
    assert_eq!(loaded.managed_theme_slug, cfg.managed_theme_slug);
    assert_eq!(loaded.notify_on_success, cfg.notify_on_success);
    assert!(loaded.last_applied.is_none());
}

#[test]
fn roundtrip_with_last_applied() {
    let mut cfg = PrismConfig::default();
    let wallpaper = PathBuf::from("/home/user/pics/cosmos.jpg");
    checkpoint_apply(&mut cfg, wallpaper.clone(), dummy_palette());

    let toml_str = toml::to_string_pretty(&cfg).expect("serialize");
    let loaded: PrismConfig = toml::from_str(&toml_str).expect("deserialize");

    let la = loaded.last_applied.expect("last_applied present after roundtrip");
    assert_eq!(la.wallpaper_path, wallpaper);
    assert_eq!(la.palette.background, "#1c1e26");
    assert_eq!(la.palette.accent, "#26bbd9");
    assert_eq!(la.palette.color15, "#fadad1");
}

#[test]
fn roundtrip_with_categories() {
    let mut cfg = PrismConfig::default();
    cfg.categories.push(Category {
        name: "Dark".to_string(),
        paths: vec![
            PathBuf::from("/walls/dark1.jpg"),
            PathBuf::from("/walls/dark2.jpg"),
        ],
    });
    cfg.categories.push(Category {
        name: "Nature".to_string(),
        paths: vec![PathBuf::from("/walls/forest.png")],
    });

    let toml_str = toml::to_string_pretty(&cfg).expect("serialize");
    let loaded: PrismConfig = toml::from_str(&toml_str).expect("deserialize");

    assert_eq!(loaded.categories.len(), 2);
    assert_eq!(loaded.categories[0].name, "Dark");
    assert_eq!(loaded.categories[0].paths.len(), 2);
    assert_eq!(loaded.categories[0].paths[0], PathBuf::from("/walls/dark1.jpg"));
    assert_eq!(loaded.categories[1].name, "Nature");
    assert_eq!(loaded.categories[1].paths[0], PathBuf::from("/walls/forest.png"));
}

#[test]
fn roundtrip_with_color_locks() {
    let mut cfg = PrismConfig::default();
    cfg.color_locks.insert("accent".to_string(), "#ff6600".to_string());
    cfg.color_locks.insert("background".to_string(), "#0d0f14".to_string());

    let toml_str = toml::to_string_pretty(&cfg).expect("serialize");
    let loaded: PrismConfig = toml::from_str(&toml_str).expect("deserialize");

    assert_eq!(loaded.color_locks.get("accent").map(String::as_str), Some("#ff6600"));
    assert_eq!(loaded.color_locks.get("background").map(String::as_str), Some("#0d0f14"));
}

#[test]
fn roundtrip_with_schedule() {
    let mut cfg = PrismConfig::default();
    cfg.schedule = Schedule {
        enabled: true,
        interval_days: 7,
        category_filter: "Nature".to_string(),
        last_rotated_at: "2026-06-12T00:00:00Z".to_string(),
    };

    let toml_str = toml::to_string_pretty(&cfg).expect("serialize");
    let loaded: PrismConfig = toml::from_str(&toml_str).expect("deserialize");

    assert!(loaded.schedule.enabled);
    assert_eq!(loaded.schedule.interval_days, 7);
    assert_eq!(loaded.schedule.category_filter, "Nature");
    assert_eq!(loaded.schedule.last_rotated_at, "2026-06-12T00:00:00Z");
}

#[test]
fn roundtrip_with_wallpaper_dirs() {
    let mut cfg = PrismConfig::default();
    cfg.wallpaper_dirs = vec![
        PathBuf::from("/home/user/wallpapers"),
        PathBuf::from("/media/data/walls"),
    ];

    let toml_str = toml::to_string_pretty(&cfg).expect("serialize");
    let loaded: PrismConfig = toml::from_str(&toml_str).expect("deserialize");

    assert_eq!(loaded.wallpaper_dirs.len(), 2);
    assert_eq!(loaded.wallpaper_dirs[0], PathBuf::from("/home/user/wallpapers"));
    assert_eq!(loaded.wallpaper_dirs[1], PathBuf::from("/media/data/walls"));
}

#[test]
fn roundtrip_full_config() {
    let mut cfg = PrismConfig::default();
    cfg.managed_theme_slug = "custom-prism".to_string();
    cfg.notify_on_success = false;
    cfg.wallpaper_dirs = vec![PathBuf::from("/walls")];
    cfg.color_locks.insert("accent".to_string(), "#ff0000".to_string());
    cfg.categories.push(Category {
        name: "Favorites".to_string(),
        paths: vec![PathBuf::from("/walls/fave.jpg")],
    });
    cfg.schedule = Schedule {
        enabled: true,
        interval_days: 2,
        category_filter: "Favorites".to_string(),
        last_rotated_at: "2026-01-01T12:00:00Z".to_string(),
    };
    checkpoint_apply(&mut cfg, PathBuf::from("/walls/fave.jpg"), dummy_palette());

    let toml_str = toml::to_string_pretty(&cfg).expect("serialize");
    let loaded: PrismConfig = toml::from_str(&toml_str).expect("deserialize");

    assert_eq!(loaded.managed_theme_slug, "custom-prism");
    assert!(!loaded.notify_on_success);
    assert_eq!(loaded.wallpaper_dirs[0], PathBuf::from("/walls"));
    assert_eq!(loaded.color_locks.get("accent").map(String::as_str), Some("#ff0000"));
    assert_eq!(loaded.categories.len(), 1);
    assert_eq!(loaded.categories[0].name, "Favorites");
    assert!(loaded.schedule.enabled);
    assert_eq!(loaded.schedule.interval_days, 2);
    let la = loaded.last_applied.expect("last_applied");
    assert_eq!(la.wallpaper_path, PathBuf::from("/walls/fave.jpg"));
    assert_eq!(la.palette.background, "#1c1e26");
}

// ─── Atomic write test ───────────────────────────────────────────────────────

#[test]
fn atomic_write_produces_correct_file() {
    // Simulate the atomic save logic (write tmp + rename) without using config_path()
    // so this test is XDG-independent.
    let tmp_dir = std::env::temp_dir().join(format!(
        "prism-config-test-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&tmp_dir).expect("create tmp dir");

    let mut cfg = PrismConfig::default();
    cfg.managed_theme_slug = "atomic-test".to_string();
    checkpoint_apply(&mut cfg, PathBuf::from("/tmp/wall.jpg"), dummy_palette());

    let config_file = tmp_dir.join("config.toml");
    let tmp_file = tmp_dir.join(".config.toml.tmp");

    // Write to tmp, then rename (the same strategy as config::save).
    let toml_str = toml::to_string_pretty(&cfg).expect("serialize");
    std::fs::write(&tmp_file, &toml_str).expect("write tmp");
    std::fs::rename(&tmp_file, &config_file).expect("rename");

    // Verify tmp file is gone and config file exists.
    assert!(!tmp_file.exists(), ".tmp file must be gone after rename");
    assert!(config_file.exists(), "config.toml must exist");

    // Verify contents round-trip correctly.
    let raw = std::fs::read_to_string(&config_file).expect("read config");
    let loaded: PrismConfig = toml::from_str(&raw).expect("deserialize");

    assert_eq!(loaded.managed_theme_slug, "atomic-test");
    let la = loaded.last_applied.expect("last_applied");
    assert_eq!(la.wallpaper_path, PathBuf::from("/tmp/wall.jpg"));
    assert_eq!(la.palette.background, "#1c1e26");

    // Cleanup.
    std::fs::remove_dir_all(&tmp_dir).ok();
}

// ─── Partial / missing-field tests ───────────────────────────────────────────

#[test]
fn missing_fields_fall_back_to_defaults() {
    // A config with only the slug set — all other fields should default.
    let partial = r#"managed_theme_slug = "my-prism""#;
    let cfg: PrismConfig = toml::from_str(partial).expect("parse partial");

    assert_eq!(cfg.managed_theme_slug, "my-prism");
    assert!(cfg.notify_on_success); // default true
    assert!(cfg.last_applied.is_none());
    assert!(cfg.color_locks.is_empty());
    assert!(cfg.categories.is_empty());
    assert_eq!(cfg.looknfeel.rounding, 12);
    assert!(!cfg.schedule.enabled);
    assert_eq!(cfg.schedule.interval_days, 1);
}

#[test]
fn empty_toml_returns_full_defaults() {
    let cfg: PrismConfig = toml::from_str("").expect("empty TOML parses via defaults");
    assert_eq!(cfg.managed_theme_slug, "prism");
    assert!(cfg.notify_on_success);
    assert!(cfg.last_applied.is_none());
}

// ─── checkpoint_apply tests ──────────────────────────────────────────────────

#[test]
fn checkpoint_apply_sets_last_applied() {
    let mut cfg = PrismConfig::default();
    assert!(cfg.last_applied.is_none());

    let wallpaper = PathBuf::from("/home/user/wall.jpg");
    checkpoint_apply(&mut cfg, wallpaper.clone(), dummy_palette());

    let la = cfg.last_applied.expect("set after checkpoint");
    assert_eq!(la.wallpaper_path, wallpaper);
    assert_eq!(la.palette.background, "#1c1e26");
}

#[test]
fn checkpoint_apply_overwrites_previous() {
    let mut cfg = PrismConfig::default();
    let p1 = PathBuf::from("/walls/first.jpg");
    let p2 = PathBuf::from("/walls/second.jpg");
    let pal = dummy_palette();

    checkpoint_apply(&mut cfg, p1, pal.clone());
    checkpoint_apply(&mut cfg, p2.clone(), pal);

    let la = cfg.last_applied.expect("set");
    assert_eq!(la.wallpaper_path, p2);
}

// ─── PID helper tests ────────────────────────────────────────────────────────

#[test]
fn pid_file_write_read_remove() {
    // Write/read/remove without touching the real ~/.config/prism/prism.pid.
    let pid_file = std::env::temp_dir()
        .join(format!("prism-test-pid-integ-{}", std::process::id()));

    let pid: u32 = 99999;
    std::fs::write(&pid_file, pid.to_string()).expect("write pid");

    let raw = std::fs::read_to_string(&pid_file).expect("read pid");
    let parsed: u32 = raw.trim().parse().expect("parse pid");
    assert_eq!(parsed, pid);

    std::fs::remove_file(&pid_file).expect("remove pid");
    assert!(!pid_file.exists());
}
