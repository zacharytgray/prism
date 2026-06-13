// Mount the Svelte app shell and register backend event listeners (ARCHITECTURE §11).

import "./app.css";
import { mount } from "svelte";
import { listen } from "@tauri-apps/api/event";

import App from "./App.svelte";
import type { PaletteDto } from "./lib/types";
import { previewPalette, status } from "./lib/stores";
import { getStatus } from "./lib/ipc";

const target = document.getElementById("app");
if (!target) {
  throw new Error("missing #app mount target");
}

const app = mount(App, { target });

// Backend emits `palette-applied` on every successful apply.
// Update the preview palette store and refresh the status store.
void listen<PaletteDto>("palette-applied", (event) => {
  previewPalette.set(event.payload);
  // Refresh status so the chrome recolors + StatusBar / capability badge stays current.
  void getStatus().then((s) => status.set(s));
  // Signal a genuine apply (Toast listens for this — previewing must NOT trigger it).
  window.dispatchEvent(new CustomEvent("prism:applied", { detail: "Theme applied" }));
});

// Backend emits `apply-error` on a failed apply.
// The Toast component listens to a writable error store (set here).
void listen<string>("apply-error", (event) => {
  console.error("apply-error:", event.payload);
  // Dispatch a custom DOM event that Toast.svelte picks up.
  window.dispatchEvent(new CustomEvent("prism:apply-error", { detail: event.payload }));
});

export default app;
