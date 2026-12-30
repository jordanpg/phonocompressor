# Implementation Plan: Calibrate Flash v2 and Turbo v2, with an exact tiler for long phrases

**Track ID:** v2-models_20261228
**Spec:** [spec.md](./spec.md)
**Issue:** [#147](https://github.com/jordanpg/phonocompressor/issues/147)
**Created:** 2026-12-28
**Status:** [x] Complete

## Overview

Listen first: exp23 says whether long jamo spellings work and whether v2 is more reliable. Then make the spelled tiler exact, calibrate v2 on the answers it gives, and check the finished engine on real audio before setting any default. Every run has its own dry run and approval, and every task stops for the user to verify it (`workflow.md`).

Credit estimates (upper bounds: 0.5 × codepoints per clip, rounded up; exp22 was billed at 40% of its estimate). Each is replaced by its dry run:

| Run | What | Credits |
|---|---|---|
| exp23 | `long1`–`long7` × 3 arms and 18 probes, 4 models, 3 seeds | 1,505 billed (dry run ≤ 3,729) |
| exp24 | Community messages, 74 keys, and 7 probes, both v2 models, 2 seeds | 331 billed (dry run ≤ 941) |
| exp25 | exp22's answers and the new tiler's, both v2 models, 2 seeds | 1,036 billed (dry run ≤ 2,796) |
| exp26 | Finished engine: 74 keys and `long1`–`long7` on all 4 models, 2 seeds; Edward subset | 1,778 billed (dry run ≤ 4,646) |

## Issues

- Track: [#147](https://github.com/jordanpg/phonocompressor/issues/147), a Feature issue. P1, XL.
- Each task is a Task sub-issue of #147, titled `<phase>.<task> <description>`, all P1. Task 2.1 is the existing [#122](https://github.com/jordanpg/phonocompressor/issues/122), which keeps its title. Sizes are on the board.

## Phase 1: Listen first

### Tasks

- [x] Task 1.1: Keep experiment artifacts. Add a harness command and task (`//tools:keep <exp>`) that copies an experiment's gitignored files (case files, exported answers, clips files, report) from a worktree to the main checkout. It never overwrites a file that differs: it lists those and fails. Tests first (new file, identical file, differing file, run from the main checkout itself). Add the step to `workflow.md`'s Experiments section, for every experiment. ([#148](https://github.com/jordanpg/phonocompressor/issues/148))
- [x] Task 1.2: exp23. Fresh dry run, approval, spend, transcribe, report, keep. PLAN.md write-up: v2 against v2.5 by mean and spread across seeds; the three arms; predicted against heard at this length; a draft v2 script table; which archaic jamo are misread. **Stop point:** if long spellings are heard badly or the predictor is far off on them, ask before Phase 2. ([#149](https://github.com/jordanpg/phonocompressor/issues/149))

### Verification

- [x] exp23's files are in the main checkout, and a second `keep` changes nothing
- [x] The write-up answers the reliability question and cites the phrases only as `long1`–`long7`

## Phase 2: Exact tiler

### Tasks

- [x] Task 2.1: Replace the capped depth-first tiler with an exact one ([#122](https://github.com/jordanpg/phonocompressor/issues/122)): the best partial tilings per (position, join state, graphemes, edits), returning several distinct spellings. Tests first: the fewest-grapheme result against brute force on short words, the existing tiler tests, a 60-letter phrase. `phono eval` in codepoint mode unchanged; grapheme mode recorded with default scripts and with jamo on; #122's drops recovered; search times before and after.
  - Deviation: codepoint mode is not unchanged. 12 of 298 answers differ, 9 score higher and 1 lower (`u77e17fe6`, −0.008). Grapheme mode with default scripts: 2 higher, 3 lower (−0.008 at most). With jamo on: 21 higher, none lower.
  - Added to meet the speed criterion: the same answers from faster generation and re-ranking. Results in PLAN.md, "The exact spelled tiler".
- [x] Task 2.2: Respellings for long phrases: `y` → `i`/`ee`, `f` → `ph`, `ck` → `k` as edits, and an edit limit that grows with the phrase's length. Leave out archaic jamo that exp23 heard misread. Tests first. `long1`–`long7` (numbers typed as words) meet the prototype's scores with jamo on; `phono eval` before and after. ([#150](https://github.com/jordanpg/phonocompressor/issues/150))
  - Finding: the respellings gain little. `long2` goes from 0.790 to 0.801, and the other six stay the same. About 0.02 more on `long1` needs 2,500 spellings re-ranked, which breaks the speed criterion. Results in PLAN.md, "Respellings".
- [x] Task 2.3: Numbers as words: a number token can also be tiled as its spoken words. Tests first (`82`, `17`, a number that has its own chunk). `long1` meets its bar with digits typed; `phono eval` before and after. ([#151](https://github.com/jordanpg/phonocompressor/issues/151))
  - Added: digits inside a word (`mp3`) and the symbols the model reads aloud (`100%`) are spelled too. Without them `100%` would have been spelled "one hundred". Results in PLAN.md, "Numbers as words".
- [x] Task 2.4 (added 2026-12-28 from exp23; done right after 2.1): Model the space ElevenLabs puts after the 31st character of an unbroken run. The reader splits the text the same way, and the tiler and search avoid cutting a word and use the split as a free boundary. Tests first. `phono eval` before and after, `calibrate` on exp23's clips; the prototype's scores that 2.2 and 2.3 are measured against are recomputed with the split. ([#159](https://github.com/jordanpg/phonocompressor/issues/159))
  - Finding: the cut goes after the last punctuation mark among the first 31 characters, if there is one. exp23's write-up is corrected.
  - Deviation: the tiler and generation don't track runs. The re-rank sees the split, and re-ranking 20 times as many spellings found no better-placed cut at 6 or 8 graphemes.
  - The prototype's scores with the split, for 2.2 and 2.3: 0.811, 0.691, 0.885, 0.962, 0.771, 0.844, 0.837.

### Verification

- [x] All seven phrases fit 6 graphemes at or above the prototype's scores
- [x] Search with jamo on is no slower than today's default on the same phrases and machine
- [x] Gates pass (`mise run ci`, `//crates/cli:e2e`, package parity); default scripts are still today's

## Phase 3: v2 profile

### Tasks

- [x] Task 3.1: A provisional v2 profile from exp23: the script table (Devanagari and Cyrillic searched if exp23 heard them as transliterated), Flash v2.5's reader constants and weights. Tests first (both ids resolve; the scripts' readings). `calibrate` baseline on exp23's v2 clips. ([#152](https://github.com/jordanpg/phonocompressor/issues/152))
  - Deviation: `glued_number_drop` is 0 rather than Flash v2.5's 1, because exp23 heard the digit in 12 of 12 v2 clips.
  - Finding: 43 of the 298 library answers on v2 now use `ѯ` "ks", which no clip has tested. It needs a probe before 3.4. Results in PLAN.md, "Provisional v2 profile".
- [x] Task 3.2: exp24: the community's messages for the 74 keys on both v2 models. Dry run, approval, spend, transcribe, report, keep; write-up next to the cached v2.5 clips for the same texts. ([#153](https://github.com/jordanpg/phonocompressor/issues/153))
  - Deviation: 7 probes added for the characters 3.1 left untested, and for how a year is read.
  - Findings: community messages are heard at 0.778 on both v2 models, against 0.808 on Flash v2.5. `ѯ` is safe. For 3.4: `҂` glued to a word is heard right in 2 of 4 clips, and v2 reads "1984" as a year, which our reader doesn't. Results in PLAN.md, "exp24 result".
- [x] Task 3.3: exp25: rebuild exp22's answers from the cache's metadata, add the new tiler's answers from the provisional profile, and play both on the v2 models. Dry run, approval, spend, transcribe, report, keep; export one v2 clips file. ([#154](https://github.com/jordanpg/phonocompressor/issues/154))
  - Deviations: exp22's supplement arm is left out (ElevenLabs drops those letters), and 7 number probes are added for 3.4.
  - Findings: our answers are heard at 0.845 and 0.851 on v2, against the community's 0.778. The same answers are heard 0.013–0.017 worse than on v2.5. `ѯ` and jamo change nothing measurable. v2 reads bare four-digit numbers in pairs ("fifteen hundred", "twenty twenty four"), and `҂` is heard in 6 of 12 probes. Results in PLAN.md, "exp25 result".
- [x] Task 3.4: Finish the profile from the v2 clips: script risks, glued digits, symbol words, capitals and split costs; `phono fit`, used only if held-out ranking improves; the close-enough cut. Decide whether Flash v2 and Turbo v2 share a profile. v2.5's and Multilingual v2's `phono eval` unchanged. ([#155](https://github.com/jordanpg/phonocompressor/issues/155))
  - Findings: v2 reads bare four-digit numbers in pairs, and doesn't say `@` inside a run (0 of 20 clips). Both are in the profile. Flash v2 and Turbo v2 share it. Refitted weights and risks don't improve held-out ranking, so Flash v2.5's stay, and so do the split costs and the 0.90 cut.
  - Deviations: `҂` and `҈` get no extra risk: inside library answers `҂` was heard in 8 of 8 clips, and a risk for `҈` changed no answer. A symbol in the phrase is now always its word, which also fixes `me @ you` on Multilingual v2. Results in PLAN.md, "The v2 profile".

### Verification

- [x] `phono --model eleven_flash_v2 compress` and `--model eleven_turbo_v2 compress` work
- [x] Each profile constant has a comment naming the clips it came from
- [x] Gates pass

## Phase 4: Live check, defaults and integration

### Tasks

- [x] Task 4.1: exp26: the finished engine's answers for the 74 keys and `long1`–`long7`, with jamo on, on v2 and v2.5. A separate small run plays the long phrases and about 20 library answers in the Edward voice. Dry run, approval, spend, transcribe, report, keep; write-up against exp24's community numbers and exp22's v2.5 answers. A follow-up issue if v2 falls short. Add a probe pair that opens with Latin `t` and with jamo `ᄐ` before the same syllable, and a bare four-digit number on v2.5. ([#156](https://github.com/jordanpg/phonocompressor/issues/156))
  - Deviations: four experiment files, because each generation gets its own profile's answers and an experiment has one voice. The default-script answers are played too, which 4.2 needs, and the community's in the Edward voice.
  - Findings: jamo on is heard 0.20–0.23 better on the long phrases and level on the 74 keys, on all four models. Our answers beat the community's on v2 by 0.07, so no follow-up issue. The findings carry over to the Edward voice. Results in PLAN.md, "exp26 result".
  - For 4.2: v2.5 reads four-digit numbers in pairs too (24 of 24 clips), and with jamo on the search loses the best answer to `132`, which needs no jamo.
- [x] Task 4.2: Set the jamo default for v2.5 and v2 from exp26: on only if long phrases are heard better and the 74 keys no worse. `phono eval` and search times before and after; change file. ([#157](https://github.com/jordanpg/phonocompressor/issues/157))
  - Done: on by default on Flash and Turbo, v2 and v2.5; off on Multilingual v2. Library means 0.9806 → 0.9913 (v2.5) and 0.9823 → 0.9909 (v2), no answer predicted lower. Searches take 1.15–1.4× as long as with jamo off, and less time than before the track.
  - Also fixed: a shorter answer that differs only in a capital the model says no longer replaces the better one (`132`), and v2.5 reads four-digit numbers in pairs. Results in PLAN.md, "Jamo on by default".
- [x] Task 4.3: Integration and docs: a v2 case in the package's parity test, a model select in the web tool (it has none today), a change file, and PLAN.md, README, package README, product.md, tech-stack.md and the conductor index. ([#158](https://github.com/jordanpg/phonocompressor/issues/158))
  - Done: two v2 parity cases, a model select in the web tool with the results naming their model, and the docs. Checked in headless Chrome: each model's guesses are the CLI's, and `?bench` matches on all four phrases.
  - Deviations: no new change file, since `flash-and-turbo-v2.md` and `jamo-by-default.md` already cover what the package ships. The docs' search times were corrected too: they dated from before grapheme counting.

### Verification

- [x] Package parity and smoke tests pass; the web tool searches with each model in a browser
- [x] The docs name every calibrated model and the jamo default

## Final Verification

- [x] All acceptance criteria met
  - Two differ from the spec's wording: codepoint mode's answers did change (2.1: 12 of 298, one scoring 0.008 lower; 4.2: 84 more with jamo on, none lower), and jamo is also on by default on v2.
  - On the final build `long1`–`long7` score 0.855, 0.801, 0.905, 0.981, 0.808, 0.857 and 0.918 in 6 graphemes, all above the prototype's.
- [x] Tests passing
- [x] Documentation updated
- [x] Every experiment's artifacts are in the main checkout
- [x] Ready for review

---

_Generated by Conductor. Tasks will be marked [~] in progress and [x] complete._
