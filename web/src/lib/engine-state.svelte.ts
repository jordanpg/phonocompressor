// Reactive wrapper around the engine client for the UI: whether the engine has started, its
// start-up details, and the page's status line. Requests go straight to `client`.

import { EngineClient, type Startup } from "phonocompressor";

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
        this.loadError = e instanceof Error ? e.message : String(e);
        this.status = "The engine failed to load.";
      },
    );
  }
}
