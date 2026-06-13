<script lang="ts">
  /**
   * GlobalWarnDialog — confirmation dialog for writes that go outside the managed theme.
   *
   * Used by LookFeelPanel (set_global_looknfeel) and potentially by walker-frost install.
   * Renders as a modal overlay. Fires `onconfirm` or `oncancel` callback props.
   *
   * Props:
   *   params     — the LookAndFeelDto to be written globally (display-only; caller owns the call)
   *   onconfirm  — called when the user confirms
   *   oncancel   — called when the user dismisses
   *
   * Pressing Escape fires oncancel. Clicking the backdrop fires oncancel.
   * The confirm button is intentionally NOT the default-focused element.
   */

  import { onMount, onDestroy } from "svelte";
  import type { LookAndFeelDto } from "../lib/types";

  interface Props {
    params: LookAndFeelDto;
    onconfirm: () => void;
    oncancel: () => void;
  }

  let { params, onconfirm, oncancel }: Props = $props();

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      oncancel();
    }
  }

  // Focus cancel button on open (safe default — confirm must be deliberate)
  let cancelBtn = $state<HTMLButtonElement | null>(null);

  onMount(() => {
    document.addEventListener("keydown", handleKeydown);
    cancelBtn?.focus();
  });

  onDestroy(() => {
    document.removeEventListener("keydown", handleKeydown);
  });

  /** Human-readable summary of what will be written globally. */
  const changeLines = $derived([
    `rounding: ${params.rounding} px`,
    `active opacity: ${params.active_opacity.toFixed(2)}`,
    `inactive opacity: ${params.inactive_opacity.toFixed(2)}`,
    `blur: ${params.blur_enabled ? `on (size ${params.blur_size}, passes ${params.blur_passes})` : "off"}`,
    `gaps: inner ${params.gaps_in} px / outer ${params.gaps_out} px`,
    `border size: ${params.border_size} px`,
    `shadows: ${params.shadow_enabled ? "on" : "off"}`,
  ]);
</script>

<!-- Backdrop — click outside to cancel -->
<div
  class="overlay"
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget) oncancel();
  }}
>
  <dialog class="dialog" open aria-modal="true" aria-labelledby="global-warn-title">
    <!-- Header -->
    <header class="dialog-header">
      <span class="warn-icon" aria-hidden="true">⚠</span>
      <h3 id="global-warn-title" class="dialog-title">Write Global Look &amp; Feel?</h3>
      <span class="global-badge" aria-label="Persistent global change">GLOBAL</span>
    </header>

    <!-- Body -->
    <div class="dialog-body">
      <p class="lead">
        This will write to
        <code>~/.config/hypr/looknfeel.conf</code>,
        which affects <strong>all Omarchy themes</strong> — not just Prism's managed theme.
      </p>

      <p class="lead">
        This change is <strong>outside the managed theme scope</strong> and will persist even when
        you switch to a different theme.
      </p>

      <details class="change-summary">
        <summary>Values to write</summary>
        <ul>
          {#each changeLines as line}
            <li><code>{line}</code></li>
          {/each}
        </ul>
      </details>

      <p class="disclaimer">
        To undo this later, use
        <code>prism undo</code> (restores the managed theme only) or manually restore
        <code>~/.config/hypr/looknfeel.conf</code> from a backup.
      </p>
    </div>

    <!-- Footer -->
    <footer class="dialog-footer">
      <button bind:this={cancelBtn} class="btn-cancel" onclick={oncancel}>
        Cancel
      </button>
      <button class="btn-confirm" onclick={onconfirm}>
        Yes, write globally
      </button>
    </footer>
  </dialog>
</div>

<style>
  /* ── Overlay ─────────────────────────────────────────────────── */
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 9000;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(0, 0, 0, 0.5);
  }

  /* ── Dialog box ──────────────────────────────────────────────── */
  .dialog {
    border: 1px solid var(--border);
    padding: 0;
    background: var(--surface);
    color: var(--text);
    border-radius: var(--radius);
    box-shadow: var(--shadow);
    width: min(460px, 90vw);
    max-height: 85vh;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
  }

  /* ── Header ──────────────────────────────────────────────────── */
  .dialog-header {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 16px 20px 13px;
    border-bottom: 1px solid var(--border);
  }

  .warn-icon {
    font-size: 1.2rem;
    color: var(--warn);
    line-height: 1;
    flex-shrink: 0;
  }

  .dialog-title {
    margin: 0;
    font-size: 0.96rem;
    font-weight: 650;
    color: var(--text);
    flex: 1;
  }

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
    user-select: none;
    flex-shrink: 0;
  }

  /* ── Body ────────────────────────────────────────────────────── */
  .dialog-body {
    padding: 16px 20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .lead {
    margin: 0;
    font-size: 0.87rem;
    color: var(--text-muted);
    line-height: 1.55;
  }

  .lead strong {
    color: var(--text);
  }

  .change-summary {
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 9px 12px;
    font-size: 0.82rem;
  }

  .change-summary summary {
    cursor: pointer;
    color: var(--text);
    font-weight: 600;
    user-select: none;
    padding: 2px 0;
  }

  .change-summary ul {
    margin: 9px 0 2px;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-muted);
  }

  .disclaimer {
    margin: 0;
    font-size: 0.78rem;
    color: var(--text-faint);
    line-height: 1.5;
  }

  /* ── Footer ──────────────────────────────────────────────────── */
  .dialog-footer {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    padding: 13px 20px 16px;
    border-top: 1px solid var(--border);
  }

  .btn-cancel {
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--text-muted);
    font-size: 0.87rem;
    padding: 8px 16px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .btn-cancel:hover {
    border-color: var(--border-strong);
    background: var(--surface-3);
    color: var(--text);
  }

  .btn-confirm {
    background: var(--warn);
    border: 1px solid transparent;
    color: #1a1206;
    font-size: 0.87rem;
    font-weight: 600;
    padding: 8px 16px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .btn-confirm:hover {
    filter: brightness(1.08);
  }
</style>
