<script lang="ts">
  /**
   * LookFeelPanel — Look & Feel tab (ARCHITECTURE §11, MANIFEST frontend).
   *
   * Controls (all theme-scoped, written to managed hyprland.conf via set_looknfeel):
   *   - active_opacity, inactive_opacity  (0.50–1.00, step 0.01)
   *   - rounding                          (0–32 px)
   *   - blur_enabled toggle + blur_size (0–24) + blur_passes (1–8)
   *   - gaps_in, gaps_out                (0–48 px)
   *   - border_size                       (0–8 px)
   *   - shadow_enabled toggle
   *
   * IPC calls: get_looknfeel (on mount), set_looknfeel (Apply button).
   * set_global_looknfeel is surfaced via GlobalWarnDialog on explicit user request.
   *
   * Controls that modify ~/.config/hypr/looknfeel.conf (GLOBAL, cross-theme) are
   * distinct from the theme-scoped controls and require explicit confirmation.
   */

  import { onMount } from "svelte";
  import { getLookNFeel, setLookNFeel, setGlobalLookNFeel } from "../lib/ipc";
  import { looknfeel as looknfeelStore } from "../lib/stores";
  import type { LookAndFeelDto } from "../lib/types";
  import GlobalWarnDialog from "./GlobalWarnDialog.svelte";

  // --- local draft state ---
  let draft = $state<LookAndFeelDto>({
    rounding: 12,
    active_opacity: 0.92,
    inactive_opacity: 0.85,
    blur_enabled: true,
    blur_size: 8,
    blur_passes: 3,
    shadow_enabled: true,
    shadow_range: 16,
    gaps_in: 4,
    gaps_out: 8,
    border_size: 2,
  });

  let loading = $state(true);
  let saving = $state(false);
  let saveError = $state<string | null>(null);
  let saveOk = $state(false);

  // Global-write dialog state
  let showGlobalDialog = $state(false);
  let pendingGlobal = $state<LookAndFeelDto | null>(null);

  onMount(async () => {
    try {
      const remote = await getLookNFeel();
      draft = { ...remote };
      looknfeelStore.set(remote);
    } catch (e) {
      saveError = String(e);
    } finally {
      loading = false;
    }
  });

  async function applyThemeScoped() {
    saving = true;
    saveError = null;
    saveOk = false;
    try {
      await setLookNFeel({ ...draft });
      looknfeelStore.set({ ...draft });
      saveOk = true;
      setTimeout(() => (saveOk = false), 2200);
    } catch (e) {
      saveError = String(e);
    } finally {
      saving = false;
    }
  }

  function requestGlobalApply() {
    pendingGlobal = { ...draft };
    showGlobalDialog = true;
  }

  async function onGlobalConfirm() {
    if (!pendingGlobal) return;
    showGlobalDialog = false;
    saving = true;
    saveError = null;
    saveOk = false;
    try {
      await setGlobalLookNFeel(pendingGlobal, true);
      saveOk = true;
      setTimeout(() => (saveOk = false), 2200);
    } catch (e) {
      saveError = String(e);
    } finally {
      saving = false;
      pendingGlobal = null;
    }
  }

  function onGlobalCancel() {
    showGlobalDialog = false;
    pendingGlobal = null;
  }

  /** Format a float to 2 decimal places, trimming trailing zeros. */
  function fmt(v: number): string {
    return v.toFixed(2).replace(/\.?0+$/, "") || "0";
  }
</script>

{#if loading}
  <section class="panel loading">
    <span class="muted">Loading…</span>
  </section>
{:else}
  <section class="panel">
    <h2 class="section-title">Look &amp; Feel</h2>
    <p class="section-sub">
      These settings are <strong>theme-scoped</strong> — they write into the managed Prism theme's
      <code>hyprland.conf</code> and are fully reversible by switching themes.
    </p>

    <!-- ── OPACITY ─────────────────────────────────────────────── -->
    <fieldset class="group">
      <legend>Opacity</legend>

      <div class="row">
        <label for="active-opacity">Active window</label>
        <input
          id="active-opacity"
          type="range"
          min="0.50"
          max="1.00"
          step="0.01"
          bind:value={draft.active_opacity}
        />
        <output class="readout">{fmt(draft.active_opacity)}</output>
      </div>

      <div class="row">
        <label for="inactive-opacity">Inactive window</label>
        <input
          id="inactive-opacity"
          type="range"
          min="0.50"
          max="1.00"
          step="0.01"
          bind:value={draft.inactive_opacity}
        />
        <output class="readout">{fmt(draft.inactive_opacity)}</output>
      </div>
    </fieldset>

    <!-- ── ROUNDING ───────────────────────────────────────────── -->
    <fieldset class="group">
      <legend>Corners</legend>

      <div class="row">
        <label for="rounding">Rounding</label>
        <input
          id="rounding"
          type="range"
          min="0"
          max="32"
          step="1"
          bind:value={draft.rounding}
        />
        <output class="readout">{draft.rounding} px</output>
      </div>
    </fieldset>

    <!-- ── BLUR ───────────────────────────────────────────────── -->
    <fieldset class="group">
      <legend>
        <span>Blur</span>
        <label class="toggle-label" title="Enable/disable compositor blur">
          <input type="checkbox" bind:checked={draft.blur_enabled} />
          <span class="toggle-track" aria-hidden="true"></span>
        </label>
      </legend>

      <div class="row" class:disabled={!draft.blur_enabled}>
        <label for="blur-size">Size</label>
        <input
          id="blur-size"
          type="range"
          min="0"
          max="24"
          step="1"
          bind:value={draft.blur_size}
          disabled={!draft.blur_enabled}
        />
        <output class="readout">{draft.blur_size}</output>
      </div>

      <div class="row" class:disabled={!draft.blur_enabled}>
        <label for="blur-passes">Passes</label>
        <input
          id="blur-passes"
          type="range"
          min="1"
          max="8"
          step="1"
          bind:value={draft.blur_passes}
          disabled={!draft.blur_enabled}
        />
        <output class="readout">{draft.blur_passes}</output>
      </div>
    </fieldset>

    <!-- ── GAPS ───────────────────────────────────────────────── -->
    <fieldset class="group">
      <legend>Gaps</legend>

      <div class="row">
        <label for="gaps-in">Inner</label>
        <input
          id="gaps-in"
          type="range"
          min="0"
          max="48"
          step="1"
          bind:value={draft.gaps_in}
        />
        <output class="readout">{draft.gaps_in} px</output>
      </div>

      <div class="row">
        <label for="gaps-out">Outer</label>
        <input
          id="gaps-out"
          type="range"
          min="0"
          max="48"
          step="1"
          bind:value={draft.gaps_out}
        />
        <output class="readout">{draft.gaps_out} px</output>
      </div>
    </fieldset>

    <!-- ── BORDER ─────────────────────────────────────────────── -->
    <fieldset class="group">
      <legend>Border</legend>

      <div class="row">
        <label for="border-size">Thickness</label>
        <input
          id="border-size"
          type="range"
          min="0"
          max="8"
          step="1"
          bind:value={draft.border_size}
        />
        <output class="readout">{draft.border_size} px</output>
      </div>
    </fieldset>

    <!-- ── SHADOWS ────────────────────────────────────────────── -->
    <fieldset class="group">
      <legend>
        <span>Shadows</span>
        <label class="toggle-label" title="Enable/disable window shadows">
          <input type="checkbox" bind:checked={draft.shadow_enabled} />
          <span class="toggle-track" aria-hidden="true"></span>
        </label>
      </legend>

      <div class="row" class:disabled={!draft.shadow_enabled}>
        <label for="shadow-range">Size</label>
        <input
          id="shadow-range"
          type="range"
          min="0"
          max="40"
          step="1"
          bind:value={draft.shadow_range}
          disabled={!draft.shadow_enabled}
        />
        <output class="readout">{draft.shadow_range} px</output>
      </div>
    </fieldset>

    <!-- ── ACTIONS ────────────────────────────────────────────── -->
    {#if saveError}
      <p class="error-msg" role="alert">{saveError}</p>
    {/if}

    <div class="actions">
      <button
        class="btn-primary"
        onclick={applyThemeScoped}
        disabled={saving}
      >
        {saving ? "Applying…" : saveOk ? "Applied ✓" : "Apply to Theme"}
      </button>

      <div class="global-action">
        <button
          class="btn-global"
          onclick={requestGlobalApply}
          disabled={saving}
          title="Write these settings to ~/.config/hypr/looknfeel.conf — affects ALL themes (persistent)"
        >
          Apply Globally…
        </button>
        <span class="global-badge" aria-label="Writes outside-theme config">GLOBAL</span>
      </div>
    </div>

    <p class="hint">
      <strong>Apply to Theme</strong> writes <code>~/.config/omarchy/themes/prism/hyprland.conf</code>
      — reversible by switching themes.<br />
      <strong>Apply Globally</strong>
      <span class="global-badge small" aria-hidden="true">GLOBAL</span>
      writes <code>~/.config/hypr/looknfeel.conf</code> — persists across <em>all</em> themes and
      requires confirmation.
    </p>
  </section>
{/if}

{#if showGlobalDialog && pendingGlobal}
  <GlobalWarnDialog
    params={pendingGlobal}
    onconfirm={onGlobalConfirm}
    oncancel={onGlobalCancel}
  />
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .panel.loading {
    justify-content: center;
    align-items: center;
    height: 100%;
  }

  .muted {
    color: var(--text-faint);
    font-size: 0.9rem;
  }

  .section-sub strong {
    color: var(--text);
  }

  /* ── Fieldset / Group (card) ────────────────────────────────── */
  fieldset.group {
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 14px 16px 14px;
    margin: 0;
    background: var(--surface);
    box-shadow: var(--shadow-sm);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  legend {
    padding: 0 6px;
    font-size: 0.78rem;
    font-weight: 650;
    color: var(--text);
    display: flex;
    align-items: center;
    gap: 10px;
  }

  /* ── Slider rows ─────────────────────────────────────────────── */
  .row {
    display: grid;
    grid-template-columns: 130px 1fr 52px;
    align-items: center;
    gap: 12px;
  }

  .row.disabled {
    opacity: 0.4;
    pointer-events: none;
  }

  label {
    font-size: 0.85rem;
    color: var(--text);
    user-select: none;
  }

  .readout {
    font-size: 0.8rem;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
    text-align: right;
    user-select: none;
  }

  /* ── Toggle (checkbox → custom pill) ────────────────────────── */
  .toggle-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    user-select: none;
  }

  .toggle-label input[type="checkbox"] {
    position: absolute;
    opacity: 0;
    width: 0;
    height: 0;
  }

  .toggle-track {
    display: block;
    width: 34px;
    height: 19px;
    border-radius: 999px;
    background: var(--surface-3);
    border: 1px solid var(--border);
    position: relative;
    transition: background 0.2s, border-color 0.2s;
  }

  .toggle-track::after {
    content: "";
    position: absolute;
    top: 2px;
    left: 2px;
    width: 13px;
    height: 13px;
    border-radius: 50%;
    background: var(--text-faint);
    transition: transform 0.2s, background 0.2s;
  }

  .toggle-label input:checked + .toggle-track {
    background: var(--accent);
    border-color: transparent;
  }

  .toggle-label input:checked + .toggle-track::after {
    transform: translateX(15px);
    background: var(--on-accent);
  }

  .toggle-label input:focus-visible + .toggle-track {
    box-shadow: 0 0 0 3px var(--accent-border);
  }

  /* ── Actions ─────────────────────────────────────────────────── */
  .actions {
    display: flex;
    gap: 10px;
    align-items: center;
    flex-wrap: wrap;
  }

  .btn-primary {
    background: var(--accent);
    border: 1px solid transparent;
    color: var(--on-accent);
    font-weight: 600;
    font-size: 0.88rem;
    padding: 9px 18px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    white-space: nowrap;
  }

  .btn-primary:hover:not(:disabled) {
    background: var(--accent-hover);
    border-color: transparent;
  }

  .btn-primary:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .global-action {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .btn-global {
    background: transparent;
    border: 1px solid var(--border);
    color: var(--text-muted);
    font-size: 0.85rem;
    padding: 8px 14px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    white-space: nowrap;
  }

  .btn-global:hover:not(:disabled) {
    border-color: var(--warn);
    background: var(--warn-soft);
    color: var(--text);
  }

  .btn-global:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }

  /* GLOBAL warning badge */
  .global-badge {
    display: inline-block;
    font-size: 0.6rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--warn);
    background: var(--warn-soft);
    border-radius: var(--radius-xs);
    padding: 2px 6px;
    vertical-align: middle;
    user-select: none;
  }

  .global-badge.small {
    font-size: 0.55rem;
  }

  /* ── Error / hint ────────────────────────────────────────────── */
  .error-msg {
    margin: 0;
    font-size: 0.82rem;
    color: var(--danger);
    background: var(--danger-soft);
    border: 1px solid var(--danger);
    border-radius: var(--radius-xs);
    padding: 7px 10px;
  }

  .hint {
    margin: 0;
    font-size: 0.78rem;
    color: var(--text-faint);
    line-height: 1.6;
  }

  .hint strong {
    color: var(--text-muted);
  }
</style>
