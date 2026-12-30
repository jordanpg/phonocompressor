<script lang="ts">
  import type { CountUnit, Guess } from "phonocompressor";
  import { secs } from "./format";
  import { modelName } from "./models";

  interface Props {
    /** Best first, as the engine returned them. */
    guesses: Guess[];
    /** Time the search took, in milliseconds. */
    ms: number;
    /** The unit the search counted its budget in. */
    count: CountUnit;
    /** The id of the model the search was for. */
    model: string;
  }

  let { guesses, ms, count, model }: Props = $props();

  /**
   * The binding's codepoint cap (`maxCodepoints`, which the form leaves at its default). Counting
   * graphemes, a guess this close to it also shows its codepoints.
   */
  const CODEPOINT_CAP = 500;
  const NEAR_CAP = 0.9 * CODEPOINT_CAP;

  const length = (g: Guess): string =>
    count === "codepoints"
      ? `${g.codepoints}`
      : g.codepoints >= NEAR_CAP
        ? `${g.graphemes} (${g.codepoints} of ${CODEPOINT_CAP} codepoints)`
        : `${g.graphemes}`;

  const caption = $derived.by(() => {
    const none = guesses.some((g) => g.closeEnough)
      ? ""
      : " No string within the budget scores well. Try a higher budget or a shorter phrase.";
    return `${guesses.length} guesses for ${modelName(model)} in ${secs(ms)}.${none}`;
  });
</script>

<table>
  <caption class="muted">{caption}</caption>
  <thead>
    <tr>
      <th>#</th>
      <th>Text</th>
      <th>{count === "codepoints" ? "Codepoints" : "Graphemes"}</th>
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
        <td class="num">{length(guess)}</td>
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

  .score,
  .num {
    font-variant-numeric: tabular-nums;
  }
</style>
