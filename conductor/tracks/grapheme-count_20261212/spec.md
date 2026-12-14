# Specification: Count the budget in grapheme clusters

**Track ID:** grapheme-count_20261212
**Type:** Feature
**Created:** 2026-12-12
**Status:** Draft
**Issue:** [#98 Count the budget in grapheme clusters](https://github.com/jordanpg/phonocompressor/issues/98)

## Summary

Add a grapheme-counting budget mode to the search that matches the chat TTS's own counter: trim the text, then count extended grapheme clusters, as `Intl.Segmenter` does. Combining Latin letters and conjoining Hangul jamo that join the character before them cost no grapheme. Grapheme mode becomes the default. Codepoint counting stays available for long-form TTS, and its output stays identical to today's.

## Context

- The product's budget has been "≤ N codepoints, spaces included" since 2026-11-24 (`product.md`, `docs/PLAN.md`). On 2026-12-12 the user found that the chat's character counter counts grapheme clusters. The client code trims the message and counts `Intl.Segmenter(undefined, { granularity: "grapheme" })` segments, falling back to codepoints (`[...t].length`) where `Intl.Segmenter` is missing.
- A grapheme can hold any number of codepoints. The user's hand-made messages on Turbo v2.5 put 9–22 codepoints into 6 graphemes, using three devices:
  - Combining Latin small letters (U+0363–036F: a e i o u c d h m r t v x) stacked on a base character, including on a space: ` ͥͭ` is one grapheme and reads " it".
  - Conjoining Hangul jamo runs, which form one grapheme under UAX #29's L/V/T rules (`ᄂ테ᅦᆫᇣ` reads "nteenbl"), and an L jamo before a precomposed syllable.
  - CJK chunks that carry their own trailing space (`恖` "S ").
- Investigation on 2026-12-12:
  - `unicode-segmentation` 1.13 counts all four examples as 6 graphemes, the same as `Intl.Segmenter`.
  - `deunicode` already transliterates every piece as intended. That includes U+1DD3–1DF4, which adds g k l n s z b f p w, so only j, q and y have no combining form.
  - `phono score` rates the examples 0.94–1.00, against about 0.73 for the best 6-codepoint `compress` output for the same phrases.
- **Consequence:** in grapheme mode most phrases of up to 6 words fit spelled literally. The first word is a letter plus marks, and each later word is a space plus marks. The 6-unit budget mostly stops binding. The search still matters for longer phrases, for words with j/q/y, and for fitting word boundaries inside chunks.
- **What the engine does today:**
  - `ChunkSet` keeps one representative character per Latin string, so `t` always beats `ͭ`.
  - Combining marks fall in the unmeasured `Other` script and are never searched.
  - Conjoining jamo are measured but off by default on Flash: misread often in exp0–exp4 (mean outcome 0.64) and heard poorly in exp15.
  - `SearchConfig::max_codepoints`, `SearchConfig::codepoint_cost`, the search state's used count `k` and the tiler's `max_cp` all assume every chunk costs at least one unit.
- **Long-form limit:** the long-form TTS allows 500 codepoints. There is no reason to think the chat's server-side cap differs, so grapheme mode keeps a 500-codepoint cap.

## User Story

As a chat viewer sending TTS messages, I want the search to count characters the way the chat's counter does (by grapheme), so that I get strings that use the whole budget and read much closer to my phrase. Long-form TTS users can still choose codepoint counting.

## Acceptance Criteria

- [x] **Counting.** Grapheme mode is the default in `SearchConfig`, the CLI and the WASM binding. Its count is the JS rule: trim, then count extended graphemes with `unicode-segmentation`. A property test checks the search's running count against `unicode-segmentation` on random chunk sequences, and the user's four examples count as 6.
- [x] **Joining characters.** In grapheme mode the search and spelled tiling use combining Latin letters (U+0363–036F, and U+1DD3–1DF4 if exp22 shows the TTS reads them) and conjoining Hangul jamo where they join the character before them at no grapheme cost. Results report graphemes and codepoints, and never go over the grapheme budget or the codepoint cap (default 500).
  - As built: exp22 found the TTS drops U+1DD3–1DF4, so the search never uses them. Jamo join by type when enabled (`--scripts`/`--all-scripts`) but stay off by default: no measured gain, and #122.
- [x] **Codepoint mode unchanged.** With `--count codepoints`, `phono eval` and the CLI e2e tests give the same output as `main` before this track.
- [x] **Calibration.** A live experiment (exp22) measures how Flash/Turbo v2.5 read combining Latin letters (both blocks, including long stacks and marks on a space) and conjoining jamo runs. Their risks and default-on flags are set from the results. It runs only after the user approves its exact dry-run credit estimate.
- [x] **Better results.** In grapheme mode, `phono eval` on the library and on the hand-picked 34 scores clearly higher than codepoint mode, and the difference is recorded in PLAN.md.
- [x] **Surfaces and docs.** The web UI offers the mode and shows the count in the active unit. `docs/PLAN.md`, `README.md` and `conductor/product.md` describe both modes.

## Dependencies

- **Existing code:**
  - Search generation (`crates/core/src/search.rs`), spelled tiling (`tile.rs`), chunk inventory and script table (`chunks.rs`), and script profiles and risks (`model.rs`).
  - The CLI (`crates/cli`), the WASM binding (`crates/wasm`, whose options and output change), and `//crates/wasm:parity`.
  - The harness, for exp22.
- **Web UI:** the web tool's UI track is about to merge. This track updates that UI to offer the mode and show grapheme counts.
- **New crate:** `unicode-segmentation` (MIT/Apache-2.0). It must pass the WASM license gate (`crates/wasm/about.toml`, `//crates/wasm:notices`).
- No incomplete track blocks this.

## Out of Scope

- **Other joining sequences:** emoji ZWJ sequences, regional-indicator pairs, tag characters, and Devanagari and other Indic marks (GB9a/GB9c) are counted as they are today. A standalone follow-up issue, [#109](https://github.com/jordanpg/phonocompressor/issues/109), records them for later investigation.
- Matching each browser's `Intl.Segmenter` Unicode version exactly. The engine follows `unicode-segmentation`, and known differences are documented.
- Models other than Flash/Turbo v2.5. Multilingual v2 keeps its current profile, with combining letters unmeasured and off.
- Re-fitting the global prediction weights (`phono fit`). Only the new scripts' risks and default-on flags are set.
- A new `phono.bin` data format or data release. The stored transliteration table already covers the BMP, combining letters included.
- Deploying the web tool.

## Technical Notes

- **Mode and cap.** `CountMode { Graphemes (default), Codepoints }` in `SearchConfig`, exposed as CLI `--count` and a WASM option. The budget (default 6) is in the active unit. `max_codepoints` becomes a cap that defaults to 500 and applies in both modes.
- **Two versions per chunk.** In `ChunkSet`, a Latin string can have two versions: one that starts a new grapheme and one that joins the previous character (a combining mark, or a V/T jamo). The search picks the cheaper valid one when it closes a chunk. The trie stays keyed by Latin letters. A path step records which version it used.
- **New script.** A `Script` entry for combining Latin letters (U+0363–036F, U+1DD3–1DF4) that reads by transliteration and is on by default in grapheme mode only. In codepoint mode it costs as much as a plain letter and carries more risk.
- **Join state.**
  - The search state tracks the grapheme count plus a small join state.
  - Combining marks (Extend) join anything except the start of the text.
  - For Hangul, the last jamo's type decides what can join next, per GB6–GB8: L before L, V, LV or LVT; V or LV before V or T; T or LVT before T.
  - The lookahead in `walk` (`k + 2 <= max`) and the beam keys stop assuming each chunk costs at least 1. The target length still bounds a path.
  - A space always starts a new grapheme, which marks can then join.
- **Ranking.** A cost per grapheme in grapheme mode, then a smaller cost per codepoint as a tie-break, so near-ties go to fewer graphemes and then fewer codepoints. The exp21 space findings still apply: a space-started word now costs one grapheme in total.
- **Calibration.** Risks for the new script and for jamo stay provisional until exp22. Experiment clips carry about 3× the codepoints of earlier ones, so credits cost more per clip. `workflow.md` rule 4 applies: every `--spend` needs the user's go-ahead, with the dry-run estimate shown first.
- **Public repo.** Committed examples use the neutral phrases ("let it ride 17 black", "where is the skip button"), not library content.

---

_Generated by Conductor. Review and edit as needed._
