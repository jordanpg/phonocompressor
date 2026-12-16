import { createRequire } from "node:module";
import { dirname } from "node:path";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig, searchForWorkspaceRoot } from "vite";
import { BundledModules } from "./vite/npm-notices.ts";
import { phonoAssets } from "./vite/phono-assets.ts";

// The engine package (packages/phonocompressor, a workspace link). Its Worker fetches the .wasm
// next to it at run time, which `dev` serves from here only if it is allowed: Vite doesn't detect
// an aube workspace, so its default allow list is just web/.
const PACKAGE = dirname(createRequire(import.meta.url).resolve("phonocompressor/package.json"));

// What the build bundles, from the page and from its Worker, for the npm packages' notices.
const bundled = new BundledModules();

export default defineConfig({
  // Relative asset URLs, so one build works at / and under the Pages sub-path /phonocompressor/.
  base: "./",
  plugins: [svelte(), phonoAssets(bundled)],
  // Module Workers, so the engine Worker can import the binding. The main build's plugins don't
  // run on Worker bundles: this records what they bundle.
  worker: { format: "es", plugins: () => [bundled.workerPlugin()] },
  server: {
    fs: { allow: [searchForWorkspaceRoot(process.cwd()), PACKAGE] },
  },
});
