<script lang="ts">
  // Root shell: top bar + left sidebar nav + content router + status bar.
  // The chrome dogfoods the *applied* Prism palette: an effect feeds `status.palette` and the
  // user's light/dark/auto choice into `applyTheme`, which writes the CSS theme tokens.
  import { onMount } from "svelte";
  import TitleBar from "./components/TitleBar.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import WallpaperBrowser from "./components/WallpaperBrowser.svelte";
  import WallpaperPreview from "./components/WallpaperPreview.svelte";
  import PaletteEditor from "./components/PaletteEditor.svelte";
  import LookFeelPanel from "./components/LookFeelPanel.svelte";
  import CategoryManager from "./components/CategoryManager.svelte";
  import RotationPanel from "./components/RotationPanel.svelte";
  import StatusBar from "./components/StatusBar.svelte";
  import Toast from "./components/Toast.svelte";
  import { status } from "./lib/stores";
  import { applyTheme, loadMode, saveMode, type ThemeMode } from "./lib/theme";
  import type { Section } from "./lib/types";

  let section = $state<Section>("wallpaper");

  let mode = $state<ThemeMode>(loadMode());

  // Recolor the chrome whenever the applied palette or the mode changes.
  $effect(() => {
    applyTheme(mode, $status?.palette ?? null);
  });

  function setMode(m: ThemeMode) {
    mode = m;
    saveMode(m);
  }

  // When on Auto with no applied palette yet, track the OS light/dark preference live.
  onMount(() => {
    const mq = window.matchMedia?.("(prefers-color-scheme: light)");
    const onChange = () => {
      if (mode === "auto" && !$status?.palette) applyTheme(mode, null);
    };
    mq?.addEventListener?.("change", onChange);
    return () => mq?.removeEventListener?.("change", onChange);
  });

  const TITLES: Record<Section, string> = {
    wallpaper: "Wallpaper",
    colors: "Colors",
    looknfeel: "Look & Feel",
    rotation: "Rotation",
    sources: "Sources",
  };
</script>

<div class="shell">
  <TitleBar {mode} {setMode} />

  <div class="workspace">
    <Sidebar bind:section />

    <main class="content" aria-label={TITLES[section]}>
      {#if section === "wallpaper"}
        <div class="wallpaper-grid">
          <WallpaperBrowser />
          <aside class="wallpaper-side">
            <WallpaperPreview />
          </aside>
        </div>
      {:else if section === "colors"}
        <div class="centered">
          <PaletteEditor />
        </div>
      {:else if section === "looknfeel"}
        <div class="centered">
          <LookFeelPanel />
        </div>
      {:else if section === "rotation"}
        <div class="centered">
          <RotationPanel />
        </div>
      {:else}
        <div class="centered">
          <CategoryManager />
        </div>
      {/if}
    </main>
  </div>

  <StatusBar />
  <Toast />
</div>

<style>
  .shell {
    display: flex;
    flex-direction: column;
    height: 100vh;
    width: 100vw;
    overflow: hidden;
    background: var(--bg);
  }

  .workspace {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: var(--sidebar-w) 1fr;
  }

  .content {
    min-width: 0;
    min-height: 0;
    overflow: auto;
    padding: var(--content-pad);
  }

  /* Wallpaper section: browser + preview rail. The rail is fluid (shrinks before it
     collapses) so the split survives a range of tile widths instead of snapping. */
  .wallpaper-grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) clamp(264px, 30%, 340px);
    gap: clamp(12px, 1.6vw, 18px);
    height: 100%;
    min-height: 0;
  }

  .wallpaper-side {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    min-height: 0;
    overflow: auto;
  }

  /* Single-panel sections get a comfortable reading width */
  .centered {
    max-width: 720px;
    margin: 0 auto;
  }

  /* Too narrow to keep the rail beside the grid: stack with the preview on top (so it
     stays visible) and let the browser fill the rest with its own internal scroll. */
  @media (max-width: 720px) {
    .wallpaper-grid {
      grid-template-columns: 1fr;
      grid-template-rows: auto minmax(0, 1fr);
    }

    .wallpaper-side {
      order: -1;
      overflow: visible;
    }
  }
</style>
