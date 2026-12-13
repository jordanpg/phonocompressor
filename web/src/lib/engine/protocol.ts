// Messages between the page (client.ts) and the engine Worker (worker.ts). Types only.
//
// Page → Worker: one `init`, then any number of `compress` requests.
// Worker → page: `ready` or `failed` once, after `init`; then `result` or `error` per request.

import type { CompressOptions, Guess } from "phonocompressor";

export type { CompressOptions, Guess };

/** Start the engine: fetch the `.wasm` and the data file at `dataUrl` (absolute). */
export interface InitMessage {
  type: "init";
  dataUrl: string;
}

/** Run `compress(phrase, options)`; answered by a `result` or `error` with the same `id`. */
export interface CompressRequest {
  type: "compress";
  id: number;
  phrase: string;
  options: CompressOptions;
}

export type ToWorker = InitMessage | CompressRequest;

/** Start-up times in milliseconds: both fetches together, compiling the `.wasm`, decoding the data. */
export interface StartupTimings {
  fetchMs: number;
  compileMs: number;
  decodeMs: number;
  totalMs: number;
}

/** Downloaded sizes in bytes, as decoded (after any HTTP compression). */
export interface StartupSizes {
  wasm: number;
  data: number;
}

export interface ReadyMessage {
  type: "ready";
  /** The binding's version and data format, e.g. `0.1.0 (data v3)`. */
  version: string;
  timings: StartupTimings;
  sizes: StartupSizes;
}

/** The engine could not start, or crashed; no request (pending or later) will be answered. */
export interface FailedMessage {
  type: "failed";
  error: string;
}

export interface ResultMessage {
  type: "result";
  id: number;
  guesses: Guess[];
  /** Time inside `compress`, in milliseconds. */
  ms: number;
}

/** The binding rejected the request, e.g. an empty phrase or an option out of range. */
export interface ErrorMessage {
  type: "error";
  id: number;
  error: string;
}

export type FromWorker = ReadyMessage | FailedMessage | ResultMessage | ErrorMessage;
