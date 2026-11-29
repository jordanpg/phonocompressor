# Specification: Shrink phono.bin

**Track ID:** shrink-data_20261128
**Type:** Chore
**Created:** 2026-11-28
**Status:** Complete (2026-11-29; `phono-data/v3.0.0` released)
**Issue:** [#3 Shrink phono.bin from 12.5 MB](https://github.com/jordanpg/phonocompressor/issues/3) (part of [#1](https://github.com/jordanpg/phonocompressor/issues/1))

## Summary

Make `phono.bin` smaller, since every browser that opens the web tool downloads it. First change the G2P tables to a lossless layout. Then quantize the log-probs, and keep that only if it passes an accuracy gate. Last, try entropy pruning under the same gate. The track ends with a `phono-data/v3.0.0` release so Pages can serve the new format.

## Context

- **Size today** (built 2026-11-28 from `ff3c7df`): 12,642,247 bytes raw. `gzip -9` gives 6.97 MB and `xz -9` 5.07 MB. GitHub Pages already gzips it on the wire (`content-encoding: gzip`, 6.93 MB transferred), and releases ship `phono.bin.gz`. So the download that matters is the gzipped size. Both are reported.
- **Where it goes** (measured by `phono-build`'s size report, task 1.1). The G2P model has 1,676 units (11-bit ids), order 5, and 696,880 n-grams (22,094 / 106,088 / 233,671 / 333,351 by context length).
  - `grams` is 6.92 MB (54.7%): 0.15 / 0.89 / 2.27 / 3.61 MB by context length. Postcard writes each packed u64 key as a 4–8 byte varint, plus a fixed 4-byte f32.
  - `backoff` is 2.95 MB (23.4%): 0.01 / 0.15 / 0.83 / 1.97 MB. Every context is also the prefix of an n-gram one level up, so its key bits are stored twice.
  - The lexicon is 2.19 MB (17.4%), larger than first estimated. Translit is 0.46 MB, features 0.09 MB, and units, counts and unigram 0.02 MB.
- **G2P held-out baseline:** 66.0% word accuracy and 9.4% phone error rate on 2,499 words.
- **Runtime:** `G2p::new` already loads the sorted `Vec<(u64, f32)>` tables into `KeyMap<f32>` hash maps, and `logp` treats a missing backoff context as ln γ = 0. So the file layout can change without touching lookups or search.
- **Releases** (`docs/RELEASES.md`): the data major equals `FORMAT_VERSION` (2 now). The Pages workflow mirrors the newest release whose major equals the format the deployed engine reads. A format bump therefore needs a `phono-data/v3.0.0` release before Pages can deploy again. Builds must stay byte-reproducible (`//crates/builder:repro`).

## Motivation

The web tool (#1) downloads `phono.bin` on first visit: about 7 MB gzipped, against 0.15 MB for the `.wasm`. Nearly all of it is G2P table overhead (keys stored twice and wider than needed, full f32 precision), not information the engine uses.

## Acceptance Criteria

- [x] **Measured breakdown.** Since format 3, the G2P tables are listed by column, not by level. `phono-build` reports the serialized size of each part of `Data`, and of each G2P table level, so every stage's gain is a number rather than an estimate.
- [x] **Lossless layout.** The G2P n-grams and backoff weights are stored as a context trie: each context once, with its backoff weight and its followers as unit ids. The values stay f32. The loaded `G2pModel` lookup tables equal today's exactly, held-out accuracy stays 66.0% / 9.4%, and `phono eval` output is identical on all 298 entries.
- [x] **Quantized log-probs, gated.** Shipped at 10 bits, with a Lloyd codebook per table. Log-probs and backoff weights are stored as quantized codes with a codebook per table level, and dequantized at load. Options to compare: u16, and 8-bit with fewer bits where they suffice. The chosen setting ships only if it passes the lossy gate below.
- [x] **Entropy pruning, gated.** Tried, and not adopted: no threshold passed the gate and shrank the gzipped file (task 4.2). Relative-entropy (Stolcke) pruning of the n-gram tables is tried at a few thresholds. A threshold ships only if it passes the lossy gate; otherwise the experiment is recorded and pruning is left off.
- [x] **Lossy gate** (each lossy stage, against the lossless baseline):
  - Held-out word accuracy drops by at most 0.2 points, and phone error rate rises by at most 0.1 points.
  - Every changed `phono eval` top answer (all 298 entries, and the hand-picked 34 summarized separately) is listed with its old and new scores and judged no worse.
- [x] **Format bump.** `data::FORMAT_VERSION` is 3. A v2 file is rejected with the existing "rebuild it" error. Two builds stay byte-identical (`//crates/builder:repro`).
- [x] **No regressions elsewhere.** Load time was measured in Node, not on the test page (no Chrome here). Back to back, there was no measurable difference. CLI e2e, WASM check and parity, and `mise run ci` pass. Data load time (`Engine::new` on the test page, and native `phono` start-up) is reported before and after, and isn't noticeably worse.
- [x] **Docs.** PLAN.md (v3 note, next-steps item 4, the Phase 3 size table), `conductor/product.md` and `conductor/tech-stack.md` carry the new sizes, and each stage's results are written up in PLAN.md.
- [x] **Release.** After the PR merges, and with the user's go-ahead for the tag push, `phono-data/v3.0.0` is released from `main` and verified. Pages is then re-run and serves the v3 file.

## Dependencies

- Existing code:
  - `G2pModel`, `G2p::new`, `into_model` and `logp` (`crates/core/src/g2p.rs`)
  - `Data`, `FORMAT_VERSION` and `sorted_map` (`crates/core/src/data.rs`)
  - the builder's training and held-out `evaluate` (`crates/builder/src/main.rs`)
  - `release-data.yml`, `pages.yml`, and `docs/RELEASES.md`
- No incomplete track. `phono eval` needs `sample/library.json` in the worktree (shared by the post-checkout hook).

## Out of Scope

- Changing G2P training itself: order, alignment, units, or smoothing.
- Changing how lookups work at run time. Tables are still loaded into `KeyMap`s, and keeping a compact trie in memory (WASM heap use) would be a separate issue.
- Shrinking the lexicon, features or translit beyond what the breakdown shows is cheap. If one turns out large, it becomes a follow-up issue.
- Changing release compression (for example xz or brotli assets) or the web client's download and caching (#1).
- The `.wasm` bundle size.

## Technical Notes

- **On-disk vs in-memory.** Add a serialized form of the G2P tables, either a `G2pTables` struct or `serialize_with`/`deserialize_with` on `G2pModel`. It converts to and from the existing sorted `(u64, f32)` vectors, so `G2pModel`'s public shape, training and lookups stay as they are.
- **Trie layout** (as built in task 2.1). Level k holds the contexts of k units, in key order, stored column by column:
  - `counts`: one follower count per n-gram of the level below (per unit for k = 1), or 0 if it isn't a context. A k-unit context is nearly always a k-unit n-gram one level down, so most contexts need no key.
  - `orphans`: (packed key, count) for the contexts that aren't. In the shipped model these are the 13 all-boundary histories.
  - `backoff`: ln γ per context.
  - `followers`: unit ids, each stored as the difference from the previous follower in its context.
  - `logp`: one per follower.

  Measured on the real model, this was the smallest of the candidates after gzip: 3.30 MB, against 3.73 MB for delta-coded context keys column by column, 4.15 MB for the same interleaved, and 4.21 MB for front-coded context units.
  - **Deviation from the first draft:** a context with followers but no backoff weight, or with a weight but no followers, can't be stored. Training never makes one (checked on every level of the shipped model). The encoder returns an error instead of round-tripping it, and a test covers that.
  - Decoding checks every count, length, order and id, so a corrupt file is an error, never a panic.
- **Quantization** (as built in task 3.1). Use a codebook per table, that is per level and per kind (log-prob vs backoff). Each codebook minimizes squared error: Lloyd's algorithm in 1-D, started from equal-population bins, with a fixed number of iterations and no random seeds, so repro holds. Values are snapped in memory, so the model the builder evaluates is the one that ships. Store codebook plus codes, and decode to f32 at load. Plain equal-population bins failed the gate at 8 bits in the research sweep (65.63% / 9.51%).
- **Pruning.** Use Stolcke 1998. Prune an n-gram only if no kept higher-order n-gram extends it, recompute γ for every context that lost followers, and drop contexts left with nothing. Record thresholds against size and accuracy in a table.
- **Measuring.** Report raw and `gzip -9 -n` bytes for every stage. Run held-out accuracy from the builder output, and `phono eval --export` diffs before and after, for all 298 entries and `--subset tools/library-keys.tsv`.
- **Release order.** The format bump lands in the PR. The v3.0.0 tag is pushed from `main` only after merge, with the user's explicit OK (an outward-facing step). Pages is then re-run manually.

---

_Generated by Conductor. Review and edit as needed._
