<script lang="ts">
  import { BENCH_RUNS, type BenchState } from "./bench.svelte";
  import { secs } from "./format";

  interface Props {
    bench: BenchState;
  }

  let { bench }: Props = $props();

  const runs = Array.from({ length: BENCH_RUNS }, (_, i) => i + 1);
</script>

<section>
  <h2>Benchmark</h2>
  <p class="muted">
    Defaults (6 codepoints, top 10). Run 1 is cold; later runs reuse the engine's G2P cache.
  </p>
  {#if bench.error}
    <p class="error" role="alert">{bench.error}</p>
  {/if}
  <table class="bench">
    <thead>
      <tr>
        <th>Phrase</th>
        {#each runs as run (run)}
          <th>Run {run}</th>
        {/each}
        <th>Top guess</th>
      </tr>
    </thead>
    <tbody>
      {#each bench.entries as entry (entry.phrase)}
        <tr>
          <td>{entry.phrase}</td>
          {#each entry.ms as ms, i (i)}
            <td>{secs(ms)}</td>
          {/each}
          <td>{entry.top ?? "(none)"}</td>
        </tr>
      {/each}
    </tbody>
  </table>
  {#if bench.result}
    <pre>{JSON.stringify(bench.result, null, 2)}</pre>
  {/if}
</section>
