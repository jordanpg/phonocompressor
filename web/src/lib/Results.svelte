<script lang="ts">
  import type { Guess } from "./engine/client";
  import { secs } from "./format";

  interface Props {
    /** Best first, as the engine returned them. */
    guesses: Guess[];
    /** Time the search took, in milliseconds. */
    ms: number;
  }

  let { guesses, ms }: Props = $props();

  const caption = $derived.by(() => {
    const none = guesses.some((g) => g.closeEnough)
      ? ""
      : " No string within the budget scores well. Try a higher budget or a shorter phrase.";
    return `${guesses.length} guesses in ${secs(ms)}.${none}`;
  });
</script>

<table>
  <caption class="muted">{caption}</caption>
  <thead>
    <tr>
      <th>#</th>
      <th>Text</th>
      <th>Latin</th>
      <th>Phones (predicted reading)</th>
      <th>Score</th>
      <th>Close enough</th>
    </tr>
  </thead>
  <tbody>
    <!-- Keyed by text: the engine never returns the same text twice. -->
    {#each guesses as guess, i (guess.text)}
      <tr>
        <td>{i + 1}</td>
        <td class="text">{guess.text}</td>
        <td class="mono">{JSON.stringify(guess.latin)}</td>
        <td class="mono">{guess.phones}</td>
        <td class="score">{guess.score.toFixed(3)}</td>
        <td>{guess.closeEnough ? "yes" : "no"}</td>
      </tr>
    {/each}
  </tbody>
</table>

<style>
  .text {
    font-size: 1.4rem;
    white-space: pre;
  }

  .mono {
    font-family: ui-monospace, monospace;
    font-size: 0.9rem;
  }

  .score {
    font-variant-numeric: tabular-nums;
  }
</style>
