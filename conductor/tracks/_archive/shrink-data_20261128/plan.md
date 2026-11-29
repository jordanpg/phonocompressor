# Implementation Plan: Shrink phono.bin

**Track ID:** shrink-data_20261128
**Spec:** [spec.md](./spec.md)
**Issue:** [#3](https://github.com/jordanpg/phonocompressor/issues/3)
**Created:** 2026-11-28
**Status:** [x] Complete (2026-11-29; `phono-data/v3.0.0` released, Pages redeployed)

## Overview

Measure first, so every stage's gain is a number. Then replace the G2P tables' on-disk form with a lossless context trie. That is the format bump (v3), and it must load into exactly today's tables. Next, quantize the log-probs, then try entropy pruning. Each lossy stage is a builder option, swept and checked against the lossy gate in `spec.md`, and becomes the default only if it passes. Last, update the docs and, after merge and with the user's OK, release `phono-data/v3.0.0` and re-run Pages. Every task stops for the user to verify it (`workflow.md`).

Setup in this worktree: `git submodule update --init` (already present), and `sample/library.json` for `phono eval`. Baseline outputs go to `target/shrink-data/` (gitignored), not the scratchpad, so they survive the track.

## Issues

- Track: [#3 Shrink phono.bin from 12.5 MB](https://github.com/jordanpg/phonocompressor/issues/3), the existing issue (part of #1).
- Each task is a Task sub-issue of #3, titled `<phase>.<task> <description>`, all P1 like #3: [#72](https://github.com/jordanpg/phonocompressor/issues/72)–[#80](https://github.com/jordanpg/phonocompressor/issues/80). Sizes are on the board.

## Phase 1: Measure and baseline

Know where the bytes are, and freeze the outputs every later stage is compared with.

### Tasks

- [x] Task 1.1: Make `phono-build` report the serialized size of each `Data` part (features, lexicon, translit, G2P units/unigram, and each `grams`/`backoff` level), in its output after "wrote …". Use postcard's serialized length per part, with no new dependency. A test checks that the parts sum to the file's size, within the struct's few bytes of framing. ([#72](https://github.com/jordanpg/phonocompressor/issues/72))
- [x] Task 1.2: Record the baseline from `ff3c7df`'s data in `target/shrink-data/baseline/`: ([#73](https://github.com/jordanpg/phonocompressor/issues/73))
  - raw and `gzip -9 -n` size
  - the size breakdown
  - held-out accuracy (66.0% / 9.4%)
  - `phono eval --export` for all 298 entries and for `--subset tools/library-keys.tsv`
  - native load time (`phono read` wall time) and `Engine::new` time on the WASM test page

  Note the library's content hash, and put the headline numbers in this plan.

  **Baseline (2026-11-28).** Built at `54770b8`. Its data is the same as `ff3c7df`'s, since task 1.1 only added output, and two builds are byte-identical.

  | Measure | Value |
  |---|---|
  | `phono.bin` | 12,642,247 B raw; 6,972,927 B `gzip -9 -n` |
  | SHA-256 | `292d99dc…6d69`, the same as `phono-data/v2.0.0`'s unpacked file |
  | Breakdown | `grams` 6.92 MB (by context length 1–4: 0.15 / 0.89 / 2.27 / 3.61); `backoff` 2.95 MB (0.01 / 0.15 / 0.83 / 1.97); lexicon 2.19 MB; translit 0.46 MB; features 0.09 MB; units, counts and unigram 0.02 MB |
  | G2P held-out | 66.0% word accuracy, 9.4% phone error rate (2,499 words) |
  | `phono eval`, all entries | community 0.862, ours 0.955; ours ≥ community on 282/298 |
  | `phono eval`, hand-picked 34 | community 0.848, ours 0.961; ours ≥ community on 33/34 |
  | `eval --export` SHA-256 | `60cc74dd…a692e`, plus a hash of the full report in `eval.sha256` |
  | Library | `sample/library.json` SHA-256 `07271233…8c2f` |
  | Native load | 0.13 s (`phono read`'s "loaded … in", 7 runs) |
  | WASM decode | `new Engine` median 204 ms, min 191 ms (7 runs) |

  - The 34 are summarized by the same full run (`--named-subset`, the default), so no separate `--subset` run is needed.
  - The WASM decode is timed in Node 26 (V8, as in Chrome) with `target/shrink-data/wasm-load.mjs`, because this machine has no Chrome for the test page. It times the step the page reports as `decodeMs`.
  - The files are in `target/shrink-data/baseline/` (gitignored): `phono.bin`, `build.log`, `eval.txt`, `eval-export.json`, `eval.sha256` and `wasm-load.json`. `eval.txt` and the export hold sample phrases, so they stay out of git and issues.

### Verification

- [x] The breakdown matches the file size, and the estimate in `spec.md` is corrected to the measured numbers.
- [x] Gates pass (`mise run ci:affected`).

## Phase 2: Lossless trie layout (format v3)

Store each context once, with its followers as unit ids. The values stay f32, and loading gives exactly today's tables.

### Tasks

- [x] Task 2.1: Add a serialized form of the G2P n-gram and backoff tables (`crates/core/src/g2p.rs`), converted to and from the sorted `(u64, f32)` vectors: ([#74](https://github.com/jordanpg/phonocompressor/issues/74))
  - Level k holds its contexts once, each with its backoff value and follower count, then the followers as (unit id, log-prob).
  - Contexts are coded as a delta or an index into the level below, whichever is smaller after gzip.
  - Bump `data::FORMAT_VERSION` to 3.
  - Tests first:
    - a toy and a randomized `G2pModel` round-trip exactly, including contexts with no followers or no backoff entry
    - the same model always gives the same bytes
    - a v2 header is rejected with the "rebuild it" error

  **Done** (`9d8c0a8`). As built:
  - Contexts are implied by the level below: one follower count per lower n-gram, plus a short list of orphan contexts. This is layout C in `spec.md`'s technical notes.
  - Contexts with no followers or no backoff weight are an encoding error, not round-tripped, since training never makes them (spec deviation).
  - `from_bytes` checks the version before decoding.
  - `phono-build`'s size report now splits the G2P tables by column.

  **Phase 2 results (format 3)**, against the baseline:

  | Measure | Baseline (format 2) | Format 3 |
  |---|---|---|
  | `phono.bin` raw | 12,642,247 B | 7,960,418 B (−37.0%) |
  | `gzip -9 -n` | 6,972,927 B | 4,503,729 B (−35.4%) |
  | G2P tables raw | 9,875,978 B | 5,194,150 B (contexts 0.36, backoff 1.30, followers 0.75, logp 2.78 MB) |
  | G2P held-out | 66.0% / 9.4% | 66.0% / 9.4% |
  | `eval --export` and full report | `60cc74dd…` / `3c899839…` | identical |
  | Native load | 0.13 s | 0.12–0.14 s (median 0.13) |
  | WASM `new Engine` (Node) | median 204 ms | median 189 ms |

  - The loaded model equals the baseline's: every unit, count, key and float bit. Checked by dumping both files with a scratch program, built against the pre-change core for the v2 file.
  - Release SHA-256 of the v3 `phono.bin`: `988e712d…7b31`. `release-data 3.0.0` passes as a local dry run, and `2.1.0` is refused (major ≠ format).
  - What's left is mostly `logp` (2.78 MB of f32, which gzip barely shrinks) and the lexicon (2.19 MB, [#81](https://github.com/jordanpg/phonocompressor/issues/81)). Phase 3 goes after `logp`.

### Verification

- [x] The loaded tables equal the baseline's exactly. A one-off check in the task compares `G2pModel` from a v2 and a v3 build of the same commit.
- [x] Held-out accuracy is still 66.0% / 9.4%, and `phono eval --export` is byte-identical to the baseline (298 entries and the 34).
- [x] `mise run //crates/builder:repro` passes, and `//crates/cli:e2e`, `//crates/wasm:check` and `//crates/wasm:parity` pass.
- [x] Size (raw and gzip), the breakdown and load times are recorded here and in PLAN.md.

## Phase 3: Quantized log-probs

Shrink the 4-byte values. Lossy, so this stage is gated.

### Tasks

- [x] Task 3.1: Add deterministic quantization of the trie's values: ([#75](https://github.com/jordanpg/phonocompressor/issues/75))
  - a codebook per level and per kind (log-prob, backoff), using equal-population bins with no random seeds
  - stored as codebook plus codes, and dequantized to f32 at load
  - a `phono-build --g2p-quant-bits <n>` option (0 = f32, the Phase 2 layout)

  Tests: with n = 16 the error is within half a bin; codes round-trip; the output is deterministic.

  **Done** (`71f6838`). As built:
  - `G2pModel::quantize(bits)` runs Lloyd's algorithm in 1-D for each table: each level's log-probs and each level's backoff weights. It starts from equal-population bins and runs a fixed 30 iterations.
  - The values are snapped in memory. A quantized column is stored as its sorted distinct values plus u8 or u16 codes. `phono-build --g2p-quant-bits <n>` defaults to 0.
  - **Deviations:**
    - **Quantizer:** Lloyd instead of plain equal-population bins. In the research sweep, equal-population failed the gate at 8 bits (65.63% / 9.51%), while Lloyd passed (66.27% / 9.36%).
    - **Default build:** not byte-identical to Phase 2. The 1-byte `quant_bits` field and the per-column tags add 9 bytes (7,960,427 B). The decoded model is identical (checked by dump), so outputs are unchanged.
    - **Error-bound test:** replaced by a "nearest codebook entry" test, plus a test that 16 bits leaves the toy model unchanged.
  - At 8 bits: 4,903,225 B raw, 2,651,781 B gzip, held-out 66.2% / 9.4%, 0.1 s to quantize, reproducible.

- [x] Task 3.2: Sweep the bits (16, 12, 8, and lower if 8 passes easily): ([#76](https://github.com/jordanpg/phonocompressor/issues/76))
  - Record size, gzip size and held-out accuracy for each.
  - For the smallest setting that passes the accuracy part of the gate, run `phono eval` (298 and 34) and list every changed top answer with its old and new scores.
  - If it passes the lossy gate, make it the default. Write the results table up in PLAN.md.

  **Done** (`cbf0282`). The default is **10 bits** (user's choice, 2026-11-29).

  | Bits | Raw | gzip -9 -n | Held-out | `phono eval` answers changed (of 298) |
  |---|---|---|---|---|
  | f32 | 7,960,427 B | 4,503,730 B | 66.0 / 9.4 | — |
  | 16 | 7,288,896 B | 4,302,421 B | 66.0 / 9.4 | |
  | 12 | 5,965,063 B | 3,272,086 B | 66.0 / 9.4 | |
  | **10** | **5,809,689 B** | **3,028,319 B** | 66.0 / 9.4 | **4** |
  | 8 | 4,903,225 B | 2,651,781 B | 66.2 / 9.4 | 22 |
  | 7 | 4,900,461 B | 2,552,252 B | 65.7 / 9.5 (fails) | |

  - **10 bits:** 4 answers changed, 1 of them in the 34 (key 81). Re-scored by the unquantized model, 3 are within 0.003 (key 81 ties at 0.816) and 1 is at −0.040 (`uf4fa645a`).
  - **8 bits:** 22 answers changed, none in the 34. Every one is lower by the unquantized model (mean −0.021, worst −0.067). By the 8-bit model it's the reverse: 20 of 22 are higher. Many changes drop the space between words. Left for a possible live check.
  - **Mean predicted fidelity (ours):**

    | Run | All 298 | The 34 |
    |---|---|---|
    | Before | 0.9546 | 0.9613 |
    | 10 bits | 0.9545 | 0.9613 |
    | 8 bits | 0.9554 | 0.9613 |

    The community's mean moves with the G2P too (0.8624 → 0.8615 at 10 bits). Unchanged answers' predicted scores drift by up to ±0.03 at 8 bits.
  - **Load time:** no measurable change. The machine was busy (load average about 2); back to back, f32 and 10-bit loads overlapped (native 0.21–0.31 s for both). Re-time when idle in Phase 4.
  - **Files:** `target/shrink-data/phase3/` has `sweep.tsv`, `q*.bin`, `eval-q8.txt`, `eval-q10.txt`, `changed.tsv`, `changed10.tsv` and `cross.tsv`.

### Verification

- [x] The default setting passes the lossy gate in `spec.md` against the Phase 2 baseline, or quantization stays off with the reason recorded.
- [x] Repro, CLI e2e, WASM check and parity pass with the new default.

## Phase 4: Entropy pruning

Drop n-grams that barely change the model. The most lossy stage; it ships only if it passes the gate.

### Tasks

- [-] Task 4.1: Implement relative-entropy (Stolcke 1998) pruning as a pass after training (`crates/core/src/g2p.rs`), with a `phono-build --g2p-prune <threshold>` option (0 = off): ([#77](https://github.com/jordanpg/phonocompressor/issues/77))
  - Prune only n-grams that no kept higher-order n-gram extends.
  - Recompute γ for every context that lost followers, and drop contexts left with nothing.
  - Tests: threshold 0 is a no-op; on a toy model every pruned context's distribution still sums to 1 (within f32 error); kept n-grams keep their probabilities; the output is deterministic.

  **Dropped (2026-11-29, user's decision).** The research sweep in task 4.2 found no threshold that passes the gate and shrinks the gzipped file, so the option would never be used. `[-]` marks a dropped task.
- [x] Task 4.2: Sweep a few thresholds on top of the Phase 3 default: ([#78](https://github.com/jordanpg/phonocompressor/issues/78))
  - Record the n-gram counts, size, gzip size and held-out accuracy for each.
  - For the largest threshold that passes the accuracy part of the gate, run `phono eval` and list the changed top answers.
  - Make it the default only if it passes the lossy gate; otherwise leave pruning off. Either way, write the table up in PLAN.md.

  **Done as a scratch sweep; pruning stays off.**
  - **Method:** Stolcke relative-entropy pruning of the f32 model, written outside the repo; the program is kept in `target/shrink-data/phase4/prune-sweep.rs`. An n-gram is pruned only if no kept higher-order n-gram extends it. Backoff weights are recomputed bottom-up from the kept n-grams. Then each model is quantized to 10 bits and written as a real `phono.bin`.
  - **Sanity check:** on the unpruned model, the recomputed weights match the stored ones to within 8.9e-5 nats.
  - **Gate:** ≥ 65.79% word accuracy and ≤ 9.52% phone error rate, against Phase 2's 65.99 / 9.42. All files are 10-bit.

  | Pruned | θ | N-grams | Held-out | Raw | gzip -9 -n |
  |---|---|---|---|---|---|
  | none (default) | — | 695,204 | 65.99 / 9.42 | 5,809,689 B | 3,028,319 B |
  | all orders | 1e-9 | 672,267 | 65.79 / 9.44 (at the limit) | 5,715,873 B | 3,063,473 B (larger) |
  | all orders | 1e-8 | 575,717 | 65.63 / 9.44 ❌ | 5,316,021 B | 2,815,587 B |
  | all orders | 1e-7 | 341,317 | 63.67 / 9.81 ❌ | 4,313,969 B | 2,219,040 B |
  | all orders | 3e-7 | 226,620 | 60.82 / 10.47 ❌ | 3,805,801 B | |
  | all orders | 1e-6 | 133,738 | 56.70 / 11.68 ❌ | 3,390,773 B | |
  | all orders | 1e-5 | 37,272 | 43.54 / 15.95 ❌ | 2,962,801 B | |
  | top order only | 1e-9 | 675,030 | 65.83 / 9.43 | 5,728,614 B | 3,066,558 B (larger) |
  | top order only | 1e-8 | 597,912 | 65.67 / 9.43 ❌ | 5,417,395 B | 2,871,435 B |
  | top order only | 1e-7 | 461,339 | 64.31 / 9.76 ❌ | 4,858,464 B | 2,500,771 B |

  - **Results:** the only thresholds within the gate make the download larger, because recomputed backoff weights repeat less, so gzip packs them worse. Every threshold that saves bytes costs 0.3 points or more of word accuracy for a 5–7% gzip saving.
  - **Why:** this is the known poor fit between entropy pruning and Kneser-Ney smoothing (Chelba et al. 2010). KN's lower orders are continuation distributions, which back off badly once higher n-grams are removed.
  - **No `phono eval`:** no candidate passed the accuracy part of the gate, so there was nothing to run it on.

### Verification

- [x] The final default passes the lossy gate against the Phase 2 baseline. The combined quantization and pruning effect is what's checked, not each stage alone. With no pruning, the default is Phase 3's 10-bit model: 66.0% / 9.4% held-out, 4 of 298 eval answers changed.
- [x] Repro, CLI e2e, WASM check and parity pass (task 3.2, unchanged since), and load times are recorded. On an idle machine (load average 0.5, 2026-11-29), back to back: native 0.20 s for both f32 and 10-bit; WASM medians 350–418 ms (f32) and 366–408 ms (10-bit). No measurable difference. Absolute times vary with the machine (0.13 s / 204 ms at the baseline), so only back-to-back runs are compared.

## Phase 5: Docs and release

### Tasks

- [x] Task 5.1: Update the sizes and descriptions: ([#79](https://github.com/jordanpg/phonocompressor/issues/79))
  - PLAN.md: the v3 note, next-steps item 4 (done, with the final numbers), and the Phase 3 size table and download estimate
  - `conductor/product.md` and `conductor/tech-stack.md`: the data file size and table layout
  - `docs/RELEASES.md`, if anything in it depends on the format, and the README if it quotes sizes

  **Done.** Updated:
  - PLAN.md: the v3 note, next-steps item 4 (marked done), the WASM decision and the Phase 3 download estimate. The dated browser-measurement table is left as measured, with a note added below it.
  - `conductor/product.md`, `conductor/tech-stack.md` and `conductor/index.md`.
  - RELEASES.md's and `crates/wasm/src/lib.rs`'s `version()` example (`data v3`).
  - The README quotes no sizes.
  - RELEASES.md's `gh release download phono-data/v2.0.0` examples (lines 40 and 96) change to `v3.0.0` in task 5.2, once that release exists.

- [x] Task 5.2: After the PR merges, and only with the user's explicit OK for the tag push: ([#80](https://github.com/jordanpg/phonocompressor/issues/80))
  - Release `phono-data/v3.0.0` from `main`, and verify its `SHA256SUMS` and manifest (format 3, sizes).
  - Re-run the Pages workflow, and check that `https://jordanpg.github.io/phonocompressor/phono.bin` serves the v3 file (size, `content-encoding`) and that the test page loads it.

  **Done (2026-11-29).**
  - **Release:** PR #83 merged as `2dac16f`, and CI on `main` passed. `phono-data/v3.0.0` was tagged on it (annotated, pushed alone, with the user's OK) and released by run 46231427880. `sha256sum -c SHA256SUMS` passes. The manifest gives format 3, source `2dac16f30d9f`, and `phono.bin.gz` at 3,024,930 B (5,809,689 B unpacked, SHA-256 `ed87d4d8…16c9`): the same file as the PR's dry run and a clean local build.
  - **Pages:** run 46231603971. `/phono.bin` is served with `content-encoding: gzip`, 3,050,593 B on the wire (6,925,601 before), and decodes to the release's file. The deployed `.wasm` reports `0.1.0 (data v3)`, decodes the deployed data, and gives the CLI's top 3 for "bad dream".
  - **RELEASES.md:** its examples now use the v3 line (`347d7b0`).

### Verification

- [x] The release exists and checks out, and Pages serves it.
- [x] #3 is closed with before/after numbers (raw, gzip, held-out accuracy, eval changes). PR #83 closed it on merge, and a comment gives the numbers.

## Final Verification

- [x] All acceptance criteria in `spec.md` met. Pruning was tried and not adopted, and the size report lists the G2P tables by column (see `spec.md`).
- [x] Tests passing (`mise run ci`), and CLI e2e, WASM check and parity, locally and in CI on PR #83 and `main`.
- [x] Documentation updated
- [x] Ready for review (merged as PR #83)

---

_Generated by Conductor. Tasks will be marked [~] in progress and [x] complete._
