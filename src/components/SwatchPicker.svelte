<script lang="ts">
  /**
   * SwatchPicker — single color swatch + native color input + optional lock toggle.
   *
   * Props:
   *   label       - display label (e.g. "bg", "accent", "color0")
   *   value       - current hex color (#rrggbb)
   *   lockable    - whether a lock toggle is shown (only bg/fg/accent are lockable)
   *   locked      - whether this swatch is currently locked (bindable)
   *   disabled    - grey out, no interaction
   *   onchange    - called with the new hex string when the user picks a color
   *   onlock      - called with the new locked boolean when toggled
   */
  import { normalizeHex } from "../lib/color";

  let {
    label = "",
    value = "#000000",
    lockable = false,
    locked = $bindable(false),
    disabled = false,
    onchange,
    onlock,
  }: {
    label?: string;
    value: string;
    lockable?: boolean;
    locked?: boolean;
    disabled?: boolean;
    onchange?: (hex: string) => void;
    onlock?: (locked: boolean) => void;
  } = $props();

  let inputRef: HTMLInputElement | undefined = $state();

  function handleColorInput(e: Event) {
    const raw = (e.target as HTMLInputElement).value;
    const hex = normalizeHex(raw);
    onchange?.(hex);
  }

  function handleLockToggle() {
    locked = !locked;
    onlock?.(locked);
  }

  function openPicker() {
    if (!disabled) {
      inputRef?.click();
    }
  }
</script>

<div class="swatch-picker" class:locked class:disabled>
  <!-- Swatch rectangle — clicking opens the color picker -->
  <button
    class="swatch"
    style="background: {value};"
    title="{label}: {value}"
    onclick={openPicker}
    {disabled}
    aria-label="Pick color for {label}"
  ></button>

  <!-- Hidden native color input — owned by the swatch button click -->
  <input
    bind:this={inputRef}
    type="color"
    class="color-input"
    value={value.slice(0, 7)}
    oninput={handleColorInput}
    tabindex="-1"
    aria-hidden="true"
    {disabled}
  />

  <!-- Label -->
  {#if label}
    <span class="swatch-label">{label}</span>
  {/if}

  <!-- Lock toggle (only for bg/fg/accent) -->
  {#if lockable}
    <button
      class="lock-btn"
      class:active={locked}
      title={locked ? "Unlock (re-derive from wallpaper)" : "Lock (pin this color)"}
      onclick={handleLockToggle}
      {disabled}
      aria-label="{locked ? 'Unlock' : 'Lock'} {label}"
    >
      {#if locked}
        <svg viewBox="0 0 16 16" width="12" height="12" fill="currentColor" aria-hidden="true">
          <path d="M11 7H5V5a3 3 0 0 1 6 0zm1 0V5a4 4 0 0 0-8 0v2H3v7h10V7zM8 9a1 1 0 0 1 1 1v1a1 1 0 0 1-2 0v-1a1 1 0 0 1 1-1z"/>
        </svg>
      {:else}
        <svg viewBox="0 0 16 16" width="12" height="12" fill="currentColor" aria-hidden="true">
          <path d="M11 7V5a3 3 0 0 0-6 0v2h1V5a2 2 0 0 1 4 0v2zm1 0H3v7h10V7zM8 9a1 1 0 0 1 1 1v1a1 1 0 0 1-2 0v-1a1 1 0 0 1 1-1z"/>
        </svg>
      {/if}
    </button>
  {/if}
</div>

<style>
  .swatch-picker {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    position: relative;
  }

  .swatch {
    width: 34px;
    height: 34px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border);
    box-shadow: var(--shadow-sm);
    cursor: pointer;
    padding: 0;
    transition: transform 0.1s ease, box-shadow 0.14s ease;
    flex-shrink: 0;
  }

  .swatch:hover:not(:disabled) {
    transform: scale(1.08);
  }

  .swatch:disabled {
    cursor: not-allowed;
    opacity: 0.45;
  }

  .locked .swatch {
    box-shadow: 0 0 0 2px var(--surface), 0 0 0 4px var(--accent);
  }

  .color-input {
    position: absolute;
    width: 0;
    height: 0;
    opacity: 0;
    pointer-events: none;
    border: none;
    padding: 0;
  }

  .swatch-label {
    font-size: 10px;
    color: var(--text-muted);
    white-space: nowrap;
    max-width: 40px;
    overflow: hidden;
    text-overflow: ellipsis;
    text-align: center;
  }

  .lock-btn {
    width: 20px;
    height: 20px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border);
    padding: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--surface);
    color: var(--text-muted);
    cursor: pointer;
    transition: border-color 0.15s, color 0.15s, background 0.15s;
  }

  .lock-btn:hover:not(:disabled) {
    border-color: var(--border-strong);
    color: var(--text);
  }

  .lock-btn.active {
    border-color: transparent;
    color: var(--accent);
    background: var(--accent-soft);
  }

  .disabled {
    pointer-events: none;
    opacity: 0.4;
  }
</style>
