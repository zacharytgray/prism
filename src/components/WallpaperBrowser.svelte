<script lang="ts">
  /**
   * WallpaperBrowser — category filter chips + scrollable thumbnail grid (ARCHITECTURE §11).
   * Clicking a thumbnail calls preview_wallpaper(path) -> previewPalette store update.
   * The selected path is written to the selectedWallpaper store for WallpaperPreview.
   */
  import { onMount } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import {
    listWallpapers,
    getThumbnails,
    previewWallpaper,
    listCategories,
    listOnlineCategories,
    onlineSourceEnabled,
    setOnlineSource,
    setOnlineCategory,
    searchOnline,
    downloadOnline,
  } from "../lib/ipc";
  import { categories, previewPalette, selectedWallpaper } from "../lib/stores";
  import type { OnlineCategory, WallhavenResult } from "../lib/types";

  // Load categories into the store once on mount.
  onMount(async () => {
    try {
      const cats = await listCategories();
      categories.set(cats);
    } catch {
      // non-fatal; chips simply won't show category names
    }
    // Online source state.
    try {
      onlineCats = await listOnlineCategories();
      onlineRotation = await onlineSourceEnabled();
    } catch {
      /* non-fatal */
    }
  });

  // ── Source: local vs online (Wallhaven) ──────────────────────────────
  let source = $state<"local" | "online">("local");
  let onlineCats = $state<OnlineCategory[]>([]);
  let onlineRotation = $state(false); // online used for Next/rotation
  let onlineGroups = $state<{ name: string; items: WallhavenResult[] }[]>([]);
  let onlineLoading = $state(false);
  let onlineError = $state<string | null>(null);

  let filter = $state<string>("");       // "" = all
  let wallpapers = $state<string[]>([]);
  let thumbs = $state<Record<string, string>>({}); // full path -> cached thumbnail path
  let loading = $state(false);
  let error = $state<string | null>(null);
  let previewing = $state<string | null>(null);   // path being previewed (spinner)

  // Reload the online browse grid whenever we're in online mode and the enabled set changes.
  $effect(() => {
    if (source === "online") {
      const enabledKey = onlineCats.filter((c) => c.enabled).map((c) => c.name).join(",");
      void loadOnline(enabledKey);
    }
  });

  // Cache search results per query so toggling categories doesn't re-hit the API (avoids 429
  // rate-limit bursts). Cleared only by the explicit Refresh button.
  let onlineCache = $state<Record<string, WallhavenResult[]>>({});

  async function loadOnline(_key: string) {
    onlineLoading = true;
    onlineError = null;
    try {
      const enabled = onlineCats.filter((c) => c.enabled);
      const groups: { name: string; items: WallhavenResult[] }[] = [];
      for (const cat of enabled) {
        if (!onlineCache[cat.query]) {
          try {
            onlineCache[cat.query] = await searchOnline(cat.query, 1, cat.light);
          } catch (e) {
            onlineError = String(e);
            continue; // keep other groups; the failed one can be retried via Refresh
          }
        }
        groups.push({ name: cat.name, items: onlineCache[cat.query] ?? [] });
      }
      onlineGroups = groups;
    } finally {
      onlineLoading = false;
    }
  }

  // Drop the cache and re-fetch enabled categories (fresh results / retry after a rate limit).
  async function refreshOnline() {
    onlineCache = {};
    await loadOnline("");
  }

  async function toggleOnlineCategory(cat: OnlineCategory) {
    const next = !cat.enabled;
    try {
      await setOnlineCategory(cat.name, next);
      onlineCats = onlineCats.map((c) => (c.name === cat.name ? { ...c, enabled: next } : c));
    } catch (e) {
      onlineError = String(e);
    }
  }

  async function toggleOnlineRotation() {
    const next = !onlineRotation;
    try {
      await setOnlineSource(next);
      onlineRotation = next;
    } catch (e) {
      onlineError = String(e);
    }
  }

  // Click an online result: download it locally, then drive the normal preview/apply path.
  async function selectOnline(item: WallhavenResult, category: string) {
    if (previewing === item.url) return;
    previewing = item.url;
    onlineError = null;
    try {
      const localPath = await downloadOnline(item.url, item.id, item.ext, category);
      await handleSelect(localPath);
    } catch (e) {
      onlineError = String(e);
    } finally {
      previewing = null;
    }
  }

  // Re-fetch when filter changes
  $effect(() => {
    void load(filter);
  });

  async function load(cat: string) {
    loading = true;
    error = null;
    try {
      const list = await listWallpapers(cat || undefined);
      wallpapers = list;
      // Resolve small cached thumbnails so the grid loads fast (vs. full-res images).
      try {
        const resolved = await getThumbnails(list);
        const map: Record<string, string> = {};
        list.forEach((p, i) => (map[p] = resolved[i] ?? p));
        thumbs = map;
      } catch {
        thumbs = {}; // fall back to full images
      }
    } catch (e) {
      error = String(e);
      wallpapers = [];
    } finally {
      loading = false;
    }
  }

  async function handleSelect(path: string) {
    if (previewing === path) return;
    previewing = path;
    selectedWallpaper.set(path);
    try {
      const palette = await previewWallpaper(path);
      previewPalette.set(palette);
    } catch (e) {
      error = String(e);
    } finally {
      previewing = null;
    }
  }

  function thumbSrc(path: string): string {
    return convertFileSrc(thumbs[path] ?? path);
  }

  function basename(p: string): string {
    return p.split("/").pop() ?? p;
  }

  function titleCase(s: string): string {
    return s.replace(/[-_]/g, " ").replace(/\b\w/g, (c) => c.toUpperCase());
  }

  /** Human-readable source group for a wallpaper path (theme name, online category, etc.). */
  function groupOf(path: string): string {
    let m = path.match(/\/omarchy\/themes\/([^/]+)\/backgrounds\//);
    if (m) return titleCase(m[1]);
    m = path.match(/\/prism\/wallpapers\/([^/]+)\//);
    if (m) return "Online · " + titleCase(m[1]);
    if (path.includes("/prism/wallpapers")) return "Online";
    if (path.includes("/omarchy/backgrounds")) return "Omarchy backgrounds";
    if (path.includes("/Pictures/")) return "Pictures";
    const parts = path.split("/");
    return parts.length >= 2 ? titleCase(parts[parts.length - 2]) : "Other";
  }

  // Group wallpapers by source, preserving first-seen order of both groups and items.
  let groups = $derived.by(() => {
    const out: { name: string; items: string[] }[] = [];
    const idx = new Map<string, number>();
    for (const wp of wallpapers) {
      const g = groupOf(wp);
      let i = idx.get(g);
      if (i === undefined) {
        i = out.length;
        idx.set(g, i);
        out.push({ name: g, items: [] });
      }
      out[i].items.push(wp);
    }
    return out;
  });
</script>

<section class="browser">
  <!-- Source toggle: Local folders vs Online (Wallhaven) -->
  <div class="source-toggle" role="tablist" aria-label="Wallpaper source">
    <button
      class="src-btn"
      class:active={source === "local"}
      role="tab"
      aria-selected={source === "local"}
      onclick={() => (source = "local")}
    >
      Local
    </button>
    <button
      class="src-btn"
      class:active={source === "online"}
      role="tab"
      aria-selected={source === "online"}
      onclick={() => (source = "online")}
    >
      Online
    </button>
  </div>

  {#if source === "local"}
    <!-- Category filter chips: "All" + one chip per category -->
    <div class="chip-bar" role="toolbar" aria-label="Category filter">
      <button class="chip" class:active={filter === ""} onclick={() => (filter = "")}>
        All
      </button>
      {#each $categories as cat (cat.name)}
        <button class="chip" class:active={filter === cat.name} onclick={() => (filter = cat.name)}>
          {cat.name}
          <span class="chip-count">{cat.count}</span>
        </button>
      {/each}
      {#if loading}
        <span class="chip-spinner" aria-label="Loading">⟳</span>
      {/if}
    </div>

    {#if error}
      <p class="error">{error}</p>
    {/if}
    {#if !loading && wallpapers.length === 0 && !error}
      <p class="empty">No wallpapers found. Add directories in the Settings tab.</p>
    {/if}

    <div class="groups" role="listbox" aria-label="Wallpapers" aria-busy={loading}>
      {#each groups as group (group.name)}
        <div class="group">
          <h3 class="group-head">
            {group.name}<span class="group-count">{group.items.length}</span>
          </h3>
          <div class="grid">
            {#each group.items as wp (wp)}
              <!-- svelte-ignore a11y_click_events_have_key_events -->
              <div
                class="thumb-wrap"
                class:selected={$selectedWallpaper === wp}
                class:busy={previewing === wp}
                role="option"
                aria-selected={$selectedWallpaper === wp}
                title={wp}
                tabindex="0"
                onclick={() => handleSelect(wp)}
                onkeydown={(e) => e.key === "Enter" && handleSelect(wp)}
              >
                <img class="thumb" src={thumbSrc(wp)} alt={basename(wp)} loading="lazy" />
                {#if previewing === wp}
                  <div class="thumb-overlay" aria-hidden="true">
                    <span class="overlay-spinner">⟳</span>
                  </div>
                {:else if $selectedWallpaper === wp}
                  <div class="thumb-check" aria-hidden="true">✓</div>
                {/if}
              </div>
            {/each}
          </div>
        </div>
      {/each}
    </div>
  {:else}
    <!-- Online (Wallhaven) browse -->
    <div class="online-controls">
      <div class="rotation-row">
        <label class="rotation-row">
          <input type="checkbox" checked={onlineRotation} onchange={toggleOnlineRotation} />
          <span>Use online for cycling &amp; rotation <em>(random from enabled categories)</em></span>
        </label>
        <button class="chip refresh" onclick={refreshOnline} title="Fetch fresh results">↻ Refresh</button>
      </div>
      <div class="chip-bar" role="group" aria-label="Online categories">
        {#each onlineCats as cat (cat.name)}
          <button class="chip" class:active={cat.enabled} onclick={() => toggleOnlineCategory(cat)}>
            {cat.enabled ? "✓ " : ""}{cat.name}
          </button>
        {/each}
        {#if onlineLoading}
          <span class="chip-spinner" aria-label="Loading">⟳</span>
        {/if}
      </div>
    </div>

    {#if onlineError}
      <p class="error">{onlineError}</p>
    {/if}
    {#if !onlineLoading && onlineGroups.length === 0 && !onlineError}
      <p class="empty">Tick a category above to browse high-rated wallpapers.</p>
    {/if}

    <div class="groups" role="listbox" aria-label="Online wallpapers" aria-busy={onlineLoading}>
      {#each onlineGroups as group (group.name)}
        <div class="group">
          <h3 class="group-head">
            {group.name}<span class="group-count">{group.items.length}</span>
          </h3>
          <div class="grid">
            {#each group.items as item (item.url)}
              <!-- svelte-ignore a11y_click_events_have_key_events -->
              <div
                class="thumb-wrap"
                class:busy={previewing === item.url}
                role="option"
                aria-selected={false}
                title={item.resolution}
                tabindex="0"
                onclick={() => selectOnline(item, group.name)}
                onkeydown={(e) => e.key === "Enter" && selectOnline(item, group.name)}
              >
                <img class="thumb" src={item.thumb} alt={item.id} loading="lazy" />
                {#if previewing === item.url}
                  <div class="thumb-overlay" aria-hidden="true">
                    <span class="overlay-spinner">⟳</span>
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        </div>
      {/each}
    </div>
  {/if}
</section>

<style>
  .browser {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    height: 100%;
    min-height: 0;
  }

  /* ---- Source toggle (Local | Online) ---- */
  .source-toggle {
    display: inline-flex;
    gap: 2px;
    padding: 3px;
    background: var(--surface-3);
    border-radius: var(--radius-sm);
    flex-shrink: 0;
    align-self: flex-start;
  }

  .src-btn {
    background: transparent;
    border: none;
    border-radius: var(--radius-xs);
    padding: 5px 18px;
    font-size: 0.82rem;
    font-weight: 550;
    color: var(--text-muted);
  }

  .src-btn:hover {
    background: transparent;
    color: var(--text);
  }

  .src-btn.active {
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow-sm);
  }

  .online-controls {
    display: flex;
    flex-direction: column;
    gap: 10px;
    flex-shrink: 0;
  }

  .rotation-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 0.8rem;
    color: var(--text);
    cursor: pointer;
  }

  .rotation-row em {
    color: var(--text-faint);
    font-style: normal;
  }

  .chip.refresh {
    margin-left: auto;
    flex-shrink: 0;
  }

  /* ---- Category filter chips ---- */
  .chip-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 13px;
    border-radius: 999px;
    font-size: 0.78rem;
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--text-muted);
    cursor: pointer;
    transition: border-color 0.15s, background 0.15s, color 0.15s;
    white-space: nowrap;
  }

  .chip:hover {
    border-color: var(--border-strong);
    color: var(--text);
  }

  .chip.active {
    background: var(--accent-soft);
    border-color: transparent;
    color: var(--accent);
    font-weight: 600;
  }

  .chip-count {
    font-size: 0.65rem;
    color: var(--text-faint);
    background: var(--surface-3);
    border-radius: 999px;
    padding: 1px 6px;
    line-height: 1.5;
  }

  .chip.active .chip-count {
    background: var(--accent-softer);
    color: var(--accent);
  }

  .chip-spinner {
    color: var(--accent);
    font-size: 1rem;
    animation: spin 0.8s linear infinite;
  }

  /* ---- State messages ---- */
  .error {
    color: var(--danger);
    font-size: 0.82rem;
    margin: 0;
    flex-shrink: 0;
  }

  .empty {
    color: var(--text-faint);
    font-size: 0.84rem;
    margin: 0;
    flex-shrink: 0;
  }

  /* ---- Grouped thumbnail grid ---- */
  .groups {
    overflow-y: auto;
    flex: 1;
    min-height: 0;
    padding-right: 4px;
  }

  .group {
    margin-bottom: 18px;
  }

  .group-head {
    position: sticky;
    top: 0;
    z-index: 2;
    margin: 0 0 10px;
    padding: 6px 2px;
    font-size: 0.72rem;
    font-weight: 650;
    letter-spacing: 0.02em;
    color: var(--text-muted);
    background: var(--bg);
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .group-count {
    font-size: 0.65rem;
    font-weight: 500;
    color: var(--text-faint);
    background: var(--surface-3);
    border-radius: 999px;
    padding: 1px 7px;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(132px, 1fr));
    grid-auto-rows: min-content;
    align-content: start;
    gap: 8px;
  }

  .thumb-wrap {
    position: relative;
    border-radius: var(--radius-sm);
    overflow: hidden;
    cursor: pointer;
    border: 1px solid var(--border);
    transition: box-shadow 0.15s ease, transform 0.1s ease;
    aspect-ratio: 16 / 9;
    background: var(--surface-2);
    outline: none;
  }

  .thumb-wrap:hover {
    transform: translateY(-2px);
    box-shadow: var(--shadow);
    z-index: 1;
  }

  .thumb-wrap:focus-visible {
    box-shadow: 0 0 0 2px var(--surface), 0 0 0 4px var(--accent-border);
  }

  .thumb-wrap.selected {
    border-color: transparent;
    box-shadow: 0 0 0 2px var(--surface), 0 0 0 4px var(--accent);
  }

  .thumb {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    transition: opacity 0.2s;
  }

  .thumb-wrap.busy .thumb {
    opacity: 0.4;
  }

  /* Spinner overlay while palette is being extracted */
  .thumb-overlay {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(0, 0, 0, 0.45);
  }

  .overlay-spinner {
    color: #fff;
    font-size: 1.4rem;
    animation: spin 0.8s linear infinite;
  }

  /* Selected check badge */
  .thumb-check {
    position: absolute;
    top: 5px;
    right: 5px;
    width: 19px;
    height: 19px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    font-size: 11px;
    font-weight: 700;
    display: flex;
    align-items: center;
    justify-content: center;
    line-height: 1;
    box-shadow: var(--shadow-sm);
  }
</style>
