<script lang="ts">
  // RotationPanel — scheduled wallpaper rotation controls (ARCHITECTURE §11, §10).
  // IPC: get_rotation, set_rotation_interval (days), set_rotation_paused.
  // Shows: enable toggle, interval-days spinner, pause toggle, timer status + last/next tick.

  import { onMount } from "svelte";
  import { rotation } from "../lib/stores";
  import {
    getRotation,
    setRotationInterval,
    setRotationPaused,
    setRotationCategory,
    onlineSourceEnabled,
    setOnlineSource,
    listOnlineCategories,
    setOnlineCategory,
    listCategories,
  } from "../lib/ipc";
  import type { RotationDto, OnlineCategory, CategoryDto } from "../lib/types";

  // Local editable state
  let dto = $state<RotationDto | null>(null);
  let intervalInput = $state<number>(1);
  let saving = $state(false);
  let error = $state<string | null>(null);

  // Cycle-source state: which wallpapers "Next"/rotation pulls from.
  let onlineMode = $state(false);            // false = local dirs, true = online categories
  let onlineCats = $state<OnlineCategory[]>([]);
  let localCats = $state<CategoryDto[]>([]);
  let cycleError = $state<string | null>(null);

  let localFilter = $derived(dto?.category_filter ?? "");

  // Keep local state in sync with the store
  rotation.subscribe((v) => {
    if (v) {
      dto = v;
      intervalInput = v.interval_days;
    }
  });

  async function refresh() {
    try {
      const r = await getRotation();
      rotation.set(r);
    } catch (e) {
      error = String(e);
    }
  }

  onMount(async () => {
    await refresh();
    try {
      onlineMode = await onlineSourceEnabled();
      onlineCats = await listOnlineCategories();
      localCats = await listCategories();
    } catch (e) {
      cycleError = String(e);
    }
  });

  async function setSource(online: boolean) {
    try {
      await setOnlineSource(online);
      onlineMode = online;
    } catch (e) {
      cycleError = String(e);
    }
  }

  async function pickLocalCategory(name: string) {
    try {
      await setRotationCategory(name);
      await refresh();
    } catch (e) {
      cycleError = String(e);
    }
  }

  async function toggleCycleCategory(cat: OnlineCategory) {
    const next = !cat.enabled;
    try {
      await setOnlineCategory(cat.name, next);
      onlineCats = onlineCats.map((c) => (c.name === cat.name ? { ...c, enabled: next } : c));
    } catch (e) {
      cycleError = String(e);
    }
  }

  async function toggleEnabled() {
    if (!dto) return;
    saving = true;
    error = null;
    try {
      if (dto.enabled) {
        // Disable by setting interval to 0
        await setRotationInterval(0);
      } else {
        // Enable by restoring the current interval (min 1)
        await setRotationInterval(Math.max(1, intervalInput));
      }
      await refresh();
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }

  async function applyInterval() {
    if (!dto) return;
    const days = Math.max(1, Math.min(365, intervalInput));
    intervalInput = days;
    saving = true;
    error = null;
    try {
      await setRotationInterval(days);
      await refresh();
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }

  async function togglePaused() {
    if (!dto) return;
    saving = true;
    error = null;
    try {
      await setRotationPaused(!dto.paused);
      await refresh();
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }

  function formatDate(iso: string | null): string {
    if (!iso) return "never";
    try {
      return new Date(iso).toLocaleString(undefined, {
        dateStyle: "medium",
        timeStyle: "short",
      });
    } catch {
      return iso;
    }
  }

  function timerStatusLabel(r: RotationDto): string {
    if (!r.enabled) return "disabled";
    if (r.paused) return "paused";
    return "active";
  }

  function timerStatusClass(r: RotationDto): string {
    if (!r.enabled) return "badge-muted";
    if (r.paused) return "badge-warn";
    return "badge-ok";
  }
</script>

<section class="rotation-panel panel">
  <header class="section-header">
    <h2 class="section-title">Scheduled Rotation</h2>
    {#if dto}
      <span class="badge {timerStatusClass(dto)}">{timerStatusLabel(dto)}</span>
    {/if}
  </header>

  {#if error}
    <div class="error-banner" role="alert">{error}</div>
  {/if}
  {#if cycleError}
    <div class="error-banner" role="alert">{cycleError}</div>
  {/if}

  <!-- ── Cycle source: what "Next" / rotation pulls from ─────────────── -->
  <div class="cycle-source card">
    <div class="cs-head">
      <h3 class="cs-title">Cycle source</h3>
      <div class="seg" role="group" aria-label="Cycle source">
        <button class="seg-btn" class:active={!onlineMode} onclick={() => setSource(false)}>
          Local
        </button>
        <button class="seg-btn" class:active={onlineMode} onclick={() => setSource(true)}>
          Online
        </button>
      </div>
    </div>

    {#if onlineMode}
      <p class="cs-sub">Cycling picks a random wallpaper from these online categories:</p>
      <div class="chip-bar" role="group" aria-label="Online cycle categories">
        {#each onlineCats as cat (cat.name)}
          <button class="chip" class:active={cat.enabled} onclick={() => toggleCycleCategory(cat)}>
            {cat.enabled ? "✓ " : ""}{cat.name}
          </button>
        {/each}
      </div>
    {:else}
      <p class="cs-sub">Cycling draws from this local source:</p>
      <div class="chip-bar" role="group" aria-label="Local cycle category">
        <button class="chip" class:active={localFilter === ""} onclick={() => pickLocalCategory("")}>
          All wallpapers
        </button>
        {#each localCats as cat (cat.name)}
          <button
            class="chip"
            class:active={localFilter === cat.name}
            onclick={() => pickLocalCategory(cat.name)}
          >
            {cat.name}<span class="chip-count">{cat.count}</span>
          </button>
        {/each}
      </div>
    {/if}
  </div>

  {#if dto === null}
    <div class="loading">Loading…</div>
  {:else}
    <!-- Enable / disable row -->
    <div class="row">
      <label class="label" for="rotation-enabled">Auto-rotate wallpaper</label>
      <button
        id="rotation-enabled"
        class="toggle {dto.enabled ? 'toggle-on' : 'toggle-off'}"
        onclick={toggleEnabled}
        disabled={saving}
        aria-pressed={dto.enabled}
        title={dto.enabled ? "Click to disable rotation" : "Click to enable rotation"}
      >
        {dto.enabled ? "On" : "Off"}
      </button>
    </div>

    <!-- Interval row -->
    <div class="row" class:row-disabled={!dto.enabled}>
      <label class="label" for="rotation-interval">Rotate every</label>
      <div class="interval-control">
        <input
          id="rotation-interval"
          class="interval-input"
          type="number"
          min="1"
          max="365"
          bind:value={intervalInput}
          disabled={!dto.enabled || saving}
          onchange={applyInterval}
          onkeydown={(e) => e.key === "Enter" && applyInterval()}
        />
        <span class="unit-label">day{intervalInput !== 1 ? "s" : ""}</span>
        <button
          class="apply-btn"
          onclick={applyInterval}
          disabled={!dto.enabled || saving || intervalInput === dto.interval_days}
        >
          Apply
        </button>
      </div>
    </div>

    <!-- Pause / resume row — only shown when enabled -->
    {#if dto.enabled}
      <div class="row">
        <label class="label" for="rotation-paused">Timer</label>
        <button
          id="rotation-paused"
          class="toggle {dto.paused ? 'toggle-warn' : 'toggle-on'}"
          onclick={togglePaused}
          disabled={saving}
          aria-pressed={dto.paused}
        >
          {dto.paused ? "Resume" : "Pause"}
        </button>
      </div>
    {/if}

    <!-- Status info block -->
    <div class="info-block frost">
      <div class="info-row">
        <span class="info-label">systemd timer</span>
        <span class="info-value {timerStatusClass(dto)}">{timerStatusLabel(dto)}</span>
      </div>
      <div class="info-row">
        <span class="info-label">Last rotated</span>
        <span class="info-value">{formatDate(dto.last_rotated_at)}</span>
      </div>
      <div class="info-row">
        <span class="info-label">Next scheduled</span>
        <span class="info-value">{formatDate(dto.next_tick)}</span>
      </div>
    </div>

    <p class="hint">
      The timer fires daily; Prism checks whether the interval has elapsed before rotating.
      Use <code>prism rotate-tick</code> to trigger manually.
    </p>
  {/if}
</section>

<style>
  .rotation-panel {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .section-header {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  /* ── Cycle source card ───────────────────────────────────────────── */
  .cycle-source {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 11px;
  }
  .cs-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .cs-title {
    margin: 0;
    font-size: 0.9rem;
    font-weight: 650;
    color: var(--text);
  }
  .cs-sub {
    margin: 0;
    font-size: 0.78rem;
    color: var(--text-muted);
  }
  .seg {
    display: inline-flex;
    padding: 3px;
    gap: 2px;
    background: var(--surface-3);
    border-radius: var(--radius-sm);
  }
  .seg-btn {
    background: transparent;
    border: none;
    border-radius: var(--radius-xs);
    padding: 5px 16px;
    font-size: 0.8rem;
    font-weight: 550;
    color: var(--text-muted);
  }
  .seg-btn:hover:not(.active) {
    background: transparent;
    color: var(--text);
  }
  .seg-btn.active {
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow-sm);
  }

  .chip-bar {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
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
  }
  .chip.active .chip-count {
    background: var(--accent-softer);
    color: var(--accent);
  }

  /* Badge */
  .badge {
    font-size: 0.66rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    padding: 3px 9px;
    border-radius: 999px;
  }
  .badge-ok    { color: var(--ok); background: var(--ok-soft); }
  .badge-warn  { color: var(--warn); background: var(--warn-soft); }
  .badge-muted { color: var(--text-faint); background: var(--surface-3); }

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

  /* Rows */
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .row-disabled {
    opacity: 0.45;
    pointer-events: none;
  }

  .label {
    flex: 0 0 auto;
    width: 160px;
    font-size: 0.9rem;
    color: var(--text);
  }

  /* Toggle buttons */
  .toggle {
    padding: 6px 18px;
    border-radius: 999px;
    font-weight: 600;
    font-size: 0.82rem;
    min-width: 76px;
  }
  .toggle-on {
    background: var(--accent);
    border-color: transparent;
    color: var(--on-accent);
  }
  .toggle-off {
    background: var(--surface-2);
    border-color: var(--border);
    color: var(--text-muted);
  }
  .toggle-warn {
    background: var(--warn-soft);
    border-color: var(--warn);
    color: var(--warn);
  }

  /* Interval control */
  .interval-control {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .interval-input {
    width: 64px;
    padding: 7px 9px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    color: var(--text);
    font: inherit;
    font-size: 0.9rem;
    text-align: right;
  }
  .interval-input:focus {
    outline: none;
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-softer);
  }
  .interval-input:disabled {
    opacity: 0.45;
  }
  .unit-label {
    font-size: 0.85rem;
    color: var(--text-muted);
  }
  .apply-btn {
    padding: 6px 13px;
    font-size: 0.82rem;
  }
  .apply-btn:disabled {
    opacity: 0.4;
    pointer-events: none;
  }

  /* Info block */
  .info-block {
    border-radius: var(--radius);
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  .info-row {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 0.85rem;
  }
  .info-label {
    flex: 0 0 130px;
    color: var(--text-muted);
  }
  .info-value {
    color: var(--text);
    font-variant-numeric: tabular-nums;
  }
  .info-value.badge-ok,
  .info-value.badge-warn,
  .info-value.badge-muted {
    flex: 0 0 auto;
    padding: 2px 9px;
    border-radius: 999px;
    font-size: 0.7rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .hint {
    font-size: 0.78rem;
    color: var(--text-faint);
    margin: 0;
    line-height: 1.55;
  }
</style>
