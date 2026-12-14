# Specification: Extract the engine into the phonocompressor npm package

**Track ID:** engine-package_20261213
**Type:** Feature
**Created:** 2026-12-13
**Status:** Draft
**Issue:** [#112 Extract the engine into the phonocompressor npm package](https://github.com/jordanpg/phonocompressor/issues/112), a sub-issue of [#1 Ship the WASM web tool](https://github.com/jordanpg/phonocompressor/issues/1)

## Summary

Move the browser engine, the wasm-bindgen output of `crates/wasm` plus the framework-free Worker, protocol and `EngineClient` now in `web/src/lib/engine/`, into its own npm package, `phonocompressor`, in `packages/phonocompressor/`. `web/` consumes it through a `link:` dependency; both stay standalone aube projects with their own lockfiles (no aube workspace: see the Phase-1 spike below). The package is made complete enough to publish (metadata, types, license, notices, README, pack checks, a consumer smoke test and a dry-run-only publish workflow), but nothing is published.

## Context

- The scaffold track (`web-scaffold_20261129`, #88) kept `web/src/lib/engine/` free of Svelte so it could become a package as it is. The app imports the binding by the bare name `phonocompressor`, which `paths` in `web/tsconfig.app.json` maps to `target/wasm-pkg` (Vite reads it through `resolve.tsconfigPaths`).
- `web/` is a standalone aube project because a root lockfile would count as a root file and select every project under `mise run --affected` (`tech-stack.md`, "aube as the front end's package manager"). Where an aube workspace goes was left to this track; the spike below found that aube 2.11 can't give one per-project lockfiles, so there is none.
- `worker.ts` has two Vite-only parts: the `?url` import of the `.wasm`, and the `import.meta.env.DEV` hints (also in `client.ts`).
- The npm name `phonocompressor` is free (checked 2026-12-13). Releases are tagged `<name>/vX.Y.Z` (`tech-stack.md`), so this package's would be `phonocompressor/vX.Y.Z`. The Cargo workspace version is 0.1.0.
- Hosts must serve `phono.bin` themselves, since GitHub Releases send no CORS headers (`docs/RELEASES.md`). They need the data format the package reads to pick a matching `phono-data` release; `pages.yml` does this today with `phono-build --format-version`.

## User Story

As a developer embedding phonocompressor in a web page (first of all `web/`), I want to install one package that runs the engine in a Worker, with typed options and results, so that I don't have to copy the binding's glue, Worker and message protocol into my app or depend on this repo's build layout.

## Acceptance Criteria

- [ ] **Project layout.** `web/` and `packages/phonocompressor/` are standalone aube projects, each with its own `aube-lock.yaml`; there is no root workspace file or lockfile. `web/` depends on the package with `link:../packages/phonocompressor`. Frozen installs work in both. `mise run --affected` selects the package and `web` for a `crates/wasm` or `crates/core` change, selects `web` for a package change, and selects neither for a `tools/` change.
- [ ] **Package.** `packages/phonocompressor/` is ESM-only (`type: module`) and built with tsc to `dist/` (JS, `.d.ts`, source maps) with the wasm-bindgen output included. Exports:
  - `phonocompressor`: `EngineClient`, `CompressOptions`, `Guess`, `Startup`, `CompressResult` and `DATA_FORMAT`;
  - `phonocompressor/binding`: the raw `Engine`, `initSync` and `version`, for Node or custom hosts.

  It uses no Vite-only syntax: the Worker and the `.wasm` load through `new URL(..., import.meta.url)`.
- [ ] **`web/` consumes it.** `web/` depends on `phonocompressor: link:../packages/phonocompressor`, and the `paths` mapping and the `target/wasm-pkg` `fs.allow` entry are gone. Dev, build, preview and `?bench` behave as before, with top guesses matching the CLI. The engine module is gone from `web/src/lib/`. The dev hints (which mise task to run) move into `web/`. The notices plugins take the binding's notices from the package.
- [ ] **Publish-ready.** `package.json` has:
  - a `version` equal to the Cargo workspace version, checked by a task;
  - Apache-2.0, `repository`, `files` and `exports`.

  The package ships:
  - a README covering install, hosting `phono.bin`, matching `DATA_FORMAT` to a `phono-data` release, and any bundler notes the smoke test turns up;
  - a LICENSE, and `third-party-notices.html` for the `.wasm`'s crates.

  `aube pack --dry-run` gives exactly the expected file list, and publint and `@arethetypeswrong/cli` pass.
- [ ] **Consumer smoke test.** The packed tarball is installed into a throwaway Vite app outside both projects, which builds and runs one `compress` in headless Chrome, and the result matches the CLI. The parity check (`cases.json` against `phono compress --json`) moves into the package and runs on `phonocompressor/binding`. Both run in CI's `wasm` job; the pack checks run in `ci` / `ci:affected`.
- [ ] **Publish workflow.** `.github/workflows/publish-npm.yml`, with actions pinned by SHA:
  - on a `phonocompressor/v*` tag, a real publish with `--provenance`;
  - on `workflow_dispatch`, always a dry run;
  - checks that the tag matches the package version, and builds from a clean checkout.

  No tag is pushed and no npm credentials are created in this track. The dispatch dry run is run once after merge.
- [ ] **Docs.**
  - `tech-stack.md`: the package and workspace rows, the `web/` section, and decisions for the project layout (no aube workspace) and the package;
  - the TypeScript style guide's engine boundary, now the package;
  - `workflow.md` commands and gates;
  - README, THIRD_PARTY.md, PLAN.md Phase 3, `docs/RELEASES.md` (`phonocompressor/v*` tags) and the `product.md` status.

## Dependencies

- Existing code: `crates/wasm` (`//crates/wasm:build`, `notices.mjs`, `parity/`), `web/` (engine module, `phono-assets.ts`, `npm-notices.ts`), `pages.yml` (must keep working through `//web:build`), and `phono.bin` from `mise run data`.
- No incomplete tracks.

## Out of Scope

- Publishing to npm: pushing a `phonocompressor/v*` tag, creating an npm token or trusted-publisher setup, and extending the tag ruleset to `phonocompressor/*`. These are a follow-up issue (task 3.4).
- A Node convenience API that loads the `.wasm` and `phono.bin` from disk.
- Shipping `phono.bin` inside the package, or hosting it on a CDN.
- `web/`'s real UI.
- Retiring or changing `crates/wasm/www` and `serve.mjs`: they stay on `target/wasm-pkg` as a no-build check of the binding.
- Unit tests (Vitest) for the client.

## Technical Notes

- **Phase-1 spike (2026-12-13, Task 1.1): no aube workspace.** The plan was a root `aube-workspace.yaml` with `sharedWorkspaceLockfile: false`. In aube 2.11.0 (and 2.11.3) that layout writes per-project lockfiles but doesn't read them back:
  - `aube install --frozen-lockfile` fails in any member with "no lockfile found": the frozen path only looks for a root lockfile. `--filter` doesn't change that.
  - A non-frozen install ignores the members' lockfiles and re-resolves everything; it moved all of `web/`'s dev dependencies to their latest versions.
  - Two alternatives were tested:
    - A shared root lockfile in pnpm format (`pnpm-workspace.yaml` + `pnpm-lock.yaml`, which aube reads and writes) works. mise 2026.11.14 infers both Node projects and the package → `web` edge from it, and for a `pnpm-lock.yaml` change it selects only the projects whose entries changed. It would add two root files and rename the lockfile, and the smoke-test app under `target/` would need its own workspace boundary.
    - A shared `aube-lock.yaml` (the plan's fallback) would be an ordinary root file to mise, so any dependency change in `web/` or the package would select every project under `--affected`.
  - **Decision (user, 2026-12-13):** no workspace. `web/` and the package stay standalone aube projects with their own `aube-lock.yaml`, and `web/` depends on `link:../packages/phonocompressor`. Frozen installs work in both, `web/`'s locked versions are unchanged, and nothing is written at the root. `workspace:*` (and its rewrite on pack) isn't needed: `web/` is private and never packed. The package's own dependencies aren't installed by `web/`'s install, so `web/`'s tasks run the package's `install` and `build` first (Task 1.2).
  - **Interim (2026-12-13):** aube v2.11.4 fixes the bug: [aubepkg/aube#2061](https://github.com/aubepkg/aube/pull/2061) reads member lockfiles under `sharedWorkspaceLockfile: false`, and [#2062](https://github.com/aubepkg/aube/pull/2062) records `link:`/`file:` paths relative to the member. Both are merged and due in v2.11.4 (release PR [#2039](https://github.com/aubepkg/aube/pull/2039), not yet released). The user's plan: hold Task 1.1 until it ships, then return to the original layout (root `aube-workspace.yaml`, per-project lockfiles, `workspace:*`) on aube 2.11.4 and redo this spike's checks. The `link:` layout above stays only until then.
- **mise project graph** (from the mise-workspace-configuration session, mise 2026.12.7):
  - mise doesn't read `aube-workspace.yaml` to define Node projects; only `pnpm-workspace.yaml` or `workspaces` in a root `package.json` do. A change to `aube-workspace.yaml` is a root file, so it selects every project unless something else defines the Node projects.
  - Since mise 2026.12.6, `[settings] task.auto_infer = ["node"]` makes every config root with a `package.json` a `node:<name>` project, with `link:` dependencies as edges. It also imports every `package.json` script as a `//<dir>:<script>` task, so a bare `mise run --affected lint` could run a script without its `install` dependency. Task 1.2 keeps `custom:` projects.
  - `[monorepo].affected_ignore` (PR #123) uses gitignore syntax, so its bare `README.md` also matches `packages/phonocompressor/README.md`. The package's README ships in the tarball and the pack check lists it, so Task 1.2 decides whether to add a `!packages/phonocompressor/README.md` exception.
- **Build:** plain `tsc` (ESM + `.d.ts`), with no bundler, so `worker.js` stays its own file and `new URL("./worker.js", import.meta.url)` resolves in the consumer's bundler. The package's build copies the wasm-bindgen output and its notices from `target/wasm-pkg` into `dist/`.
- **Vite pre-bundling:** linked packages (a `link:` dependency resolves outside `node_modules`) are not pre-bundled (Vite 8 docs, `optimizeDeps.include`), so `web/` is fine. A tarball install in `node_modules` is pre-bundled, which can break the Worker and `.wasm` URLs. The smoke test settles whether the README needs `optimizeDeps.exclude: ["phonocompressor"]`.
- **`DATA_FORMAT`:** generated at build time (from `phono-build --format-version` or the binding) and checked against `version()`'s `(data vN)`.
- **Notices:**
  - The package ships the crates' `third-party-notices.html`.
  - `web/vite/npm-notices.ts` must attribute the package's code as ours (or as an Apache-2.0 package) and keep its allowlist gate.
  - New dev dependencies (publint, attw, a headless-Chrome driver) get a license check.
  - A driver that uses the runner's preinstalled Chrome (e.g. `puppeteer-core`) is preferred over one that downloads browsers.
- **Publish auth:** aube 2.11 documents `--provenance` (GitHub OIDC) but not npm trusted publishing (OIDC token exchange). The workflow uses whichever works, and the credential is left to the follow-up.
- **Gates:** the usual ones, plus a headless Chrome `?bench` run on `web/` (dev and preview), compared with the earlier start-up and parity numbers.

---

_Generated by Conductor. Review and edit as needed._
