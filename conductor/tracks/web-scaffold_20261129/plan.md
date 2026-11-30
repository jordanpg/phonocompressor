# Implementation Plan: Scaffold the Svelte front end

**Track ID:** web-scaffold_20261129
**Spec:** [spec.md](./spec.md)
**Issue:** [#88](https://github.com/jordanpg/phonocompressor/issues/88) (sub-issue of [#1](https://github.com/jordanpg/phonocompressor/issues/1))
**Created:** 2026-11-29
**Status:** [x] Complete (2026-11-29; follow-up #96)

## Overview

Create `web/` as a standalone aube project and wire it into mise, so the binding builds before the front end and the root gates run its checks. Then port the test page in three steps: the framework-free engine module (Worker, protocol, client), the Svelte UI, and the `?bench` mode. Finish with the formatter and linter, the hk step, and the docs. No tests in this track (spec, Out of Scope). Every task stops for the user to verify it (`workflow.md`). Every `.svelte` and `.svelte.ts` file is checked with the Svelte MCP autofixer before it is committed.

## Issues

- Track: [#88 Scaffold the Svelte front end](https://github.com/jordanpg/phonocompressor/issues/88), a Feature issue under #1. P0, M.
- Each task is a Task sub-issue of the track issue, titled `<phase>.<task> <description>`, P0, sized on the board.
- Follow-up, created during the track: [#96 Third-party notices for web/'s bundled JavaScript](https://github.com/jordanpg/phonocompressor/issues/96), under #1 (needed before `web/` is deployed). P1, S.

## Phase 1: Project and wiring

A Svelte + Vite + TypeScript project that installs with aube, builds, and is part of the mise monorepo.

### Tasks

- [x] Task 1.1: Create `web/` with aube: `package.json` (private, `type: module`, `packageManager: aube@2.11.0`), `svelte`, `vite`, `@sveltejs/vite-plugin-svelte`, `typescript` 6.0.x and `svelte-check`; committed `aube-lock.yaml`; `index.html`, `src/main.ts` (`mount`) and a placeholder `App.svelte`; `svelte.config.js` (`vitePreprocess`); strict `tsconfig.json` (style-guide settings plus `verbatimModuleSyntax`, `isolatedModules`); `web/node_modules` and `web/dist` in `.gitignore`. Check each dependency's license and any `minimumReleaseAge` or `allowBuilds` report from aube ([#89](https://github.com/jordanpg/phonocompressor/issues/89))
  - Done as create-vite's `svelte-ts` layout: `tsconfig.json` references `tsconfig.app.json` (`src/`, checked by svelte-check) and `tsconfig.node.json` (`vite.config.ts`, checked by `tsc`), which adds `@types/node` as a dev dependency; the base settings are written out instead of extending `@tsconfig/svelte`. `package.json` has `dev`, `build`, `preview` and `check` scripts for the mise tasks to call. Resolved: svelte 5.59.2, vite 8.4.0, vite-plugin-svelte 7.3.2, svelte-check 4.7.8, typescript 6.0.3, @types/node 26.6.11. `minimumReleaseAge` (24 h) held nothing back; aube reported no ignored builds, so no `allowBuilds` entries. Licenses (74 packages): MIT, Apache-2.0, ISC, BSD-3-Clause, and MPL-2.0 for lightningcss (Vite's CSS minifier, a build tool; nothing of it ships). The only third-party code in `dist/` is Svelte's runtime and Vite's module-preload helper, both MIT.
- [x] Task 1.2: Wire `web/` into mise and the binding: `web/mise.toml` (aube 2.11.0; `install`, `dev`, `build`, `preview`, `check` tasks, with `dev` and `check` depending on `//crates/wasm:build`); `web` in `config_roots` and the project graph's dependency on `phono-wasm` so a core or binding change selects it; the `phonocompressor` alias to `target/wasm-pkg` (Vite and tsconfig, one mapping if Vite 8 can read tsconfig paths) with `server.fs.allow`; a Vite plugin serving `/phono.bin` and `/third-party-notices.html` in `dev` and `preview`, and copying the notices into `dist/`; `base: "./"`, `worker.format: "es"` ([#90](https://github.com/jordanpg/phonocompressor/issues/90))
  - mise infers Node projects only from a workspace at the repo root, so `web/` is declared as `custom:web` in `[monorepo.projects]` with `depends = ["cargo:phono-wasm"]` (not the `depends_add` on an inferred project that `tech-stack.md` expected). `build` also depends on `//crates/wasm:build`, since it can't bundle without the binding. The one mapping is `paths` in `tsconfig.app.json`, read by Vite through `resolve.tsconfigPaths`; it points at `phono_wasm` without an extension, so TypeScript picks the `.d.ts` and Vite the `.js` (with `allowJs`, a `.js` target makes TypeScript check the glue code). The plugin is `web/vite/phono-assets.ts`; it matches the two file names under any base path, and a missing file gets a 404 and a start-up warning naming the command that makes it. A throwaway probe (a module Worker importing `phonocompressor` and `phonocompressor/phono_wasm_bg.wasm?url`, then `initSync`) reported the binding's version in headless Chrome under `dev`, under `preview`, and under `preview --base /phonocompressor/`.

### Verification

- [x] A fresh `mise run //web:install` from the frozen lockfile works; `mise run //web:check` runs svelte-check clean and builds `dist/`
- [x] `mise run //web:dev` serves the placeholder page, and `/phono.bin` and `/third-party-notices.html` load
- [x] `mise run --affected` selects `web` for a change in `crates/wasm` or `crates/core`, and not for a change in `tools/`

## Phase 2: Engine in a Worker

The test page's Worker and request logic, typed, with no Svelte in it, so a later npm package can take it as it is.

### Tasks

- [x] Task 2.1: Add `web/src/lib/engine/`: `protocol.ts` (typed `init`, request, `ready`, `failed`, `result` and `error` messages, using the generated `CompressOptions` and `Guess`), `worker.ts` (a port of `worker.js`: the data URL from `init`, the `.wasm` via `?url` and `initSync`, the same timings and sizes) and `client.ts` (start the Worker, a `ready` promise, `request(phrase, options)` resolving to guesses and time, a Worker load error with the build hint). No Svelte imports ([#91](https://github.com/jordanpg/phonocompressor/issues/91))
  - `EngineClient` (`new EngineClient(dataUrl)`, `ready`, `request()`, `terminate()`) resolves the data URL against the page, since the Worker's own URL is under `assets/`. A start-up failure (`failed`, or the Worker's `error` event) rejects `ready`, every pending request and every later one. The worker answers a request sent before `init` with an `error` rather than ignoring it. The mise hints (`mise run data`, `//crates/wasm:build`) are added only under `import.meta.env.DEV`, so neither the production bundle nor a later package carries them. The worker declares the two global members it uses instead of the WebWorker lib, which conflicts with the DOM lib in one program. Until task 3.1, `main.ts` logs start-up and one `compress("bad dream")`. In headless Chrome it gave the CLI's top guess (`받d레암`, 1.0) in dev, built at `/` and built at `/phonocompressor/`: ready in 0.27–0.34 s, first search 1.7–2.0 s.

### Verification

- [x] svelte-check is clean; the placeholder page reaches `ready` and runs one `compress` call (logged), and the built `dist/` does the same under `vite preview`

## Phase 3: Test-page parity UI

The Svelte port of `main.js` and `index.html`.

### Tasks

- [x] Task 3.1: Add the UI: `engine-state.svelte.ts` (a class with `$state` fields for status and start-up, wrapping the client), `App.svelte` (title, intro, start-up line, status, error, notices footer), `CompressForm.svelte` (phrase, budget and top N, `novalidate`, empty inputs left out so the binding's defaults apply, input kept on error, button disabled while searching) and `Results.svelte` (keyed table and caption, with the "no string scores well" note); the test page's styles ([#92](https://github.com/jordanpg/phonocompressor/issues/92))
  - Also `src/lib/format.ts` (`secs`, `size`, shared with the bench) and `src/app.css` (page-wide styles; component styles are scoped). `EngineState` holds `startup` (`$state.raw`), `loadError`, `status` and a derived `ready`; `App.svelte` owns the last result (`$state.raw`) and the request error, and starts each search from the form's `onsearch` handler. Results are keyed by text, which the search de-duplicates. Checked in headless Chrome: parity cases 1–8 (the ones the form can express) give the CLI's top guess and result count; an empty phrase, budget 0 and top N 51 show the binding's messages with the input kept; empty budget and top N take the defaults; a missing `phono.bin` shows the load error with the button disabled; the build works at `/phonocompressor/`, notices link included.
- [x] Task 3.2: Add `?bench` mode: `Bench.svelte` (the four parity phrases × 3 runs at the defaults, the table, the JSON dump), `window.benchResult` set on completion or failure, and the form hidden in this mode ([#93](https://github.com/jordanpg/phonocompressor/issues/93))
  - The run lives in a `BenchState` class (`src/lib/bench.svelte.ts`, like `EngineState`), which `App.svelte` creates only with `?bench`; it starts when the engine's `ready` settles, not from an `$effect`, and sets `window.benchResult` to the error on a load failure too. `Bench.svelte` only displays it. Headless Chrome 158, built app, four passes (three at `/`, one at `/phonocompressor/`); every top guess is the CLI's. Engine ready 0.24–0.45 s, page usable 0.34–0.58 s (PLAN.md: 0.36–0.53 s and 0.68–1.02 s). First / repeat search: bad dream 1.75–2.80 / 0.70–1.14 s; hundred thousand apartments 3.05–4.88 / 1.82–2.81 s; good morning everyone 3.52–5.38 / 1.44–2.29 s; zorblax is here 3.15–4.74 / 1.26–1.98 s, in line with PLAN.md's Chrome 158 table (1.9–2.2 / 0.8–0.9, 3.7–3.9 / 2.2–3.0, 4.2–5.8 / 1.7–2.3, 3.7–4.9 / 1.5–2.0 s).

### Verification

- [x] The parity phrases give the CLI's top guesses; empty phrase, budget 0 and `topN` 51 show the binding's messages and keep the input; a missing `phono.bin` shows the load error
- [x] Headless Chrome `?bench` on the built app: `window.benchResult` set, timings in line with PLAN.md's browser measurements; the build also works served from `/phonocompressor/`

## Phase 4: Tooling and docs

### Tasks

- [x] Task 4.1: Add Prettier (`prettier-plugin-svelte`, 100 columns) and ESLint (`eslint-plugin-svelte`, `typescript-eslint`) with `fmt`, `fmt:check` and `lint` tasks in `web/mise.toml`, picked up by the root tasks; a Prettier step for `web/**` in `hk.pkl`'s pre-commit; check that CI's `checks` job runs the `web` gates through `ci:affected` (aube installed by mise) with no workflow change, or make the smallest change that does; format and lint the existing code ([#94](https://github.com/jordanpg/phonocompressor/issues/94))
  - Prettier 3.10 (`.prettierrc.json`: 100 columns, `prettier-plugin-svelte`; `.prettierignore` skips `dist/` and the lockfile) and ESLint 10 (`eslint.config.js`: `@eslint/js` recommended, typescript-eslint 8.74 `recommendedTypeChecked` through the project service, eslint-plugin-svelte 3.24 `recommended` + `prettier`, `globals`). The type-aware rules are the reason `lint` depends on `//crates/wasm:build`, and it runs with `--max-warnings 0`. `tsconfig.node.json` now also checks `svelte.config.js` and `eslint.config.js` (`allowJs`, `checkJs`), since the project service needs every linted file in a tsconfig. The hk step runs in `web/` as `mise x -- aube exec prettier` (`check_list_files`, `check`, `fix`), so `web/mise.toml`'s aube is on PATH and `aube exec` installs `node_modules` if needed; ESLint stays on push. CI needs no workflow change: `mise run` installs a project's tools when one of its tasks runs (`task.run_auto_install`), as CI's wasm job already relies on for wasm-bindgen and cargo-about. The root `ci` task (CI on `main`) gained `//web:check`, since it named `//crates/wasm:check` alone; `ci:affected` already reaches `//web:check` through `--affected check`. `mise run ci:affected origin/main` passed after deleting `web/node_modules`. Prettier changed only one paragraph's wrapping in `App.svelte`; ESLint found nothing. New licenses: BlueOak-1.0.0 (minimatch and a glob helper, under ESLint), permissive; nothing new ships in `dist/`.
- [x] Task 4.2: Update the docs: `tech-stack.md` (aube decision record, the front-end and quality-tool rows, TypeScript 6.0 pin and why), the TypeScript style guide's overrides (formatter and linter chosen, `web/` exists), `workflow.md` (development commands, gates table), README (developing the web tool) and PLAN.md Phase 3 status; open the follow-up issue for bundled-JS notices ([#95](https://github.com/jordanpg/phonocompressor/issues/95))
  - `tech-stack.md`: the overview row, a `web/` section (engine module, binding import, state, the assets plugin, base path, sizes and timings, dev dependencies) in place of the planned one, aube, Prettier, ESLint and svelte-check in the tools table, the front-end testing row, the CI and hook lines, the Svelte + Vite decision updated (no SvelteKit), new decisions for aube and the TypeScript 6.0 pin, `custom:web` in place of `depends_add` in the hk decision, and aube and TypeScript in the version table. The TypeScript style guide's overrides: runes and state conventions, the strict extras, the formatter and linter, the engine boundary. `workflow.md`: format and lint rows, new Web check and Web in a browser gates, `aube licenses` in the licensing gate, the CI and hooks paragraph, and the `//web:` commands. README: status, layout, requirements, the task list, and a Web tool section. PLAN.md Phase 3: status, Chrome's decode and start-up times on data format 3, and `web/` in the repo layout. Opened [#96](https://github.com/jordanpg/phonocompressor/issues/96) for the bundled JavaScript's notices, a Task under #1, P1, S. aube's README link is aube.sh: its GitHub repo moved from `jdx/aube` to `aubepkg/aube`.

### Verification

- [x] `mise run fmt:check`, `mise run lint` and `mise run ci:affected` pass; a commit touching `web/` runs Prettier in pre-commit

## Final Verification

- [x] All acceptance criteria in `spec.md` met
- [x] Quality gates pass (fmt, lint, svelte-check, build; Rust gates unaffected)
- [x] Documentation updated
- [x] Ready for review

---

_Generated by Conductor. Tasks will be marked [~] in progress and [x] complete._
