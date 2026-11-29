import { fileURLToPath } from "node:url";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig, searchForWorkspaceRoot } from "vite";
import { phonoAssets } from "./vite/phono-assets.ts";

// The binding's wasm-bindgen package, imported as `phonocompressor` through tsconfig.app.json's
// `paths` (the one mapping: Vite reads it with `resolve.tsconfigPaths`).
const WASM_PKG = fileURLToPath(new URL("../target/wasm-pkg", import.meta.url));

export default defineConfig({
  // Relative asset URLs, so one build works at / and under the Pages sub-path /phonocompressor/.
  base: "./",
  plugins: [svelte(), phonoAssets()],
  resolve: { tsconfigPaths: true },
  // Module Workers, so the engine Worker can import the binding.
  worker: { format: "es" },
  server: {
    fs: { allow: [searchForWorkspaceRoot(process.cwd()), WASM_PKG] },
  },
});
