// phonocompressor: the engine for web pages. `EngineClient` runs the wasm binding in a module Web
// Worker, so a multi-second search never blocks the page; the page hosts the data file
// (phono.bin) itself and passes its URL.
//
// The raw binding, for Node or a custom host, is `phonocompressor/binding`.

export { EngineClient } from "./client.js";
export type {
  CompressOptions,
  CompressResult,
  CountUnit,
  Guess,
  Startup,
  StartupSizes,
  StartupTimings,
} from "./client.js";
export { DATA_FORMAT } from "./data-format.js";
