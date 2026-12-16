// The consumer smoke test: builds the throwaway app consumer.mjs installed the tarball into, serves
// it with phono.bin through `vite preview` and through Vite's dev server (which pre-bundles the
// package), and in each runs one compress in headless Chrome, compared with `phono compress
// --json` (cli.mjs's compare). Exits 1 on a failure or a difference, 2 if an input is missing.
//
// Chrome: CHROME_CDP=http://host:port uses a browser already running with remote debugging (for
// example Windows Chrome from WSL); otherwise CHROME_BIN, or google-chrome or chromium on PATH, is
// started headless. Chrome is driven over the DevTools protocol with Node's WebSocket.
//
// Usage: mise run //packages/phonocompressor:smoke (packs, installs and builds the CLI first), or
//   node test/smoke.mjs

import { spawn, spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readdirSync, rmSync, statSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { CONSUMER, DATA, compare, needInputs, runNative } from "./cli.mjs";

const PHRASE = "bad dream";
const OPTIONS = { topN: 5 };
const PAGE_TIMEOUT_MS = 180_000;

needInputs();
const VITE = join(CONSUMER, "node_modules", ".bin", "vite");

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function freePort() {
  return new Promise((resolve, reject) => {
    const server = createServer().listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
    server.on("error", reject);
  });
}

/** Starts a Vite server (`vite` or `vite preview`) in the consumer app; resolves once it answers. */
async function startVite(args) {
  const port = await freePort();
  const child = spawn(
    VITE,
    [...args, "--host", "127.0.0.1", "--port", String(port), "--strictPort"],
    {
      cwd: CONSUMER,
      stdio: ["ignore", "ignore", "inherit"],
    },
  );
  const url = `http://127.0.0.1:${port}/`;
  for (const t0 = Date.now(); Date.now() - t0 < 30_000; await sleep(250)) {
    if (child.exitCode !== null)
      throw new Error(`vite ${args.join(" ")} exited (${child.exitCode})`);
    try {
      if ((await fetch(url)).ok) return { url, stop: () => child.kill() };
    } catch {
      // not listening yet
    }
  }
  child.kill();
  throw new Error(`vite ${args.join(" ")} didn't answer at ${url}`);
}

function findChrome() {
  if (process.env.CHROME_BIN) return process.env.CHROME_BIN;
  for (const name of ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"]) {
    const r = spawnSync("which", [name], { encoding: "utf8" });
    if (r.status === 0) return r.stdout.trim();
  }
  return null;
}

/** A Chrome to drive: { endpoint, close }, where endpoint is its DevTools HTTP address. */
async function startChrome() {
  if (process.env.CHROME_CDP) return { endpoint: process.env.CHROME_CDP, close: async () => {} };
  const bin = findChrome();
  if (!bin) {
    console.error("no Chrome found; set CHROME_BIN, or CHROME_CDP for a running one");
    process.exit(2);
  }
  const profile = mkdtempSync(join(tmpdir(), "phonocompressor-chrome-"));
  const args = [
    "--headless=new",
    "--remote-debugging-port=0",
    `--user-data-dir=${profile}`,
    "--no-first-run",
    "--no-default-browser-check",
    // GitHub's Ubuntu runners don't allow Chrome's sandbox (AppArmor); the page is our own.
    ...(process.env.CI ? ["--no-sandbox"] : []),
    "about:blank",
  ];
  const child = spawn(bin, args, { stdio: ["ignore", "ignore", "pipe"] });
  const exited = new Promise((resolve) => child.once("exit", resolve));
  // SIGTERM, then SIGKILL if Chrome is still up after 10 s. The profile goes only once Chrome has
  // exited, since it writes there while shutting down.
  const close = async () => {
    if (child.exitCode === null && child.signalCode === null) {
      child.kill();
      const timer = setTimeout(() => child.kill("SIGKILL"), 10_000);
      await exited;
      clearTimeout(timer);
    }
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
  };
  const endpoint = await new Promise((resolve, reject) => {
    let err = "";
    const timer = setTimeout(() => reject(new Error(`Chrome didn't start:\n${err}`)), 30_000);
    child.stderr.on("data", (chunk) => {
      err += chunk;
      const m = /DevTools listening on ws:\/\/([^/\s]+)\//.exec(err);
      if (m) {
        clearTimeout(timer);
        resolve(`http://${m[1]}`);
      }
    });
    child.on("exit", (code) => reject(new Error(`Chrome exited (${code}):\n${err}`)));
  }).catch(async (e) => {
    await close();
    throw e;
  });
  return { endpoint, close };
}

/** Opens url in a new tab and waits for window.smokeResult; returns it with the page's logs. */
async function runPage(endpoint, url) {
  const target = await (await fetch(`${endpoint}/json/new`, { method: "PUT" })).json();
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = () => reject(new Error(`can't reach ${target.webSocketDebuggerUrl}`));
  });
  const pending = new Map();
  const logs = [];
  let id = 0;
  ws.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id && pending.has(m.id)) {
      pending.get(m.id)(m);
      pending.delete(m.id);
    } else if (m.method === "Runtime.exceptionThrown") {
      const d = m.params.exceptionDetails;
      logs.push(`exception: ${d.exception?.description ?? d.text}`);
    } else if (m.method === "Runtime.consoleAPICalled") {
      logs.push(
        `console.${m.params.type}: ${m.params.args.map((a) => a.value ?? a.description).join(" ")}`,
      );
    } else if (m.method === "Log.entryAdded") {
      logs.push(`${m.params.entry.level}: ${m.params.entry.text} ${m.params.entry.url ?? ""}`);
    }
  };
  const send = (method, params = {}) =>
    new Promise((resolve) => {
      pending.set(++id, resolve);
      ws.send(JSON.stringify({ id, method, params }));
    });
  try {
    await send("Runtime.enable");
    await send("Log.enable");
    await send("Page.navigate", { url });
    for (const t0 = Date.now(); Date.now() - t0 < PAGE_TIMEOUT_MS; await sleep(500)) {
      const r = await send("Runtime.evaluate", {
        expression: "JSON.stringify(window.smokeResult ?? null)",
        returnByValue: true,
      });
      const result = JSON.parse(r.result?.result?.value ?? "null");
      if (result) return { result, logs };
    }
    return { result: { error: `no result after ${PAGE_TIMEOUT_MS / 1000} s` }, logs };
  } finally {
    ws.close();
    await fetch(`${endpoint}/json/close/${target.id}`).catch(() => {});
  }
}

// The app, built, with phono.bin next to it (public/ serves it in dev and copies it into dist/).
mkdirSync(join(CONSUMER, "public"), { recursive: true });
copyFileSync(DATA, join(CONSUMER, "public", "phono.bin"));
const build = spawnSync(VITE, ["build", "--logLevel", "warn"], { cwd: CONSUMER, stdio: "inherit" });
if (build.status !== 0) {
  console.error(`vite build failed (exit ${build.status})`);
  process.exit(1);
}
const assets = readdirSync(join(CONSUMER, "dist", "assets"));
const sizes = assets.map(
  (f) => `${f} ${Math.round(statSync(join(CONSUMER, "dist", "assets", f)).size / 1024)} KB`,
);
console.log(`vite build: ${sizes.join(", ")}`);
for (const [what, re] of [
  ["the .wasm", /\.wasm$/],
  ["the Worker", /^worker-.*\.js$/],
]) {
  if (!assets.some((f) => re.test(f))) {
    console.error(`vite build: no ${what} in dist/assets`);
    process.exit(1);
  }
}

const native = runNative(PHRASE, OPTIONS);
const query = `?phrase=${encodeURIComponent(PHRASE)}&options=${encodeURIComponent(JSON.stringify(OPTIONS))}`;
const chrome = await startChrome();
let failed = 0;
try {
  for (const [mode, args] of [
    ["preview", ["preview"]],
    ["dev", []],
  ]) {
    const server = await startVite(args);
    try {
      const { result, logs } = await runPage(chrome.endpoint, server.url + query);
      const problems = result.error
        ? [result.error]
        : compare(native.results, result.guesses).problems;
      if (problems.length === 0) {
        console.log(
          `ok    ${mode}: ${JSON.stringify(PHRASE)} ${JSON.stringify(OPTIONS)} matches the CLI ` +
            `(${result.guesses.length} guesses, top ${JSON.stringify(result.guesses[0].text)}); ` +
            `engine ${result.version}, DATA_FORMAT ${result.dataFormat}, ` +
            `ready in ${(result.startup.totalMs / 1000).toFixed(2)} s, search ${(result.ms / 1000).toFixed(1)} s`,
        );
      } else {
        failed++;
        console.log(`FAIL  ${mode} (${server.url})`);
        for (const p of problems.slice(0, 5)) console.log(`        ${p}`);
        for (const l of logs) console.log(`        ${l}`);
      }
    } finally {
      server.stop();
    }
  }
} finally {
  await chrome.close();
}

console.log(
  failed === 0
    ? "smoke: the packed package works in a Vite app"
    : `smoke: ${failed} of 2 runs failed`,
);
process.exit(failed === 0 ? 0 : 1);
