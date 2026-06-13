// Theme controller — drives the app's own look from the *applied* Prism palette.
//
// Prism dogfoods the themes it produces: the chrome takes its accent + a hue wash of its main
// (background) color from the currently APPLIED palette (`status.palette`), recoloring on Apply.
// Surfaces are a curated neutral light/dark ramp *tinted* toward the palette so contrast stays
// safe regardless of wallpaper. The user can force Light/Dark or leave it on Auto, where Auto
// follows the applied palette's own luminance (`is_dark`).

import type { PaletteDto } from "./types";
import { mixHex, rgbTriplet, readableOn } from "./color";

export type ThemeMode = "auto" | "light" | "dark";

const STORAGE_KEY = "prism.themeMode";

/** A curated neutral surface/text ramp per mode; tinted toward the palette at apply time. */
const NEUTRAL = {
  dark: {
    bg: "#15161a",
    surface: "#1c1d23",
    surface2: "#23252d",
    surface3: "#2b2e38",
    border: "#31343e",
    borderStrong: "#454956",
    text: "#e9e9ee",
    textMuted: "#a2a5b0",
    textFaint: "#6c6f7a",
    shadow: "0 1px 2px rgba(0,0,0,0.40), 0 6px 20px rgba(0,0,0,0.28)",
    shadowSm: "0 1px 2px rgba(0,0,0,0.35)",
    fallbackAccent: "#7c83ff",
    tint: 0.14,
  },
  light: {
    bg: "#f2f3f6",
    surface: "#ffffff",
    surface2: "#fafafc",
    surface3: "#ecedf1",
    border: "#e4e5eb",
    borderStrong: "#d0d1da",
    text: "#1b1c22",
    textMuted: "#5d5f69",
    textFaint: "#9a9ca6",
    shadow: "0 1px 2px rgba(22,22,40,0.05), 0 8px 24px rgba(22,22,40,0.08)",
    shadowSm: "0 1px 2px rgba(22,22,40,0.06)",
    fallbackAccent: "#5b61e6",
    tint: 0.10,
  },
} as const;

export function loadMode(): ThemeMode {
  const v = localStorage.getItem(STORAGE_KEY);
  return v === "light" || v === "dark" || v === "auto" ? v : "auto";
}

export function saveMode(mode: ThemeMode): void {
  try {
    localStorage.setItem(STORAGE_KEY, mode);
  } catch {
    /* private mode / disabled storage — non-fatal */
  }
}

/** Resolve the abstract mode to a concrete light/dark, honoring Auto. */
export function resolveMode(mode: ThemeMode, palette: PaletteDto | null): "light" | "dark" {
  if (mode === "light" || mode === "dark") return mode;
  if (palette) return palette.is_dark ? "dark" : "light";
  // No applied palette yet — fall back to the OS preference.
  return window.matchMedia?.("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

/**
 * Write the resolved theme tokens onto `:root`. Returns the concrete mode applied.
 * Call this whenever the applied palette or the mode changes.
 */
export function applyTheme(mode: ThemeMode, palette: PaletteDto | null): "light" | "dark" {
  const resolved = resolveMode(mode, palette);
  const base = NEUTRAL[resolved];
  const root = document.documentElement;
  root.dataset.theme = resolved;

  // Tint the neutral ramp toward the palette's main (background) color. When the resolved mode
  // matches the palette's polarity (the common case), tint fully; when the user forced the
  // opposite mode, tint gently so surfaces stay safely light/dark.
  const matchesPolarity = palette ? palette.is_dark === (resolved === "dark") : false;
  const tintAmt = palette ? (matchesPolarity ? base.tint : base.tint * 0.45) : 0;
  const tintColor = palette?.background ?? base.bg;
  const t = (c: string, scale = 1) =>
    palette ? mixHex(c, tintColor, tintAmt * scale) : c;

  const set = (k: string, v: string) => root.style.setProperty(k, v);

  set("--bg", t(base.bg));
  set("--surface", t(base.surface));
  set("--surface-2", t(base.surface2));
  set("--surface-3", t(base.surface3));
  set("--border", t(base.border, 0.7));
  set("--border-strong", t(base.borderStrong, 0.7));
  set("--text", t(base.text, 0.22));
  set("--text-muted", t(base.textMuted, 0.3));
  set("--text-faint", t(base.textFaint, 0.3));
  set("--shadow", base.shadow);
  set("--shadow-sm", base.shadowSm);

  const accent = palette?.accent ?? base.fallbackAccent;
  const rgb = rgbTriplet(accent);
  set("--accent", accent);
  set("--accent-hover", mixHex(accent, resolved === "dark" ? "#ffffff" : "#000000", 0.16));
  set("--accent-rgb", rgb);
  set("--on-accent", readableOn(accent));
  set("--accent-soft", `rgba(${rgb}, ${resolved === "dark" ? 0.18 : 0.12})`);
  set("--accent-softer", `rgba(${rgb}, ${resolved === "dark" ? 0.1 : 0.07})`);
  set("--accent-border", `rgba(${rgb}, 0.42)`);

  return resolved;
}
