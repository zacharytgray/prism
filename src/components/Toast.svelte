<script lang="ts">
  // Toast — surfaces palette-applied success and apply-error failure events (ARCHITECTURE §11).
  // Listens to custom DOM events dispatched by main.ts and the previewPalette store.
  import { onMount, onDestroy } from "svelte";
  import { applyError } from "../lib/stores";

  interface Toast {
    id: number;
    kind: "success" | "error";
    message: string;
  }

  let toasts = $state<Toast[]>([]);
  let counter = 0;

  function push(kind: "success" | "error", message: string) {
    const id = ++counter;
    toasts = [...toasts, { id, kind, message }];
    setTimeout(() => {
      toasts = toasts.filter((t) => t.id !== id);
    }, kind === "error" ? 6000 : 3500);
  }

  // Unsubscriber
  let unsubError: () => void;

  onMount(() => {
    // apply-error: dispatched as a DOM CustomEvent by main.ts
    unsubError = applyError.subscribe((msg) => {
      if (msg) push("error", msg);
    });

    // A genuine theme apply (NOT a preview) — dispatched by main.ts on the backend
    // `palette-applied` event. Previewing a wallpaper must not show this toast.
    function handleApplied(e: Event) {
      push("success", (e as CustomEvent<string>).detail || "Theme applied");
    }
    function handleApplyError(e: Event) {
      const detail = (e as CustomEvent<string>).detail;
      applyError.set(detail);
    }
    window.addEventListener("prism:applied", handleApplied);
    window.addEventListener("prism:apply-error", handleApplyError);

    return () => {
      window.removeEventListener("prism:applied", handleApplied);
      window.removeEventListener("prism:apply-error", handleApplyError);
    };
  });

  onDestroy(() => {
    unsubError?.();
  });
</script>

<div class="toast-container" aria-live="polite">
  {#each toasts as t (t.id)}
    <div class="toast {t.kind}">
      <span class="icon">{t.kind === "success" ? "✓" : "✕"}</span>
      <span class="msg">{t.message}</span>
      <button class="dismiss" onclick={() => { toasts = toasts.filter((x) => x.id !== t.id); }}>×</button>
    </div>
  {/each}
</div>

<style>
  .toast-container {
    position: fixed;
    bottom: 36px;
    right: 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 9999;
    pointer-events: none;
  }

  .toast {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--text);
    font-size: 0.85rem;
    min-width: 220px;
    pointer-events: all;
    box-shadow: var(--shadow);
    animation: slide-in 0.2s ease-out;
  }

  .toast.success .icon {
    color: var(--ok);
  }

  .toast.error .icon {
    color: var(--danger);
  }

  .icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    font-size: 0.7rem;
    font-weight: 700;
    flex-shrink: 0;
  }

  .toast.success .icon {
    background: var(--ok-soft);
  }

  .toast.error .icon {
    background: var(--danger-soft);
  }

  .msg {
    flex: 1;
  }

  .dismiss {
    background: transparent;
    border: none;
    color: var(--text-faint);
    padding: 0 4px;
    cursor: pointer;
    font-size: 1rem;
    line-height: 1;
    border-radius: var(--radius-xs);
  }

  .dismiss:hover {
    color: var(--text);
    background: var(--surface-3);
  }

  @keyframes slide-in {
    from { opacity: 0; transform: translateX(20px); }
    to   { opacity: 1; transform: translateX(0); }
  }
</style>
