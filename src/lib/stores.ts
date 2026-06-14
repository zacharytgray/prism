// Svelte stores for shared frontend state (ARCHITECTURE §11).
// These are the single source of truth for reactive data shared across tabs/components.

import { writable } from "svelte/store";

import type {
  CategoryDto,
  LookAndFeelDto,
  PaletteDto,
  RotationDto,
  StatusDto,
} from "./types";

/** The palette currently in the preview pane (null = nothing previewed). */
export const previewPalette = writable<PaletteDto | null>(null);

/** Full daemon status (capability badge, active wallpaper, managed theme). */
export const status = writable<StatusDto | null>(null);

/** All categories from the backend. */
export const categories = writable<CategoryDto[]>([]);

/** Current look & feel settings. */
export const looknfeel = writable<LookAndFeelDto | null>(null);

/** Rotation schedule state. */
export const rotation = writable<RotationDto | null>(null);

/** Error messages surfaced from apply-error events (consumed by Toast). */
export const applyError = writable<string | null>(null);

/** Path of the currently selected wallpaper in the browser (drives WallpaperPreview). */
export const selectedWallpaper = writable<string | null>(null);

/**
 * Monotonic selection token. Every place that begins selecting/previewing a wallpaper (the grid,
 * the prev/next arrows, online downloads) bumps this first, then ignores its own async result if a
 * newer selection has since started. Prevents a slow extract/download from clobbering a newer
 * choice — the root of the "applied the wrong wallpaper / wrong colors" race.
 */
const _selectionToken = { current: 0 };
export function beginSelection(): number {
  return ++_selectionToken.current;
}
export function isCurrentSelection(token: number): boolean {
  return token === _selectionToken.current;
}
