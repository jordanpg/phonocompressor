<script lang="ts">
  import type { CompressOptions, CountUnit } from "./engine/client";

  interface Props {
    /** True while the engine is loading or a search is running. */
    disabled: boolean;
    /** Called on submit with the phrase and the options that were filled in. */
    onsearch: (phrase: string, options: CompressOptions) => void;
  }

  let { disabled, onsearch }: Props = $props();

  // Kept as they are after a failed search, so the input can be corrected.
  let phrase = $state("hundred thousand apartments");
  let count = $state<CountUnit>("graphemes");
  let max = $state<number | null>(6);
  let top = $state<number | null>(10);

  /** An empty number input is left out, so the binding's default applies. */
  const option = (value: number | null | undefined): number | undefined => value ?? undefined;

  function submit(event: SubmitEvent): void {
    event.preventDefault();
    if (disabled) return;
    onsearch(phrase, { count, budget: option(max), topN: option(top) });
  }
</script>

<!-- novalidate: out-of-range values go to the binding, so its error messages show. -->
<form novalidate onsubmit={submit}>
  <label>
    Phrase
    <input class="phrase" autocomplete="off" bind:value={phrase} />
  </label>
  <label>
    Count
    <select bind:value={count}>
      <option value="graphemes">Graphemes (chat)</option>
      <option value="codepoints">Codepoints (long-form TTS)</option>
    </select>
  </label>
  <label>
    Budget ({count})
    <input type="number" bind:value={max} />
  </label>
  <label>
    Top N
    <input type="number" bind:value={top} />
  </label>
  <button type="submit" {disabled}>Compress</button>
</form>

<style>
  form {
    display: flex;
    flex-wrap: wrap;
    gap: 1rem;
    align-items: end;
    margin: 1rem 0;
  }

  label {
    display: flex;
    flex-direction: column;
    font-size: 0.9rem;
  }

  input,
  select {
    font: inherit;
    padding: 0.25rem 0.5rem;
  }

  .phrase {
    width: 22rem;
  }

  input[type="number"] {
    width: 6rem;
  }

  button {
    font: inherit;
    padding: 0.3rem 1rem;
  }
</style>
