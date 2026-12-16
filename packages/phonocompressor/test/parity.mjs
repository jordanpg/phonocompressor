// Check that the packed binding returns the same guesses as `phono compress --json`.
//
// For every case in cases.json, runs the release CLI and `phonocompressor/binding` from the
// tarball installed in the consumer app (under Node, with initSync) on the same phrase and
// options, then compares the results (cli.mjs's compare). Exits 1 on any difference, 2 if an input
// is missing.
//
// Usage: mise run //packages/phonocompressor:parity (packs, installs and builds the CLI first), or
//   node test/parity.mjs [--skew-wasm '{"topN": 3}']
// --skew-wasm merges extra options into the package's side only, to check that a difference fails.

import { readFileSync } from "node:fs";
import { parseArgs } from "node:util";
import { DATA, compare, consumerResolve, needInputs, runNative } from "./cli.mjs";

const CASES = new URL("cases.json", import.meta.url);

const { values: flags } = parseArgs({ options: { "skew-wasm": { type: "string" } } });
const skew = flags["skew-wasm"] ? JSON.parse(flags["skew-wasm"]) : {};

needInputs();

function runWasm(engine, phrase, options) {
  const t = performance.now();
  const results = engine.compress(phrase, { ...options, ...skew });
  return { results, secs: (performance.now() - t) / 1000 };
}

const bindingUrl = consumerResolve("phonocompressor/binding");
const wasm = await import(bindingUrl.href);
wasm.initSync({ module: readFileSync(new URL("./phono_wasm_bg.wasm", bindingUrl)) });
const engine = new wasm.Engine(readFileSync(DATA));
const { cases } = JSON.parse(readFileSync(CASES, "utf8"));
console.log(`phonocompressor/binding from the tarball: ${wasm.version()}`);
if (Object.keys(skew).length > 0) console.log(`skewing the wasm side with ${JSON.stringify(skew)}`);

let failed = 0;
for (const { phrase, options = {} } of cases) {
  const label = `${JSON.stringify(phrase)} ${JSON.stringify(options)}`;
  let problems;
  let summary = "";
  try {
    const native = runNative(phrase, options);
    const ours = runWasm(engine, phrase, options);
    const cmp = compare(native.results, ours.results);
    problems = cmp.problems;
    summary =
      `${native.results.length} results, max score diff ${cmp.maxDelta.toExponential(1)}, ` +
      `native ${native.secs.toFixed(1)} s, wasm ${ours.secs.toFixed(1)} s`;
  } catch (e) {
    problems = [String(e.message ?? e)];
  }
  if (problems.length === 0) {
    console.log(`ok    ${label}: ${summary}`);
  } else {
    failed++;
    console.log(`FAIL  ${label}${summary ? `: ${summary}` : ""}`);
    for (const p of problems.slice(0, 5)) console.log(`        ${p}`);
    if (problems.length > 5) console.log(`        … ${problems.length - 5} more`);
  }
}

console.log(
  failed === 0
    ? `parity: all ${cases.length} cases match`
    : `parity: ${failed} of ${cases.length} cases differ`,
);
process.exit(failed === 0 ? 0 : 1);
