<script lang="ts">
  // Left navigation rail. Top-level sections; the active one is highlighted with the live accent.
  // A capability dot at the foot mirrors the Omarchy environment health from the status store.
  import { status } from "../lib/stores";
  import type { Section } from "../lib/types";

  let { section = $bindable() }: { section: Section } = $props();

  type Item = { id: Section; label: string; icon: string };

  // 24×24 stroke icons (currentColor).
  const ITEMS: Item[] = [
    {
      id: "wallpaper",
      label: "Wallpaper",
      icon: "M3 5.5A1.5 1.5 0 0 1 4.5 4h15A1.5 1.5 0 0 1 21 5.5v13A1.5 1.5 0 0 1 19.5 20h-15A1.5 1.5 0 0 1 3 18.5zM3 16l5-4 4 3 4-5 5 5M9 9.5a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0Z",
    },
    {
      id: "colors",
      label: "Colors",
      icon: "M12 3c4.97 0 9 3.58 9 8 0 2.5-2 4-4 4h-1.5a1.5 1.5 0 0 0-1 2.6c.4.4.5 1 .2 1.5-.3.5-.9.8-1.7.8-5 0-9-3.58-9-8s4.03-8 9-8ZM7.5 12a1 1 0 1 0 0-2 1 1 0 0 0 0 2Zm2.5-3.5a1 1 0 1 0 0-2 1 1 0 0 0 0 2Zm4 0a1 1 0 1 0 0-2 1 1 0 0 0 0 2Z",
    },
    {
      id: "looknfeel",
      label: "Look & Feel",
      icon: "M4 7h10M18 7h2M4 12h2M10 12h10M4 17h7M15 17h5M14 5v4M6 10v4M11 15v4",
    },
    {
      id: "rotation",
      label: "Rotation",
      icon: "M20 12a8 8 0 1 1-2.34-5.66M20 4v3.5h-3.5",
    },
    {
      id: "sources",
      label: "Sources",
      icon: "M3 6.5A1.5 1.5 0 0 1 4.5 5h4l2 2.2h8.5A1.5 1.5 0 0 1 20.5 8.7V17.5A1.5 1.5 0 0 1 19 19H4.5A1.5 1.5 0 0 1 3 17.5z",
    },
  ];

  function capInfo(cap: string | undefined): { cls: string; label: string } {
    switch (cap) {
      case "Full":
        return { cls: "ok", label: "Omarchy ready" };
      case "NoWallpaper":
        return { cls: "warn", label: "No wallpaper set" };
      case "Degraded":
        return { cls: "warn", label: "Degraded" };
      case undefined:
        return { cls: "muted", label: "Connecting…" };
      default:
        return { cls: "danger", label: "Omarchy offline" };
    }
  }

  let cap = $derived(capInfo($status?.capability));
</script>

<nav class="sidebar" aria-label="Sections">
  <ul class="nav">
    {#each ITEMS as item (item.id)}
      <li>
        <button
          class="nav-item"
          class:active={section === item.id}
          onclick={() => (section = item.id)}
          title={item.label}
          aria-current={section === item.id ? "page" : undefined}
        >
          <svg
            class="nav-icon"
            viewBox="0 0 24 24"
            width="18"
            height="18"
            fill="none"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
          >
            <path d={item.icon} />
          </svg>
          <span class="nav-label">{item.label}</span>
        </button>
      </li>
    {/each}
  </ul>

  <div class="cap" title={cap.label}>
    <span class="cap-dot {cap.cls}" aria-hidden="true"></span>
    <span class="cap-label">{cap.label}</span>
  </div>
</nav>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border-right: 1px solid var(--border);
    padding: 12px 10px;
    min-height: 0;
  }

  .nav {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
  }

  .nav-item {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 9px 11px;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    color: var(--text-muted);
    font-size: 0.875rem;
    font-weight: 530;
    text-align: left;
  }

  .nav-item:hover:not(.active) {
    background: var(--surface-3);
    border-color: transparent;
    color: var(--text);
  }

  .nav-item.active {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .nav-icon {
    flex-shrink: 0;
    opacity: 0.9;
  }

  .nav-item.active .nav-icon {
    opacity: 1;
  }

  .nav-label {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Capability indicator */
  .cap {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 11px;
    margin-top: 8px;
    border-top: 1px solid var(--border);
    font-size: 0.74rem;
    color: var(--text-faint);
  }

  .cap-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--text-faint);
  }

  .cap-dot.ok {
    background: var(--ok);
    box-shadow: 0 0 0 3px var(--ok-soft);
  }
  .cap-dot.warn {
    background: var(--warn);
    box-shadow: 0 0 0 3px var(--warn-soft);
  }
  .cap-dot.danger {
    background: var(--danger);
    box-shadow: 0 0 0 3px var(--danger-soft);
  }
  .cap-dot.muted {
    background: var(--text-faint);
  }

  .cap-label {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Icon-only rail: matches the --sidebar-w step-down in app.css. Labels are dropped
     and icons centered so the nav stays usable when Hyprland tiles Prism narrow.
     The button title="" attributes keep each item discoverable on hover. */
  @media (max-width: 760px) {
    .sidebar {
      padding: 12px 6px;
    }

    .nav-item {
      justify-content: center;
      gap: 0;
      padding: 9px 0;
    }

    .nav-label {
      display: none;
    }

    .cap {
      justify-content: center;
      gap: 0;
      padding: 8px 0;
    }

    .cap-label {
      display: none;
    }
  }
</style>
