// Makes the throwaway consumer app the smoke test and parity run on: packs the package, writes
// target/phonocompressor-consumer/ (consumer/'s files and a package.json naming the tarball and
// Vite) and installs it with npm, outside the aube workspace, as a user of the package would.
// Needs a build first, and the network for Vite.
//
// Usage: node test/consumer.mjs (or `mise run //packages/phonocompressor:consumer`)

import { spawnSync } from "node:child_process";
import { cpSync, mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { CONSUMER } from "./cli.mjs";

// web/'s locked Vite, pinned exactly so a new Vite release can't change the result unnoticed.
const VITE = "8.4.0";

function run(cmd, args, opts = {}) {
  const r = spawnSync(cmd, args, { stdio: "inherit", ...opts });
  if (r.error) throw r.error;
  if (r.status !== 0) {
    console.error(`${cmd} ${args.join(" ")} failed (exit ${r.status})`);
    process.exit(1);
  }
  return r;
}

// A fresh app each time; node_modules stays, so npm only fetches Vite once.
mkdirSync(CONSUMER, { recursive: true });
for (const name of readdirSync(CONSUMER)) {
  if (name !== "node_modules") rmSync(join(CONSUMER, name), { recursive: true, force: true });
}
rmSync(join(CONSUMER, "node_modules", "phonocompressor"), { recursive: true, force: true });
cpSync(new URL("consumer/", import.meta.url), CONSUMER, { recursive: true });

const packed = run("aube", ["pack", "--json", "--pack-destination", CONSUMER], {
  stdio: ["ignore", "pipe", "inherit"],
  encoding: "utf8",
});
const tarball = basename(JSON.parse(packed.stdout)[0].filename);

const manifest = {
  name: "phonocompressor-consumer",
  private: true,
  type: "module",
  scripts: { dev: "vite", build: "vite build", preview: "vite preview" },
  dependencies: { phonocompressor: `file:./${tarball}` },
  devDependencies: { vite: VITE },
};
writeFileSync(join(CONSUMER, "package.json"), JSON.stringify(manifest, null, 2) + "\n");

run("npm", ["install", "--no-package-lock", "--no-audit", "--no-fund", "--loglevel=error"], {
  cwd: CONSUMER,
});
console.log(`${CONSUMER}: ${tarball} installed with Vite ${VITE}`);
