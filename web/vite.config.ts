import { fileURLToPath } from "node:url";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig, searchForWorkspaceRoot } from "vite";
import { BundledModules } from "./vite/npm-notices.ts";
import { phonoAssets } from "./vite/phono-assets.ts";

// The binding's wasm-bindgen package, imported as `phonocompressor` through tsconfig.app.json's
// `paths` (the one mapping: Vite reads it with `resolve.tsconfigPaths`).
const WASM_PKG = fileURLToPath(new URL("../target/wasm-pkg", import.meta.url));

// What the build bundles, from the page and from its Worker, for the npm packages' notices.
const bundled = new BundledModules();

export default defineConfig({
  // Relative asset URLs, so one build works at / and under the Pages sub-path /phonocompressor/.
  base: "./",
  plugins: [svelte(), phonoAssets(bundled)],
  resolve: { tsconfigPaths: true },
  // Module Workers, so the engine Worker can import the binding. The main build's plugins don't
  // run on Worker bundles: this records what they bundle.
  worker: { format: "es", plugins: () => [bundled.workerPlugin()] },
  server: {
    fs: { allow: [searchForWorkspaceRoot(process.cwd()), WASM_PKG] },
  },
});
