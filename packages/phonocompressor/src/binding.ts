// phonocompressor/binding: the wasm-bindgen binding itself, for Node or a custom host that loads
// the .wasm and the data file its own way and calls the engine directly (on the thread it runs
// on). Web pages want `EngineClient` from `phonocompressor` instead.
//
//   initSync({ module: wasmBytes });
//   const engine = new Engine(dataBytes);
//   engine.compress("bad dream", { topN: 3 });

export { Engine, initSync, version } from "./phono_wasm.js";
export type { CompressOptions, Guess, InitOutput, SyncInitInput } from "./phono_wasm.js";
