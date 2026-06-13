<script lang="ts">
  // StatusBar — capability badge, active wallpaper path, managed theme name (ARCHITECTURE §11).
  // Polls get_status on mount and subscribes to the status store.
  import { onMount } from "svelte";
  import { status } from "../lib/stores";
  import { getStatus } from "../lib/ipc";

  onMount(async () => {
    try {
      const s = await getStatus();
      status.set(s);
    } catch (e) {
      console.warn("StatusBar: get_status failed", e);
    }
  });

  // Capability pill color
  function capClass(cap: string): string {
    if (cap === "Full") return "cap-full";
    if (cap === "NoWallpaper") return "cap-warn";
    if (cap === "Degraded") return "cap-warn";
    return "cap-absent";
  }

  function capLabel(cap: string): string {
    if (cap === "Full") return "Full";
    if (cap === "NoWallpaper") return "No BG";
    if (cap === "Degraded") return "Degraded";
    return "Offline";
  }

  // Trim absolute wallpaper path to just the filename for display
  function basename(p: string | null): string {
    if (!p) return "—";
    const parts = p.split("/");
    return parts[parts.length - 1] ?? "—";
  }
</script>

<footer class="statusbar">
  {#if $status}
    <span class="pill {capClass($status.capability)}" title="Omarchy capability: {$status.capability}">
      {capLabel($status.capability)}
    </span>
    <span class="item theme" title="Managed theme: {$status.managed_theme}">
      theme: <strong>{$status.managed_theme}</strong>
    </span>
    <span class="item wallpaper" title={$status.active_wallpaper ?? "none"}>
      {basename($status.active_wallpaper)}
    </span>
  {:else}
    <span class="item muted">Loading…</span>
  {/if}
</footer>

<style>
  .statusbar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 5px 16px;
    background: var(--surface);
    border-top: 1px solid var(--border);
    font-size: 0.74rem;
    color: var(--text-muted);
    min-height: 30px;
    user-select: none;
    flex-shrink: 0;
  }

  .pill {
    display: inline-flex;
    align-items: center;
    padding: 2px 9px;
    border-radius: 999px;
    font-size: 0.68rem;
    font-weight: 600;
    border: 1px solid transparent;
  }

  .cap-full {
    background: var(--ok-soft);
    color: var(--ok);
  }

  .cap-warn {
    background: var(--warn-soft);
    color: var(--warn);
  }

  .cap-absent {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .item {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .item strong {
    color: var(--text);
    font-weight: 600;
  }

  .wallpaper {
    flex: 1;
    text-align: right;
    color: var(--text-faint);
    font-family: var(--mono);
    font-size: 0.7rem;
  }

  .muted {
    color: var(--text-faint);
    font-style: italic;
  }
</style>
