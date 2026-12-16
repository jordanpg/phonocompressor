// Shared by parity.mjs and smoke.mjs: the paths they read, the release CLI as the reference, and
// the comparison of its guesses with the packed engine's.

import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

export const ROOT = fileURLToPath(new URL("../../../", import.meta.url));
export const DATA = `${ROOT}data/generated/phono.bin`;
export const CLI = `${ROOT}target/release/phono`;
/** The throwaway app consumer.mjs installs the packed tarball into, outside the workspace. */
export const CONSUMER = `${ROOT}target/phonocompressor-consumer`;
/** Scores may differ in the last bits between native and wasm floating point. */
export const TOLERANCE = 1e-4;

/** Exits 2 with the fix when an input is missing. */
export function need(path, fix) {
  if (!existsSync(path)) {
    console.error(`${path} not found; ${fix}`);
    process.exit(2);
  }
}

/** Checks the inputs every test here needs: the data, the CLI and the installed tarball. */
export function needInputs() {
  need(DATA, "run `mise run data`");
  need(CLI, "run `cargo build --release -p phono-cli`");
  need(
    `${CONSUMER}/node_modules/phonocompressor/package.json`,
    "run `mise run //packages/phonocompressor:consumer`",
  );
}

/** The URL of a module of the installed tarball, resolved as the consumer app would. */
export function consumerResolve(specifier) {
  return pathToFileURL(createRequire(`${CONSUMER}/package.json`).resolve(specifier));
}

/** `phono compress --json` arguments for a phrase and `compress` options. */
function cliArgs(phrase, options) {
  const args = ["--data", DATA, "compress", phrase, "--json"];
  for (const [key, value] of Object.entries(options)) {
    if (key === "model") args.push("--model", value);
    else if (key === "budget") args.push("--max", String(value));
    else if (key === "count") args.push("--count", value);
    else if (key === "maxCodepoints") args.push("--max-codepoints", String(value));
    else if (key === "topN") args.push("--top", String(value));
    else if (key === "allowedScripts") args.push("--scripts", value.join(","));
    else throw new Error(`no CLI flag for option ${key}`);
  }
  return args;
}

/** The CLI's guesses for a phrase, and how long it took. */
export function runNative(phrase, options) {
  const t = performance.now();
  const out = spawnSync(CLI, cliArgs(phrase, options), { encoding: "utf8" });
  if (out.status !== 0) {
    throw new Error(`phono compress failed (${out.status}): ${out.stderr.trim()}`);
  }
  return { results: JSON.parse(out.stdout), secs: (performance.now() - t) / 1000 };
}

/**
 * Differences between two guess lists: the same text, Latin, phones, close-enough flag and lengths
 * in the same order, and scores within TOLERANCE. Also the largest score difference.
 */
export function compare(native, ours) {
  const problems = [];
  if (native.length === 0) {
    problems.push("no native results; pick a phrase the engine can compress");
  }
  if (native.length !== ours.length) {
    problems.push(`${native.length} native results vs ${ours.length} from the package`);
  }
  let maxDelta = 0;
  for (let i = 0; i < Math.min(native.length, ours.length); i++) {
    const [n, w] = [native[i], ours[i]];
    for (const key of ["text", "latin", "phones", "closeEnough", "graphemes", "codepoints"]) {
      if (n[key] !== w[key]) {
        const [a, b] = [JSON.stringify(n[key]), JSON.stringify(w[key])];
        problems.push(`#${i + 1} ${key}: native ${a}, package ${b}`);
      }
    }
    const delta = Math.abs(n.score - w.score);
    maxDelta = Math.max(maxDelta, delta);
    if (!(delta <= TOLERANCE)) {
      problems.push(`#${i + 1} score: native ${n.score}, package ${w.score}`);
    }
  }
  return { problems, maxDelta };
}
