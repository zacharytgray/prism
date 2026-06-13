// Display-only color helpers + contrast badge math (ARCHITECTURE §11). No backend coupling.

/** Normalize a hex string to lowercase `#rrggbb`. */
export function normalizeHex(hex: string): string {
  let h = hex.trim().toLowerCase();
  if (!h.startsWith("#")) h = `#${h}`;
  if (h.length === 4) {
    h = `#${h[1]}${h[1]}${h[2]}${h[2]}${h[3]}${h[3]}`;
  }
  return h;
}

/** Parse `#rrggbb` into [r, g, b] in 0..255. */
function toRgb(hex: string): [number, number, number] {
  const h = normalizeHex(hex);
  return [
    parseInt(h.slice(1, 3), 16),
    parseInt(h.slice(3, 5), 16),
    parseInt(h.slice(5, 7), 16),
  ];
}

/** WCAG relative luminance of a hex color (0..1). */
function luminance(hex: string): number {
  const channel = (c: number): number => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  };
  const [r, g, b] = toRgb(hex);
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

/** WCAG contrast ratio between two hex colors (1..21). */
export function contrastRatio(a: string, b: string): number {
  const la = luminance(a);
  const lb = luminance(b);
  const lighter = Math.max(la, lb);
  const darker = Math.min(la, lb);
  return (lighter + 0.05) / (darker + 0.05);
}

/** Whether a hex color is "dark" (luminance below mid). */
export function isDark(hex: string): boolean {
  return luminance(hex) < 0.18;
}

/** Clamp a number to the 0..255 byte range and round. */
function clampByte(n: number): number {
  return Math.max(0, Math.min(255, Math.round(n)));
}

/** Format an [r,g,b] triple as `#rrggbb`. */
function fromRgb([r, g, b]: [number, number, number]): string {
  const hex = (c: number) => clampByte(c).toString(16).padStart(2, "0");
  return `#${hex(r)}${hex(g)}${hex(b)}`;
}

/**
 * Mix two hex colors in sRGB space. `t` is the weight of `b` (0 → all `a`, 1 → all `b`).
 * Used to tint the neutral UI ramp toward the applied palette and to lighten/darken accents.
 */
export function mixHex(a: string, b: string, t: number): string {
  const [ar, ag, ab] = toRgb(a);
  const [br, bg, bb] = toRgb(b);
  const k = Math.max(0, Math.min(1, t));
  return fromRgb([ar + (br - ar) * k, ag + (bg - ag) * k, ab + (bb - ab) * k]);
}

/** Return the `r, g, b` triplet string (for use inside `rgba(var(--x-rgb), a)`). */
export function rgbTriplet(hex: string): string {
  const [r, g, b] = toRgb(hex);
  return `${r}, ${g}, ${b}`;
}

/**
 * Pick a readable foreground (near-black or near-white) to sit on top of `bg`,
 * whichever yields the higher WCAG contrast.
 */
export function readableOn(bg: string): string {
  const dark = "#101114";
  const light = "#ffffff";
  return contrastRatio(dark, bg) >= contrastRatio(light, bg) ? dark : light;
}
