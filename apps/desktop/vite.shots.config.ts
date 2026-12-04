import { svelte } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

// Local UI preview build: the same Svelte components with
// hand-written fixture answers (`src/shots/`), emitted to
// `dist-shots/` and served from the host. Never the app bundle:
// `dist/` (what Tauri serves) is untouched by this config, and
// `dist-shots/` is git-ignored. Replaces the Tart Safari-preview
// legs — these states render on the host in milliseconds.
export default defineConfig({
  plugins: [svelte(), tailwindcss()],
  clearScreen: false,
  resolve: {
    alias: {
      $lib: fileURLToPath(new URL("./src/lib", import.meta.url)),
    },
  },
  build: {
    outDir: "dist-shots",
    emptyOutDir: true,
    target: "esnext",
    rollupOptions: {
      input: fileURLToPath(new URL("./shots.html", import.meta.url)),
    },
  },
});
