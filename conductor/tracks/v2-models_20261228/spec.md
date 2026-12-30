# Specification: Calibrate Flash v2 and Turbo v2, with an exact tiler for long phrases

**Track ID:** v2-models_20261228
**Type:** Feature
**Created:** 2026-12-28
**Status:** Approved
**Issue:** [#147](https://github.com/jordanpg/phonocompressor/issues/147)

## Summary

Make the spelled tiler exact, so whole sentences fit in 6 graphemes using conjoining Hangul jamo and combining letters. Then calibrate the English-only `eleven_flash_v2` and `eleven_turbo_v2` on the answers it gives, so the CLI, the npm package and the web tool can search for them.

## Context

- Product goals 2 (more TTS models) and 3 (beat hand-made messages). Only `eleven_flash_v2_5`/`eleven_turbo_v2_5` and `eleven_multilingual_v2` have profiles.
- People now hand-make messages of 24–42 codepoints (26–60 letters) in 6 graphemes, and report that the v2 models read them more reliably. The investigation of seven of these (`long1`–`long7`) found:
  - **How they fit.** One grapheme holds a run of jamo (L, then V, then T) and then any number of combining letters. A spelling needs a new grapheme only when it goes back from combining letters to a letter with no combining form.
  - **Our search is weak at this length.** With default scripts, `compress` is predicted at 0.40–0.84 on the seven, below the hand-made message on five. With jamo on (and some rarer scripts off) it reaches 0.60–0.96, but `long2` and `long5` didn't finish in 75 s (#122).
  - **An exact search works.** A prototype over (position, join state, graphemes) takes about 0.2 s per spelling. With small respellings all seven fit in 6 graphemes, predicted at 0.72–0.96.
  - **exp22 didn't test this.** It found no gain from jamo, but on library phrases: median 12 letters, 2 of 298 with 25 or more.
- exp0's 20 Flash v2 clips (one seed): v2 transliterates scripts that v2.5 reads natively (`क` → "k", `Ж` → "Zh").
- All predictions above come from a scorer that has hardly been tested on run-on text this long.

## User Stories

- As a chat viewer whose stream's TTS uses Flash v2 or Turbo v2, I want to pick that model and get 6-grapheme strings for whole sentences, so that long messages are read back as my phrase without hand-crafting them.
- As a viewer on Flash or Turbo v2.5, I want long phrases to use the free jamo and combining letters, so that I get better guesses than today's default.

## Acceptance Criteria

- [x] **Exact tiler (closes #122).**
  - It finds the fewest-grapheme tiling for its allowed edits, with no cap on tilings.
  - With jamo on, `long1`–`long7` each get an answer in 6 graphemes, predicted no lower than the prototype's (0.833, 0.715, 0.885, 0.962, 0.779, 0.844, 0.899; with long runs split as ElevenLabs does, #159: 0.811, 0.691, 0.885, 0.962, 0.771, 0.844, 0.837).
  - The jamo-on drops recorded in #122 are recovered.
  - Codepoint mode's `phono eval` output is unchanged.
  - Search time per phrase with jamo on is no worse than today's default search on the same phrases and machine.
- [x] **Numbers as words.** The tiler also tries a number token's spoken words ("82" → "eighty two"), and `long1` meets its bar with the digits typed as digits.
- [x] **Listening test (exp23).** Hand-made, current and prototype answers for the seven phrases, plus the probes, on all four Flash/Turbo models at 3 seeds. The write-up says whether v2 is more reliable, by mean score and by spread across seeds, and how predicted and heard scores compare at this length.
- [x] **Jamo default on v2.5.** Decided from clips: on by default only if long phrases are heard better and the 74 keys of `exp22.keys` no worse.
- [x] **v2 profile.** `--model eleven_flash_v2` and `eleven_turbo_v2` work in the CLI and the npm package. Script table, reader rules and weights are each checked against v2 clips. The two models share a profile only if their clips agree.
- [x] **Live check (exp26).** The finished engine's answers on v2 are heard at least as well as the community's messages on the same library keys. If they fall short, the profile still ships and a follow-up issue says where. A small separate run in the Edward voice reports whether the findings carry over to the voice streams use; it doesn't feed the calibration.
- [x] **Artifacts kept.** Every experiment's gitignored artifacts are in the main checkout before its task is marked done, and `workflow.md` makes this a step for all experiments.

## Dependencies

- Existing code: the spelled tiler (`tile.rs`), join rules and re-rank (`search.rs`), `ModelProfile` (`model.rs`), reader rules (`reading.rs`), `phono eval`/`calibrate`/`fit`, the harness, the npm package's parity check.
- Issue #122 becomes a sub-issue of this track.
- Finished tracks it builds on: `grapheme-count_20261212`, `multilingual-v2_20261125`.
- exp22's answers: the files are gone, but the texts for all 74 keys are in the harness cache's metadata, so the replay can be rebuilt.
- Credits: about 31,000 left on 2026-12-28; the period resets on 2026-12-30.

## Out of Scope

- v3, v4 and reading model N (#7); changes to the Multilingual v2 profile.
- Changing the default model. It stays Flash v2.5.
- The beam search: duplicate entries (#111) and spelling with context (#5).
- Other joining sequences (#109). Devanagari and Cyrillic count here only as scripts v2 transliterates.
- Data format changes, a `phono-data` release, and web UI work beyond the new models being selectable.
- Calibrating on the Edward voice.

## Technical Notes

- **Order.** exp23 runs first, with the prototype's answers, so we hear whether long jamo spellings work before building the tiler. v2 is calibrated after the tiler, on the kind of answers that ship.
- **Tiler.** Replace the capped depth-first search with one that keeps the best partial tilings per (position, join state, graphemes, edits). It must still return several different spellings, because the re-rank, not the tiler, decides which sounds right.
- **Respellings.** Add the ones that made the prototype fit (`y` → `i`/`ee`, `f` → `ph`, `ck` → `k`). Long phrases need more edits than `spelled_edits` allows today, so the limit grows with length.
- **Archaic jamo.** The prototype uses seven (U+1113, 1152, 11C6, 11C9, 11D0, 11E5, 11E9) that hand-made messages don't. exp23 probes each; any that is misread is excluded.
- **Stop point.** If exp23 shows the predictor is far off on long text, or long spellings are heard badly, stop and ask before building on it.
- **Weights.** v2 starts from Flash v2.5's; a refit is used only if held-out ranking improves.
- **Voice.** Experiments keep the stand-in voice (`pNInz6obpgDQGcFmaJgB`) so results compare with exp0–exp22.
- **Credits.** Four runs, each with its own dry run and approval: exp23 (≤ 3,729 estimated), exp24 (community messages on v2), exp25 (replay of exp22's answers on v2), exp26 (live check, with the Edward run).
- **Artifacts.** The harness cache (audio, transcripts) is already linked to the main checkout. `data/generated/` and `tools/results/` are per worktree and were lost with earlier ones: the main checkout has no report after exp9. The files to keep are case files, exported answers, clips files and reports. They are copied to the main **checkout**, never committed, because the repo is public and they hold sample text. The copy never overwrites a file that differs; it reports it.
- **Privacy.** The seven phrases are cited as `long1`–`long7` in committed files, issues and PRs.

---

_Generated by Conductor. Review and edit as needed._
