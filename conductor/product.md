# Product Definition

## Overview

**Name:** phonocompressor

**One line:** A phonetic compression engine (Rust: a native CLI and a browser binding, also packaged for npm, with the web tool planned) that searches for short exotic-character strings whose TTS reading matches a target phrase.

**How it works, briefly:** ElevenLabs' Flash and Turbo models (v2 and v2.5), and for most scripts Multilingual v2, transliterate unfamiliar scripts into Latin letters and read the result as English spelling. The engine turns an English phrase into target phones, searches for strings whose transliteration spells those sounds within a budget (configurable, default 6, spaces count) counted in graphemes as the chat's character counter counts them, or in codepoints for long-form TTS, predicts how the TTS will read each candidate, and returns the top N. TTS output is not deterministic, so it returns several guesses rather than one answer. Example: "hundred thousand apartments" → `҈㌀s` (3 characters). Counting graphemes, combining Latin letters ride free on the character before them (`wͪͤͬͤ` reads "where" in one grapheme).

Full design, experiments and decision history: [`docs/PLAN.md`](../docs/PLAN.md).

## Problem

Live-chat TTS messages (e.g. Twitch) have a tiny character budget, and no tool finds the shortest string a specific TTS model will read as a given phrase. People hand-craft these messages by trial and error instead, which is slow, costs synthesis credits, and gives inconsistent results.

## Users

### Primary: chat viewers

- **Who:** Viewers in live-stream chats who send TTS messages.
- **Goal:** Type a phrase, get a few short strings that the stream's TTS will read back as that phrase.
- **Pain points:** Character limits; no way to predict what the TTS will say without paying to hear it.
- **How they use it:** The planned in-browser web tool. No install, no account, no API key.

### Secondary: the developer/researcher

- **Who:** The maintainer, running the CLI and the Python harness.
- **Goal:** Calibrate the engine against real ElevenLabs output and improve it, one measured change at a time.
- **How they use it:** `phono compress/score/read/eval/calibrate/fit`, plus `//tools:synth/transcribe/report` within the ElevenLabs free tier.

## Goals

1. **Ship the WASM web tool (Phase 3).** Run the engine fully in the browser. The binding (`crates/wasm`) works and matches the CLI, and the `phonocompressor` npm package (`packages/phonocompressor`) wraps it in a Web Worker client for any page; the front end (`web/`) is scaffolded on that package at parity with the test page, and its real UI is next.
2. **Add more TTS models.** Calibrate more ElevenLabs models as new `ModelProfile`s. `eleven_multilingual_v2` was the second (`multilingual-v2_20261125`), the English-only Flash v2 and Turbo v2 the third (`v2-models_20261228`). Each needs an exp0-style probe, a community-message run, a replay of earlier answers for fitting, and a live check. v3/v4 also need reading model N.
3. **Beat hand-made messages.** Keep matching or beating hand-crafted reference messages on intelligibility of real TTS output.

## Current status (2026-12-29)

- Phase 0 (harness, reading-model experiment) and Phase 1 (native CLI search) are done. The CLI runs end to end in about 4–12 s per short phrase (release build; 1.5–3 s before it counted graphemes and searched jamo).
- Phase 2 is partly done: an order-5 Kneser-Ney G2P handles unknown words. Reading model N (native readings for v3/v4) is not started.
- Phase 3 (WASM): the binding is done (`wasm-binding_20261125`, #14): typed `compress()`, CLI parity, a Worker test page, measured in Chrome and Firefox. The Svelte front end is scaffolded (`web-scaffold_20261129`, #88): `web/` does what the test page does, with the engine in a Web Worker; the notices for its bundled JavaScript (#96) and a manual GitHub Pages deploy are done. The engine is the `phonocompressor` npm package (`engine-package_20261213`, #112), which `web/` uses through an aube workspace; 0.1.0 is on npm (#125, 2026-12-16). Its versions and changelog are managed with knope, and Knope Bot's release PR cuts the next releases (`knope-releases_20261216`, #128). The real UI is not started.
- Three profiles cover five models: `eleven_flash_v2_5` (the default) with `eleven_turbo_v2_5`, `eleven_flash_v2` with `eleven_turbo_v2` (since `v2-models_20261228`, #147), and `eleven_multilingual_v2` (since `multilingual-v2_20261125`, #6). The CLI, the binding and the web tool's model select offer these; other models are rejected.
- Long phrases: with conjoining jamo on by default on Flash and Turbo (exp26), phrases of about 60 letters fit 6 graphemes and are heard at 0.81–0.83, against 0.70–0.77 for the community's own long messages.
- On Multilingual v2 (exp14), the engine's answers beat the community's messages (phone fidelity 0.774 vs 0.739, Whisper 0.803 vs 0.734), level with Flash's answers played on that model. The model reads everything about 0.07 worse than Flash.

## Success metrics

All measured on real ElevenLabs clips (Flash v2.5), transcribed locally, over the community library: 298 entries in `sample/library.json` (`mise run //tools:fetch-library`, gitignored). The 34 hand-picked messages that exp1–exp10 used stay a named subset (`tools/library-keys.tsv`), so older results stay comparable.

| Metric | Latest: all 298 (exp15–exp16, phono v6) | Community, all 298 | Latest: the 34 | Community, the 34 (exp1) | Target |
|---|---|---|---|---|---|
| Whisper similarity to the phrase | 0.881 | 0.864 | 0.893 | 0.847 | ≥ community, and rising |
| Phone fidelity (wav2vec2) | 0.828 | 0.824 | 0.840 | 0.791 | ≥ community, and rising |
| Credits per experiment | 14 (exp7) to 1971 (exp16) | — | — | — | Stay within the 10,000/month free tier |

Over the whole library the engine is only level with the community. Its lead on the 34 (exp5–exp8) does not carry over: see `docs/PLAN.md`, "exp16 result".

Since grapheme counting (#98), the metrics are measured in the chat's unit. On 74 library keys in exp22 (the 34, plus the 40 with the largest predicted gain), grapheme-mode answers are heard at Whisper/phone mean 0.856 on Flash v2.5 and 0.864 on Turbo v2.5, against 0.796 and 0.794 for codepoint-mode answers. See `docs/PLAN.md`, "exp22 result" and "Counting graphemes". On the same 74 keys, exp26 heard the current engine at 0.859 on Flash v2.5, 0.864 on Turbo v2.5, 0.848 on Flash v2 and 0.849 on Turbo v2; the community's messages are at 0.808 on Flash v2.5 and 0.778 on both v2 models ("exp26 result").

**North star:** a viewer hears the intended phrase on the first try.

Secondary measures: prediction quality of the scorer on unseen clips (Pearson/Spearman), within-phrase ranking accuracy, native time per phrase, and (for the web tool) data file and bundle size. The data file is 5.8 MB, 3.0 MB gzipped, since data format 3 (#3); it was 12.6 MB.

## Scope

### In scope

- English input phrases.
- ElevenLabs TTS models that have a calibrated `ModelProfile`.
- A configurable budget (default 6), in graphemes (the default, as the chat counts) or codepoints (long-form TTS), with a 500-codepoint cap in both.
- Top-N results with scores.

### Out of scope today

- Non-English input.
- TTS providers other than ElevenLabs. Nothing in the repo supports them yet, and each would need its own measurement work, not just a new profile. The design should not rule them out (see [product-guidelines.md](./product-guidelines.md)).
- A server or hosted API. Everything shipped runs client-side.

### Known failure modes

Voicing swaps, ambiguous spellings and rare scripts. See PLAN.md.
