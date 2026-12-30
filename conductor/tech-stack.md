# Tech Stack

## Overview

| Layer | Choice | Status |
|---|---|---|
| Engine | Rust (edition 2024, stable) | Working |
| Data build | Rust (`phono-builder`) | Working |
| CLI | Rust (`phono-cli`, clap) | Working |
| Browser binding | Rust (`phono-wasm`, wasm-bindgen + tsify) | Working: matches the CLI, runs in Chrome and Firefox |
| Test harness | Python ≥ 3.13 (uv) | Working |
| Engine package | `phonocompressor` npm package in `packages/phonocompressor/` (TypeScript, tsc): the binding plus a Web Worker client | On npm since 0.1.0, 2026-12-16 (`engine-package_20261213`, #112; first publish #125) |
| Web front end | TypeScript + Svelte 5 + Vite 8 in `web/`, over the `phonocompressor` package (aube workspace) | Scaffolded: test-page parity (`web-scaffold_20261129`, #88); the real UI is planned |
| Backend | None: the engine runs client-side | — |
| Database | None: one postcard-encoded data file | — |
| Hosting | GitHub Pages (static) | `pages.yml` deploys `web/` (manual runs) |
| CI | GitHub Actions (`.github/workflows/ci.yml`), through mise | Working |
| Data releases | GitHub Releases tagged `phono-data/vX.Y.Z`, built by `.github/workflows/release-data.yml` (`docs/RELEASES.md`) | Working; first release `phono-data/v2.0.0` |
| npm releases | `phonocompressor` on npm, tagged `phonocompressor/vX.Y.Z`, published by `.github/workflows/publish-npm.yml` with provenance | Trusted publishing from 0.1.1; 0.1.0 was published by hand, without provenance (#125) |

## Rust workspace

Cargo workspace, `resolver = "3"`, version 0.1.0, license `Apache-2.0`.

| Crate | Binary | Purpose | Dependencies |
|---|---|---|---|
| `crates/core` (`phono-core`) | — | Phone features, G2P, reader, scorer, search. No I/O; builds for `wasm32`. | `serde` 1 (derive), `postcard` 1 (alloc), `unicode-segmentation` 1.14 (graphemes for the budget) |
| `crates/builder` (`phono-builder`) | `phono-build` | Builds `data/generated/phono.bin` from Phoible, CMUdict, the G2P model and the transliteration table; `--format-version` prints the data format. Tasks `repro` (two builds must be byte-identical) and `release-data` (`release-data.mjs`: writes a `phono-data` release) | `phono-core`, `clap` 4, `deunicode` 1.6 |
| `crates/cli` (`phono-cli`) | `phono` | `compress` (`--json`), `score`, `read`, `phones`, `spell`, `eval`, `calibrate`, `fit` | `phono-core`, `clap` 4, `serde_json` 1 |
| `crates/wasm` (`phono-wasm`) | — | Browser binding: `Engine` from the data file's bytes and a typed `compress()`; option checks. Also a test page (`www/`), its dev server (`serve.mjs`) and the third-party notices generator (`notices.mjs`, `about.toml`) | `phono-core`, `wasm-bindgen` =0.2.130, `tsify` 0.5 (`js`), `serde-wasm-bindgen` 0.6, `js-sys` 0.3 |

Build profiles: dependencies build at `opt-level = 2` and the workspace at `opt-level = 1` in dev builds, so the builder's G2P training stays usable without `--release`.

### Data file

- `data/generated/phono.bin`, postcard-encoded, built by `mise run data` (about 15 s). Not committed.
- 5.8 MB, 3.0 MB gzipped, since data format 3 (#3, track `shrink-data_20261128`); it was 12.6 MB.
  - **The G2P n-gram tables are a context trie:** each context is a follower count against the level below, then column by column. Log-probs and backoff weights are quantized to 10 bits, with a Lloyd codebook per table (`phono-build --g2p-quant-bits`, 0 = f32). Held-out accuracy is unchanged.
  - **Entropy pruning was tried and not adopted:** it fails the accuracy gate before it saves any gzip.
  - **The largest part left is the CMUdict lexicon** (2.2 MB raw, #81).
- Byte-reproducible: `Translit.map` and `Lexicon.words` stay `HashMap`s but are written in key order (`data::sorted_map`), so the same commit always gives the same bytes. `mise run //crates/builder:repro` checks a full build.
- Format `FORMAT_VERSION` (3, in `crates/core/src/data.rs`); an engine rejects any other, checking the version before decoding the rest. Published as `phono-data/vX.Y.Z` releases with major = format (`docs/RELEASES.md`).

### Data sources

| Source | Where | Used for | License |
|---|---|---|---|
| Phoible | `phoible/` (submodule) | Phone feature vectors / distance | CC BY 4.0 |
| CMUdict | `cmudict/` (submodule) | English pronunciations, G2P training | BSD-style |
| `deunicode` crate | Cargo | Transliteration table, plus overrides from exp10 in `crates/builder/src/translit.rs` | BSD-3-Clause |
| Python `unidecode` | `tools/` | Dev-only comparison; never feeds `phono.bin` | GPL-2.0+ |

## Python harness (`tools/`)

Package `phono-harness` 0.1.0, built with `uv_build`, run through the mise tasks in `tools/mise.toml` (`//tools:…`). Its virtualenv lives in `~/.cache/phonocompressor/tools-venv` (`UV_PROJECT_ENVIRONMENT`, set in `tools/mise.toml`).

| Dependency | Purpose |
|---|---|
| `httpx` ≥ 0.28 | ElevenLabs API |
| `numpy` ≥ 2.0 | Audio and metrics (`asr` group) |
| `torch` ≥ 2.6 | Local ASR, GPU intended (`asr` group) |
| `transformers` ≥ 4.56 | Whisper (words) and wav2vec2 (IPA phones) (`asr` group) |
| `unidecode` ≥ 1.3 | Dev-only reading-model-T predictions (GPL; never shipped) |

The ASR packages are a dependency group, `asr`, on by default (`default-groups`); `//tools:test` leaves it out (`--no-group asr`), so the tests and CI don't download torch.

Modules: `cli`, `elevenlabs`, `asr`, `cache`, `experiments`. Experiments are defined in `tools/experiments/exp*.toml`. Clips and transcripts are cached in `.cache/harness/`, and reports go to `tools/results/` (both gitignored).

## npm workspace (aube)

`aube-workspace.yaml` at the repo root lists `web` and `packages/*`, with `sharedWorkspaceLockfile: false`: each project keeps its own `aube-lock.yaml`, and there is no root lockfile (see the decision "An aube workspace with per-project lockfiles"). A root `node_modules/` holds aube's shared store (`.aube/`) and is gitignored. Installs are filtered to one project: `//packages/phonocompressor:install` runs `aube install --frozen-lockfile --filter phonocompressor`, and `//web:install` runs after it with `--filter 'phonocompressor-web...'` (web/ and the workspace packages it depends on), so the two never write the store at once. After an `aube add` in one project, check `git status` for the other project's lockfile: aube 2.12.0 can re-resolve an optional peer there too.

## Engine package (`packages/phonocompressor/`)

The npm package `phonocompressor`: the wasm-bindgen output of `crates/wasm` plus the framework-free Worker, message protocol and `EngineClient` that were `web/src/lib/engine/` until `engine-package_20261213`. Its tasks are in `packages/phonocompressor/mise.toml` (`//packages/phonocompressor:…`); its README is the user-facing documentation.

- **Exports:** `phonocompressor` (`EngineClient`, the `CompressOptions`, `Guess`, `Startup` and `CompressResult` types, and `DATA_FORMAT`); `phonocompressor/binding` (the raw `Engine`, `initSync` and `version`, for Node or a custom host); `phonocompressor/third-party-notices.html`. ESM only (`type: module`), no runtime dependencies, `engines.node >= 20` (the binding was run on Node 20, 22, 24 and 26).
- **No bundler-specific syntax:** the Worker and the `.wasm` load through `new URL("./…", import.meta.url)`, which the consumer's bundler resolves. Only Vite is tested: the smoke test showed Vite 8.4 needs no `optimizeDeps` setting: its dev server pre-bundles the package and the Worker and `.wasm` still load.
- **Build:** `gen` (`scripts/gen.mjs`) stages the binding (`phono_wasm.js`, `.d.ts`, `.wasm`) and its `third-party-notices.html` from `target/wasm-pkg` into `gen/` (gitignored), and writes `data-format.js` with `DATA_FORMAT` read from the binding's `version()`. `build` (`scripts/build.mjs`) runs plain `tsc` (ESM, `.d.ts`, source maps; `rootDirs` lets `src/` import `gen/`'s files as siblings) into `dist/`, then copies `gen/` in. No bundler, so `worker.js` stays its own file.
- **Version:** `package.json`'s version is the Cargo workspace version, since the package ships the crates' build; `//packages/phonocompressor:version` (`scripts/check-version.mjs`) fails if they differ.
- **Pack check:** `//packages/phonocompressor:pack` (`scripts/pack.mjs`) packs the package for real into a temp directory and fails unless the tarball holds exactly the files worked out from `src/` and `gen/` (each `src/X.ts` gives `dist/X.{js,d.ts}` and their maps, each `gen/` file lands in `dist/`, plus `LICENSE`, `README.md` and `package.json`), so a new module needs no edit to the check. Then publint (`--strict`) and `@arethetypeswrong/cli` (`--profile esm-only`, with the notices export excluded) run on the tarball. `//packages/phonocompressor:check` runs the build, the version check and the pack check; `ci` and `ci:affected` run it.
- **Consumer tests:** `//packages/phonocompressor:consumer` (`test/consumer.mjs`) installs the packed tarball with npm into a throwaway Vite 8.4 app in `target/phonocompressor-consumer`, outside the workspace. `:parity` (`test/parity.mjs`) runs `test/cases.json` through `phono compress --json` and the installed `phonocompressor/binding` under Node. `:smoke` (`test/smoke.mjs`) builds that app, serves it with `vite preview` and then the dev server, and runs one `compress` in headless Chrome over the DevTools protocol (Node's built-in WebSocket, no driver dependency), comparing the guesses with the CLI's. It launches `CHROME_BIN`, or `google-chrome` / `chromium` from `PATH`, or attaches to a running Chrome at `CHROME_CDP`. `:e2e` runs both on one install; CI's `wasm` job runs it.
- **Publishing:** `.github/workflows/publish-npm.yml` (see Infrastructure, and `docs/RELEASES.md`).

| Dev dependency | Purpose |
|---|---|
| `typescript` ~6.0.3 | The build (`tsc`) and its type check |
| `prettier` 3.10 | Formatting, 100 columns |
| `eslint` 10, `@eslint/js`, `typescript-eslint` 8.74, `globals` | Lint, with typescript-eslint's type-aware rules |
| `publint` 0.3.25 | Checks the tarball's `package.json` and `exports` against its files |
| `@arethetypeswrong/cli` 0.18.6 | Checks that each export's types resolve for ESM consumers |

`publint`'s and attw's dependency trees were checked by hand when they were added (62 packages: MIT, ISC, Apache-2.0, BSD-3-Clause and BlueOak-1.0.0; no GPL). They are dev tools and never ship.

## Web front end (`web/`)

An aube project in the workspace (`web/package.json`, `web/aube-lock.yaml`), with its tasks in `web/mise.toml` (`//web:…`). It depends on the engine package as `phonocompressor: workspace:*`, a link to `packages/phonocompressor`, and imports it from its `dist/`; the `web` tasks that need it build it first (`//packages/phonocompressor:build`, which builds the binding). Svelte 5 with runes and Vite 8, without SvelteKit: `index.html` and `src/main.ts` (`mount`) start one `App.svelte`. Today it does what the binding's test page does (form, results, start-up line, `?bench`); the real UI is a later track under #1.

- **Engine:** `EngineClient` from `phonocompressor`. The package's `worker.js` runs the binding in a module Web Worker: it fetches the `.wasm` and the data file, then `initSync` and `new Engine(bytes)`; the client sends the data URL in an `init` message and turns the replies into a `ready` promise and `request(phrase, options)`. `src/lib/engine-state.svelte.ts` wraps it for Svelte and adds the dev-only hints (which mise task to run when `phono.bin` or the package's build is missing).
- **Dev server:** Vite doesn't detect an aube workspace, so `vite.config.ts` adds the package's directory to `server.fs.allow`, where the Worker fetches the `.wasm` at run time.
- **Svelte state:** classes with `$state` fields (`EngineState`, `BenchState`) wrap the client; guesses and bench results are `$state.raw`; requests start from event handlers, not `$effect`.
- **Data and notices:** a Vite plugin (`web/vite/phono-assets.ts`) serves `/phono.bin` (from `data/generated/`) and `/third-party-notices.html` (the engine package's `third-party-notices.html` export) in `dev` and `preview`, under any base path. The build copies the notices into `dist/`; `phono.bin` stays out, since a deploy takes it from a `phono-data` release.
- **One build for any path:** `base: "./"`, so `dist/` works at `/` and at the Pages project path `/phonocompressor/`.
- **Size:** 55 KB of JS (21 KB gzipped), a 7.9 KB Worker chunk and the 526 KB `.wasm` (161 KB gzipped), next to 3.0 MB of gzipped data. In headless Chrome 158 the engine is ready in 0.24–0.45 s (decode 0.22–0.41 s) and first searches take 1.8–5.4 s, as the test page measured (PLAN.md, Phase 3).
- **Runtime dependencies:** only the engine package; Svelte compiles to a small runtime in the bundle. Every package below is a dev dependency.

| Dev dependency | Purpose |
|---|---|
| `svelte` 5.59, `@sveltejs/vite-plugin-svelte` 7.3 | Components (runes only) |
| `vite` 8.4 | Dev server and build (Rolldown) |
| `typescript` ~6.0.3, `svelte-check` 4.7, `@types/node` | Type checks: `svelte-check` for `src/`, `tsc` for the Node-side config and plugin |
| `prettier` 3.10, `prettier-plugin-svelte` 4.2 | Formatting, 100 columns |
| `eslint` 10, `@eslint/js`, `typescript-eslint` 8.74, `eslint-plugin-svelte` 3.24, `globals` | Lint, with typescript-eslint's type-aware rules |

## Infrastructure

- **Hosting:** GitHub Pages, serving the static web tool (HTML, JS, `.wasm`, data file) and its `third-party-notices.html` (`mise run //crates/wasm:notices`; see `THIRD_PARTY.md`). No server. The deploy mirrors the data file from a `phono-data` release, since GitHub Releases sends no CORS headers (`docs/RELEASES.md`).
- **npm versions and changelog:** knope (`knope.toml`) bumps the Cargo workspace version, `packages/phonocompressor/package.json` and the crates' `Cargo.lock` entries together, and writes `packages/phonocompressor/CHANGELOG.md` from change files (`.changeset/`) and the package's conventional commits. Knope Bot (GitHub App, installed on this repository only) keeps the release PR (`knope/release`) open; merging it creates the `phonocompressor/vX.Y.Z` tag and its GitHub Release, and the tag push starts `publish-npm.yml` (`docs/RELEASES.md`).
- **npm releases:** `.github/workflows/publish-npm.yml`.
  - **On a pushed `phonocompressor/v*` tag** (Knope Bot's, or the admin's): the `build` job fails unless the tag is `phonocompressor/v<package.json's version>`, runs `//packages/phonocompressor:check` from a clean checkout (no Rust cache), packs the tarball with `SHA256SUMS` and runs `npm publish --dry-run` on it. The `publish` job (`id-token: write`, no checkout, no repository code) downloads the tarball, checks it and runs `npm publish --provenance --access public` with the npm CLI, since aube 2.12 documents `--provenance` but not npm trusted publishing.
  - **Dry runs:** on `workflow_dispatch` and on pull requests that change the workflow: the `build` job only.
  - **Credential:** npm trusted publishing (OIDC) naming `publish-npm.yml`, with tokens disallowed. 0.1.0 was published by hand (#125), since npm can't trust a publisher before the package exists.
- **Data releases:** `.github/workflows/release-data.yml`.
  - **On a pushed `phono-data/v*` tag:** it runs `//crates/builder:repro` and `//crates/builder:release-data <version>`, checks the files, then creates a GitHub Release with `phono.bin.gz`, `manifest.json`, the data-only `third-party-notices.html` and `SHA256SUMS`, never marked Latest (Knope Bot uses the Latest release; `docs/RELEASES.md`).
  - **Permissions:** only the `publish` job has `contents: write`, and it runs no repository code.
  - **Dry runs:** on pull requests that touch the data's inputs, and on `workflow_dispatch`. They upload the files as a workflow artifact without creating a release.
  - **Tag protection:** `phono-data/*` tags are protected by ruleset 28262654 ("data release tags"), so only the admin can create, move or delete them. `phonocompressor/*` tags have their own ruleset, 29769035 ("npm release tags"), which also lets Knope Bot create them; a ruleset's bypass actors apply to all its patterns, hence two.
- **Code distribution:** GitHub (`jordanpg/phonocompressor`), with submodules.
- **Secrets:** `ELEVENLABS_API_KEY` via fnox, exposed by mise only to the tasks that call the API (`//tools:credits`, `//tools:models`, `//tools:voices`, `//tools:synth`). `fnox.toml` is gitignored.
- **CI:** GitHub Actions, `.github/workflows/ci.yml`, on every pull request and push to `main`. Job `checks` runs `mise run ci:affected origin/<base>` on a pull request, the same task as the pre-push hook, and `mise run ci` (fmt:check, lint, test, wasm32 check, then the engine package's check and `web/`'s type check and build, everywhere) on `main`. mise installs aube the first time a `//web:` or `//packages/phonocompressor:` task runs, so the workflow needs no Node setup of its own. Job `wasm` runs `mise run data`, `mise run //crates/cli:e2e` and `mise run //packages/phonocompressor:e2e`: parity with the CLI and a smoke test in the runner's Chrome, on the packed npm package installed outside the workspace. Packing builds the binding and its notices (the license gate) first. No secrets: nothing in CI calls ElevenLabs or needs `sample/library.json`, so `phono eval` stays a local gate. Actions are pinned by commit SHA.
- **Git hooks:** hk (`hk.pkl`), run from the wrappers in `.githooks/`; `mise run hooks` enables them per clone (sets `core.hooksPath`, relative, so a worktree on a branch without `.githooks/` runs none). pre-commit fixes and checks only the staged files (rustfmt, ruff format, ruff, and Prettier on `web/` and the engine package), with unstaged work stashed under hk's own refs, not the shared `git stash` list. pre-push runs `mise run ci:affected`. `--no-verify` or `HK=0` skips them.
- **Issue tracking:** GitHub Issues on the public repo, planned on the private user project `phonocompressor` (#8), which is linked to the repo. Managed with the `gh` CLI (2.105; needs the `project` scope). Issue types: Feature, Bug, Task. Board fields: Status, Priority, Size, Iteration. See `workflow.md`.

## Development tools

| Tool | Purpose | Config |
|---|---|---|
| mise (≥ 2026.12.1) | Installs Rust (with the wasm32 target), uv, fnox, Node, hk, ruff, knope, the wasm-bindgen CLI, cargo-about and aube (`mise install --monorepo`); runs all tasks; picks the projects a change affects (`--affected`) | `mise.toml` (root), `tools/mise.toml`, `crates/*/mise.toml`, `web/mise.toml`, `packages/phonocompressor/mise.toml` |
| wasm-bindgen CLI 0.2.130 | Generates the JS glue and `.d.ts` for `crates/wasm`. Must equal the `wasm-bindgen` crate version | `crates/wasm/mise.toml` (`github:wasm-bindgen/wasm-bindgen`), `Cargo.toml` |
| cargo-about 0.9.3 | Finds the license texts of the crates in the `.wasm` for the third-party notices, and fails on a license `about.toml` doesn't accept | `crates/wasm/mise.toml` (`github:EmbarkStudios/cargo-about`), `crates/wasm/about.toml` |
| Node 26 (LTS) | Runs the engine package's build scripts and its parity check and smoke test (`//packages/phonocompressor:e2e`), the test page server (`//crates/wasm:serve`), the notices generator (`//crates/wasm:notices`), the data release script (`//crates/builder:release-data`) and `web/`'s tools. The smoke test installs the tarball with Node's npm | `mise.toml` (root) |
| cargo | Rust build and tests | `Cargo.toml` |
| uv | Python env and runs | `tools/pyproject.toml`, `tools/uv.lock` |
| fnox | Secret injection | `fnox.toml` (gitignored) |
| rustfmt | Rust formatting | `rustfmt.toml` (edition 2024) |
| clippy | Rust lint, warnings as errors | `mise run lint` |
| ruff | Python format, lint, import sort (installed by mise) | `[tool.ruff]` in `tools/pyproject.toml` |
| aube 2.12.0 | The package manager of the npm workspace (`web/` and `packages/phonocompressor`): installs from each project's `aube-lock.yaml` (`--frozen-lockfile`), runs the `package.json` scripts, packs the engine package | `aube-workspace.yaml`; `web/mise.toml` and `packages/phonocompressor/mise.toml`, and `packageManager` in both `package.json`s (all four must match) |
| Prettier | Format `web/` (with `prettier-plugin-svelte`) and the engine package, 100 columns | `.prettierrc.json` and `.prettierignore` in each |
| ESLint | Lint `web/` and the engine package: `@eslint/js`, typescript-eslint (type-aware, through the project service), and eslint-plugin-svelte in `web/`; warnings are errors | `eslint.config.js` in each |
| publint, `@arethetypeswrong/cli` | Check the engine package's packed tarball | `packages/phonocompressor/scripts/pack.mjs` |
| svelte-check | Type-check `web/src` (`.svelte` and `.ts`) | `web/tsconfig.app.json` |
| knope 0.24.0 | Versions and changelog of the npm package: `knope document-change` adds a change file, `knope prepare-release --dry-run` previews the next release. Knope Bot runs the same config on GitHub | `knope.toml`; `mise.toml` (root, `github:knope-dev/knope` with `version_prefix = "knope/v"`, since its tags are `knope/vX.Y.Z`) |
| hk 2.14.0 | Git hooks: staged-file fixes on commit, `ci:affected` on push. Must equal the hk package `hk.pkl` imports | `hk.pkl`, `.githooks/` |

### Testing

| Kind | Tool | Command |
|---|---|---|
| Rust unit tests | `cargo test` (inline `#[cfg(test)] mod tests`) | `cargo test --workspace` (or `mise run test`, which adds the harness's pytest) |
| CLI end-to-end | `cargo test` integration tests (`crates/cli/tests/e2e/`) that run the `phono` binary; most need `phono.bin` and are `#[ignore]`d otherwise | `mise run //crates/cli:e2e` |
| Engine regression | `phono eval` over the community library (`sample/library.json`, gitignored), with the hand-picked 34 as a subset | `mise run phono eval` |
| Prediction vs. real clips | `phono calibrate` | `mise run phono calibrate` |
| Real TTS experiments | harness `synth` → `transcribe` → `report` | `mise run //tools:…` (spends credits) |
| wasm32 build | `phono-core` and `phono-wasm` build for `wasm32-unknown-unknown` | `mise run //crates/wasm:check` |
| Reproducible data | Two full builds of `phono.bin` compared byte for byte (also the release workflow's first step) | `mise run //crates/builder:repro` |
| Engine package tarball | The packed tarball's file list, publint and attw | `mise run //packages/phonocompressor:pack` (in `ci` through `:check`) |
| Binding vs. CLI | Node runs `packages/phonocompressor/test/cases.json` through the CLI and the packed `phonocompressor/binding` and compares; a smoke test runs one compress in headless Chrome from a Vite app (build and dev server) with the tarball installed | `mise run //packages/phonocompressor:e2e` (or `:parity`, `:smoke`) |
| Binding in a browser | Test page with the engine in a Web Worker; `/?bench` times it | `mise run //crates/wasm:serve` |
| Python tests | none yet | — |
| Front end | No tests yet. svelte-check and `vite build` (`//web:check`); a headless browser run of `?bench` checks parity and start-up by hand | `mise run //web:check`; `mise run //web:preview`, then open `/?bench` |

## Decision log

### Calibrate on ElevenLabs Flash v2.5

**Date:** 2026-11-24 · **Status:** accepted

**Context:** exp0 showed the 2.5-generation models transliterate unfamiliar scripts and read the result as English (reading model T), while v3/v4 read some scripts natively.

**Decision:** Target `eleven_flash_v2_5` (which also covers `eleven_turbo_v2_5`), since it is predictable and bills at 0.5×.

**Consequences:** Model-specific settings live in a `ModelProfile` (v6.2). Other models need their own probe, community-message run and fitted weights.

### Add Multilingual v2 as a second profile

**Date:** 2026-11-26 · **Status:** accepted

**Context:** Goal 2 is more TTS models. exp11–exp14 (about 1,870 credits) found `eleven_multilingual_v2` reads most scripts by transliteration like Flash v2.5, but reads kana, Cyrillic and Devanagari natively, never reads `@` as "at", reads glued digits, and is noisier (about 0.07 lower truth on the same texts).

**Decision:** Ship `MULTILINGUAL_V2` in `PROFILES` with its own script table (kana native; risks for `҈`, syllabics, Ethiopic, conjoining jamo), symbol words and `glued_number_drop`. It keeps Flash's preference order, split costs, weights and prediction settings: once its script risks were set, `phono fit` gave no held-out gain over Flash's weights (78.3–80.8% vs 79.5%). Flash stays the default.

**Consequences:** `ReaderParams` carries the per-model symbol table (`symbol_words`), and `phono fit --prior profile` can start a new model from an existing profile. The capital-letter and plural rules stay shared, since Multilingual v2's clips agree with them. Its live answers beat the community's on that model but don't beat Flash's answers there.

### Add the English-only Flash v2 and Turbo v2 as a third profile

**Date:** 2026-12-29 · **Status:** accepted

**Context:** The community reported that the v2 models read long messages more reliably. exp23–exp26 (about 4,650 credits) found that Flash v2 and Turbo v2 read alike, and mostly as v2.5 does: they transliterate Cyrillic and Devanagari, which v2.5 reads natively, say every glued digit, and don't say `@` between other scripts. They are steadier only on hand-made long messages; our answers are heard about equally well on both generations.

**Decision:** Ship `FLASH_V2` in `PROFILES`, covering both models, with its own script table, symbol words and `glued_number_drop`, and Flash v2.5's weights, risks and close-enough cut: refitting them gave no held-out gain. Flash v2.5 stays the default. Turn conjoining jamo on by default on Flash and Turbo, v2 and v2.5: exp26 heard long phrases 0.20–0.23 better with it and short ones the same.

**Consequences:** `ReaderParams` also carries `four_digit_pairs` (off only on Multilingual v2, not measured there), and `ModelProfile` carries `max_run`. Most default answers changed. The web tool lists the models by hand (`web/src/lib/models.ts`), so a new profile has to be added there.

### Transliteration table from `deunicode`, not `unidecode`

**Date:** 2026-11-25 · **Status:** accepted

**Context:** The table ships inside the WASM bundle and is published on GitHub (inside `phono.bin`, in the `phono-data` releases). A table derived from GPL-2.0+ `unidecode` would put both under the GPL.

**Decision:** Build the table from `deunicode` (BSD-3) in Rust, with ten overrides justified by exp10 clips. Keep `unidecode` for dev comparisons only.

**Consequences:** The repo is Apache-2.0. The 34 sample answers and `calibrate` output were unchanged. `mise run data` no longer needs Python.

### Tags `<name>/v<semver>`; data versioned by its format

**Date:** 2026-11-27 · **Status:** accepted (`data-release_20261127`, [#9](https://github.com/jordanpg/phonocompressor/issues/9))

**Context:** The web tool should download `phono.bin` once, keep it, and offer updates. The data changes without code (retrained G2P, overrides, input bumps) and code without data, so they need separate versions. CLI builds will be released too, probably with dist.

**Decision:**
- **Tags:** every artifact is released on a tag `<name>/v<semver>`, named after the Cargo package where there is one (`phono-cli/v…` later). dist reads a `PACKAGE/VERSION` tag as a release of one package; `@` is not one of its forms.
- **Data versions:** `phono-data/vX.Y.Z`. X is `FORMAT_VERSION`, Y a change to `phono.bin`, and Z a rebuild with the same `phono.bin`.
- **Release contents:** the release is `phono.bin.gz` (Node zlib, level 9, no name or timestamp), `manifest.json` (schema 1), the data-only notices and `SHA256SUMS`.
- **Where releases are built:** always in CI from the tag, never from a local file.

**Consequences:**
- `phono.bin` had to become byte-reproducible (sorted map serialization; same format, same reader).
- Clients check `unpacked_sha256`, which doesn't depend on the compressor.
- Browsers can't fetch release assets (no CORS), so the web deploy mirrors them.
- No readable transliteration table is published.
- When dist is added, its tag-triggered workflow must ignore `phono-data/*` tags.

### Svelte + Vite for the web tool

**Date:** 2026-11-25 · **Status:** accepted (scaffolded in `web-scaffold_20261129`, #88)

**Context:** The web tool is one page with a little state, next to a large WASM module and data file.

**Decision:** TypeScript, Svelte and Vite. Since 2026-11-29: Svelte 5 (runes only) and Vite 8, without SvelteKit, since a single static page needs no routing or server rendering.

**Consequences:** Small runtime overhead; TypeScript style guide applies. `index.html`, `main.ts` and `vite.config.ts` are written by hand rather than generated by SvelteKit.

### aube as the front end's package manager

**Date:** 2026-11-29 · **Status:** accepted (`web-scaffold_20261129`, #88)

**Context:** `web/` is the repo's first Node project with dependencies. mise already installs and runs every other tool, and hk (git hooks) comes from the same author as aube and mise.

**Decision:** aube, chosen by the user, pinned to 2.11.0 in `web/mise.toml` and in `packageManager` in `web/package.json` (2.12.0 since `engine-package_20261213`). `web/` is a standalone project with its own `aube-lock.yaml`, not a workspace at the repo root.

**Consequences:**
- mise installs aube like any other tool, so CI needs no `setup-node` or package-manager step.
- aube's defaults hold back versions published less than 24 hours ago (`minimumReleaseAge`) and skip dependencies' install scripts unless `allowBuilds` names them. Neither has held back or skipped anything here yet.
- The lockfile stays inside `web/`: a root lockfile would count as a root file, and select every project under `mise run --affected`. Since `engine-package_20261213`, `web/` is one project of an aube workspace with per-project lockfiles (below).

### TypeScript 6.0, not 7

**Date:** 2026-11-29 · **Status:** accepted (`web-scaffold_20261129`, #88)

**Context:** TypeScript 7 exists, but svelte-check 4.7 accepts `typescript` `^5 || ^6`, and typescript-eslint 8.74 accepts `<6.1`.

**Decision:** Pin `typescript` to `~6.0.3` in `web/package.json`.

**Consequences:** Move to 7 when both svelte-check and typescript-eslint accept it.

### The engine as the `phonocompressor` npm package

**Date:** 2026-12-13 · **Status:** accepted (`engine-package_20261213`, #112)

**Context:** `web/src/lib/engine/` (Worker, protocol, `EngineClient`) was kept free of Svelte so it could become a package. `web/` imported the binding by the bare name `phonocompressor`, mapped to `target/wasm-pkg` by `paths` in `tsconfig.app.json`, and the Worker used Vite's `?url` import for the `.wasm`.

**Decision:**
- **One package, `phonocompressor`,** in `packages/phonocompressor/`: the binding's output plus the Worker client, with the raw binding as a `binding` subpath. The npm name was free.
- **Plain `tsc`, no bundler,** and `new URL(…, import.meta.url)` for the Worker and the `.wasm`, so any bundler that follows that pattern handles them and nothing Vite-only remains. The dev-only hints moved into `web/`.
- **The package's version is the Cargo workspace's**, checked by a task. Releases are tagged `phonocompressor/vX.Y.Z` (the `<name>/v<semver>` convention) and published from CI with provenance.
- **`phono.bin` is not in the package.** The host serves it, and `DATA_FORMAT` says which `phono-data` major to take.
- **Tested as a consumer would use it:** parity and a headless-Chrome smoke test run on the packed tarball installed outside the workspace, not on the workspace link.
- **The smoke test drives Chrome over the DevTools protocol itself**, with Node's built-in WebSocket: no driver dependency (and so no license check for one), and no browser download, since it uses the runner's preinstalled Chrome or a local one.

**Consequences:** `web/`'s `paths` mapping and its `target/wasm-pkg` `fs.allow` entry are gone; `web/` takes the binding's notices from the package. Parity moved from `crates/wasm/parity/` into the package. `crates/wasm/www` and `serve.mjs` stay on `target/wasm-pkg` as a no-build check of the binding. The first real publish needs an npm credential and a tag ruleset (#125).

### An aube workspace with per-project lockfiles

**Date:** 2026-12-13 · **Status:** accepted (`engine-package_20261213`, #112; working since aube 2.12.0, 2026-12-15)

**Context:** `web/` has to use the package from the repo, and a root lockfile would count as a root file and select every project under `mise run --affected`.

**Decision:** A root `aube-workspace.yaml` listing `web` and `packages/*`, with `sharedWorkspaceLockfile: false`. `web/` depends on `phonocompressor: workspace:*`. aube is pinned to 2.12.0 exactly.

**Consequences:**
- aube 2.11.0–2.11.3 wrote per-project lockfiles but never read them back (frozen installs failed, plain installs re-resolved everything). For two days `web/` used a `link:` dependency instead. 2.12.0 fixed it, and the exact pin was installed inside mise's 24-hour release-age window.
- mise doesn't read `aube-workspace.yaml`, so both projects are declared as `custom:` projects, and a change to that file selects every project. It rarely changes.
- `task.auto_infer = ["node"]` stays off: it would import every `package.json` script as a task, without its `install` dependency.
- Installs are filtered per project and ordered, since both write one shared store.

### Static hosting on GitHub Pages

**Date:** 2026-11-25 · **Status:** accepted (not yet deployed)

**Context:** Everything runs client-side, and the code lives on GitHub.

**Decision:** Host the web tool on GitHub Pages.

**Consequences:** No server-side code, keys or storage. The data file is served as a static asset next to the `.wasm` (see "Fetch the data file at run time").

### Fetch the data file at run time, don't embed it

**Date:** 2026-11-25 · **Status:** accepted (`wasm-binding_20261125`)

**Context:** PLAN.md planned to embed `phono.bin` (12.6 MB) in the `.wasm`.

**Decision:** The page fetches `phono.bin` and passes its bytes to `new Engine(bytes)`.

**Consequences:** The `.wasm` stays at 150 KB gzipped. The browser caches code and data separately, so a code change doesn't download the data again, and the raw bytes can be freed after decoding (0.3–0.4 s). The front end has to fetch two files and handle a failed data download.

### `tsify` for the binding's TypeScript types

**Date:** 2026-11-25 · **Status:** accepted (`wasm-binding_20261125`)

**Context:** wasm-bindgen doesn't generate interfaces for plain option and result objects, and the types must be generated, not hand-written.

**Decision:** `tsify` 0.5 (MIT OR Apache-2.0; `tsify-next` is deprecated in its favour) with its `Ts<T>` wrapper and the `js` feature (serde-wasm-bindgen). Options are read field by field because serde-wasm-bindgen ignores unknown keys.

**Consequences:** `phono_wasm.d.ts` has typed `CompressOptions` and `Guess` with no `any`. The conversion layer is about 3% of the `.wasm`'s code.

### mise monorepo layout for tasks

**Date:** 2026-11-25 · **Status:** accepted ([#24](https://github.com/jordanpg/phonocompressor/issues/24))

**Context:** One flat `mise.toml` held the tasks of three projects (Rust workspace, `tools/` harness, `crates/wasm`), and the web front end would add a fourth.

**Decision:** Use mise's monorepo layout. The root keeps shared tools, fnox secrets and workspace tasks (`data`, `phono`, `fmt`, `fmt:check`, `lint`); `tools/` and `crates/wasm/` (later `web/`) have their own `mise.toml`, and their tasks are named by path (`//tools:synth`, `//crates/wasm:build`). No aliases for the old names. The harness tasks share a task template for `uv run phono-harness`.

**Consequences:** Root `fmt`, `fmt:check` and `lint` run cargo, then each project's task of the same name (`depends_post = ["//...:fmt"]`), so a new project only adds its own tasks. mise forbids `secrets` in templates, so each API task lists the key itself. The wasm32 target stays on the root `rust`, because a second `rust@stable` request with other options breaks `mise install --monorepo`. Plain `mise install` only installs the root's tools; use `--monorepo`. Inside a project directory, a bare task name only finds that project's tasks.

### Git hooks with hk, gates scoped with `mise run --affected`

**Date:** 2026-11-26 · **Status:** accepted

**Context:** Hooks that run the whole repo's gates on every commit or push get slower with each project, and the web front end will add the slowest (type checks, browser tests). Most changes touch one project.

**Decision:** Hooks are hk's (`hk.pkl`). pre-commit fixes and checks the staged files with per-file tools only (rustfmt, ruff format, ruff). pre-push, and CI on pull requests, run `mise run ci:affected`: `lint`, `test` and `check` in the projects changed since the base and in the projects that depend on them, using mise's project graph. Cargo crates and their path dependencies come from `Cargo.toml`; `tools/` is declared in `[monorepo.projects]`, since a file outside every project counts as a change to all of them, and files that no gate reads (`docs/`, `conductor/`, READMEs, licenses, hook config, the Pages and release workflows) are listed in `[monorepo].affected_ignore` (since 2026-12-13; before that, `docs/` and `conductor/` were empty `custom:` projects). Each crate has its own `lint` and `test` (root templates `cargo:lint`, `cargo:test`); root `lint` and `test` only gather every project's. CI on `main` runs every gate (`mise run ci`). `fmt:check` stays whole-repo; it takes under a second.

**Consequences:** A change to one crate lints and tests only that crate and its dependents; a docs, conductor or README change runs no lint or tests. A root `Cargo.toml` change selects only the crates and their dependents, and a `Cargo.lock` change only the crates whose locked dependencies changed. `mise.toml`, `.gitignore`, `ci.yml`, `.gitmodules` and the submodules select everything. `affected_ignore` uses gitignore syntax, so a bare `README.md` also matches the crate and `web/` READMEs; a crate that includes its README in its docs needs a `!` exception. Clippy and tests now run once per crate, so dependencies can build twice with different features. Not `hk install`: it writes into `.git/hooks`, which worktrees share, and fails on branches without `hk.pkl`. The `.githooks/` wrappers resolve per worktree. mise infers Node projects only from a root `pnpm-workspace.yaml` or `package.json` `workspaces` (not `aube-workspace.yaml`), or from `config_roots` with `task.auto_infer = ["node"]`, which also imports every `package.json` script as a task. Neither applies here, so `web/` is declared as `custom:web` with `depends = ["cargo:phono-wasm"]`: a core or binding change selects it too. Since `engine-package_20261213`, the engine package is `custom:phonocompressor` (depending on `cargo:phono-wasm`) and `web/` depends on it as well.

### knope for the npm package's versions and changelog

**Date:** 2026-12-16 · **Status:** accepted (`knope-releases_20261216`, #128)

**Context:** The npm package's version is the Cargo workspace's, so a release bumps `Cargo.toml`, `package.json` and `Cargo.lock` together; 0.1.0 was bumped and tagged by hand. Commits reach `main` as many small per-task steps through merge commits, about 40% `chore(conductor)`, so a changelog built from commits alone would be noisy. `phono-data` versions come from the data (format and checksum), which commits can't tell.

**Decision:**
- **knope**, with one package, `phonocompressor`, whose versioned files are the workspace `Cargo.toml`, `package.json` (by regex: knope's own `package.json` support drops the final newline, which Prettier rejects) and the four crates' `Cargo.lock` entries. Its multi-package form tags `{name}/v{version}`, which is the `<name>/v<semver>` convention.
- **Change files plus conventional commits.** knope can only ignore conventional commits globally, not per package, so they stay on and the commit rules change: `feat`/`fix`/`!` only for user-visible changes, always scoped, and `scopes` in `knope.toml` limit the package to the engine and binding scopes. The track id moved from commit summaries to a `Track:` footer. A change can appear both as a commit and as a change file; the release PR is tidied by hand.
- **Knope Bot** runs the release PR and creates the tag and GitHub Release, so a release needs no local tool or admin step. It was tried in a scratch repository first: it handles the multi-package form, bumps `Cargo.lock`, CI runs on its PR, and its tag starts `push: tags` workflows.
- **`phono-data` stays manual**, and `phono-cli` isn't a knope package until it ships with dist.

**Consequences:** Anyone who can merge to `main` can release the npm package; the tag ruleset was split so the bot can create only `phonocompressor/*` tags. `publish-npm.yml` is unchanged apart from its header. The bot's documentation check stays, skippable with the `no changelog` label, though it passes for nearly every PR. Squash and rebase merging were turned off (PRs already landed as merge commits), since with squash allowed the check also requires a conventional-commit PR title. The bot drops hand edits to its PR whenever `main` changes, and its GitHub Release notes ignore them, so tidying happens just before merging and in the Release afterwards. `phono-cli`'s crate version moves with the package's. Found after the merge: the bot takes the repository's Latest GitHub Release as the previous release, not the package's tag, so npm releases stay Latest and `phono-data` releases are created with `--latest=false`; changing Latest while a release PR was open made the bot tag 0.1.2 for a PR holding 0.1.1 (#137).

## Version requirements

| Component | Minimum | Notes |
|---|---|---|
| Rust | stable with edition 2024 (1.85+) | Installed by mise |
| Python | 3.13 | `requires-python = ">=3.13"`, ruff `target-version = "py313"` |
| mise | 2026.12.1 | Older versions lack `[monorepo].affected_ignore` and select every crate for a `Cargo.lock` change (before 2026.12.1), can't find a project's own task templates from another project (before 2026.11.7), or reject `secrets` on a task (before 2026.10.4) |
| wasm target | `wasm32-unknown-unknown` | For `phono-core` and `crates/wasm`; `targets` on `rust` in the root `mise.toml` |
| wasm-bindgen | 0.2.130, exactly | The crate and the CLI must match |
| Node | 26 for development; 20 for the package's users | 26 runs the tasks (mise). The engine package declares `engines.node >= 20`, the oldest the binding was run on |
| aube | 2.12.0, exactly (2.12.0 or later reads per-project lockfiles in a workspace) | The two projects' `mise.toml` and `packageManager` in their `package.json`s must match |
| TypeScript | 6.0.x | svelte-check 4.7 and typescript-eslint 8.74 don't accept 7 yet |
