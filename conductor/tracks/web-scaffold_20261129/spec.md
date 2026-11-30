# Specification: Scaffold the Svelte front end

**Track ID:** web-scaffold_20261129
**Type:** Feature
**Created:** 2026-11-29
**Status:** Complete (2026-11-29)
**Issue:** [#88 Scaffold the Svelte front end](https://github.com/jordanpg/phonocompressor/issues/88), a sub-issue of [#1 Ship the WASM web tool](https://github.com/jordanpg/phonocompressor/issues/1)

## Summary

Create `web/`, the TypeScript + Svelte + Vite front end, and bring it to parity with the WASM test page (`crates/wasm/www`): the same form, results, errors, start-up line and `?bench` mode, with the engine in a module Web Worker. This sets up the project, its tooling and its mise tasks; the real UI and the Pages deploy come in later tracks under #1.

## Context

- Product goal 1 is the WASM web tool (Phase 3). The binding is done (`wasm-binding_20261125`, #14) and the data file is 3.0 MB gzipped (`shrink-data_20261128`, #3). The front end does not exist yet.
- `mise run //crates/wasm:build` writes the `--target web` package to `target/wasm-pkg/`: `phono_wasm.js`, `phono_wasm.d.ts` (tsify types `CompressOptions` and `Guess`), `phono_wasm_bg.wasm` and `third-party-notices.html`. There is no `package.json` there.
- The test page is plain JS with no build step: `www/main.js` (form, results table, `?bench`, `window.benchResult`), `www/worker.js` (fetches the `.wasm` and `phono.bin`, `initSync`, `new Engine(data)`, then answers `{id, phrase, options}` with `ready`/`failed`/`result`/`error`), and `serve.mjs` (serves `/`, `/pkg/` and `/phono.bin`).
- `tech-stack.md` already plans `web/` with its own `mise.toml`, added to `config_roots`, with `depends_add = ["cargo:phono-wasm"]`. It leaves the package manager, formatter and linter to be chosen. The TypeScript style guide asks for strict settings, the generated wasm-bindgen types (no hand-written duplicates), the engine in a Worker, no server calls, and justified runtime dependencies.
- `.github/workflows/pages.yml` deploys the test page; it stays as it is in this track.
- A later, separate track may publish the binding as an npm package named `phonocompressor`, which `web/` would then consume from an aube workspace.

## User Story

As the developer building the web tool, I want a working Svelte + Vite project that runs the engine the way the test page does, with its tooling, mise tasks and CI gates in place, so that the real UI can be built on a foundation that is known to work.

## Acceptance Criteria

- [x] **Standalone aube project.** `web/` has a `package.json` (private, `"packageManager": "aube@2.11.0"`) and a committed `aube-lock.yaml`. `web/mise.toml` pins aube 2.11.0. A clean install with the frozen lockfile works. Every dependency's license is checked.
- [x] **mise tasks.** `web/mise.toml` has `install`, `dev`, `build`, `preview`, `check` (svelte-check, then `vite build`), `lint`, `fmt` and `fmt:check`. `web` is in `config_roots`. The root `fmt`, `fmt:check` and `lint` tasks and `ci:affected`'s `check` run them, and a change to `crates/core` or `crates/wasm` selects `web` under `--affected`. `dev` and `check` build the binding first.
- [x] **Test-page parity.** `mise run //web:dev` serves an app that does what the test page does: phrase, budget and top-N inputs (`novalidate`, so the binding's errors show); a results table with #, text, Latin, phones, score and close enough; the caption, including the "no string scores well" note; the start-up line (version, fetch/compile/decode times, sizes); errors shown without losing the input; a third-party notices link; and `?bench` (the four parity phrases × 3 runs, the table, the JSON dump and `window.benchResult`). The top guesses for `crates/wasm/parity/cases.json` match the CLI.
- [x] **Engine boundary ready for a package.** The engine runs in a module Web Worker. The Worker, its message protocol and the client live in `web/src/lib/engine/` with no Svelte imports. The data URL reaches the Worker in an `init` message instead of being hard-coded. The binding is imported by the bare name `phonocompressor` (a Vite alias and a tsconfig path to `target/wasm-pkg`), and its types come from the generated `.d.ts`.
- [x] **Builds for a sub-path.** `vite build` output works when served from `/phonocompressor/` (the Pages project site) and from `/`.
- [x] **Docs.** `tech-stack.md` (aube decision, the front-end rows, the TypeScript pin), the TypeScript style guide's overrides, `workflow.md` (commands and gates), README and PLAN.md Phase 3 describe `web/`.

## Dependencies

- Existing code: `crates/wasm` (the binding and `//crates/wasm:build`, which also writes the notices) and `phono.bin` from `mise run data`.
- No incomplete tracks.

## Out of Scope

- The real UI: design, model and script selectors, copy buttons, the accessibility pass from `product-guidelines.md`, caching the data file and offering updates.
- Deploying `web/` to GitHub Pages and any change to `pages.yml`.
- Third-party notices for the bundled JavaScript (Svelte's runtime). This is needed before `web/` is deployed; it becomes a follow-up issue.
- Tests (Vitest, a Playwright smoke test of `?bench`).
- The `phonocompressor` npm package and an aube workspace (a separate track).
- Retiring `crates/wasm/www` and `serve.mjs`: they stay, as a no-build check of the binding alone.
- Browser speed tuning.

## Technical Notes

- **Stack:** Svelte 5 (runes only) and Vite 8 with `@sveltejs/vite-plugin-svelte`, without SvelteKit. `main.ts` uses `mount`; `svelte.config.js` uses `vitePreprocess()`.
- **TypeScript 6.0.x, not 7.** svelte-check 4.7 accepts `typescript` `^5 || ^6`, and typescript-eslint 8.74 accepts `<6.1`. Record the pin and its reason in `tech-stack.md`.
- **Formatter and linter:** Prettier with `prettier-plugin-svelte`, and ESLint with `eslint-plugin-svelte` and `typescript-eslint`, at the repo's 100-column limit. Prettier also runs as an hk pre-commit step on `web/**`; ESLint runs on push through `ci:affected`.
- **Binding import:** the bare name `phonocompressor`, so moving to a `workspace:*` dependency later needs no source change. Keep the mapping in one place if Vite 8 can read tsconfig paths itself. `server.fs.allow` must cover `target/wasm-pkg`. The Worker imports the `.wasm` with `?url`, fetches the bytes and calls `initSync`, so the fetch, compile and decode timings stay separate (and Vite hashes the file name).
- **Data and notices:** a small Vite plugin serves `/phono.bin` from `data/generated/` and `/third-party-notices.html` from `target/wasm-pkg` in `dev` and `preview`. The build copies the notices into `dist/`; `phono.bin` stays out of `dist/` because the deploy adds it from a `phono-data` release.
- **`base: "./"`** so one build works under any path. Check module Worker URLs in the built output.
- **Svelte state:** a thin class with `$state` fields wraps the engine client. Guesses and bench results are `$state.raw` (replaced, never mutated). Derived values use `$derived`; requests start from event handlers, not `$effect`. Each blocks are keyed. Components are checked with the Svelte MCP autofixer.
- **aube:** check whether `minimumReleaseAge` holds any chosen version back. Vite 8 uses Rolldown rather than esbuild, so `allowBuilds` may need no entries; review whatever aube reports.
- **Gates:** the usual ones plus svelte-check, ESLint and Prettier. A headless Chrome run of `?bench` checks parity and start-up against PLAN.md's measurements.

---

_Generated by Conductor. Review and edit as needed._
