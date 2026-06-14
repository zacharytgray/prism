<script lang="ts">
  /**
   * WallpaperBrowser — category filter chips + scrollable thumbnail grid (ARCHITECTURE §11).
   * Clicking a thumbnail previews it (race-guarded) → previewPalette + selectedWallpaper stores.
   *
   * Online (Wallhaven) browsing is strictly on-demand: it loads once when you first open the
   * Online tab and otherwise ONLY on an explicit Refresh, which is rate-limited by a cooldown so
   * Prism never polls the API into a 429 storm.
   */
  import { onMount, onDestroy } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import {
    listWallpapers,
    getThumbnails,
    previewWallpaper,
    listCategories,
    listOnlineCategories,
    setOnlineCategory,
    searchOnline,
    downloadOnline,
    getOnlinePerPage,
    setOnlinePerPage,
    importWallpapers,
  } from "../lib/ipc";
  import {
    categories,
    previewPalette,
    selectedWallpaper,
    beginSelection,
    isCurrentSelection,
  } from "../lib/stores";
  import type { OnlineCategory, WallhavenResult } from "../lib/types";

  // ── Source: local vs online (Wallhaven) ──────────────────────────────
  let source = $state<"local" | "online">("local");

  // ── Online browse state ──────────────────────────────────────────────
  let onlineCats = $state<OnlineCategory[]>([]);
  let onlineGroups = $state<{ name: string; items: WallhavenResult[] }[]>([]);
  let onlineLoading = $state(false);
  let onlineError = $state<string | null>(null);
  let onlineLoadedOnce = $state(false);
  let perPage = $state(24);
  // Per-query result cache; only (re)filled by the initial load, Refresh, or enabling a category.
  let onlineCache = $state<Record<string, WallhavenResult[]>>({});
  let refreshSeed = 0; // bumped each Refresh so a fresh page is fetched

  const PER_PAGE_OPTIONS = [12, 24, 48, 72, 96];

  // Refresh cooldown — Wallhaven rate-limits ~45 req/min, so a manual Refresh (which may fetch
  // several categories) is gated to avoid 429s. No background polling exists.
  const REFRESH_COOLDOWN_MS = 60_000;
  let cooldownUntil = $state(0);
  let nowTs = $state(0);
  let cooldownTimer: ReturnType<typeof setInterval> | null = null;
  let cooldownLeft = $derived(Math.max(0, Math.ceil((cooldownUntil - nowTs) / 1000)));

  // ── Local browse state ───────────────────────────────────────────────
  let filter = $state<string>("");       // "" = all
  let wallpapers = $state<string[]>([]);
  let thumbs = $state<Record<string, string>>({}); // full path -> cached thumbnail path
  let loading = $state(false);
  let error = $state<string | null>(null);
  let uploading = $state(false);
  let previewing = $state<string | null>(null);   // path/url being previewed (spinner)

  // While the grid is actively scrolling, suppress thumbnail hover effects. On webkitgtk the
  // :hover repaint churn (lift + shadow) as rows slide under a stationary cursor — plus mid-scroll
  // image decodes — stalls fast wheel scrolling in a stop/start stutter. Gating pointer-events for
  // a beat after each scroll keeps the fling smooth, then restores hover when it settles.
  let scrolling = $state(false);
  let scrollEndTimer: ReturnType<typeof setTimeout> | null = null;
  function onGridScroll() {
    if (!scrolling) scrolling = true;
    if (scrollEndTimer) clearTimeout(scrollEndTimer);
    scrollEndTimer = setTimeout(() => (scrolling = false), 140);
  }

  onMount(async () => {
    try {
      categories.set(await listCategories());
    } catch {
      /* non-fatal; chips just won't show category names */
    }
    try {
      onlineCats = await listOnlineCategories();
      perPage = await getOnlinePerPage();
    } catch {
      /* non-fatal */
    }
  });

  onDestroy(() => {
    if (cooldownTimer) clearInterval(cooldownTimer);
    if (scrollEndTimer) clearTimeout(scrollEndTimer);
  });

  // Local grid refetches when the category filter changes (no network — fast).
  $effect(() => {
    void load(filter);
  });

  // ── Online: on-demand loading only ───────────────────────────────────
  function startCooldown() {
    cooldownUntil = Date.now() + REFRESH_COOLDOWN_MS;
    nowTs = Date.now();
    if (cooldownTimer) clearInterval(cooldownTimer);
    cooldownTimer = setInterval(() => {
      nowTs = Date.now();
      if (nowTs >= cooldownUntil && cooldownTimer) {
        clearInterval(cooldownTimer);
        cooldownTimer = null;
      }
    }, 500);
  }

  /** Rebuild the visible groups from cache: enabled categories, in order, non-empty only. */
  function rebuildOnlineGroups() {
    onlineGroups = onlineCats
      .filter((c) => c.enabled)
      .map((c) => ({ name: c.name, items: onlineCache[c.query] ?? [] }))
      .filter((g) => g.items.length > 0);
  }

  /** Fetch enabled categories (only those uncached unless `force`). Sequential = gentle on the API. */
  async function loadEnabled(force: boolean, seed: number) {
    onlineLoading = true;
    onlineError = null;
    try {
      for (const cat of onlineCats.filter((c) => c.enabled)) {
        if (force || !onlineCache[cat.query]) {
          try {
            onlineCache[cat.query] = await searchOnline(cat.query, cat.light, perPage, seed);
          } catch (e) {
            onlineError = String(e);
          }
        }
      }
      rebuildOnlineGroups();
      onlineLoadedOnce = true;
    } finally {
      onlineLoading = false;
    }
  }

  /** Enter the Online tab: load once, lazily. Re-entering never refetches (no polling). */
  async function switchToOnline() {
    source = "online";
    if (!onlineLoadedOnce) await loadEnabled(false, 0);
  }

  /** Explicit Refresh: cooldown-gated, fresh random page, drops the cache. */
  async function refreshOnline() {
    if (cooldownLeft > 0 || onlineLoading) return;
    refreshSeed = Math.floor(Math.random() * 90000) + 1;
    onlineCache = {};
    await loadEnabled(true, refreshSeed);
    startCooldown();
  }

  async function toggleOnlineCategory(cat: OnlineCategory) {
    const next = !cat.enabled;
    try {
      await setOnlineCategory(cat.name, next);
      onlineCats = onlineCats.map((c) => (c.name === cat.name ? { ...c, enabled: next } : c));
      // Enabling a not-yet-cached category fetches just that one (a single request), not a reload.
      if (next && !onlineCache[cat.query]) {
        onlineLoading = true;
        try {
          onlineCache[cat.query] = await searchOnline(cat.query, cat.light, perPage, refreshSeed);
        } catch (e) {
          onlineError = String(e);
        } finally {
          onlineLoading = false;
        }
      }
      rebuildOnlineGroups();
    } catch (e) {
      onlineError = String(e);
    }
  }

  async function changePerPage(n: number) {
    try {
      perPage = await setOnlinePerPage(n);
    } catch (e) {
      onlineError = String(e);
    }
    // Apply now if the cooldown allows; otherwise it takes effect on the next Refresh.
    if (cooldownLeft === 0 && !onlineLoading) await refreshOnline();
  }

  // Click an online result: download, then drive the normal preview/select path (race-guarded).
  async function selectOnline(item: WallhavenResult, category: string) {
    if (previewing === item.url) return;
    const token = beginSelection();
    previewing = item.url;
    onlineError = null;
    try {
      const localPath = await downloadOnline(item.url, item.id, item.ext, category);
      if (!isCurrentSelection(token)) return; // a newer selection superseded this download
      await selectPath(localPath, token);
    } catch (e) {
      if (isCurrentSelection(token)) onlineError = String(e);
    } finally {
      if (isCurrentSelection(token)) previewing = null;
    }
  }

  // ── Local loading + selection ────────────────────────────────────────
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

  /** Select + preview a local path, ignoring the result if a newer selection has started. */
  async function selectPath(path: string, token: number) {
    selectedWallpaper.set(path);
    const palette = await previewWallpaper(path);
    if (isCurrentSelection(token)) previewPalette.set(palette);
  }

  async function handleSelect(path: string) {
    if (previewing === path) return;
    const token = beginSelection();
    previewing = path;
    try {
      await selectPath(path, token);
    } catch (e) {
      if (isCurrentSelection(token)) error = String(e);
    } finally {
      if (isCurrentSelection(token)) previewing = null;
    }
  }

  /** Open a native file picker and import the chosen images into the local library. */
  async function uploadWallpapers() {
    if (uploading) return;
    let selected: string | string[] | null;
    try {
      selected = await openDialog({
        multiple: true,
        title: "Add wallpapers to your library",
        filters: [{ name: "Images", extensions: ["jpg", "jpeg", "png", "webp"] }],
      });
    } catch (e) {
      error = String(e);
      return;
    }
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    if (paths.length === 0) return;
    uploading = true;
    error = null;
    try {
      const imported = await importWallpapers(paths);
      await load(filter); // refresh the local grid so new uploads appear
      if (imported.length > 0) await handleSelect(imported[0]); // preview the first upload
    } catch (e) {
      error = String(e);
    } finally {
      uploading = false;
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

  /** Human-readable source group for a wallpaper path (theme name, online category, uploads, …). */
  function groupOf(path: string): string {
    let m = path.match(/\/omarchy\/themes\/([^/]+)\/backgrounds\//);
    if (m) return titleCase(m[1]);
    m = path.match(/\/prism\/wallpapers\/([^/]+)\//);
    if (m) return m[1].toLowerCase() === "uploads" ? "My Uploads" : "Online · " + titleCase(m[1]);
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
      onclick={switchToOnline}
    >
      Online
    </button>
  </div>

  {#if source === "local"}
    <!-- Toolbar: category filter chips + Upload -->
    <div class="local-toolbar">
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
      <button
        class="upload-btn"
        onclick={uploadWallpapers}
        disabled={uploading}
        title="Add your own image files to the wallpaper library"
      >
        {uploading ? "Adding…" : "＋ Add wallpapers"}
      </button>
    </div>

    {#if error}
      <p class="error">{error}</p>
    {/if}
    {#if !loading && wallpapers.length === 0 && !error}
      <p class="empty">No wallpapers found. Add directories in the Settings tab.</p>
    {/if}

    <div
      class="groups"
      class:scrolling
      onscroll={onGridScroll}
      role="listbox"
      aria-label="Wallpapers"
      aria-busy={loading}
    >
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
                <img
                  class="thumb"
                  src={thumbSrc(wp)}
                  alt={basename(wp)}
                  loading="lazy"
                  decoding="async"
                />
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
      <div class="online-toolbar">
        <label class="count-control" title="How many wallpapers to load per category on refresh">
          <span>Per category</span>
          <select
            value={perPage}
            onchange={(e) => changePerPage(Number(e.currentTarget.value))}
            disabled={onlineLoading}
          >
            {#each PER_PAGE_OPTIONS as n}
              <option value={n}>{n}</option>
            {/each}
          </select>
        </label>
        <button
          class="refresh-btn"
          onclick={refreshOnline}
          disabled={onlineLoading || cooldownLeft > 0}
          title={cooldownLeft > 0
            ? `Rate-limit cooldown — available in ${cooldownLeft}s`
            : "Fetch a fresh set of wallpapers"}
        >
          {#if onlineLoading}Loading…{:else if cooldownLeft > 0}Refresh in {cooldownLeft}s{:else}↻ Refresh{/if}
        </button>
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
      <p class="online-hint">
        Browsing is on-demand — hit Refresh for a fresh set. Choose which categories to cycle through
        in the <strong>Rotation</strong> tab.
      </p>
    </div>

    {#if onlineError}
      <p class="error">{onlineError}</p>
    {/if}
    {#if !onlineLoading && onlineGroups.length === 0 && !onlineError}
      <p class="empty">Tick a category above to browse high-rated wallpapers.</p>
    {/if}

    <div
      class="groups"
      class:scrolling
      onscroll={onGridScroll}
      role="listbox"
      aria-label="Online wallpapers"
      aria-busy={onlineLoading}
    >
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
                <img class="thumb" src={item.thumb} alt={item.id} loading="lazy" decoding="async" />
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

  .online-toolbar {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .count-control {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 0.8rem;
    color: var(--text-muted);
  }

  .count-control select {
    padding: 5px 8px;
    font-size: 0.8rem;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .refresh-btn {
    margin-left: auto;
    flex-shrink: 0;
    font-size: 0.8rem;
    font-variant-numeric: tabular-nums;
    min-width: 110px;
  }

  .online-hint {
    margin: 0;
    font-size: 0.74rem;
    color: var(--text-faint);
    line-height: 1.45;
  }

  .online-hint strong {
    color: var(--text-muted);
    font-weight: 600;
  }

  /* ---- Local toolbar (chips + upload) ---- */
  .local-toolbar {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    flex-shrink: 0;
  }

  .local-toolbar .chip-bar {
    flex: 1;
  }

  .upload-btn {
    flex-shrink: 0;
    font-size: 0.8rem;
    font-weight: 550;
    background: var(--accent-soft);
    border-color: transparent;
    color: var(--accent);
    white-space: nowrap;
  }

  .upload-btn:hover:not(:disabled) {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--accent);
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

  /* Tight tiles: smaller thumbnails keep at least two per row instead of one giant column. */
  @media (max-width: 460px) {
    .grid {
      grid-template-columns: repeat(auto-fill, minmax(104px, 1fr));
    }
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
    /* Isolate each thumb's layout + paint so hovering/animating one doesn't repaint neighbors. */
    contain: layout paint;
  }

  .thumb-wrap:hover {
    transform: translateY(-2px);
    box-shadow: var(--shadow);
    z-index: 1;
  }

  /* During an active scroll, disable hit-testing so rows sliding under the cursor don't trigger a
     storm of :hover repaints (the webkitgtk fast-scroll stutter). Restored ~140ms after scroll. */
  .groups.scrolling .thumb-wrap {
    pointer-events: none;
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
