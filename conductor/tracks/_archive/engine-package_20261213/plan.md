# Implementation Plan: Extract the engine into the phonocompressor npm package

**Track ID:** engine-package_20261213
**Spec:** [spec.md](./spec.md)
**Issue:** [#112](https://github.com/jordanpg/phonocompressor/issues/112) (sub-issue of [#1](https://github.com/jordanpg/phonocompressor/issues/1))
**Created:** 2026-12-13
**Status:** [x] Complete

## Overview

First the aube workspace and an empty package, wired into mise, so the riskiest part (per-project lockfiles and `--affected` scoping) is settled before any code moves. Then the engine module moves into the package with `git mv`, becomes bundler-agnostic, and `web/` switches to consuming it. Then the package is made publishable: metadata and docs, pack checks, a consumer smoke test and parity on the packed binding, and a publish workflow that is only dry-run. Docs last. Every task stops for the user to verify it (`workflow.md`).

## Issues

- Track: [#112 Extract the engine into the phonocompressor npm package](https://github.com/jordanpg/phonocompressor/issues/112), a Feature issue under #1. P1, L.
- Each task is a Task sub-issue of the track issue, titled `<phase>.<task> <description>`, P1, sized on the board.

## Phase 1: Workspace and package skeleton

An aube workspace with per-project lockfiles and an empty, buildable `packages/phonocompressor/`, both part of the mise monorepo.

### Tasks

- [x] Task 1.1: Create the aube workspace and package skeleton ([#113](https://github.com/jordanpg/phonocompressor/issues/113)):
  - a root `aube-workspace.yaml` listing `web` and `packages/*`, with `sharedWorkspaceLockfile: false`;
  - `packages/phonocompressor/package.json`: name, version 0.1.0, `type: module`, `packageManager: aube@2.12.0`, Apache-2.0;
  - a stub `src/index.ts`, a strict tsconfig, and the package's own `aube-lock.yaml`.

  Confirm that frozen installs work from both projects and that no root lockfile is written. Needs aube 2.12.0: 2.11.x couldn't read per-project lockfiles (spec, Technical Notes), so aube moves from 2.11.0 to 2.12.0 in `web/` too.
- [x] Task 1.2: Wire the package into mise ([#114](https://github.com/jordanpg/phonocompressor/issues/114)):
  - `packages/phonocompressor/mise.toml` with `install`, `build` (depends on `//crates/wasm:build`), `check`, `lint`, `fmt` and `fmt:check`;
  - add the package to `config_roots`;
  - project graph: the package depends on `cargo:phono-wasm`, and `web` on the package. Both stay `custom:` projects: mise doesn't define Node projects from `aube-workspace.yaml`, and `task.auto_infer` would import every `package.json` script as a task (spec, Technical Notes);
  - decide whether `packages/phonocompressor/README.md` selects the package (a `!` exception to `affected_ignore`'s `README.md`);
  - Prettier and ESLint config, and hk's Prettier glob;
  - root `fmt`, `fmt:check`, `lint` and `ci:affected` reach the package.

### Verification

- [x] Frozen installs of `web` and the package work from a clean checkout, and `mise run //web:check` still passes
- [x] `mise run --affected` selects the package and `web` for a `crates/wasm` change, `web` for a package change, and neither for a `tools/` change

## Phase 2: Move the engine

The engine lives in the package, works with any bundler, and `web/` uses it.

### Tasks

- [x] Task 2.1: Move the engine module into the package ([#115](https://github.com/jordanpg/phonocompressor/issues/115)):
  - `git mv` `client.ts`, `protocol.ts` and `worker.ts` into `packages/phonocompressor/src/`;
  - load the `.wasm` with `new URL("./phono_wasm_bg.wasm", import.meta.url)` instead of `?url`, and drop `import.meta.env`;
  - add `index.ts` (`EngineClient`, types, `DATA_FORMAT`) and `binding.ts` (re-exports `Engine`, `initSync`, `version`);
  - generate `DATA_FORMAT` at build time and check it against `version()`;
  - `build`: tsc to `dist/`, plus the wasm-bindgen output and its notices copied in;
  - `exports` (`.`, `./binding`, `./package.json`), `files` and `sideEffects`.

  Done differently (2026-12-15):
  - `git mv` leaves `web/` without the module, so this task also made the minimal switch that keeps `web/` building: its imports, the `paths` mapping, the `fs.allow` entry (now the package's directory, since Vite doesn't detect an aube workspace) and its tasks' dependency on the package's build. `?bench` in headless Chrome matched the CLI in `dev` and `preview`.
  - The binding and `DATA_FORMAT` are staged in a gitignored `gen/` (`scripts/gen.mjs`, with `DATA_FORMAT` parsed from the binding's `version()`). tsconfig's `rootDirs` lets `src/` import them as siblings, and `scripts/build.mjs` copies them into `dist/`.
  - `files` includes `src/`, so the source and declaration maps resolve.
  - `lib` adds `ESNext.Disposable` for the binding's `[Symbol.dispose]`.
  - `./third-party-notices.html` is also exported, for Task 2.2's notices plugin.
- [x] Task 2.2: Switch `web/` to the workspace package ([#116](https://github.com/jordanpg/phonocompressor/issues/116)):
  - ~~`phonocompressor: workspace:*`; remove the `paths` mapping and the `target/wasm-pkg` `fs.allow` entry~~ done in Tasks 1.1 and 2.1;
  - move the dev hints into `web/`, where it reports an engine failure;
  - `phono-assets.ts` takes the notices from the package, and `npm-notices.ts` attributes the package and keeps its allowlist gate;
  - ~~delete `web/src/lib/engine/` and update `web/mise.toml` dependencies~~ done in Task 2.1;
  - fix the comments that still describe the binding in `target/wasm-pkg` (`npm-notices.ts`, `web/package.json`'s description).

  Run `?bench` in headless Chrome under `dev`, `preview` and `--base /phonocompressor/`.

### Verification

- [x] `mise run //web:check`, `//web:lint` and the package's `check` and `lint` pass, and `web/dist` still contains the Worker, the `.wasm` and the notices
- [x] The `?bench` top guesses match the CLI for `cases.json`, and start-up times are in line with the scaffold's numbers

## Phase 3: Publish readiness

The package can be packed, installed and used outside this repo, and a dry run of the publish workflow passes.

### Tasks

- [x] Task 3.1: Add the package's metadata, README and license ([#117](https://github.com/jordanpg/phonocompressor/issues/117)):
  - `package.json` `description`, `repository` (with `directory`), `homepage`, `bugs`, `keywords` and `engines`;
  - README: install, `EngineClient` usage, hosting `phono.bin`, matching `DATA_FORMAT` to a `phono-data` release, the `binding` subpath;
  - LICENSE, and `third-party-notices.html` in `files`;
  - a `version` task: `package.json` must equal the Cargo workspace version.
- [x] Task 3.2: Add pack checks ([#118](https://github.com/jordanpg/phonocompressor/issues/118)):
  - a `pack` task: `aube pack --dry-run --json` against the expected file list, then publint and `@arethetypeswrong/cli` on the tarball;
  - license check of the new dev dependencies;
  - run in `ci` and `ci:affected`.
- [x] Task 3.3: Add a consumer smoke test and move parity onto the package ([#119](https://github.com/jordanpg/phonocompressor/issues/119)):
  - pack the tarball and install it into a throwaway Vite app under `target/`, outside the workspace;
  - build it, serve it with `phono.bin`, run one `compress` in headless Chrome (a driver on the runner's preinstalled Chrome), and compare with the CLI;
  - add `optimizeDeps` guidance to the README if it turns out to be needed;
  - move `crates/wasm/parity/` into the package, running on the packed `phonocompressor/binding`;
  - both run in CI's `wasm` job; update task names in CI and docs.
- [x] Task 3.4: Add the npm publish workflow, dry run only ([#120](https://github.com/jordanpg/phonocompressor/issues/120)):
  - `.github/workflows/publish-npm.yml`: on a `phonocompressor/v*` tag, a real publish (`--provenance`, `id-token: write`); on `workflow_dispatch`, always `--dry-run`;
  - checks that the tag equals the package version, builds the binding and package from a clean checkout, and runs the pack checks;
  - least-privilege permissions, actions pinned by SHA;
  - open a follow-up issue for the first real publish (credentials, tag ruleset).

### Verification

- [x] The pack checks, smoke test and parity pass locally and in CI on the PR (PR #126, 6aee63a)
- [x] After merge: one `workflow_dispatch` dry run of `publish-npm.yml` passes (needs the workflow on `main`): run 49928025183, 2026-12-16

## Phase 4: Docs

### Tasks

- [x] Task 4.1: Document the package and workspace ([#121](https://github.com/jordanpg/phonocompressor/issues/121)):
  - `tech-stack.md`: package row, workspace layout and package decisions, `web/` section;
  - the TypeScript style guide's engine boundary;
  - `workflow.md` commands and gates;
  - README, THIRD_PARTY.md, PLAN.md Phase 3, `docs/RELEASES.md` (`phonocompressor/v*`), and the `product.md` status.

### Verification

- [x] No doc still describes `web/src/lib/engine/`, the `paths` mapping or `crates/wasm/parity` as current

## Final Verification

- [x] All acceptance criteria met (the publish workflow's dispatch dry run waits for merge)
- [x] `mise run ci` (locally, 2026-12-16) and the `wasm` job (PR #126) pass
- [x] Documentation updated
- [x] Ready for review (PR #126)

---

_Generated by Conductor. Tasks will be marked [~] in progress and [x] complete._
