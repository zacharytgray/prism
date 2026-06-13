<script lang="ts">
  // Top bar: drag region + brand, theme mode toggle (Light/Dark/Auto), window controls.
  // X (close) and minimize both hide to tray — the daemon lives on via its SNI tray icon.
  import { hideWindow } from "../lib/ipc";
  import type { ThemeMode } from "../lib/theme";

  let { mode, setMode }: { mode: ThemeMode; setMode: (m: ThemeMode) => void } = $props();

  const MODES: { id: ThemeMode; label: string }[] = [
    { id: "light", label: "Light" },
    { id: "dark", label: "Dark" },
    { id: "auto", label: "Auto" },
  ];

  async function handleClose() {
    await hideWindow();
  }
</script>

<header class="titlebar" data-tauri-drag-region>
  <div class="brand" data-tauri-drag-region>
    <span class="logo" aria-hidden="true"></span>
    <span class="name">Prism</span>
  </div>

  <div class="spacer" data-tauri-drag-region></div>

  <div class="mode-toggle" role="group" aria-label="Theme mode">
    {#each MODES as m (m.id)}
      <button
        class="mode-btn"
        class:active={mode === m.id}
        onclick={() => setMode(m.id)}
        aria-pressed={mode === m.id}
      >
        {m.label}
      </button>
    {/each}
  </div>

  <div class="window-controls">
    <button class="ctrl" title="Minimize to tray" aria-label="Minimize" onclick={handleClose}>
      <svg viewBox="0 0 12 12" width="11" height="11" aria-hidden="true">
        <path d="M2.5 6h7" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      </svg>
    </button>
    <button class="ctrl close" title="Close to tray" aria-label="Close" onclick={handleClose}>
      <svg viewBox="0 0 12 12" width="11" height="11" aria-hidden="true">
        <path
          d="M3 3l6 6M9 3l-6 6"
          stroke="currentColor"
          stroke-width="1.4"
          stroke-linecap="round"
        />
      </svg>
    </button>
  </div>
</header>

<style>
  .titlebar {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 46px;
    padding: 0 10px 0 16px;
    background: var(--surface);
    border-bottom: 1px solid var(--border);
    user-select: none;
    flex-shrink: 0;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    flex-shrink: 0;
  }

  .logo {
    width: 16px;
    height: 16px;
    border-radius: 5px;
    /* A small spectrum mark — nods to "Prism" without the neon. */
    background: conic-gradient(
      from 210deg,
      var(--accent),
      #e9b3ff,
      #ffd29a,
      #9af0c9,
      var(--accent)
    );
    box-shadow: var(--shadow-sm);
  }

  .name {
    font-weight: 650;
    font-size: 0.95rem;
    letter-spacing: -0.01em;
    color: var(--text);
  }

  .spacer {
    flex: 1;
    align-self: stretch;
  }

  /* Segmented theme toggle */
  .mode-toggle {
    display: inline-flex;
    padding: 3px;
    gap: 2px;
    background: var(--surface-3);
    border-radius: var(--radius-sm);
    flex-shrink: 0;
  }

  .mode-btn {
    background: transparent;
    border: none;
    border-radius: var(--radius-xs);
    padding: 4px 12px;
    font-size: 0.78rem;
    font-weight: 550;
    color: var(--text-muted);
  }

  .mode-btn:hover:not(.active) {
    background: transparent;
    color: var(--text);
  }

  .mode-btn.active {
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow-sm);
  }

  .window-controls {
    display: flex;
    gap: 4px;
    flex-shrink: 0;
  }

  .ctrl {
    width: 28px;
    height: 28px;
    padding: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: transparent;
    border: none;
    border-radius: var(--radius-xs);
    color: var(--text-muted);
  }

  .ctrl:hover {
    background: var(--surface-3);
    color: var(--text);
  }

  .ctrl.close:hover {
    background: var(--danger-soft);
    color: var(--danger);
  }
</style>
