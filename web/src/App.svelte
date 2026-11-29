<script lang="ts">
  import CompressForm from "./lib/CompressForm.svelte";
  import Results from "./lib/Results.svelte";
  import type { CompressOptions, CompressResult } from "./lib/engine/client";
  import { EngineState } from "./lib/engine-state.svelte";
  import { secs, size } from "./lib/format";

  // Resolved against the page, so it works at / and under a sub-path.
  const engine = new EngineState("phono.bin");

  /** The last successful search. Replaced, never mutated. */
  let result = $state.raw<CompressResult | undefined>();
  let requestError = $state<string | undefined>();
  let searching = $state(false);

  const error = $derived(engine.loadError ?? requestError);

  const startupLine = $derived.by(() => {
    const s = engine.startup;
    if (!s) return "";
    const t = s.timings;
    return (
      `Engine ready (${s.version}) in ${secs(t.totalMs)}: fetched in ${secs(t.fetchMs)} ` +
      `(.wasm ${size(s.sizes.wasm)}, data ${size(s.sizes.data)}), compiled in ` +
      `${secs(t.compileMs)}, decoded in ${secs(t.decodeMs)}.`
    );
  });

  async function search(phrase: string, options: CompressOptions): Promise<void> {
    searching = true;
    requestError = undefined;
    engine.status = "Searching…";
    try {
      result = await engine.client.request(phrase, options);
      engine.status = `Searched in ${secs(result.ms)}.`;
    } catch (e) {
      result = undefined; // the previous search's guesses don't answer this one
      requestError = e instanceof Error ? e.message : String(e);
      engine.status = "The search failed.";
    } finally {
      searching = false;
    }
  }
</script>

<main>
  <h1>phonocompressor</h1>
  <p class="muted">
    Early build of the web tool, with the features of the engine's test page. The engine runs in
    a Web Worker, off the main thread. Results are guesses: the TTS doesn't read a string the same
    way every time.
  </p>
  {#if startupLine}
    <p class="muted">{startupLine}</p>
  {/if}
  <p role="status" aria-live="polite">{engine.status}</p>

  <CompressForm disabled={!engine.ready || searching} onsearch={search} />

  {#if error}
    <p class="error" role="alert">{error}</p>
  {:else if result}
    <Results guesses={result.guesses} ms={result.ms} />
  {/if}
</main>

<footer class="muted">
  <p><a href="third-party-notices.html">Third-party notices</a></p>
</footer>
