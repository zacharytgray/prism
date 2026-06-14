<script lang="ts">
  /**
   * WallpaperPreview — large preview of the selected wallpaper + prev/next cycling,
   * Apply / Undo buttons, and WCAG contrast badge (ARCHITECTURE §11).
   *
   * IPC commands called:
   *   list_wallpapers     — build the full cycle list
   *   preview_wallpaper   — extract palette when cycling prev/next
   *   apply_theme         — write managed theme from current preview palette in AppState
   *   undo_last_apply     — restore backup + omarchy-theme-refresh
   */
  import { onMount } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import {
    listWallpapers,
    previewWallpaper as ipcPreview,
    applyWallpaper,
    undoLastApply,
  } from "../lib/ipc";
  import {
    selectedWallpaper,
    previewPalette,
    applyError,
    beginSelection,
    isCurrentSelection,
  } from "../lib/stores";
  import { contrastRatio } from "../lib/color";

  let applying = $state(false);
  let undoing = $state(false);
  let navigating = $state(false);
  let busy = $derived(applying || undoing || navigating);

  // Full wallpaper list for prev/next cycling. Loaded once on mount; updates when
  // the wallpaper list may have changed are a best-effort refresh.
  let allWallpapers = $state<string[]>([]);

  onMount(async () => {
    try {
      allWallpapers = await listWallpapers();
    } catch {
      allWallpapers = [];
    }
  });

  // Index of the currently selected wallpaper in the full list.
  let currentIndex = $derived(
    $selectedWallpaper && allWallpapers.length > 0
      ? allWallpapers.indexOf($selectedWallpaper)
      : -1
  );

  let contrastLabel = $derived.by(() => {
    const p = $previewPalette;
    if (!p) return null;
    const fg_bg = contrastRatio(p.foreground, p.background).toFixed(1);
    const ac_bg = contrastRatio(p.accent, p.background).toFixed(1);
    return `FG/BG ${fg_bg}:1 · AC/BG ${ac_bg}:1`;
  });

  function basename(path: string): string {
    return path.split("/").pop() ?? path;
  }

  /** Cycle to the next or previous wallpaper by delta (+1 / -1). */
  async function navigate(delta: number) {
    if (allWallpapers.length < 2 || navigating) return;
    const base = currentIndex >= 0 ? currentIndex : 0;
    const next = (base + delta + allWallpapers.length) % allWallpapers.length;
    const nextPath = allWallpapers[next];
    const token = beginSelection();
    navigating = true;
    selectedWallpaper.set(nextPath);
    try {
      const dto = await ipcPreview(nextPath);
      if (isCurrentSelection(token)) previewPalette.set(dto);
    } catch (e) {
      if (isCurrentSelection(token)) applyError.set(String(e));
    } finally {
      if (isCurrentSelection(token)) navigating = false;
    }
  }

  // Apply the EXACT selected wallpaper by path (fresh extract, honoring persisted color locks).
  // This is race-free: it can't apply a stale preview left in daemon state by a superseded click.
  async function handleApply() {
    const path = $selectedWallpaper;
    if (busy || !path) return;
    applying = true;
    try {
      await applyWallpaper(path, false);
    } catch (e) {
      applyError.set(String(e));
    } finally {
      applying = false;
    }
  }

  async function handleUndo() {
    if (busy) return;
    undoing = true;
    try {
      await undoLastApply();
    } catch (e) {
      applyError.set(String(e));
    } finally {
      undoing = false;
    }
  }

  function imgSrc(path: string | null): string | null {
    if (!path) return null;
    return convertFileSrc(path);
  }
</script>

<section class="preview-panel card">
  <header class="pv-head">
    <span class="pv-title">Preview</span>
    {#if $previewPalette}
      <span class="pv-tag">candidate</span>
    {/if}
  </header>

  <!-- Large image with prev/next arrows overlaid on the sides -->
  <div class="img-wrap">
    {#if $selectedWallpaper}
      <img
        class="preview-img"
        src={imgSrc($selectedWallpaper) ?? ""}
        alt={basename($selectedWallpaper)}
        decoding="async"
      />
    {:else}
      <div class="placeholder">Select a wallpaper</div>
    {/if}

    <!-- Prev/Next overlay arrow buttons (visible on hover) -->
    {#if allWallpapers.length > 1}
      <button
        class="nav-arrow nav-prev"
        onclick={() => navigate(-1)}
        disabled={busy}
        title="Previous wallpaper"
        aria-label="Previous wallpaper"
      >
        ‹
      </button>
      <button
        class="nav-arrow nav-next"
        onclick={() => navigate(+1)}
        disabled={busy}
        title="Next wallpaper"
        aria-label="Next wallpaper"
      >
        ›
      </button>
    {/if}

    <!-- Navigating spinner -->
    {#if navigating}
      <div class="img-overlay" aria-hidden="true">
        <span class="spinner">⟳</span>
      </div>
    {/if}
  </div>

  <!-- Filename + position counter -->
  {#if $selectedWallpaper}
    <div class="img-meta">
      <span class="img-name" title={$selectedWallpaper}>
        {basename($selectedWallpaper)}
      </span>
      {#if currentIndex >= 0 && allWallpapers.length > 0}
        <span class="img-pos">{currentIndex + 1} / {allWallpapers.length}</span>
      {/if}
    </div>
  {/if}

  <!-- WCAG contrast badge -->
  {#if $previewPalette}
    <div
      class="contrast-badge"
      class:ok={$previewPalette.contrast_ok}
      class:fail={!$previewPalette.contrast_ok}
    >
      {#if $previewPalette.contrast_ok}
        ✓ WCAG
      {:else}
        ⚠ Low contrast
      {/if}
      <span class="ratio">{contrastLabel}</span>
      <span class="mode-badge">{$previewPalette.is_dark ? "dark" : "light"}</span>
    </div>

    <!-- Candidate palette at a glance -->
    <div class="swatch-strip" aria-label="Candidate palette">
      {#each [$previewPalette.background, $previewPalette.foreground, $previewPalette.accent, $previewPalette.color1, $previewPalette.color2, $previewPalette.color3, $previewPalette.color4, $previewPalette.color5, $previewPalette.color6] as c}
        <span class="strip-swatch" style="background: {c};" title={c}></span>
      {/each}
    </div>
  {/if}

  <!-- Apply / Undo action buttons -->
  <div class="actions">
    <button
      class="btn-apply"
      disabled={busy || !$selectedWallpaper}
      onclick={handleApply}
    >
      {applying ? "Applying…" : "Apply"}
    </button>
    <button
      class="btn-undo"
      disabled={busy}
      onclick={handleUndo}
    >
      {undoing ? "Undoing…" : "Undo"}
    </button>
  </div>
</section>

<style>
  .preview-panel {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px;
  }

  .pv-head {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .pv-title {
    font-size: 0.78rem;
    font-weight: 650;
    color: var(--text);
  }

  .pv-tag {
    margin-left: auto;
    font-size: 0.62rem;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--accent);
    background: var(--accent-soft);
    border-radius: 999px;
    padding: 2px 8px;
  }

  /* --- Image frame --- */
  .img-wrap {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 9;
    /* Cap the height so that when the preview stacks on top of the browser (narrow tiles)
       or the tile is short, the image can't push the controls off-screen. */
    max-height: 46vh;
    border-radius: var(--radius-sm);
    overflow: hidden;
    background: var(--surface-2);
    border: 1px solid var(--border);
  }

  .preview-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .placeholder {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    color: var(--text-faint);
    font-size: 0.85rem;
  }

  /* --- Prev/Next arrow buttons (overlaid, revealed on hover) --- */
  .nav-arrow {
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
    width: 34px;
    height: 54px;
    padding: 0;
    font-size: 1.6rem;
    line-height: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(0, 0, 0, 0.5);
    border: none;
    color: #fff;
    cursor: pointer;
    opacity: 0;
    transition: opacity 0.18s, background 0.15s;
    border-radius: var(--radius-sm);
    z-index: 2;
  }

  /* Reveal arrows on image hover or focus-within */
  .img-wrap:hover .nav-arrow,
  .img-wrap:focus-within .nav-arrow {
    opacity: 1;
  }

  .nav-prev { left: 7px; }
  .nav-next { right: 7px; }

  .nav-arrow:hover:not(:disabled) {
    background: rgba(0, 0, 0, 0.7);
    color: #fff;
  }

  .nav-arrow:disabled {
    cursor: not-allowed;
    opacity: 0 !important;
  }

  /* Navigating spinner overlay */
  .img-overlay {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(0, 0, 0, 0.4);
    z-index: 3;
  }

  .spinner {
    color: #fff;
    font-size: 2rem;
    animation: spin 0.7s linear infinite;
  }

  @keyframes spin {
    from { transform: rotate(0deg); }
    to   { transform: rotate(360deg); }
  }

  /* --- Filename + position --- */
  .img-meta {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .img-name {
    font-size: 0.72rem;
    font-family: var(--mono);
    color: var(--text-muted);
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .img-pos {
    font-size: 0.68rem;
    color: var(--text-faint);
    flex-shrink: 0;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  /* --- Contrast badge --- */
  .contrast-badge {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    border-radius: var(--radius-xs);
    font-size: 0.74rem;
    font-weight: 600;
  }

  .contrast-badge.ok {
    background: var(--ok-soft);
    color: var(--ok);
  }

  .contrast-badge.fail {
    background: var(--warn-soft);
    color: var(--warn);
  }

  .ratio {
    font-weight: 400;
    opacity: 0.85;
    font-size: 0.68rem;
    font-variant-numeric: tabular-nums;
  }

  .mode-badge {
    margin-left: auto;
    font-size: 0.64rem;
    opacity: 0.75;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    font-weight: 600;
  }

  /* --- Candidate palette strip --- */
  .swatch-strip {
    display: flex;
    gap: 0;
    height: 22px;
    border-radius: var(--radius-xs);
    overflow: hidden;
    border: 1px solid var(--border);
  }

  .strip-swatch {
    flex: 1;
  }

  /* --- Action buttons --- */
  .actions {
    display: flex;
    gap: 8px;
    margin-top: 2px;
  }

  .btn-apply {
    flex: 1;
    background: var(--accent);
    border-color: transparent;
    color: var(--on-accent);
    font-weight: 600;
  }

  .btn-apply:hover:not(:disabled) {
    background: var(--accent-hover);
    border-color: transparent;
  }

  .btn-apply:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }

  .btn-undo {
    background: transparent;
    border-color: var(--border);
    color: var(--text-muted);
  }

  .btn-undo:hover:not(:disabled) {
    border-color: var(--border-strong);
    color: var(--text);
  }

  .btn-undo:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
</style>
