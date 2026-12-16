// Fails unless package.json's version equals the Cargo workspace version (Cargo.toml,
// [workspace.package]): the package ships the engine crates' build, so it takes their version.
// DATA_FORMAT, the data file format, is separate and comes from the binding (gen.mjs).
//
// Usage: node scripts/check-version.mjs (or `mise run //packages/phonocompressor:version`)

import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");

const pkg = JSON.parse(read("../package.json")).version;
const section = /^\[workspace\.package\]\n([\s\S]*?)(?=^\[|(?![\s\S]))/m.exec(
  read("../../../Cargo.toml"),
);
const cargo = section && /^version\s*=\s*"([^"]+)"/m.exec(section[1])?.[1];
if (!cargo) throw new Error("no version in Cargo.toml's [workspace.package]");
if (pkg !== cargo) {
  console.error(`package.json version ${pkg} != Cargo workspace version ${cargo} (Cargo.toml)`);
  process.exit(1);
}
console.log(`version ${pkg} (the Cargo workspace's)`);
