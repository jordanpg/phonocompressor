// Builds dist/ from scratch: tsc compiles src/ (ESM, .d.ts, source maps), then the staged files in
// gen/ (the binding, its notices, data-format.js) are copied next to the output, where src/'s
// `./phono_wasm.js` and `./data-format.js` imports find them. Run gen.mjs first.
//
// Usage: node scripts/build.mjs (or `mise run //packages/phonocompressor:build`, which runs gen)

import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, readdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const PKG = fileURLToPath(new URL("../", import.meta.url));
const GEN = join(PKG, "gen");
const DIST = join(PKG, "dist");

if (!existsSync(join(GEN, "data-format.js"))) {
  throw new Error(`${GEN} is not staged; run \`node scripts/gen.mjs\` first`);
}

rmSync(DIST, { recursive: true, force: true });
// `aube run` puts node_modules/.bin on PATH.
const tsc = spawnSync("tsc", ["-p", "tsconfig.json"], { cwd: PKG, stdio: "inherit" });
if (tsc.error) throw tsc.error;
if (tsc.status !== 0) process.exit(tsc.status ?? 1);

for (const file of readdirSync(GEN)) copyFileSync(join(GEN, file), join(DIST, file));
console.log(`dist/: ${readdirSync(DIST).length} files`);
