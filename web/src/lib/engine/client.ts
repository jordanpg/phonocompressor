// The page's side of the engine Worker: starts it, sends `init` with the data file's URL, and
// turns requests and answers into promises. No UI code, so it can move into a package as it is.

import type {
  CompressOptions,
  FromWorker,
  Guess,
  StartupSizes,
  StartupTimings,
  ToWorker,
} from "./protocol";

export type { CompressOptions, Guess, StartupSizes, StartupTimings };

/** The unit a budget is counted in: graphemes as the chat counts, or codepoints. */
export type CountUnit = NonNullable<CompressOptions["count"]>;

/** The engine has started: the Worker's `ready`, plus when the page saw it. */
export interface Startup {
  version: string;
  timings: StartupTimings;
  sizes: StartupSizes;
  /** `performance.now()` on the page when `ready` arrived. */
  pageReadyMs: number;
}

/** One request's answer: the guesses, best first, and the time inside `compress`. */
export interface CompressResult {
  guesses: Guess[];
  ms: number;
}

interface Pending {
  resolve: (result: CompressResult) => void;
  reject: (error: Error) => void;
}

export class EngineClient {
  /** Resolves once the engine can answer; rejects if it can't start. */
  readonly ready: Promise<Startup>;

  readonly #worker: Worker;
  readonly #pending = new Map<number, Pending>();
  #nextId = 1;
  #failure: Error | undefined;
  #rejectReady: (error: Error) => void = () => {};

  /**
   * Starts the engine Worker, which fetches the `.wasm` and the data file at `dataUrl`. A relative
   * URL is resolved against the page (`document.baseURI`, or `location` where there is no
   * document), not the Worker's script.
   */
  constructor(dataUrl: string | URL) {
    let onReady!: (startup: Startup) => void;
    this.ready = new Promise((resolve, reject) => {
      onReady = resolve;
      this.#rejectReady = reject;
    });

    this.#worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
    this.#worker.onmessage = ({ data: msg }: MessageEvent<FromWorker>) => {
      switch (msg.type) {
        case "ready":
          onReady({ ...msg, pageReadyMs: performance.now() });
          break;
        case "failed":
          this.#fail(new Error(msg.error));
          break;
        case "result":
        case "error": {
          const p = this.#pending.get(msg.id);
          this.#pending.delete(msg.id);
          if (msg.type === "result") p?.resolve({ guesses: msg.guesses, ms: msg.ms });
          else p?.reject(new Error(msg.error));
          break;
        }
      }
    };
    // Fires when the Worker's script can't load or throws outside a request, e.g. a missing
    // binding in dev.
    this.#worker.onerror = (e: ErrorEvent) => {
      const hint = import.meta.env.DEV ? " (did `mise run //crates/wasm:build` run?)" : "";
      this.#fail(new Error(`${e.message || "the engine Worker failed to load"}${hint}`));
    };

    // A reply that can't be deserialized would otherwise leave its request pending forever.
    this.#worker.onmessageerror = () => {
      this.#fail(new Error("a message from the engine Worker could not be read"));
    };

    const base = globalThis.document?.baseURI ?? globalThis.location.href;
    this.#send({ type: "init", dataUrl: new URL(dataUrl, base).href });
  }

  /**
   * Runs `compress(phrase, options)` in the Worker. Rejects with the binding's message when the
   * phrase or an option is invalid, or with the start-up error if the engine failed to start.
   * Options left out (or `undefined`) take the binding's defaults.
   */
  request(phrase: string, options: CompressOptions = {}): Promise<CompressResult> {
    if (this.#failure) return Promise.reject(this.#failure);
    const id = this.#nextId++;
    return new Promise((resolve, reject) => {
      this.#pending.set(id, { resolve, reject });
      this.#send({ type: "compress", id, phrase, options });
    });
  }

  /** Stops the Worker; pending and later requests are rejected. */
  terminate(): void {
    this.#worker.terminate();
    this.#fail(new Error("the engine was stopped"));
  }

  /** Rejects `ready` (if still pending), every pending request and every later one. */
  #fail(error: Error): void {
    if (this.#failure) return;
    this.#failure = error;
    this.#rejectReady(error);
    for (const p of this.#pending.values()) p.reject(error);
    this.#pending.clear();
  }

  #send(msg: ToWorker): void {
    this.#worker.postMessage(msg);
  }
}
