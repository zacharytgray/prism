//! Look & feel region for the managed `hyprland.conf` (ARCHITECTURE §8, D13).
//!
//! Produces the fenced `# >>> prism looknfeel >>>` block that is appended after the templated
//! Event Horizon structural block in `hyprland.conf.tpl`. Because this region appears LAST, its
//! `decoration {}` / `general {}` overrides win over the EH defaults.
//!
//! The 10 knobs written here:
//!   rounding          -> `decoration { rounding }`
//!   active_opacity    -> `decoration { active_opacity }`  (commented-out in EH block; we set it)
//!   inactive_opacity  -> `decoration { inactive_opacity }` (same)
//!   blur_enabled      -> `decoration { blur { enabled } }`
//!   blur_size         -> `decoration { blur { size } }`
//!   blur_passes       -> `decoration { blur { passes } }`
//!   shadow_enabled    -> `decoration { shadow { enabled } }`
//!   gaps_in           -> `general { gaps_in }`
//!   gaps_out          -> `general { gaps_out }`
//!   border_size       -> `general { border_size }`
//!
//! Border colors (`col.active_border` / `col.inactive_border`) are NOT written here — they come
//! from the palette-driven `{{ color6_strip }}` / `{{ accent_strip }}` / `{{ color2_strip }}`
//! substitutions in the templated block above.

use crate::config::LookNFeel;

/// Fence markers used to delimit the managed look & feel region inside `hyprland.conf`.
pub const FENCE_OPEN: &str = "# >>> prism looknfeel >>>";
pub const FENCE_CLOSE: &str = "# <<< prism looknfeel <<<";

/// Render the fenced look & feel region.
///
/// The returned string is the **full fenced block** (including the fence markers) suitable for
/// replacing the existing fence region in the rendered `hyprland.conf`, or for appending to it
/// when no existing fence is present.
///
/// Hyprland allows repeating blocks: the last `decoration { }` / `general { }` wins. The block
/// produced here is intentionally placed after the EH structural block so its values take
/// precedence.
pub fn render_block(looknfeel: &LookNFeel) -> String {
    let blur_enabled = if looknfeel.blur_enabled {
        "true"
    } else {
        "false"
    };
    let shadow_enabled = if looknfeel.shadow_enabled {
        "true"
    } else {
        "false"
    };

    // Hyprland represents opacity as a float (1.0 = fully opaque). Two decimal places give
    // enough precision for the slider range 0.0–1.0 without spurious trailing digits.
    let active_opacity = format!("{:.2}", looknfeel.active_opacity);
    let inactive_opacity = format!("{:.2}", looknfeel.inactive_opacity);

    format!(
        "{open}\n\
         # Managed by Prism — edit via the Prism look & feel editor, not by hand.\n\
         \n\
         general {{\n\
             gaps_in = {gaps_in}\n\
             gaps_out = {gaps_out}\n\
             border_size = {border_size}\n\
         }}\n\
         \n\
         decoration {{\n\
             rounding = {rounding}\n\
             active_opacity = {active_opacity}\n\
             inactive_opacity = {inactive_opacity}\n\
         \n\
             blur {{\n\
                 enabled = {blur_enabled}\n\
                 size = {blur_size}\n\
                 passes = {blur_passes}\n\
             }}\n\
         \n\
             shadow {{\n\
                 enabled = {shadow_enabled}\n\
                 range = {shadow_range}\n\
                 render_power = 3\n\
             }}\n\
         }}\n\
         {close}\n",
        open = FENCE_OPEN,
        close = FENCE_CLOSE,
        gaps_in = looknfeel.gaps_in,
        gaps_out = looknfeel.gaps_out,
        border_size = looknfeel.border_size,
        rounding = looknfeel.rounding,
        active_opacity = active_opacity,
        inactive_opacity = inactive_opacity,
        blur_enabled = blur_enabled,
        blur_size = looknfeel.blur_size,
        blur_passes = looknfeel.blur_passes,
        shadow_enabled = shadow_enabled,
        shadow_range = looknfeel.shadow_range,
    )
}

/// Inject (or replace) the looknfeel region inside an already-rendered `hyprland.conf` string.
///
/// If the fence markers are present, the content between them is replaced. If they are absent
/// (e.g. the template predates the fence convention), the full fenced block is appended at the
/// end. Returns the mutated string.
pub fn inject_into(conf: &str, looknfeel: &LookNFeel) -> String {
    let block = render_block(looknfeel);

    if let (Some(open_pos), Some(close_pos)) = (conf.find(FENCE_OPEN), conf.find(FENCE_CLOSE)) {
        if open_pos <= close_pos {
            let after_close = close_pos + FENCE_CLOSE.len();
            // Consume the optional trailing newline so we don't leave a blank line.
            let rest_start = if conf.as_bytes().get(after_close) == Some(&b'\n') {
                after_close + 1
            } else {
                after_close
            };
            let mut out = String::with_capacity(conf.len() + block.len());
            out.push_str(&conf[..open_pos]);
            out.push_str(&block);
            out.push_str(&conf[rest_start..]);
            return out;
        }
    }

    // No fence found — append.
    let mut out = conf.to_owned();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push('\n');
    out.push_str(&block);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_lnf() -> LookNFeel {
        LookNFeel::default()
    }

    // ── render_block ────────────────────────────────────────────────────────────

    #[test]
    fn render_block_contains_fence_markers() {
        let block = render_block(&default_lnf());
        assert!(block.contains(FENCE_OPEN), "missing open fence");
        assert!(block.contains(FENCE_CLOSE), "missing close fence");
        // open comes before close
        assert!(block.find(FENCE_OPEN) < block.find(FENCE_CLOSE));
    }

    #[test]
    fn render_block_writes_all_10_knobs() {
        let lnf = LookNFeel {
            rounding: 16,
            active_opacity: 0.95,
            inactive_opacity: 0.80,
            blur_enabled: false,
            blur_size: 12,
            blur_passes: 4,
            shadow_enabled: false,
            shadow_range: 18,
            gaps_in: 6,
            gaps_out: 14,
            border_size: 3,
        };
        let block = render_block(&lnf);

        assert!(block.contains("rounding = 16"), "rounding");
        assert!(block.contains("active_opacity = 0.95"), "active_opacity");
        assert!(
            block.contains("inactive_opacity = 0.80"),
            "inactive_opacity"
        );
        assert!(
            block.contains("enabled = false"),
            "blur/shadow enabled=false"
        );
        assert!(block.contains("size = 12"), "blur_size");
        assert!(block.contains("passes = 4"), "blur_passes");
        assert!(block.contains("gaps_in = 6"), "gaps_in");
        assert!(block.contains("gaps_out = 14"), "gaps_out");
        assert!(block.contains("border_size = 3"), "border_size");
    }

    #[test]
    fn render_block_defaults_produce_valid_hypr_syntax_shape() {
        let block = render_block(&default_lnf());

        // Must have both `general { }` and `decoration { }` blocks.
        assert!(block.contains("general {"), "general block present");
        assert!(block.contains("decoration {"), "decoration block present");

        // Each opening brace must have a matching closing brace.
        let opens = block.chars().filter(|&c| c == '{').count();
        let closes = block.chars().filter(|&c| c == '}').count();
        assert_eq!(opens, closes, "balanced braces");
    }

    #[test]
    fn render_block_blur_enabled_true() {
        let mut lnf = default_lnf();
        lnf.blur_enabled = true;
        let block = render_block(&lnf);
        // At minimum one `enabled = true` must appear (blur).
        assert!(block.contains("enabled = true"));
    }

    #[test]
    fn render_block_shadow_enabled_false() {
        let mut lnf = default_lnf();
        lnf.shadow_enabled = false;
        let block = render_block(&lnf);
        assert!(block.contains("enabled = false"));
    }

    #[test]
    fn render_block_opacity_two_decimal_places() {
        let mut lnf = default_lnf();
        lnf.active_opacity = 1.0;
        lnf.inactive_opacity = 0.0;
        let block = render_block(&lnf);
        assert!(
            block.contains("active_opacity = 1.00"),
            "1.0 formatted as 1.00"
        );
        assert!(
            block.contains("inactive_opacity = 0.00"),
            "0.0 formatted as 0.00"
        );
    }

    #[test]
    fn render_block_zero_rounding() {
        let mut lnf = default_lnf();
        lnf.rounding = 0;
        let block = render_block(&lnf);
        assert!(block.contains("rounding = 0"));
    }

    // ── inject_into ─────────────────────────────────────────────────────────────

    #[test]
    fn inject_replaces_existing_fence() {
        let original = format!(
            "general {{\n    border_size = 1\n}}\n\n{open}\n# old content\n{close}\n",
            open = FENCE_OPEN,
            close = FENCE_CLOSE,
        );
        let lnf = default_lnf();
        let result = inject_into(&original, &lnf);

        // Old content must be gone.
        assert!(!result.contains("# old content"), "old content removed");
        // New knobs must be present.
        assert!(result.contains(&format!("rounding = {}", lnf.rounding)));
        // The preamble before the fence must survive.
        assert!(result.contains("general {"), "preamble preserved");
        // Exactly one open and one close fence.
        assert_eq!(result.matches(FENCE_OPEN).count(), 1);
        assert_eq!(result.matches(FENCE_CLOSE).count(), 1);
    }

    #[test]
    fn inject_appends_when_no_fence_present() {
        let original = "decoration {\n    rounding = 12\n}\n";
        let lnf = default_lnf();
        let result = inject_into(original, &lnf);

        assert!(result.starts_with("decoration {"), "original preserved");
        assert!(result.contains(FENCE_OPEN), "fence appended");
        assert!(result.contains(FENCE_CLOSE), "fence appended");
    }

    #[test]
    fn inject_does_not_duplicate_fence() {
        // Apply twice; fence count must remain 1.
        let base = "# header\n";
        let lnf = default_lnf();
        let once = inject_into(base, &lnf);
        let twice = inject_into(&once, &lnf);

        assert_eq!(
            twice.matches(FENCE_OPEN).count(),
            1,
            "open fence appears once"
        );
        assert_eq!(
            twice.matches(FENCE_CLOSE).count(),
            1,
            "close fence appears once"
        );
    }

    #[test]
    fn inject_replaces_in_template_style_fence() {
        // Simulate the placeholder comment that the .tpl file ships.
        let template_fence = format!(
            "{open}\n# (Prism appends the rendered look&feel region here at apply time.)\n{close}\n",
            open = FENCE_OPEN,
            close = FENCE_CLOSE,
        );
        let lnf = default_lnf();
        let result = inject_into(&template_fence, &lnf);

        assert!(
            !result.contains("Prism appends"),
            "placeholder comment replaced"
        );
        assert!(result.contains(&format!("rounding = {}", lnf.rounding)));
    }
}
