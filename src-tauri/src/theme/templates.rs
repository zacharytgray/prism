//! Embedded template set + static assets (ARCHITECTURE §8). The 14 `.tpl` files are compiled
//! in via `include_str!`; the 8 static assets via `include_bytes!`.

/// One templated file: logical filename + raw `.tpl` source with `{{ key }}` placeholders.
#[derive(Debug, Clone, Copy)]
pub struct TemplateSet {
    /// Output filename written into the managed theme dir.
    pub filename: &'static str,
    /// Raw template source (with placeholders).
    pub source: &'static str,
}

/// A static (non-templated) asset copied verbatim into the managed theme dir.
#[derive(Debug, Clone, Copy)]
pub struct StaticAsset {
    pub filename: &'static str,
    pub bytes: &'static [u8],
}

/// The 14 templated files (ARCHITECTURE §8).
pub static TEMPLATES: &[TemplateSet] = &[
    TemplateSet { filename: "walker.css", source: include_str!("../../assets/templates/walker.css.tpl") },
    TemplateSet { filename: "waybar.css", source: include_str!("../../assets/templates/waybar.css.tpl") },
    TemplateSet { filename: "alacritty.toml", source: include_str!("../../assets/templates/alacritty.toml.tpl") },
    TemplateSet { filename: "foot.ini", source: include_str!("../../assets/templates/foot.ini.tpl") },
    TemplateSet { filename: "ghostty.conf", source: include_str!("../../assets/templates/ghostty.conf.tpl") },
    TemplateSet { filename: "kitty.conf", source: include_str!("../../assets/templates/kitty.conf.tpl") },
    TemplateSet { filename: "mako.ini", source: include_str!("../../assets/templates/mako.ini.tpl") },
    TemplateSet { filename: "btop.theme", source: include_str!("../../assets/templates/btop.theme.tpl") },
    TemplateSet { filename: "hyprlock.conf", source: include_str!("../../assets/templates/hyprlock.conf.tpl") },
    TemplateSet { filename: "swayosd.css", source: include_str!("../../assets/templates/swayosd.css.tpl") },
    TemplateSet { filename: "hyprland.conf", source: include_str!("../../assets/templates/hyprland.conf.tpl") },
    TemplateSet { filename: "gtk.css", source: include_str!("../../assets/templates/gtk.css.tpl") },
    TemplateSet { filename: "vencord.theme.css", source: include_str!("../../assets/templates/vencord.theme.css.tpl") },
    TemplateSet { filename: "cava-theme", source: include_str!("../../assets/templates/cava-theme.tpl") },
];

/// The 8 static assets (ARCHITECTURE §8).
pub static STATIC_ASSETS: &[StaticAsset] = &[
    StaticAsset { filename: "hyprland.lua", bytes: include_bytes!("../../assets/static/hyprland.lua") },
    StaticAsset { filename: "vscode.json", bytes: include_bytes!("../../assets/static/vscode.json") },
    StaticAsset { filename: "icons.theme", bytes: include_bytes!("../../assets/static/icons.theme") },
    StaticAsset { filename: "warp.yaml", bytes: include_bytes!("../../assets/static/warp.yaml") },
    StaticAsset { filename: "waybar-theme", bytes: include_bytes!("../../assets/static/waybar-theme") },
    StaticAsset { filename: "wofi.css", bytes: include_bytes!("../../assets/static/wofi.css") },
    StaticAsset { filename: "aether.override.css", bytes: include_bytes!("../../assets/static/aether.override.css") },
    StaticAsset { filename: "aether.zed.json", bytes: include_bytes!("../../assets/static/aether.zed.json") },
];
