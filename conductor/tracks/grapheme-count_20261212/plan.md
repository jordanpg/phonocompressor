# Implementation Plan: Count the budget in grapheme clusters

**Track ID:** grapheme-count_20261212
**Spec:** [spec.md](./spec.md)
**Issue:** [#98](https://github.com/jordanpg/phonocompressor/issues/98)
**Created:** 2026-12-12
**Status:** [x] Complete

## Overview

Steps:

1. Add the counting mode and the codepoint cap. Codepoint mode stays the default until the end, so every step can be checked against today's output.
2. Teach the chunk inventory, the search and the spelled tiler about characters that join the previous one: combining Latin letters first, then Hangul jamo.
3. Calibrate both live in exp22, with credits only after the user approves the estimate.
4. Make grapheme mode the default, and update the web UI and the docs.

Every task stops for the user to verify it (`workflow.md`).

## Issues

- Track: [#98 Count the budget in grapheme clusters](https://github.com/jordanpg/phonocompressor/issues/98), a Feature issue. P1, L.
- Each task is a Task sub-issue of #98, titled `<phase>.<task> <description>`, all P1. Sizes are on the board.
- Standalone follow-up: [#109](https://github.com/jordanpg/phonocompressor/issues/109) (Task, P2), investigate the other joining sequences (emoji ZWJ, regional-indicator pairs, tag characters, Devanagari and other Indic marks).

## Phase 1: Counting mode and cap

Add the counting rule and option plumbing without changing which strings the search builds.

### Tasks

- [x] Task 1.1: Add the counting mode and the codepoint cap.
  - **Core:** add `unicode-segmentation` and `CountMode { Graphemes, Codepoints }`, with a `count(text, mode)` that applies the JS rule (trim, then count extended graphemes). `SearchConfig` gets `count` (temporarily defaulting to `Codepoints`), a budget in the active unit, and a `max_codepoints` cap (default 500) that both modes apply. `Candidate` reports `graphemes` as well as `codepoints`, and the final filter and messages use the active unit.
  - **Surfaces:** CLI `--count graphemes|codepoints`, the WASM `count` option, `compress --json` fields.
  - **Gates:** `about.toml` and the notices gate accept the new crate.
  - **Tests:** `count` on the user's four examples (6 graphemes each), on leading and trailing whitespace, and on an empty string. ([#99](https://github.com/jordanpg/phonocompressor/issues/99))

### Verification

- [x] `phono eval` and the e2e tests give unchanged output in codepoint mode.
- [x] `//crates/wasm:notices` and `//crates/wasm:parity` pass.
- [x] Gates pass.

## Phase 2: Combining Latin letters

Make the search and tiler use combining letters that join the previous character for free.

### Tasks

- [x] Task 2.1: Add a `Script` for combining Latin letters (U+0363–036F, U+1DD3–1DF4).
  - **Profile:** reads by transliteration, provisional risk, on by default in grapheme mode only.
  - **Chunks:** `ChunkSet` keeps up to two versions per Latin string, one that starts a grapheme and one that joins.
  - **Wider scripts table:** update everything that depends on `Script::COUNT`: the risks arrays, `--risks` parsing, and the `fit` and `calibrate` per-script output.
  - **Tests:** the version picks, and that codepoint mode never selects a joining version. ([#100](https://github.com/jordanpg/phonocompressor/issues/100))
  - **As built:** two scripts, one per block: `combining-latin` (U+0363–036F, on by default on Flash) and `combining-latin-supplement` (U+1DD3–1DF4, off until exp22 hears it), so exp22 can set them apart. Both read by transliteration with a provisional risk of 0.01; Multilingual v2 leaves them unmeasured. They only give joining versions, which only grapheme mode uses, so "on in grapheme mode only" needs no per-mode flag. Joining versions share the trie, but `Trie::step` only enters nodes that lead to a start version (`step_any` and `join_at` see both), so codepoint mode walks the same trie as before.
- [x] Task 2.2: Make search generation join-aware.
  - **State:** the grapheme count plus a join state in `Entry` and the beam keys.
  - **Chunk cost:** 0 or 1 grapheme depending on the join state, and a space always starts a grapheme.
  - **Lookahead:** rework the `walk` lookahead so it no longer assumes each chunk costs at least 1.
  - **Bounds and ranking:** apply the codepoint cap, and rank by a cost per grapheme with a smaller cost per codepoint as tie-break.
  - **Tests:** a property test checks the running count against `unicode-segmentation` on random chunk sequences, and the four example phrases find answers that fit in 6 graphemes. ([#101](https://github.com/jordanpg/phonocompressor/issues/101))
  - **As built:**
    - **Versions at close:** closing a chunk takes its joining version when it can join (0 graphemes), else its start version. A later pass swaps joined letters back to start versions while graphemes are left over and the risk saved beats `grapheme_cost`.
    - **Ranking:** `grapheme_cost` 0.005 per grapheme, then `grapheme_codepoint_cost` 0.001 per codepoint (`SearchConfig::length_cost`).
    - **Two passes:** counting graphemes, generation also runs under the same budget in codepoints, and re-ranks `rerank` candidates from each pass. On its own, the looser pass filled the beam with letter-by-letter spellings and lost `҈㌀s` for "hundred thousand apartments" (0.893 against 0.937). The two passes make a search 2–3 times as long (2.7 s → 8.2 s for "where is the skip button"); a full `phono eval` took 38 min against 19.
    - **Literal spellings:** generation rarely finds the hand-made literal spellings (e.g. `ꇌͭ ͥͭ ͬͥͩͤ`), because per-state pruning by the last two letters drops the joined path after a space. The spelled tiler (2.3) is the route for those.
    - **Follow-up:** [#111](https://github.com/jordanpg/phonocompressor/issues/111), duplicate beam entries, which predate this track.
- [x] Task 2.3: Make the spelled tiler (`tile.rs`) join-aware in the same way, so it can spell a phrase literally with a space or letter as the base and marks after it. Tests cover a 6-word phrase in 6 graphemes, and a word with j/q/y that falls back to plain letters. ([#102](https://github.com/jordanpg/phonocompressor/issues/102))
  - **As built:**
    - **Shared budget:** the tiler takes the search's `Limits`, tracks units and join state per chunk, and takes a joining version wherever one may follow, as generation does. Each tiling then goes through the same swap-back (`spend_spare_graphemes`) before it is ranked.
    - **Codepoint mode:** walks only start versions, in the same order as before.
    - **Pool:** counting graphemes, one spelling has very many tilings (most letters can also be marks). So the pool counts distinct spellings and keeps the lowest-risk tiling of each. Each edit pass has its own pool and keeps only tilings with exactly its number of edits. Each pass sees at most 250,000 complete tilings. With a shared pool of raw tilings, the exact pass used it all and one-edit spellings were lost (`o하유미및한`, 0.953 → 0.907).
    - **Spaces stay optional:** run together, a whole phrase can be marks on one letter (`lͤͭͥͭ…`). The re-rank decides whether a space is worth its grapheme.
    - **Numbers:** a number token still needs one number chunk with its digits, so "let it ride 17 black" gets no spelled tiling in either mode (`7ͭͤͤᷠ` for "17" is a respelling, not a tiling).

### Verification

- [x] `phono eval` in codepoint mode is unchanged.
- [x] In grapheme mode, `phono eval` on the library and on the 34 is recorded against codepoint mode.
- [x] Search time per phrase is recorded for both modes.
- [x] `phono score` on the top grapheme-mode answers for the four example phrases is noted.
- [x] Gates pass.
- **Results** (Flash v2.5, default scripts; library mean and the 34):
  - **Codepoint mode:** 0.954, 284/298; the 34: 0.961, 33/34. Identical to main.
  - **Grapheme mode:** 0.979, 291/298; the 34: 0.987, 34/34. Against codepoint mode, 117 cases are better, 5 lower by ≤ 0.010 (each one grapheme shorter), 176 the same.
  - **Search time:** grapheme mode takes 2–3.5 times as long, 5–8 s against 2–3 s per phrase. A full eval took about 25 minutes against 12.
  - **Example phrases:** "where is the skip button" goes from 0.731 (codepoint mode) to 0.909 in grapheme mode, and 0.947 with `combining-latin-supplement` on. "let it ride 17 black" stays at 0.736 in both modes: the tiler needs one number chunk for "17" and has none. All scores are predictions that rely on the provisional combining-letter risk of 0.01, pending exp22.

## Phase 3: Hangul jamo joining

### Tasks

- [x] Task 3.1: Add conjoining jamo joins (UAX #29 GB6–GB8) to the chunk versions, the search's join state and the tiler.
  - **Join state:** the last jamo's type, L, V, T, LV or LVT.
  - **Precomposed syllables:** a syllable joins after an L jamo.
  - **Defaults:** jamo stay off by default until exp22.
  - **Tests:** extend the property test with jamo runs and syllables, and check `ᄂ테ᅦᆫᇣ` counts as one grapheme. ([#103](https://github.com/jordanpg/phonocompressor/issues/103))
  - **As built:**
    - **Versions:** a conjoining jamo gives a start version as before, and a joining version keyed by Latin and join class (combining letter, L, V, T). So a jamo L "n" and a T "n" are both kept, and the trie holds several joining versions per node.
    - **Join state:** `Join::Hangul(type)` follows a jamo or syllable (`Hangul::joins` is GB6–GB8). Without jamo in the chunk set, syllables leave the state at `Base`, so default-script results don't change.
    - **Closing a chunk:** `versions()` gives at most one version per state after it, the one with the fewest graphemes. A jamo that doesn't join is still kept when it changes the state: `ᄂ` then `테` is one grapheme, `n` then `테` two. Generation and the tiler both close through it.

### Verification

- [x] The property test passes with jamo included.
- [x] `phono eval` in codepoint mode is unchanged.
- [x] Grapheme-mode eval with jamo turned on (`--scripts`) is recorded.
- [x] Gates pass.
- **Results:**
  - **Codepoint mode:** identical to main. Grapheme mode with default scripts is identical to Phase 2.
  - **Grapheme mode with `hangul-jamo` on:** 0.978, 289/298; the 34: 0.984, 34/34. 39 answers use jamo; 15 cases are better and 21 worse than with jamo off.
  - **Why some cases are worse:** the worst drops (0.957 → 0.895) are one-edit spellings the tiler never reaches. Jamo add so many tilings per spelling that each pass hits its cap of 250,000 first. Follow-up: [#122](https://github.com/jordanpg/phonocompressor/issues/122).
  - **Eval time:** 41 min with jamo, against 32 without, run three at a time.

## Phase 4: Calibration (exp22)

### Tasks

- [x] Task 4.1: Define exp22 on Flash v2.5 (and Turbo v2.5 if the harness supports it), 2 seeds. Show the dry-run credit estimate and wait for the user's approval. Cases:
  - each combining letter in both blocks, on a plain base and on a space;
  - stacks of 5, 10 and 20 marks;
  - conjoining jamo runs;
  - the user's examples;
  - grapheme-mode top answers for a library subset, next to their codepoint-mode answers. ([#104](https://github.com/jordanpg/phonocompressor/issues/104))
- [x] Task 4.2: Synthesize, transcribe and report exp22, then write it up in PLAN.md (setup, credits, results, decision).
  - **Scripts:** set the risks and default-on flags for combining letters, per block if they differ, and for jamo in grapheme mode.
  - **Long stacks:** set a stack length limit if long stacks degrade.
  - **Measure:** compare `phono eval` and `phono calibrate` before and after. ([#105](https://github.com/jordanpg/phonocompressor/issues/105))
  - **As built:** 1570 credits. The supplement is `ScriptReading::Dropped`: the normalization never says it. `combining-latin` keeps 0.01. `hangul-jamo` risk goes to 0 and stays off by default. No stack limit. Our answers are unchanged in both modes; `calibrate` on exp22: ranking 38.3% → 88.7%. Write-up in `docs/PLAN.md`.

### Verification

- [x] The write-up exists, with no library phrases in committed files.
- [x] Risk changes are backed by the clips.
- [x] Gates pass.

Results: exp22 written up in `docs/PLAN.md` (keys, synthetic cases and the two neutral phrases only). Risks follow the normalized-text counts and `calibrate --fit-risks`. e2e 37/37, parity 15/15, `//:ci` and harness tests pass.

## Phase 5: Default, web UI and docs

### Tasks

- [x] Task 5.1: Make grapheme mode the default in the core, CLI and WASM binding.
  - **Tests:** update the e2e budget assertions and `wasm` option tests.
  - **Messages:** say "graphemes" or "codepoints" as appropriate.
  - **Help:** CLI help text describes both modes and the cap. ([#106](https://github.com/jordanpg/phonocompressor/issues/106))
  - **As built:** `CountMode`'s default moved to `Graphemes`, which `SearchConfig`, the CLI's `--count` and the WASM option all take. The web form's budget label and benchmark note say graphemes (the selector is 5.2). e2e `check` takes the budget's unit; the text-output and tight-budget tests cover both units, and a test checks the default equals `--count graphemes`. `phono eval` default = grapheme mode (0.979, 291/298); `--count codepoints` gives main's answers. e2e takes 2.5× longer (138 s).
- [x] Task 5.2: Update the web UI, after the web UI track merges: a mode selector (graphemes by default), the budget and count shown in the active unit, and the codepoint count when it's near the cap. ([#107](https://github.com/jordanpg/phonocompressor/issues/107))
  - **As built:** the web UI track had merged already; this branch also merges `origin/main` (#110, #123). A Count select (graphemes by default) labels the budget and sends `count`. Results add a length column in the search's unit, and in grapheme mode show codepoints at 450 or more (90% of the cap). Lightpanda renders the form and the label follows the select, but can't start the engine Worker, so the in-browser search check needs a real browser.
- [x] Task 5.3: Update the docs.
  - `docs/PLAN.md`: the design decision and grapheme- vs codepoint-mode results.
  - `README.md`: both modes, with the budget's default unit.
  - `conductor/product.md`: the "How it works" budget wording and success metrics. ([#108](https://github.com/jordanpg/phonocompressor/issues/108))
  - **As built:** README: both units, the cap, a grapheme example for "where is the skip button", the binding's `count` default, the web unit select, and that marks bill below the harness estimate. product.md: budget wording, scope, and exp22's heard results under the metrics. PLAN.md: a "Counting graphemes" section (finding, design, eval and heard results, cost, follow-ups), plus pointers from the Goal and the #99 note.

### Verification

- [x] `//crates/cli:e2e`, `//crates/wasm:parity` and the web checks pass.
- [x] The web tool searches in both modes in a browser.

Results: e2e 37/37, parity 15/15, web check, lint and build pass (`//:ci`). The user searched in both modes in a browser.

## Final Verification

- [x] All acceptance criteria met
- [x] Tests passing (`mise run ci`, e2e, parity, notices)
- [x] `phono eval` in codepoint mode matches pre-track `main`, and the grapheme-mode gain is recorded
- [x] Documentation updated
- [x] Ready for review

Results (2026-12-13): `//:ci`, e2e 37/37, parity 15/15, notices and harness tests pass. `phono eval --count codepoints` gives main's answers (community scores move on five texts with jamo, from 4.2's risk change); grapheme mode 0.979 / 291 of 298 against 0.954 / 284 (the 34: 0.987 against 0.961), recorded in `docs/PLAN.md`. No library phrases in the track's committed changes.

---

_Generated by Conductor. Tasks will be marked [~] in progress and [x] complete._
