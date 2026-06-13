<script lang="ts">
  // CategoryManager — manage wallpaper source dirs, categories, and tag/untag (ARCHITECTURE §11).
  // IPC: list_categories, add_category, remove_category, tag_wallpaper, untag_wallpaper,
  //      list_wallpapers (for the tag browser).

  import { onMount } from "svelte";
  import { categories } from "../lib/stores";
  import {
    listCategories,
    addCategory,
    removeCategory,
    tagWallpaper,
    untagWallpaper,
    listWallpapers,
  } from "../lib/ipc";
  import type { CategoryDto } from "../lib/types";

  // ─── local state ─────────────────────────────────────────────────────────────

  let cats = $state<CategoryDto[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);

  // New-category form
  let newCatName = $state("");
  let newCatDirs = $state("");            // comma- or newline-separated paths
  let addingCat = $state(false);

  // Selected category for tag/untag UI
  let selectedCat = $state<string | null>(null);

  // Wallpapers for the tag panel (all scanned + the selected category's current members)
  let allWallpapers = $state<string[]>([]);
  let tagPanelLoading = $state(false);
  let tagError = $state<string | null>(null);

  // Keep store in sync
  categories.subscribe((v) => {
    cats = v;
  });

  // ─── helpers ─────────────────────────────────────────────────────────────────

  function basename(p: string): string {
    return p.split("/").pop() ?? p;
  }

  function catByName(name: string): CategoryDto | undefined {
    return cats.find((c) => c.name === name);
  }

  function parsePaths(raw: string): string[] {
    return raw
      .split(/[\n,]+/)
      .map((s) => s.trim())
      .filter(Boolean);
  }

  // ─── data loading ─────────────────────────────────────────────────────────────

  async function refresh() {
    try {
      const list = await listCategories();
      categories.set(list);
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function openTagPanel(catName: string) {
    selectedCat = catName;
    tagPanelLoading = true;
    tagError = null;
    try {
      // All wallpapers across all dirs (no category filter)
      allWallpapers = await listWallpapers();
    } catch (e) {
      tagError = String(e);
    } finally {
      tagPanelLoading = false;
    }
  }

  onMount(() => {
    refresh();
  });

  // ─── actions ─────────────────────────────────────────────────────────────────

  async function handleAddCategory() {
    const name = newCatName.trim();
    if (!name) return;
    const paths = parsePaths(newCatDirs);
    addingCat = true;
    error = null;
    try {
      await addCategory(name, paths);
      newCatName = "";
      newCatDirs = "";
      await refresh();
    } catch (e) {
      error = String(e);
    } finally {
      addingCat = false;
    }
  }

  async function handleRemoveCategory(name: string) {
    if (!confirm(`Remove category "${name}"? Wallpaper files are not deleted.`)) return;
    error = null;
    try {
      await removeCategory(name);
      if (selectedCat === name) selectedCat = null;
      await refresh();
    } catch (e) {
      error = String(e);
    }
  }

  function isMember(path: string): boolean {
    const cat = catByName(selectedCat!);
    return cat?.paths.includes(path) ?? false;
  }

  async function toggleTag(path: string) {
    if (!selectedCat) return;
    tagError = null;
    try {
      if (isMember(path)) {
        await untagWallpaper(selectedCat, path);
      } else {
        await tagWallpaper(selectedCat, path);
      }
      await refresh();
    } catch (e) {
      tagError = String(e);
    }
  }
</script>

<section class="cat-manager panel">
  <!-- ─── section title ────────────────────────────────────────────────────── -->
  <header class="section-header">
    <h2 class="section-title">Categories</h2>
  </header>

  {#if error}
    <div class="error-banner" role="alert">{error}</div>
  {/if}

  <!-- ─── category list ───────────────────────────────────────────────────── -->
  {#if loading}
    <div class="loading">Loading…</div>
  {:else}
    <div class="cat-list">
      {#if cats.length === 0}
        <div class="empty-state">No categories yet. Create one below.</div>
      {:else}
        {#each cats as cat (cat.name)}
          <div
            class="cat-row frost"
            class:cat-row-selected={selectedCat === cat.name}
          >
            <button
              class="cat-name-btn"
              onclick={() => {
                if (selectedCat === cat.name) {
                  selectedCat = null;
                } else {
                  openTagPanel(cat.name);
                }
              }}
              title="Click to manage wallpapers in this category"
            >
              <span class="cat-name">{cat.name}</span>
              <span class="cat-count">{cat.count} wallpaper{cat.count !== 1 ? "s" : ""}</span>
            </button>

            <!-- Paths chips -->
            {#if cat.paths.length > 0}
              <div class="path-chips">
                {#each cat.paths as p}
                  <span class="path-chip" title={p}>{basename(p)}</span>
                {/each}
              </div>
            {/if}

            <button
              class="remove-btn"
              onclick={() => handleRemoveCategory(cat.name)}
              title="Remove category"
              aria-label="Remove {cat.name}"
            >
              ✕
            </button>
          </div>
        {/each}
      {/if}
    </div>
  {/if}

  <!-- ─── tag panel (inline when a cat is selected) ────────────────────────── -->
  {#if selectedCat !== null}
    {@const currentCat = catByName(selectedCat)}
    <div class="tag-panel frost">
      <header class="tag-panel-header">
        <h3 class="tag-title">
          Assign wallpapers &rarr; <em>{selectedCat}</em>
        </h3>
        <button class="close-btn" onclick={() => (selectedCat = null)} title="Close">✕</button>
      </header>

      {#if tagError}
        <div class="error-banner" role="alert">{tagError}</div>
      {/if}

      {#if tagPanelLoading}
        <div class="loading">Loading wallpapers…</div>
      {:else if allWallpapers.length === 0}
        <div class="empty-state">
          No wallpapers found. Add source directories by creating a category with paths.
        </div>
      {:else}
        <ul class="wallpaper-list">
          {#each allWallpapers as wp}
            {@const tagged = currentCat?.paths.includes(wp) ?? false}
            <li class="wp-row" class:wp-tagged={tagged}>
              <button
                class="wp-toggle {tagged ? 'wp-toggle-on' : 'wp-toggle-off'}"
                onclick={() => toggleTag(wp)}
                title={tagged ? "Remove from category" : "Add to category"}
                aria-pressed={tagged}
              >
                {tagged ? "✓" : "+"}
              </button>
              <span class="wp-name" title={wp}>{basename(wp)}</span>
              <span class="wp-dir" title={wp}>{wp.slice(0, wp.lastIndexOf("/")) || "/"}</span>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}

  <!-- ─── add category form ────────────────────────────────────────────────── -->
  <div class="add-form frost">
    <h3 class="form-title">New Category</h3>
    <div class="form-field">
      <label class="form-label" for="new-cat-name">Name</label>
      <input
        id="new-cat-name"
        class="text-input"
        type="text"
        placeholder="e.g. Nature"
        bind:value={newCatName}
        onkeydown={(e) => e.key === "Enter" && handleAddCategory()}
        disabled={addingCat}
      />
    </div>
    <div class="form-field">
      <label class="form-label" for="new-cat-dirs">Source paths</label>
      <textarea
        id="new-cat-dirs"
        class="text-input path-textarea"
        placeholder="One path per line (or comma-separated).&#10;E.g. /home/user/Wallpapers/Nature"
        bind:value={newCatDirs}
        disabled={addingCat}
        rows="3"
      ></textarea>
    </div>
    <div class="form-actions">
      <button
        class="primary-btn"
        onclick={handleAddCategory}
        disabled={addingCat || !newCatName.trim()}
      >
        {addingCat ? "Adding…" : "Add Category"}
      </button>
    </div>
  </div>
</section>

<style>
  .cat-manager {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  /* ── Section header ──────────────────────────────────────────────────────── */
  .section-header {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  /* ── Error / loading / empty ─────────────────────────────────────────────── */
  .error-banner {
    background: var(--danger-soft);
    border: 1px solid var(--danger);
    border-radius: var(--radius-sm);
    padding: 8px 12px;
    font-size: 0.85rem;
    color: var(--danger);
  }
  .loading {
    color: var(--text-faint);
    font-size: 0.9rem;
  }
  .empty-state {
    font-size: 0.85rem;
    color: var(--text-faint);
    padding: 8px 0;
  }

  /* ── Category list ───────────────────────────────────────────────────────── */
  .cat-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .cat-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    border-radius: var(--radius);
    padding: 12px 14px;
    transition: border-color 0.15s, box-shadow 0.15s;
  }
  .cat-row-selected {
    border-color: var(--accent) !important;
    box-shadow: 0 0 0 1px var(--accent);
  }

  .cat-name-btn {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 10px;
    background: transparent;
    border: none;
    padding: 0;
    text-align: left;
    cursor: pointer;
  }
  .cat-name-btn:hover {
    background: transparent;
    border-color: transparent;
  }
  .cat-name {
    font-weight: 600;
    font-size: 0.9rem;
    color: var(--text);
  }
  .cat-count {
    font-size: 0.78rem;
    color: var(--text-faint);
  }

  /* path chips */
  .path-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    flex: 2;
  }
  .path-chip {
    font-size: 0.72rem;
    font-family: var(--mono);
    background: var(--surface-3);
    border-radius: var(--radius-xs);
    padding: 2px 7px;
    color: var(--text-muted);
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .remove-btn {
    flex-shrink: 0;
    padding: 4px 9px;
    font-size: 0.8rem;
    border-radius: var(--radius-xs);
    background: transparent;
    border-color: transparent;
    color: var(--text-faint);
  }
  .remove-btn:hover {
    color: var(--danger);
    background: var(--danger-soft);
    border-color: transparent;
  }

  /* ── Tag panel ───────────────────────────────────────────────────────────── */
  .tag-panel {
    border-radius: var(--radius);
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-height: 340px;
    overflow: hidden;
  }
  .tag-panel-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .tag-title {
    margin: 0;
    font-size: 0.88rem;
    font-weight: 600;
    color: var(--text);
  }
  .tag-title em {
    color: var(--accent);
    font-style: normal;
  }
  .close-btn {
    background: transparent;
    border: none;
    padding: 2px 7px;
    font-size: 0.9rem;
    color: var(--text-faint);
    border-radius: var(--radius-xs);
  }
  .close-btn:hover {
    color: var(--text);
    background: var(--surface-3);
  }

  .wallpaper-list {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .wp-row {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 5px 7px;
    border-radius: var(--radius-xs);
    transition: background 0.1s;
  }
  .wp-row:hover {
    background: var(--surface-2);
  }
  .wp-tagged {
    background: var(--accent-softer);
  }

  .wp-toggle {
    flex-shrink: 0;
    width: 26px;
    height: 26px;
    padding: 0;
    border-radius: var(--radius-xs);
    font-size: 0.85rem;
    font-weight: 700;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .wp-toggle-on {
    background: var(--accent);
    border-color: transparent;
    color: var(--on-accent);
  }
  .wp-toggle-off {
    background: var(--surface-2);
    border-color: var(--border);
    color: var(--text-faint);
  }

  .wp-name {
    font-size: 0.84rem;
    color: var(--text);
    flex: 0 0 auto;
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .wp-dir {
    font-size: 0.72rem;
    font-family: var(--mono);
    color: var(--text-faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: 1;
  }

  /* ── Add-category form ───────────────────────────────────────────────────── */
  .add-form {
    border-radius: var(--radius);
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .form-title {
    margin: 0;
    font-size: 0.9rem;
    font-weight: 650;
    color: var(--text);
  }
  .form-field {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .form-label {
    font-size: 0.74rem;
    font-weight: 550;
    color: var(--text-muted);
  }
  .text-input {
    font: inherit;
    font-size: 0.88rem;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 8px 11px;
    color: var(--text);
    resize: vertical;
  }
  .text-input:focus {
    outline: none;
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-softer);
  }
  .text-input:disabled {
    opacity: 0.45;
  }
  .path-textarea {
    font-family: var(--mono);
    font-size: 0.8rem;
    line-height: 1.5;
  }

  .form-actions {
    display: flex;
    justify-content: flex-end;
  }
  .primary-btn {
    background: var(--accent);
    border-color: transparent;
    color: var(--on-accent);
    font-weight: 600;
    padding: 8px 18px;
  }
  .primary-btn:hover:not(:disabled) {
    background: var(--accent-hover);
    border-color: transparent;
  }
  .primary-btn:disabled {
    opacity: 0.4;
    pointer-events: none;
  }
</style>
