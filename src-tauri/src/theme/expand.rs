//! Placeholder expansion (ARCHITECTURE §8). Three placeholder forms: `{{ key }}` -> `#rrggbb`,
//! `{{ key_strip }}` -> `rrggbb`, `{{ key_rgb }}` -> `r,g,b`. Unknown keys left untouched.
//!
//! The substitution table is built once per apply and reused across all 14 templates. The
//! placeholder regex is compiled once for the lifetime of the process via [`std::sync::LazyLock`].

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::palette::resolved::KEYS;
use crate::palette::ResolvedPalette;
use crate::theme::templates::TEMPLATES;

/// One expanded file ready to write into the managed theme dir.
#[derive(Debug, Clone)]
pub struct RenderedFile {
    pub filename: &'static str,
    pub content: String,
}

/// Matches `{{ key }}` with optional surrounding whitespace. `key` is `[A-Za-z0-9_]+`.
static PLACEHOLDER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{\s*(\w+)\s*\}\}").expect("placeholder regex is valid"));

/// Build the substitution table (every key in all three forms) from a resolved palette.
///
/// For each of the 24 `colors.toml` keys this inserts:
/// - `key`        -> `#rrggbb`
/// - `key_strip`  -> `rrggbb`
/// - `key_rgb`    -> `r,g,b` (decimal)
pub fn build_sub_table(palette: &ResolvedPalette) -> HashMap<String, String> {
    let mut map = HashMap::with_capacity(KEYS.len() * 3);

    for &key in KEYS.iter() {
        // `get` always returns Some for canonical keys; default to a safe black if somehow absent.
        let hex_with_hash = palette.get(key).unwrap_or("#000000");
        let stripped = hex_with_hash.trim_start_matches('#');

        // `{{ key }}` -> `#rrggbb` (canonical, lowercase from ResolvedPalette).
        map.insert(key.to_string(), format!("#{stripped}"));
        // `{{ key_strip }}` -> `rrggbb`.
        map.insert(format!("{key}_strip"), stripped.to_string());
        // `{{ key_rgb }}` -> `r,g,b`.
        map.insert(format!("{key}_rgb"), hex_to_rgb_decimal(stripped));
    }

    map
}

/// Convert a 6-char hex string (no `#`) into `r,g,b` decimal. Malformed channels fall back to 0.
fn hex_to_rgb_decimal(stripped: &str) -> String {
    let channel = |range: std::ops::Range<usize>| -> u8 {
        stripped
            .get(range)
            .and_then(|s| u8::from_str_radix(s, 16).ok())
            .unwrap_or(0)
    };
    let r = channel(0..2);
    let g = channel(2..4);
    let b = channel(4..6);
    format!("{r},{g},{b}")
}

/// Expand a single template source against a prebuilt substitution table.
///
/// Every `{{ key }}` occurrence is replaced with the table value. Unknown keys are left verbatim
/// (forward-compatible: a future omarchy key Prism does not yet know about passes through to the
/// downstream omarchy template engine untouched).
pub fn expand_template(source: &str, table: &HashMap<String, String>) -> String {
    PLACEHOLDER_RE
        .replace_all(source, |caps: &Captures<'_>| {
            let key = &caps[1];
            match table.get(key) {
                Some(value) => value.clone(),
                None => caps[0].to_string(),
            }
        })
        .into_owned()
}

/// Expand all 14 templates for the given palette into [`RenderedFile`]s, preserving template order.
pub fn expand_all(palette: &ResolvedPalette) -> Vec<RenderedFile> {
    let table = build_sub_table(palette);
    TEMPLATES
        .iter()
        .map(|t| RenderedFile {
            filename: t.filename,
            content: expand_template(t.source, &table),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eh_palette() -> ResolvedPalette {
        let toml = r##"
accent = "#26bbd9"
active_border_color = "#3fc4de"
active_tab_background = "#26bbd9"
cursor = "#fadad1"
foreground = "#fadad1"
background = "#1c1e26"
selection_foreground = "#1c1e26"
selection_background = "#26bbd9"
color0 = "#1c1e26"
color1 = "#e95678"
color2 = "#29d398"
color3 = "#fab795"
color4 = "#26bbd9"
color5 = "#ee64ac"
color6 = "#59e3e3"
color7 = "#fadad1"
color8 = "#6c6f93"
color9 = "#ec6a88"
color10 = "#3fdaa4"
color11 = "#fbc3a7"
color12 = "#3fc4de"
color13 = "#f075b5"
color14 = "#6be4e6"
color15 = "#fadad1"
"##;
        ResolvedPalette::from_colors_toml(toml).unwrap()
    }

    #[test]
    fn three_placeholder_forms() {
        let table = build_sub_table(&eh_palette());
        // {{ accent }} -> #26bbd9
        assert_eq!(table.get("accent").unwrap(), "#26bbd9");
        // {{ accent_strip }} -> 26bbd9
        assert_eq!(table.get("accent_strip").unwrap(), "26bbd9");
        // {{ accent_rgb }} -> 38,187,217
        assert_eq!(table.get("accent_rgb").unwrap(), "38,187,217");
    }

    #[test]
    fn expand_substitutes_each_form() {
        let table = build_sub_table(&eh_palette());
        let src = "a={{ background }} b={{ color6_strip }} c={{ color5_rgb }}";
        let out = expand_template(src, &table);
        assert_eq!(out, "a=#1c1e26 b=59e3e3 c=238,100,172");
    }

    #[test]
    fn whitespace_variants_match() {
        let table = build_sub_table(&eh_palette());
        assert_eq!(expand_template("{{accent}}", &table), "#26bbd9");
        assert_eq!(expand_template("{{  accent  }}", &table), "#26bbd9");
        assert_eq!(expand_template("{{\taccent\t}}", &table), "#26bbd9");
    }

    #[test]
    fn unknown_key_passes_through() {
        let table = build_sub_table(&eh_palette());
        let src = "keep {{ this_is_not_a_key }} verbatim";
        assert_eq!(expand_template(src, &table), src);
    }

    #[test]
    fn eh_hyprland_border_mapping() {
        // ARCHITECTURE §8 / templating §1.3: active border gradient + inactive border with
        // literal alpha 55 preserved.
        let p = eh_palette();
        let rendered = expand_all(&p);
        let hypr = rendered
            .iter()
            .find(|f| f.filename == "hyprland.conf")
            .expect("hyprland.conf rendered");
        assert!(hypr.content.contains("rgb(59e3e3)"), "color6_strip border");
        assert!(hypr.content.contains("rgb(26bbd9)"), "accent_strip border");
        assert!(hypr.content.contains("rgb(29d398)"), "color2_strip border");
        assert!(
            hypr.content.contains("rgba(59e3e355)"),
            "inactive border keeps literal alpha 55"
        );
        // Structural lines must survive untouched.
        assert!(hypr.content.contains("rounding = 12"));
        assert!(hypr.content.contains("bezier = smoothFlow"));
    }

    #[test]
    fn expand_all_covers_14_templates() {
        let rendered = expand_all(&eh_palette());
        assert_eq!(rendered.len(), 14);
        // No residual color placeholders should remain in any rendered file.
        for f in &rendered {
            assert!(
                !PLACEHOLDER_RE.is_match(&f.content)
                    || f.content.contains("prism looknfeel"),
                "unexpanded placeholder left in {}",
                f.filename
            );
        }
    }
}
