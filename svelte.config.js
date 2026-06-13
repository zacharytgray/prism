import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";

export default {
  // Enable TypeScript + PostCSS preprocessing inside .svelte files.
  preprocess: vitePreprocess(),
};
