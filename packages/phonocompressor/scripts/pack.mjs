// Packs the package as it would be published and checks the tarball: its file list must equal
// EXPECTED, then publint (strict) and Are the Types Wrong? must pass on it. Needs a build first.
//
// Usage: node scripts/pack.mjs (or `mise run //packages/phonocompressor:pack`)

import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// Every file the tarball may hold. dist/ is tsc's output plus the files gen.mjs stages; a new
// source file or a new staged file means a new line here.
const EXPECTED = [
  "LICENSE",
  "README.md",
  "package.json",
  ...["binding", "client", "index", "protocol", "worker"].flatMap((m) => [
    `dist/${m}.d.ts`,
    `dist/${m}.d.ts.map`,
    `dist/${m}.js`,
    `dist/${m}.js.map`,
    `src/${m}.ts`,
  ]),
  "dist/data-format.d.ts",
  "dist/data-format.js",
  "dist/phono_wasm.d.ts",
  "dist/phono_wasm.js",
  "dist/phono_wasm_bg.wasm",
  "dist/third-party-notices.html",
].sort();

class CheckFailed extends Error {}

function run(cmd, args, opts = {}) {
  const r = spawnSync(cmd, args, { stdio: "inherit", ...opts });
  if (r.error) throw r.error;
  if (r.status !== 0) throw new CheckFailed(`${cmd} failed (exit ${r.status})`);
  return r;
}

const dir = mkdtempSync(join(tmpdir(), "phonocompressor-pack-"));
try {
  const packed = run("aube", ["pack", "--json", "--pack-destination", dir], {
    stdio: ["ignore", "pipe", "inherit"],
    encoding: "utf8",
  });
  const [result] = JSON.parse(packed.stdout);
  const tarball = result.filename;
  const files = result.files.map((f) => f.path).sort();

  const missing = EXPECTED.filter((f) => !files.includes(f));
  const extra = files.filter((f) => !EXPECTED.includes(f));
  if (missing.length || extra.length) {
    for (const f of missing) console.error(`missing from the tarball: ${f}`);
    for (const f of extra) console.error(`not expected in the tarball: ${f}`);
    throw new CheckFailed(
      "the tarball's files differ (update EXPECTED in scripts/pack.mjs if intended)",
    );
  }
  console.log(`${tarball}: ${files.length} files, as expected`);

  run("publint", [tarball, "--strict"]);
  // ESM only, so CommonJS resolution is out of scope (esm-only profile). The notices export is a
  // plain HTML file for copy steps, not a module, so attw has nothing to resolve there.
  run("attw", [
    tarball,
    "--profile",
    "esm-only",
    "--exclude-entrypoints",
    "./third-party-notices.html",
    "--format",
    "table-flipped",
  ]);
} catch (e) {
  if (!(e instanceof CheckFailed)) throw e;
  console.error(e.message);
  process.exitCode = 1;
} finally {
  rmSync(dir, { recursive: true, force: true });
}
