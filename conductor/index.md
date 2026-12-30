# Conductor - phonocompressor

Navigation hub for project context.

## Quick Links

- [Product Definition](./product.md)
- [Product Guidelines](./product-guidelines.md)
- [Tech Stack](./tech-stack.md)
- [Workflow](./workflow.md)
- [Tracks](./tracks.md)

Design, experiment results and decision history: [`docs/PLAN.md`](../docs/PLAN.md).

Tickets: [issues](https://github.com/jordanpg/phonocompressor/issues) (public) on the [project board](https://github.com/users/jordanpg/projects/8) (private). How tracks and tasks map to issues: [`workflow.md`](./workflow.md#issues-and-the-project-board).

## Style Guides

- [General](./code_styleguides/general.md)
- [Rust](./code_styleguides/rust.md)
- [Python](./code_styleguides/python.md) (`tools/` harness)
- [TypeScript](./code_styleguides/typescript.md) (`packages/phonocompressor`, `web/`)

Each guide starts with a "phonocompressor overrides" section; the repo's tool configs (`rustfmt.toml`, `[tool.ruff]`, the `mise.toml` tasks at the root and in `tools/`) win over the guides.

## Active Tracks

<!-- Auto-populated by /conductor:new-track -->

- [x] [Calibrate Flash v2 and Turbo v2, with an exact tiler for long phrases](./tracks/v2-models_20261228/index.md) (`v2-models_20261228`, [#147](https://github.com/jordanpg/phonocompressor/issues/147)): hear long 6-grapheme messages on Flash/Turbo v2 and v2.5 (exp23), make the spelled tiler exact with jamo and combining letters ([#122](https://github.com/jordanpg/phonocompressor/issues/122)), calibrate a profile for the English-only v2 models (exp24–exp25), then a live check that sets the jamo default (exp26): on by default on Flash and Turbo. 13/13 tasks; complete.

- [x] [Count the budget in grapheme clusters](./tracks/grapheme-count_20261212/index.md) (`grapheme-count_20261212`, [#98](https://github.com/jordanpg/phonocompressor/issues/98)): count the budget in grapheme clusters as the chat's counter does, with combining Latin letters and Hangul jamo joining for free; grapheme mode becomes the default and codepoint mode stays for long-form TTS (500-codepoint cap in both). 10/10 tasks; complete (PR [#124](https://github.com/jordanpg/phonocompressor/pull/124)).

- [x] [Scaffold the Svelte front end](./tracks/_archive/web-scaffold_20261129/index.md) (`web-scaffold_20261129`, [#88](https://github.com/jordanpg/phonocompressor/issues/88), part of [#1](https://github.com/jordanpg/phonocompressor/issues/1)): `web/` as a standalone aube project (Svelte 5 + Vite 8, no SvelteKit) at parity with the wasm test page, with a framework-free engine Worker, mise tasks and Prettier/ESLint. 7/7 tasks; complete (follow-up [#96](https://github.com/jordanpg/phonocompressor/issues/96)).

- [x] [Use the full community sample library](./tracks/community-library_20261126/index.md) (`community-library_20261126`, [#39](https://github.com/jordanpg/phonocompressor/issues/39)): fetch the full community library (298 entries) locally, baseline it offline, probe low-scoring scripts live, run the rest and refit (not adopted). 8/8 tasks.

## Archived Tracks

- [x] [Manage the engine package's versions and changelog with knope](./tracks/_archive/knope-releases_20261216/index.md) (`knope-releases_20261216`, [#128](https://github.com/jordanpg/phonocompressor/issues/128)): knope bumps the Cargo workspace and `phonocompressor` package versions together and writes the package's CHANGELOG from change files and conventional commits. Knope Bot's release PR tags `phonocompressor/vX.Y.Z` and starts the npm publish. The Conductor commit rules change to fit. `phono-data` stays manual and `phono-cli` waits for dist. 7/7 tasks; complete (PR [#136](https://github.com/jordanpg/phonocompressor/pull/136); follow-up [#137](https://github.com/jordanpg/phonocompressor/issues/137): 0.1.1 released with provenance, by hand after the bot mis-tagged 0.1.2; the bot counts from the Latest GitHub Release).

- [x] [Extract the engine into the phonocompressor npm package](./tracks/_archive/engine-package_20261213/index.md) (`engine-package_20261213`, [#112](https://github.com/jordanpg/phonocompressor/issues/112), part of [#1](https://github.com/jordanpg/phonocompressor/issues/1)): move the binding and the framework-free Worker/`EngineClient` into `packages/phonocompressor/`, consumed by `web/` through a root aube workspace with per-project lockfiles; publish-ready (pack checks, consumer smoke test, dry-run publish workflow) but not published. 9/9 tasks; complete (follow-up [#125](https://github.com/jordanpg/phonocompressor/issues/125), the first publish).

- [x] [Shrink phono.bin](./tracks/_archive/shrink-data_20261128/index.md) (`shrink-data_20261128`, [#3](https://github.com/jordanpg/phonocompressor/issues/3), part of [#1](https://github.com/jordanpg/phonocompressor/issues/1)): lossless context-trie layout for the G2P tables (format v3), then quantized log-probs and entropy pruning, each gated on held-out accuracy and `phono eval`; released as [`phono-data/v3.0.0`](https://github.com/jordanpg/phonocompressor/releases/tag/phono-data/v3.0.0). 8/9 tasks, 1 dropped (pruning not adopted); complete.

- [x] [Publish the runtime data release](./tracks/_archive/data-release_20261127/index.md) (`data-release_20261127`, [#9](https://github.com/jordanpg/phonocompressor/issues/9)): byte-reproducible `phono.bin` published as `phono-data/vX.Y.Z` GitHub Releases (gzip, manifest, data notices, checksums), a tag ruleset, and `docs/RELEASES.md` as the contract for the web tool. 8/8 tasks, complete; first release [`phono-data/v2.0.0`](https://github.com/jordanpg/phonocompressor/releases/tag/phono-data/v2.0.0).

- [x] [Calibrate a second ElevenLabs model (Multilingual v2)](./tracks/_archive/multilingual-v2_20261125/index.md) (`multilingual-v2_20261125`, [#6](https://github.com/jordanpg/phonocompressor/issues/6)): exp11–exp14 on `eleven_multilingual_v2` and its `ModelProfile` (own script table, symbol words and glued-digit rule; Flash's weights after a fit found no held-out gain). 9/9 tasks, complete.

- [x] [Build the WASM binding](./tracks/_archive/wasm-binding_20261125/index.md) (`wasm-binding_20261125`, [#14](https://github.com/jordanpg/phonocompressor/issues/14), part of [#1](https://github.com/jordanpg/phonocompressor/issues/1)): `crates/wasm` binding, CLI parity check and a Worker test page. 9/9 tasks, complete.

## Project Status

- Phases 0–1 done: native CLI works end to end on `eleven_flash_v2_5`; `eleven_turbo_v2_5`, `eleven_flash_v2`, `eleven_turbo_v2` and `eleven_multilingual_v2` are calibrated too (`--model`).
- Phase 2 partly done (KN G2P shipped; reading model N not started).
- Phase 3: WASM binding built (`wasm-binding_20261125`); front end scaffolded (`web-scaffold_20261129`, #88); the engine is the `phonocompressor` npm package (`engine-package_20261213`, #112), publish-ready; the real UI follows.
- Data format 3 (`shrink-data_20261128`, #3): `phono.bin` is 5.8 MB, 3.0 MB gzipped (was 12.6 / 7.0), using a G2P context trie with 10-bit quantized values. Released as [`phono-data/v3.0.0`](https://github.com/jordanpg/phonocompressor/releases/tag/phono-data/v3.0.0) and served by Pages.
- Runtime data published as `phono-data/vX.Y.Z` GitHub Releases, built in CI from the tag (`data-release_20261127`, [`docs/RELEASES.md`](../docs/RELEASES.md)); first release [`phono-data/v2.0.0`](https://github.com/jordanpg/phonocompressor/releases/tag/phono-data/v2.0.0).

## Commands

```sh
mise run data                                          # build data/generated/phono.bin
mise run phono compress 'bad dream'                    # use the engine
mise run ci                                            # fmt:check, lint, test, wasm32, package and web checks (= CI on main)
mise run ci:affected                                   # the same, only in projects changed since origin/main
mise run phono eval                                    # engine regression check
mise run //crates/builder:repro                        # check two phono.bin builds are byte-identical
mise run //crates/builder:release-data 2.0.0           # write a phono-data release to target/phono-data/
```

## Getting Started

Run `/conductor:new-track` to create your first feature track.
