// Typed wrappers over @tauri-apps/api `invoke` for every IPC command (ARCHITECTURE §7).
// Backend phase fills in nothing here — this is the frontend's typed boundary; the leaf agent
// implementing the frontend keeps these signatures aligned with dto.rs / commands/*.

import { invoke } from "@tauri-apps/api/core";

import type {
  ApplyResult,
  CategoryDto,
  LookAndFeelDto,
  OnlineCategory,
  PaletteDto,
  RotationDto,
  StatusDto,
  WallhavenResult,
} from "./types";

export function toggleWindow(): Promise<void> {
  return invoke("toggle_window");
}

export function hideWindow(): Promise<void> {
  return invoke("hide_window");
}

export function listWallpapers(category?: string): Promise<string[]> {
  return invoke("list_wallpapers", { category: category ?? null });
}

/** Resolve cached thumbnail paths (generated on demand) aligned 1:1 with `paths`. */
export function getThumbnails(paths: string[]): Promise<string[]> {
  return invoke("get_thumbnails", { paths });
}

// ── Online (Wallhaven) source ────────────────────────────────────────────────
export function listOnlineCategories(): Promise<OnlineCategory[]> {
  return invoke("list_online_categories");
}
export function onlineSourceEnabled(): Promise<boolean> {
  return invoke("online_source_enabled");
}
export function setOnlineSource(enabled: boolean): Promise<void> {
  return invoke("set_online_source", { enabled });
}
export function setOnlineCategory(name: string, enabled: boolean): Promise<void> {
  return invoke("set_online_category", { name, enabled });
}
export function searchOnline(query: string, page = 1, light = false): Promise<WallhavenResult[]> {
  return invoke("search_online", { query, page, light });
}
export function downloadOnline(
  url: string,
  id: string,
  ext: string,
  category: string,
): Promise<string> {
  return invoke("download_online", { url, id, ext, category });
}

export function previewWallpaper(path: string): Promise<PaletteDto> {
  return invoke("preview_wallpaper", { path });
}

export function applyWallpaper(path: string, dryRun = false): Promise<PaletteDto> {
  return invoke("apply_wallpaper", { path, dryRun });
}

export function getPreviewPalette(): Promise<PaletteDto | null> {
  return invoke("get_preview_palette");
}

export function overridePaletteKeys(overrides: Record<string, string>): Promise<PaletteDto> {
  return invoke("override_palette_keys", { overrides });
}

export function extractPalette(path: string): Promise<PaletteDto> {
  return invoke("extract_palette", { path });
}

export function applyTheme(dryRun = false): Promise<ApplyResult> {
  return invoke("apply_theme", { dryRun });
}

export function undoLastApply(): Promise<void> {
  return invoke("undo_last_apply");
}

export function getLookNFeel(): Promise<LookAndFeelDto> {
  return invoke("get_looknfeel");
}

export function setLookNFeel(params: LookAndFeelDto): Promise<void> {
  return invoke("set_looknfeel", { params });
}

export function setGlobalLookNFeel(params: LookAndFeelDto, confirmed: boolean): Promise<void> {
  return invoke("set_global_looknfeel", { params, confirmed });
}

export function listCategories(): Promise<CategoryDto[]> {
  return invoke("list_categories");
}

export function addCategory(name: string, paths: string[]): Promise<CategoryDto> {
  return invoke("add_category", { name, paths });
}

export function removeCategory(name: string): Promise<void> {
  return invoke("remove_category", { name });
}

export function tagWallpaper(category: string, path: string): Promise<void> {
  return invoke("tag_wallpaper", { category, path });
}

export function untagWallpaper(category: string, path: string): Promise<void> {
  return invoke("untag_wallpaper", { category, path });
}

export function getRotation(): Promise<RotationDto> {
  return invoke("get_rotation");
}

export function setRotationInterval(days: number): Promise<void> {
  return invoke("set_rotation_interval", { days });
}

export function setRotationPaused(paused: boolean): Promise<void> {
  return invoke("set_rotation_paused", { paused });
}

export function getStatus(): Promise<StatusDto> {
  return invoke("get_status");
}
