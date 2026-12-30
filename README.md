# phonocompressor

[![NPM Version](https://img.shields.io/npm/v/phonocompressor?style=flat-square)](https://www.npmjs.com/package/phonocompressor) [![phono-data GitHub Release](https://img.shields.io/github/v/release/jordanpg/phonocompressor?sort=semver&filter=phono-data%2F*&style=flat-square)](https://github.com/jordanpg/phonocompressor/releases?q=tag%3Aphono-data%2Fv3&expanded=true) [![GitHub License](https://img.shields.io/github/license/jordanpg/phonocompressor?style=flat-square)](https://github.com/jordanpg/phonocompressor/blob/main/LICENSE-APACHE)

Turn an English phrase into a **very short string of Unicode characters** that sounds like the phrase when read aloud by ElevenLabs text-to-speech. The budget is configurable (default 6, spaces count) and is counted in one of two units:

- **graphemes** (the default), as a live chat's character counter counts them (`Intl.Segmenter`): a letter plus any combining marks or conjoining Hangul jamo after it is one character;
- **codepoints**, as the long-form TTS counts them (`--count codepoints`).

Either way, a result never has more than 500 codepoints (`--max-codepoints`).

For example, "hundred thousand apartments" can be written as `҈㌀s` (3 characters in either unit): `҈` reads as "*100.000*", `㌀` reads as "apartment", and `s` pluralizes it. Counting graphemes, combining Latin letters ride on the character before them for free: "where is the skip button" can be written in 6 graphemes as `wͪͤͬͤ잇ͭͪͣs킾붙톤` (13 codepoints; `wͪͤͬͤ` reads "where"), against `趰잇咜싶붙탄` in 6 codepoints.

This project searches for short strings of exotic characters whose TTS reading lands on the intended sound. (It was built for short messages read aloud by a TTS in a live chat, hence the small default budget.)

## How it works

ElevenLabs' Flash and Turbo models (v2 and v2.5), and for most scripts Multilingual v2, don't read unfamiliar scripts in their native language. They **transliterate** each character into Latin letters (a table equivalent to Python's [`unidecode`](https://pypi.org/project/Unidecode/); we build ours from Rust's [`deunicode`](https://crates.io/crates/deunicode)), then read the result as English spelling. `딧잇` becomes "dis·is" and is read as "this is"; `㌀` becomes "apartment". The engine exploits that:

```
English phrase
  │  CMUdict (+ order-5 Kneser-Ney G2P for unknown words)
  ▼
target phones
  │  ① beam search: spell phones with transliteration chunks, ≤ 6 graphemes (or codepoints)
  │  ② re-rank: predict how the TTS reads each candidate, score against target
  ▼
top-N strings with scores
```

- **Phone distance** uses [Phoible](https://phoible.org/) feature vectors, with a weighted edit distance that cares about stress and position.
- **Reader** models how the TTS turns a Latin string into sounds: dictionary lookup, word splitting of run-together pseudo-words, initialisms, number words.
- **Scorer** weights are fitted offline against real ElevenLabs clips (`phono fit`), including per-script risk and a spelling-closeness term so results stay recognizable as words.
- **Model profiles** (`crates/core/src/model.rs`) hold everything that depends on the TTS model. Three are calibrated, for five models: `eleven_flash_v2_5` (the default) and `eleven_turbo_v2_5`, `eleven_flash_v2` and `eleven_turbo_v2`, and `eleven_multilingual_v2`. Other models are rejected until they get a profile.

Output is non-deterministic on the TTS side, so the engine returns the top N guesses rather than one answer.

The full design, experiment write-ups and decision history are in [`docs/PLAN.md`](docs/PLAN.md).

## Status

The native CLI works end to end (roughly 2–8 s for a short phrase in release). The browser binding (`crates/wasm`) works too: it returns the same guesses as the CLI and runs in Chrome and Firefox, about 0.5 s to start and roughly 3–10 s for a first search (see PLAN.md, Phase 3). The npm package `phonocompressor` (`packages/phonocompressor`) wraps it in a Web Worker client for any web page, published on npm. The web front end (`web/`, Svelte + Vite) is scaffolded on that package: it does what the binding's test page does, plus a choice of model, with the engine in a Web Worker. Its real UI is not built yet; `.github/workflows/pages.yml` deploys it to GitHub Pages on a manual run.

**Scope today:** the engine targets five ElevenLabs models with three profiles, each calibrated against its own recorded output:

- `eleven_flash_v2_5` (the default, and `eleven_turbo_v2_5`, which behaves the same);
- `eleven_flash_v2` and `eleven_turbo_v2`, the English-only models. They read Cyrillic and Devanagari by transliteration, so the search uses those too; they say every digit glued to letters; and they don't read `@` as "at" between other scripts. Our answers are heard about as well as on v2.5;
- `eleven_multilingual_v2` (`--model eleven_multilingual_v2`). It reads kana, Cyrillic and Devanagari natively, so the search doesn't use them; it doesn't read `@` as "at"; and it reads digits glued to letters. It is noisier than Flash: on the same texts it is heard about 0.07 less accurately, whoever wrote them.

The CLI rejects models without a calibrated profile. Model-specific settings are kept in a `ModelProfile`, so more ElevenLabs models can be added by probing and calibrating them. Other TTS providers might be supported someday, but nothing in the repo does that yet, and it would need its own measurement work, not just a new profile.

Against a set of hand-made reference messages (34 samples, Whisper transcripts of real ElevenLabs output), the engine matches or beats them on sound and word intelligibility on Flash v2.5 and Multilingual v2, and on 74 library messages (including those 34) it beats them on Flash and Turbo v2 too. Whole sentences of up to about 60 letters fit 6 graphemes, thanks to conjoining Hangul jamo, which the search uses by default on Flash and Turbo; see PLAN.md for the numbers and for known failure modes (voicing swaps, ambiguous spellings, rare scripts).

## Layout

| Path | Contents |
|---|---|
| `crates/core` | Phone features, G2P, reader, scorer, search. No I/O; builds for `wasm32`. |
| `crates/builder` | Builds `data/generated/phono.bin` from Phoible, CMUdict, the G2P model and the transliteration table. |
| `crates/cli` | The `phono` command-line tool. |
| `crates/wasm` | Browser binding (wasm-bindgen): `Engine` and a typed `compress()`, plus a test page (`www/`). |
| `packages/phonocompressor` | The npm package `phonocompressor`: the binding plus `EngineClient`, which runs it in a Web Worker. Its tests check the packed tarball against the CLI. |
| `web/` | The web tool (TypeScript, Svelte 5, Vite 8): for now the test page's features, over the `phonocompressor` package. `web/` and `packages/*` form an aube workspace (`aube-workspace.yaml`), each with its own lockfile. |
| `tools/` | Python harness (uv): ElevenLabs synthesis, local Whisper/wav2vec2 transcription, experiment reports. |
| `tools/experiments/` | Experiment definitions (`exp0`–`exp9`). |
| `docs/PLAN.md` | Design, results and decisions. |
| `cmudict/`, `phoible/` | Git submodules (data sources). |

## Getting started

Requirements: [mise](https://mise.jdx.dev/) (it installs Rust with the wasm32 target, uv, fnox, Node, the wasm-bindgen CLI, cargo-about and aube), and a clone with submodules.

```sh
git clone --recurse-submodules https://github.com/jordanpg/phonocompressor.git
cd phonocompressor

mise run data      # build data/generated/phono.bin (~15 s; skipped when it is up to date)
```

Tasks are split across mise configs: the root (`data`, `phono`, `fmt`, `fmt:check`, `lint`, `test`, `ci`, `ci:affected`, `hooks`), the harness in `tools/`, each crate in `crates/` (`lint`, `test`; the CLI's `e2e`, and the binding's build tasks too), the npm package in `packages/phonocompressor/`, and the web tool in `web/`. Project tasks are named by path, such as `mise run //tools:synth`; `mise tasks --all` lists them all. Each task installs the tools it needs on first run; `mise install --monorepo` installs them all up front. `mise run ci` runs the format, lint, test, wasm32, npm package and web checks that GitHub Actions runs (CI also runs `//crates/cli:e2e`, and parity and a browser smoke test on the packed npm package), and `mise run ci:affected` runs them only in the projects changed since `origin/main` (and the ones that depend on them). `mise run hooks` turns on the git hooks (`hk.pkl`): each commit formats and lints its staged files, and each push runs `ci:affected`. The `post-checkout` hook sets up each new git worktree from the main checkout: it symlinks the gitignored `fnox.toml`, `sample/` and `.cache/harness/` (so secrets and paid TTS clips are shared) and clones the submodules from the main checkout's copies. For a worktree made before the hook existed, run `.githooks/post-checkout 0000000000000000000000000000000000000000 HEAD 1` from its root.

### CLI

```sh
mise run phono compress 'hundred thousand apartments'   # find strings (-n top, -m budget, --count graphemes|codepoints, --json)
mise run phono score '҈㌀s' 'hundred thousand apartments' # fidelity + alignment
mise run phono read 'ꀠddꏒꀊm'                            # how the TTS should read a string
mise run phono phones 'bad dream'                        # target pronunciation
mise run phono spell 'K S'                               # spelling options for one G2P unit's phones
```

Global flags: `--model <id>` (default `eleven_flash_v2_5`), `--all-scripts` (also search scripts the profile leaves off by default), `--scripts <names>` (search only these, e.g. `latin,hangul,yi`), `--data <path>`, `--no-progress` and `-v`/`--verbose` (print load and search times to stderr). `phono --version` prints the data format the build reads.

Without `--data`, the CLI loads `PHONO_DATA` if it is set and not empty, else the first that exists of the user data directory's `phono/phono.bin` (`~/.local/share/phono/phono.bin` on Linux) and `data/generated/phono.bin` under the working directory. Outside the repo, download `phono.bin.gz` from a `phono-data` release ([docs/RELEASES.md](docs/RELEASES.md)) and unpack it there.

`eval` and `fit` show a progress bar with an ETA, and `compress` a spinner, when stderr is a terminal; `--no-progress` turns them off.

`phono completions <shell>` prints a completion script for bash, zsh, fish, PowerShell or elvish; `phono completions --help` says where each shell loads it from.

Evaluation commands (hidden from `phono --help`, since they need recorded clips or the community library; `phono <command> --help` still documents each):

```sh
mise run phono eval                 # score the community library and compress its phrases
mise run phono calibrate            # predicted vs. actual fidelity on harness clips
mise run phono fit                  # fit scorer weights with cross-validation
```

`mise run //crates/cli:e2e` runs the CLI's end-to-end tests (`crates/cli/tests/e2e/`): they run the built binary on public or made-up phrases and small made-up fixtures, and check what should hold whatever the weights (the JSON shape, budgets, ranking, commands agreeing with each other, error messages) plus a few quality floors. They need `phono.bin`, so the task builds it first; plain `cargo test` runs only the ones that don't.

`eval` reads `sample/library.json`, the community message library (gitignored; `mise run //tools:fetch-library` writes it, with the library URL from fnox). It also summarizes the 34 hand-picked messages that exp1–exp10 used (`tools/library-keys.tsv`). `--subset <keys>` scores only some entries, and `eval sample/messages.json` still reads the old file. `calibrate` and `fit` need clips exported by the harness.

Each model profile has a close-enough cut on predicted fidelity, set from its clips: 0.90 on Flash and Turbo, 0.88 on Multilingual v2. On exp1–exp16, Whisper heard 88% of Flash answers predicted at 0.90 or more well (similarity ≥ 0.8), and 38% of those below; on Flash and Turbo v2 it was 70% and 38%. `compress` says so when no guess reaches the cut, and `--json` marks each guess with `closeEnough`. `calibrate` prints the table the cut comes from (`--heard-well` sets the Whisper level).

### WASM binding

`crates/wasm` runs the same engine in a browser. The caller fetches `phono.bin` and passes its bytes in; the engine decodes them once and is reused for every phrase. The test page does this in a Web Worker so a search doesn't block the page.

```js
import init, { Engine } from "./pkg/phono_wasm.js";

await init();
const engine = new Engine(new Uint8Array(await (await fetch("phono.bin")).arrayBuffer()));
engine.compress("bad dream", { budget: 6, topN: 10 });
// → [{ text, latin, phones, score, closeEnough, graphemes, codepoints }, …]
```

Options: `model` (any calibrated model's id, default `eleven_flash_v2_5`), `budget` (default 6), `count` (the budget's unit, `"graphemes"` or `"codepoints"`, default `"graphemes"`), `maxCodepoints` (a cap in either unit, default 500), `topN` (default 10) and `allowedScripts` (names such as `latin`, `hangul`, `yi`; default: the model's default scripts). The numbers take what `phono compress`'s flags take: any whole number, 0 or more. Invalid input throws an `Error` that says what to change. When no guess has `closeEnough`, no string within the budget scores well, and the page should say so. The TypeScript types are generated into `phono_wasm.d.ts`.

```sh
mise run //crates/wasm:build     # target/wasm-pkg: .wasm, JS glue, .d.ts, third-party notices
mise run //crates/wasm:notices   # just the notices: third-party-notices.html (cargo-about); --out <file>
mise run //crates/wasm:check     # phono-core and phono-wasm build for wasm32
mise run //crates/wasm:serve     # test page at http://127.0.0.1:8000/; open /?bench to time it
```

### npm package

`packages/phonocompressor` is the binding as an npm package, `phonocompressor`, for any web page: `EngineClient` runs the engine in a module Web Worker, and `phonocompressor/binding` exposes the raw `Engine` for Node or a custom host. The page hosts `phono.bin` itself, from the `phono-data` release whose major equals the package's `DATA_FORMAT`. Its [README](packages/phonocompressor/README.md) covers usage, hosting the data and bundlers. It is on npm as [`phonocompressor`](https://www.npmjs.com/package/phonocompressor) (`npm install phonocompressor`); releases are tagged `phonocompressor/vX.Y.Z`, and each version's changes are in its [CHANGELOG](packages/phonocompressor/CHANGELOG.md).

A pull request that changes what the package ships adds a change file with [knope](https://knope.tech) (`knope document-change`, installed by `mise install`), which goes into the next release's changelog. Releases are cut by merging Knope Bot's release PR ([docs/RELEASES.md](docs/RELEASES.md)).

```js
import { EngineClient } from "phonocompressor";

const engine = new EngineClient("/phono.bin");
await engine.ready;
const { guesses } = await engine.request("bad dream", { topN: 5 });
```

```sh
mise run //packages/phonocompressor:build   # dist/ (builds the binding first)
mise run //packages/phonocompressor:check   # build, version check, pack check (file list, publint, attw)
mise run //packages/phonocompressor:e2e     # the packed tarball vs `phono compress --json`: parity (Node) and a smoke test (Chrome; needs phono.bin)
```

The smoke test installs the tarball into a throwaway Vite app under `target/`, builds and serves it, and runs one compress in headless Chrome: it launches `CHROME_BIN`, or `google-chrome` or `chromium` from `PATH`, or attaches to a running Chrome at `CHROME_CDP` (`http://host:port`).

### Web tool

`web/` is the browser front end: TypeScript, Svelte 5 and Vite 8 (no SvelteKit), with [aube](https://aube.sh/) as its package manager. For now it does what the binding's test page does, plus the budget's unit: a phrase, the unit (graphemes or codepoints), a budget and a result count; the results table, with each guess's length in that unit; the start-up times; and `?bench`, which times the four parity phrases and sets `window.benchResult`. The engine is the `phonocompressor` package, a `workspace:*` dependency, so the app uses the same `EngineClient` and Worker as any other page.

```sh
mise run data                    # phono.bin, which dev and preview serve at /phono.bin
mise run //web:dev               # http://localhost:5173/ with hot reload (builds the engine package first)
mise run //web:check             # svelte-check, then vite build into web/dist
mise run //web:preview           # serve the build at http://localhost:4173/; open /?bench to time it
mise run //web:lint              # ESLint; //web:fmt runs Prettier
```

The build (`web/dist`) works from any path, such as `/phonocompressor/` on GitHub Pages. It includes the third-party notices (the engine package's, plus the npm packages the build bundled; see `THIRD_PARTY.md`) but not `phono.bin`, which a deploy adds from a `phono-data` release. The `pages` workflow (manual runs only) builds it, adds the newest `phono-data` release for the current data format, unpacked, and deploys it to https://jordanpg.github.io/phonocompressor/.

### Test harness

The harness synthesizes candidates through ElevenLabs and transcribes them locally. It is built to fit the **free tier** (10,000 credits/month); synthesized clips are cached, so nothing is paid for twice.

Cost per clip is `ceil(codepoints × model multiplier)`, so it follows the codepoint budget directly. Flash and Turbo bill at 0.5× on the API, and each request rounds up to a whole credit:

| Codepoints in the clip | Credits (Flash, Turbo) |
|---|---|
| 1–2 | 1 |
| 3–4 | 2 |
| 5–6 | 3 |

Multilingual v2 bills at 1×, so the same clip costs twice as much there (one credit per codepoint).

At a budget of 6 codepoints, a candidate costs at most 3 credits per seed, so two seeds is at most 6. Grapheme-mode answers run to more codepoints, but combining marks were billed far below this rate in exp22 (1570 credits charged against an estimate of 3996), so for them the estimate is an upper bound. The free tier's 10,000 credits would cover roughly 3,300 clips of that length, before counting reruns. `//tools:synth` prints the same estimate on a dry run and refuses to spend past an experiment's `max_credits`. These figures are the harness's estimate, and ElevenLabs' own usage counter has not always agreed with it, so treat the dashboard as authoritative.

```sh
mise run //tools:credits               # credit usage (free API call)
mise run //tools:synth exp9            # dry run: estimated cost of uncached clips
mise run //tools:synth exp9 --spend    # actually synthesize
mise run //tools:transcribe exp9       # local Whisper + wav2vec2 (no credits)
mise run //tools:report exp9           # → tools/results/exp9.md
mise run //tools:keep exp9             # copy its gitignored files to the main checkout
mise run //tools:export                # clips → data/generated/clips.tsv for calibrate/fit
```

The API key is `ELEVENLABS_API_KEY`, provided through [fnox](https://fnox.jdx.dev/) and only exposed to the tasks that call the API. Transcription uses PyTorch and is intended to run on a GPU.

## slop

hello this is human. this was larely developed with agentic coding methods, with my oversight and review over each turn. it's largely an experiment for me but I hope this turns out useful. just want to be honest about that up front aga


## Data and licenses

| Source | Used for | License |
|---|---|---|
| Phoible | phone distance | CC BY 4.0 |
| CMUdict | English pronunciations | BSD-style |
| [`deunicode`](https://crates.io/crates/deunicode) | transliteration table, built by `phono-build` | BSD-3-Clause |
| Python `unidecode` | dev comparison only (`mise run //tools:translit-unidecode`); never feeds the data file | GPL-2.0+ |

Generated data lives in `data/generated/` and is not committed. See [THIRD_PARTY.md](THIRD_PARTY.md) for attribution. The browser build ships a generated `third-party-notices.html` with these data notices and the licenses of the Rust crates compiled into the `.wasm`. The code is licensed Apache-2.0.

The built data file is published as GitHub Releases tagged `phono-data/vX.Y.Z`, built in CI from the tag. Each release has `phono.bin.gz`, a `manifest.json` with checksums and inputs, `SHA256SUMS`, and the data's own `third-party-notices.html`, which must ship with any copy. The tag convention, versioning and how a client should use a release are in [docs/RELEASES.md](docs/RELEASES.md).
