<script lang="ts">
  import { onDestroy } from "svelte";
  import Bench from "./lib/Bench.svelte";
  import CompressForm from "./lib/CompressForm.svelte";
  import Results from "./lib/Results.svelte";
  import type { CompressOptions, CompressResult, CountUnit } from "phonocompressor";
  import { BenchState } from "./lib/bench.svelte";
  import { EngineState } from "./lib/engine-state.svelte";
  import { secs, size } from "./lib/format";
  import { DEFAULT_MODEL } from "./lib/models";

  // Resolved against the page, so it works at / and under a sub-path.
  const engine = new EngineState("phono.bin");
  // Hot reload in dev remounts App; without this, each reload would leave a Worker running.
  onDestroy(() => engine.client.terminate());

  /** With `?bench` in the URL, the page times the parity phrases instead of showing the form. */
  const bench = new URLSearchParams(location.search).has("bench")
    ? new BenchState(engine)
    : undefined;

  /** The last successful search, its model and the unit it counted in. Replaced, never mutated. */
  let result = $state.raw<(CompressResult & { count: CountUnit; model: string }) | undefined>();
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
      const answer = await engine.client.request(phrase, options);
      result = {
        ...answer,
        count: options.count ?? "graphemes",
        model: options.model ?? DEFAULT_MODEL,
      };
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
    Early build of the web tool, with the features of the engine's test page. The engine runs in a
    Web Worker, off the main thread. Results are guesses: the TTS doesn't read a string the same way
    every time. Add <code>?bench</code> to the URL to time the parity phrases.
  </p>
  {#if startupLine}
    <p class="muted">{startupLine}</p>
  {/if}
  <p role="status" aria-live="polite">{engine.status}</p>

  {#if !bench}
    <CompressForm disabled={!engine.ready || searching} onsearch={search} />
  {/if}

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if bench}
    <Bench {bench} />
  {:else if result && !error}
    <Results guesses={result.guesses} ms={result.ms} count={result.count} model={result.model} />
  {/if}
</main>

<footer class="muted">
  <p><a href="third-party-notices.html">Third-party notices</a></p>
</footer>
