<script lang="ts">
  /**
   * PaletteEditor — Colors tab panel (ARCHITECTURE §11, MANIFEST frontend).
   *
   * Shows:
   *  - All 16 ANSI colors (color0–color15) + anchor (bg/fg/accent) + derived extras.
   *  - Lock toggles on bg/fg/accent: pinned values are sent as manual overrides to the backend.
   *  - Contrast/readability indicator: fg/bg ≥ 4.5:1 (WCAG AA) and accent/bg ≥ 3.0:1.
   *  - "Re-derive" button: pushes current locked overrides to override_palette_keys.
   *  - "Apply Theme" button: calls apply_theme() to write managed theme via full pipeline.
   *
   * IPC commands called:
   *   override_palette_keys  — rederive from clusters with user overrides/locks
   *   apply_theme            — write managed theme via full apply pipeline
   */
  import SwatchPicker from "./SwatchPicker.svelte";
  import { onMount } from "svelte";
  import { overridePaletteKeys, getColorLocks, applyWallpaper } from "../lib/ipc";
  import { previewPalette, selectedWallpaper } from "../lib/stores";
  import { contrastRatio } from "../lib/color";
  import type { PaletteDto } from "../lib/types";

  // Local color-lock state: colors.toml key -> "#rrggbb". These are the manual overrides.
  // Hydrated from persisted config on mount so the lock toggles reflect what's actually pinned —
  // and, paired with the backend's authoritative-replace, so unlocking a swatch truly clears it.
  let locks = $state<Record<string, string>>({});

  onMount(async () => {
    try {
      locks = await getColorLocks();
    } catch {
      /* non-fatal: fall back to an empty lock set */
    }
  });
  let deriving = $state(false);
  let applying = $state(false);
  let lastError = $state<string | null>(null);
  let applySuccess = $state<string | null>(null);

  // Read palette from store reactively.
  let palette = $derived($previewPalette);

  // ANSI ramp slot descriptors.
  const RAMP_SLOTS: { key: keyof PaletteDto; label: string }[] = [
    { key: "color0",  label: "0" },
    { key: "color1",  label: "1" },
    { key: "color2",  label: "2" },
    { key: "color3",  label: "3" },
    { key: "color4",  label: "4" },
    { key: "color5",  label: "5" },
    { key: "color6",  label: "6" },
    { key: "color7",  label: "7" },
    { key: "color8",  label: "8" },
    { key: "color9",  label: "9" },
    { key: "color10", label: "10" },
    { key: "color11", label: "11" },
    { key: "color12", label: "12" },
    { key: "color13", label: "13" },
    { key: "color14", label: "14" },
    { key: "color15", label: "15" },
  ];

  // Named primary swatches that support locking.
  const NAMED_SLOTS: { key: keyof PaletteDto; label: string }[] = [
    { key: "background",          label: "bg" },
    { key: "foreground",          label: "fg" },
    { key: "accent",              label: "accent" },
    { key: "cursor",              label: "cursor" },
    { key: "selection_background", label: "sel-bg" },
    { key: "selection_foreground", label: "sel-fg" },
    { key: "active_border_color",  label: "border" },
    { key: "active_tab_background", label: "tab-bg" },
  ];

  // Lockable keys (only bg/fg/accent re-derive the ANSI ramp when overridden).
  const LOCKABLE = new Set(["background", "foreground", "accent"]);

  function getVal(key: keyof PaletteDto): string {
    if (!palette) return "#000000";
    return (palette[key] as string) ?? "#000000";
  }

  /** User changed a color picker — stage override and immediately re-derive preview. */
  async function handleChange(key: keyof PaletteDto, hex: string) {
    locks = { ...locks, [key]: hex };
    await pushOverrides();
  }

  /** Lock toggled: pin current value (lock=true) or remove override (lock=false). */
  async function handleLock(key: keyof PaletteDto, nowLocked: boolean) {
    if (nowLocked) {
      const current = getVal(key);
      locks = { ...locks, [key]: current };
    } else {
      const next = { ...locks };
      delete next[key as string];
      locks = next;
    }
    await pushOverrides();
  }

  /**
   * Re-derive: sends current locks as overrides to the backend palette engine.
   * The engine re-derives the full ramp from cached clusters with these pinned anchors.
   * IPC: override_palette_keys(overrides: Record<string, string>) -> PaletteDto
   */
  async function pushOverrides() {
    if (deriving) return;
    deriving = true;
    lastError = null;
    try {
      const dto = await overridePaletteKeys(locks);
      previewPalette.set(dto);
    } catch (e) {
      lastError = String(e);
    } finally {
      deriving = false;
    }
  }

  /**
   * Apply: re-extract + apply the selected wallpaper by path. Manual color tweaks are persisted
   * to config locks by `override_palette_keys`, so the fresh extract reproduces the tuned palette.
   * Applying by explicit path (not shared daemon preview state) avoids the wrong-wallpaper race.
   * IPC: apply_wallpaper(path, dry_run) -> PaletteDto
   */
  async function handleApply() {
    const path = $selectedWallpaper;
    if (applying || !palette || !path) return;
    applying = true;
    lastError = null;
    applySuccess = null;
    try {
      await applyWallpaper(path, false);
      applySuccess = "Theme applied.";
      setTimeout(() => { applySuccess = null; }, 3000);
    } catch (e) {
      lastError = String(e);
    } finally {
      applying = false;
    }
  }

  // Derived contrast ratios (display only — enforcement happens in backend).
  let fgBgRatio = $derived(
    palette ? contrastRatio(palette.foreground, palette.background) : null
  );
  let fgBgOk = $derived(fgBgRatio !== null ? fgBgRatio >= 4.5 : null);
  let accentBgRatio = $derived(
    palette ? contrastRatio(palette.accent, palette.background) : null
  );
  let accentBgOk = $derived(accentBgRatio !== null ? accentBgRatio >= 3.0 : null);

  let busy = $derived(deriving || applying);
</script>

<section class="palette-editor frost">
  <header class="pe-header">
    <span class="pe-title">Extracted Palette</span>
    {#if palette}
      <span class="contrast-badges">
        <span class="badge" class:ok={fgBgOk} class:warn={!fgBgOk} title="fg/bg contrast (needs ≥4.5)">
          fg/bg {fgBgRatio?.toFixed(1)}:1
        </span>
        <span class="badge" class:ok={accentBgOk} class:warn={!accentBgOk} title="accent/bg contrast (needs ≥3.0)">
          accent {accentBgRatio?.toFixed(1)}:1
        </span>
        {#if !palette.contrast_ok}
          <span class="badge warn" title="Contrast may not meet WCAG minimums">⚠ contrast</span>
        {/if}
      </span>
    {/if}
    {#if busy}
      <span class="pe-busy">applying…</span>
    {/if}
  </header>

  {#if !palette}
    <div class="pe-empty">Select a wallpaper to extract its palette.</div>
  {:else}
    <!-- Named primary swatches -->
    <div class="named-swatches">
      {#each NAMED_SLOTS as slot (slot.key)}
        <SwatchPicker
          label={slot.label}
          value={getVal(slot.key)}
          lockable={LOCKABLE.has(slot.key)}
          locked={slot.key in locks}
          disabled={busy}
          onchange={(hex) => handleChange(slot.key, hex)}
          onlock={(v) => handleLock(slot.key, v)}
        />
      {/each}
    </div>

    <!-- ANSI ramp: 8 normal + 8 bright, shown as two rows of compact swatches -->
    <div class="ramp-section">
      <span class="ramp-label">ANSI ramp</span>
      <div class="ramp-row">
        {#each RAMP_SLOTS.slice(0, 8) as slot (slot.key)}
          <SwatchPicker
            label={slot.label}
            value={getVal(slot.key)}
            lockable={false}
            locked={slot.key in locks}
            disabled={busy}
            onchange={(hex) => handleChange(slot.key, hex)}
          />
        {/each}
      </div>
      <div class="ramp-row">
        {#each RAMP_SLOTS.slice(8) as slot (slot.key)}
          <SwatchPicker
            label={slot.label}
            value={getVal(slot.key)}
            lockable={false}
            locked={slot.key in locks}
            disabled={busy}
            onchange={(hex) => handleChange(slot.key, hex)}
          />
        {/each}
      </div>
    </div>

    <!-- Actions: Re-derive (with current locks) + Apply Theme -->
    <div class="pe-actions">
      <button
        class="btn-rederive"
        onclick={pushOverrides}
        disabled={busy || !palette}
        title="Re-derive ramp from clusters using current locked overrides"
      >
        {deriving ? "Deriving…" : "Re-derive"}
      </button>
      <button
        class="btn-apply"
        onclick={handleApply}
        disabled={busy || !palette}
        title="Apply current palette to the Omarchy managed theme"
      >
        {applying ? "Applying…" : "Apply Theme"}
      </button>
    </div>

    {#if lastError}
      <div class="pe-error" role="alert">{lastError}</div>
    {/if}
    {#if applySuccess}
      <div class="pe-success" role="status">{applySuccess}</div>
    {/if}
  {/if}
</section>

<style>
  .palette-editor {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }

  .pe-header {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .pe-title {
    font-size: 1rem;
    font-weight: 650;
    color: var(--text);
    flex-shrink: 0;
  }

  .pe-busy {
    font-size: 0.72rem;
    color: var(--accent);
    animation: pulse 1s ease-in-out infinite;
  }

  @keyframes pulse {
    0%, 100% { opacity: 1; }
    50%       { opacity: 0.4; }
  }

  .contrast-badges {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    margin-left: auto;
  }

  .badge {
    font-size: 0.66rem;
    font-weight: 600;
    padding: 3px 8px;
    border-radius: 999px;
    background: var(--surface-3);
    color: var(--text-muted);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .badge.ok {
    background: var(--ok-soft);
    color: var(--ok);
  }

  .badge.warn {
    background: var(--warn-soft);
    color: var(--warn);
  }

  .pe-empty {
    font-size: 0.85rem;
    color: var(--text-faint);
    text-align: center;
    padding: 28px 0;
  }

  .named-swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    padding: 14px;
    background: var(--surface-2);
    border-radius: var(--radius-sm);
  }

  .ramp-section {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .ramp-label {
    font-size: 0.7rem;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: var(--text-muted);
  }

  .ramp-row {
    display: flex;
    gap: 6px;
    flex-wrap: nowrap;
    overflow-x: auto;
    padding-bottom: 2px;
  }

  /* Compact ramp swatches: just the color block, no label space */
  .ramp-row :global(.swatch-picker) {
    flex-shrink: 0;
  }

  .pe-error {
    font-size: 0.78rem;
    color: var(--danger);
    padding: 7px 10px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--danger);
    background: var(--danger-soft);
  }

  /* ── Action buttons ── */
  .pe-actions {
    display: flex;
    gap: 8px;
    margin-top: 2px;
  }

  .btn-rederive,
  .btn-apply {
    flex: 1;
    padding: 9px 12px;
    font-size: 0.85rem;
    font-weight: 600;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .btn-rederive {
    background: var(--surface-2);
    color: var(--text);
    border: 1px solid var(--border);
  }

  .btn-rederive:hover:not(:disabled) {
    background: var(--surface-3);
    border-color: var(--border-strong);
  }

  .btn-apply {
    background: var(--accent);
    color: var(--on-accent);
    border: 1px solid transparent;
  }

  .btn-apply:hover:not(:disabled) {
    background: var(--accent-hover);
    border-color: transparent;
  }

  .btn-rederive:disabled,
  .btn-apply:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }

  .pe-success {
    font-size: 0.78rem;
    color: var(--ok);
    padding: 7px 10px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--ok);
    background: var(--ok-soft);
  }
</style>
