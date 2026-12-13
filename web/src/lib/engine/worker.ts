// Module Worker that owns the engine: loads the wasm binding and the data file once, then answers
// compress requests, so a multi-second search never blocks the page. See protocol.ts.

import { Engine, initSync, version } from "phonocompressor";
import wasmUrl from "phonocompressor/phono_wasm_bg.wasm?url";
import type { CompressRequest, FromWorker, ToWorker } from "./protocol";

// The Worker's global scope. The app is type-checked with the DOM lib, which conflicts with the
// WebWorker lib, so only the two members used here are declared.
const scope = self as unknown as {
  postMessage(msg: FromWorker): void;
  onmessage: ((ev: MessageEvent<ToWorker>) => void) | null;
};

const since = (t: number): number => performance.now() - t;
const message = (e: unknown): string => (e instanceof Error ? e.message : String(e));

// In dev, a failed fetch says which mise task makes the file. A build drops these strings.
const DEV_FIX = import.meta.env.DEV
  ? { wasm: "run `mise run //crates/wasm:build`", data: "run `mise run data`" }
  : undefined;

/** Fetches `url` as bytes; an HTTP error names the URL and status, then `fix` if given. */
async function fetchBytes(url: string, fix: string | undefined): Promise<Uint8Array> {
  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`${url}: HTTP ${res.status} ${res.statusText}${fix ? `; ${fix}` : ""}`);
  }
  return new Uint8Array(await res.arrayBuffer());
}

async function start(dataUrl: string): Promise<Engine> {
  const t0 = performance.now();
  const [wasm, data] = await Promise.all([
    fetchBytes(wasmUrl, DEV_FIX?.wasm),
    fetchBytes(dataUrl, DEV_FIX?.data),
  ]);
  const fetchMs = since(t0);
  let t = performance.now();
  initSync({ module: wasm });
  const compileMs = since(t);
  t = performance.now();
  const engine = new Engine(data); // copies the bytes in; `data` can be collected after this
  const decodeMs = since(t);
  scope.postMessage({
    type: "ready",
    version: version(),
    timings: { fetchMs, compileMs, decodeMs, totalMs: since(t0) },
    sizes: { wasm: wasm.length, data: data.length },
  });
  return engine;
}

let engine: Promise<Engine> | undefined;
/** Set when the engine trapped (a Rust panic): its state can't be trusted, so it isn't called again. */
let crashed = false;

async function answer({ id, phrase, options }: CompressRequest): Promise<void> {
  if (!engine) {
    scope.postMessage({ type: "error", id, error: "the engine was asked to compress before init" });
    return;
  }
  let ready: Engine;
  try {
    ready = await engine;
  } catch {
    return; // start-up failure already reported as `failed`
  }
  if (crashed) return; // already reported as `failed`
  const t = performance.now();
  try {
    const guesses = ready.compress(phrase, options);
    scope.postMessage({ type: "result", id, guesses, ms: since(t) });
  } catch (e) {
    if (e instanceof WebAssembly.RuntimeError) {
      // A panic aborts mid-call and leaves the Engine borrowed (every later call would fail with
      // "recursive use of an object"), so the engine is done; the client fails every request.
      crashed = true;
      scope.postMessage({
        type: "failed",
        error: `the engine crashed (${message(e)}); reload the page`,
      });
    } else {
      scope.postMessage({ type: "error", id, error: message(e) });
    }
  }
}

scope.onmessage = ({ data: msg }) => {
  if (msg.type === "init") {
    if (engine) return; // started already
    engine = start(msg.dataUrl);
    engine.catch((e: unknown) => scope.postMessage({ type: "failed", error: message(e) }));
  } else {
    void answer(msg);
  }
};
