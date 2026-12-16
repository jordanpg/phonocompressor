// Packs the package as it would be published and checks the tarball: its files must equal those
// expected from src/ and gen/, then publint (strict) and Are the Types Wrong? must pass on it.
// Needs a build first.
//
// Usage: node scripts/pack.mjs (or `mise run //packages/phonocompressor:pack`)

import { spawnSync } from "node:child_process";
import { mkdtempSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("..", import.meta.url));

// Files under ROOT/dir, as package-relative paths with forward slashes.
function list(dir) {
  return readdirSync(join(ROOT, dir), { recursive: true, withFileTypes: true })
    .filter((e) => e.isFile())
    .map((e) => relative(ROOT, join(e.parentPath, e.name)).split(sep).join("/"));
}

// The tarball's files, worked out from the inputs rather than listed by hand. tsc turns each
// src/X.ts into dist/X.js and dist/X.d.ts with their maps, and src/ ships for the maps. build.mjs
// copies gen/, which holds exactly what gen.mjs stages, into dist/. npm adds the rest.
function expectedFiles() {
  const fromSrc = list("src").flatMap((f) => {
    if (!f.endsWith(".ts") || f.endsWith(".d.ts")) return [f];
    const out = f.replace(/^src\//, "dist/").replace(/\.ts$/, "");
    return [f, `${out}.js`, `${out}.js.map`, `${out}.d.ts`, `${out}.d.ts.map`];
  });
  const fromGen = list("gen").map((f) => f.replace(/^gen\//, "dist/"));
  return ["LICENSE", "README.md", "package.json", ...fromSrc, ...fromGen].sort();
}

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

  const expected = expectedFiles();
  const missing = expected.filter((f) => !files.includes(f));
  const extra = files.filter((f) => !expected.includes(f));
  if (missing.length || extra.length) {
    for (const f of missing) console.error(`missing from the tarball: ${f}`);
    for (const f of extra) console.error(`not expected in the tarball: ${f}`);
    throw new CheckFailed("the tarball's files differ from those expected from src/ and gen/");
  }
  console.log(`${tarball}: ${files.length} files, as expected from src/ and gen/`);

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
