// Reactive wrapper around the engine client for the UI: whether the engine has started, its
// start-up details, and the page's status line. Requests go straight to `client`.

import { EngineClient, type Startup } from "phonocompressor";

/**
 * In dev, which mise task makes the file a start-up error is about: the data file, or the engine
 * package's .wasm and Worker. A build drops these strings.
 */
function devHint(error: string): string {
  if (!import.meta.env.DEV) return "";
  if (error.includes("phono.bin")) return " (run `mise run data`)";
  if (/\.wasm|Worker/.test(error)) return " (run `mise run //packages/phonocompressor:build`)";
  return "";
}

export class EngineState {
  readonly client: EngineClient;

  /** Set once the engine is ready. Replaced, never mutated. */
  startup = $state.raw<Startup | undefined>();
  /** The start-up error, if the engine failed to load. */
  loadError = $state<string | undefined>();
  /** The page's status line: start-up, then what the last search or benchmark did. */
  status = $state("Loading the engine…");

  readonly ready = $derived(this.startup !== undefined);

  constructor(dataUrl: string | URL) {
    this.client = new EngineClient(dataUrl);
    this.client.ready.then(
      (startup) => {
        this.startup = startup;
        this.status = "Ready.";
      },
      (e: unknown) => {
        const error = e instanceof Error ? e.message : String(e);
        this.loadError = error + devHint(error);
        this.status = "The engine failed to load.";
      },
    );
  }
}
