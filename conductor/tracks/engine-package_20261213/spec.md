# Specification: Extract the engine into the phonocompressor npm package

**Track ID:** engine-package_20261213
**Type:** Feature
**Created:** 2026-12-13
**Status:** Complete
**Issue:** [#112 Extract the engine into the phonocompressor npm package](https://github.com/jordanpg/phonocompressor/issues/112), a sub-issue of [#1 Ship the WASM web tool](https://github.com/jordanpg/phonocompressor/issues/1)

## Summary

Move the browser engine, the wasm-bindgen output of `crates/wasm` plus the framework-free Worker, protocol and `EngineClient` now in `web/src/lib/engine/`, into its own npm package, `phonocompressor`, in `packages/phonocompressor/`. `web/` consumes it as a `workspace:*` dependency through a root aube workspace with per-project lockfiles. The package is made complete enough to publish (metadata, types, license, notices, README, pack checks, a consumer smoke test and a dry-run-only publish workflow), but nothing is published.

## Context

- The scaffold track (`web-scaffold_20261129`, #88) kept `web/src/lib/engine/` free of Svelte so it could become a package as it is. The app imports the binding by the bare name `phonocompressor`, which `paths` in `web/tsconfig.app.json` maps to `target/wasm-pkg` (Vite reads it through `resolve.tsconfigPaths`).
- `web/` is a standalone aube project because a root lockfile would count as a root file and select every project under `mise run --affected` (`tech-stack.md`, "aube as the front end's package manager"). Where an aube workspace goes was left to this track.
- `worker.ts` has two Vite-only parts: the `?url` import of the `.wasm`, and the `import.meta.env.DEV` hints (also in `client.ts`).
- The npm name `phonocompressor` is free (checked 2026-12-13). Releases are tagged `<name>/vX.Y.Z` (`tech-stack.md`), so this package's would be `phonocompressor/vX.Y.Z`. The Cargo workspace version is 0.1.0.
- Hosts must serve `phono.bin` themselves, since GitHub Releases send no CORS headers (`docs/RELEASES.md`). They need the data format the package reads to pick a matching `phono-data` release; `pages.yml` does this today with `phono-build --format-version`.

## User Story

As a developer embedding phonocompressor in a web page (first of all `web/`), I want to install one package that runs the engine in a Worker, with typed options and results, so that I don't have to copy the binding's glue, Worker and message protocol into my app or depend on this repo's build layout.

## Acceptance Criteria

- [x] **Workspace.** A root `aube-workspace.yaml` lists `web` and `packages/*` with `sharedWorkspaceLockfile: false`: each project keeps its own lockfile, and there is no root lockfile. Frozen installs work. `mise run --affected` selects the package and `web` for a `crates/wasm` or `crates/core` change, selects `web` for a package change, and selects neither for a `tools/` change.
- [x] **Package.** `packages/phonocompressor/` is ESM-only (`type: module`) and built with tsc to `dist/` (JS, `.d.ts`, source maps) with the wasm-bindgen output included. Exports:
  - `phonocompressor`: `EngineClient`, `CompressOptions`, `Guess`, `Startup`, `CompressResult` and `DATA_FORMAT`;
  - `phonocompressor/binding`: the raw `Engine`, `initSync` and `version`, for Node or custom hosts.

  It uses no Vite-only syntax: the Worker and the `.wasm` load through `new URL(..., import.meta.url)`.
- [x] **`web/` consumes it.** `web/` depends on `phonocompressor: workspace:*`, and the `paths` mapping and the `target/wasm-pkg` `fs.allow` entry are gone. Dev, build, preview and `?bench` behave as before, with top guesses matching the CLI. The engine module is gone from `web/src/lib/`. The dev hints (which mise task to run) move into `web/`. The notices plugins take the binding's notices from the package.
- [x] **Publish-ready.** `package.json` has:
  - a `version` equal to the Cargo workspace version, checked by a task;
  - Apache-2.0, `repository`, `files` and `exports`.

  The package ships:
  - a README covering install, hosting `phono.bin`, matching `DATA_FORMAT` to a `phono-data` release, and any bundler notes the smoke test turns up;
  - a LICENSE, and `third-party-notices.html` for the `.wasm`'s crates.

  `aube pack --dry-run` gives exactly the expected file list, and publint and `@arethetypeswrong/cli` pass.
- [x] **Consumer smoke test.** The packed tarball is installed into a throwaway Vite app outside the workspace, which builds and runs one `compress` in headless Chrome, and the result matches the CLI. The parity check (`cases.json` against `phono compress --json`) moves into the package and runs on `phonocompressor/binding`. Both run in CI's `wasm` job; the pack checks run in `ci` / `ci:affected`.
- [x] **Publish workflow.** `.github/workflows/publish-npm.yml`, with actions pinned by SHA:
  - on a `phonocompressor/v*` tag, a real publish with `--provenance`;
  - on `workflow_dispatch`, always a dry run;
  - checks that the tag matches the package version, and builds from a clean checkout.

  No tag is pushed and no npm credentials are created in this track. The dispatch dry run is run once after merge.
- [x] **Docs.**
  - `tech-stack.md`: the package and workspace rows, the `web/` section, and decisions for the workspace layout and the package;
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

- **Phase-1 spike (Task 1.1, 2026-12-13 to 2026-12-15): the workspace needs aube 2.12.0.**
  - aube 2.11.0–2.11.3 wrote per-project lockfiles under `sharedWorkspaceLockfile: false` but never read them back. `--frozen-lockfile` failed with "no lockfile found", and a plain install re-resolved every dependency to latest. The user reported it upstream. For two days `web/` used a `link:` dependency with no workspace, as a stopgap.
  - aube **v2.12.0** (2026-12-15) fixes it ([aubepkg/aube#2061](https://github.com/aubepkg/aube/pull/2061), [#2062](https://github.com/aubepkg/aube/pull/2062), [#2064](https://github.com/aubepkg/aube/pull/2064)). Checked on 2.12.0:
    - frozen installs pass from `web/`, from the package and from the root;
    - a lockfile that no longer matches its `package.json` fails the frozen install;
    - switching `link:` to `workspace:*` kept every locked version in `web/`;
    - no root lockfile is written.
  - aube, web/ and the package are pinned to 2.12.0. The user chose to install it inside mise's 24-hour `minimum_release_age` window; an exact pin isn't held back.
  - A root `node_modules/` (aube's virtual store, `.aube/`) is gitignored.
  - Pack-time `workspace:*` rewriting is moot: `web/` is private and never packed, and the package has no workspace dependencies.
- **mise project graph** (mise 2026.12.7, from the mise-workspace-configuration session):
  - mise doesn't read `aube-workspace.yaml` to define Node projects; only `pnpm-workspace.yaml` or `workspaces` in a root `package.json` do. `aube-workspace.yaml` is an ordinary root file, so a change to it selects every project. That is acceptable, since it rarely changes.
  - Since mise 2026.12.6, `[settings] task.auto_infer = ["node"]` makes every config root with a `package.json` a `node:<name>` project. It also imports every `package.json` script as a `//<dir>:<script>` task, so a bare `mise run --affected lint` could run a script without its `install` dependency. Task 1.2 keeps `custom:` projects.
  - `[monorepo].affected_ignore` (PR #123) uses gitignore syntax, so its bare `README.md` also matches `packages/phonocompressor/README.md`. That README ships in the tarball and the pack check lists it, so Task 1.2 decides whether to add a `!packages/phonocompressor/README.md` exception.
- **Build:** plain `tsc` (ESM + `.d.ts`), with no bundler, so `worker.js` stays its own file and `new URL("./worker.js", import.meta.url)` resolves in the consumer's bundler. The package's build copies the wasm-bindgen output and its notices from `target/wasm-pkg` into `dist/`.
- **Vite pre-bundling:** linked workspace packages are not pre-bundled (Vite 8 docs, `optimizeDeps.include`), so `web/` is fine. A tarball install in `node_modules` is pre-bundled, which can break the Worker and `.wasm` URLs. The smoke test settles whether the README needs `optimizeDeps.exclude: ["phonocompressor"]`.
- **`DATA_FORMAT`:** generated at build time (from `phono-build --format-version` or the binding) and checked against `version()`'s `(data vN)`.
- **Notices:**
  - The package ships the crates' `third-party-notices.html`.
  - `web/vite/npm-notices.ts` must attribute the package's code as ours (or as an Apache-2.0 package) and keep its allowlist gate.
  - New dev dependencies (publint, attw, a headless-Chrome driver) get a license check.
  - A driver that uses the runner's preinstalled Chrome (e.g. `puppeteer-core`) is preferred over one that downloads browsers.
- **Pack check (Task 3.2, 2026-12-15):** the tarball's expected files are worked out from `src/` and `gen/` (each `src/X.ts` gives `dist/X.{js,d.ts}` and their maps; each staged `gen/` file lands in `dist/`; plus `LICENSE`, `README.md`, `package.json`), not kept as a hand-written list, so a new module needs no edit to the check. It still fails on anything extra or missing, including the Worker and `.wasm`, which publint can't see since only `new URL(...)` reaches them. The task packs for real into a temp directory rather than `--dry-run`, since publint and attw need a tarball.
- **`aube add` and the other lockfile (Task 3.2):** adding publint and attw in the package also rewrote `web/aube-lock.yaml`: `debug`'s optional `supports-color` peer, which attw's `chalk` brings in, got resolved there too. `web/`'s dependencies hadn't changed, so its original lockfile was kept; frozen and plain installs from `web/`, the package and the root accept it and change neither lockfile. After an `aube add`, check `git status` for the other project's lockfile.
- **Publish auth:** aube 2.11 documents `--provenance` (GitHub OIDC) but not npm trusted publishing (OIDC token exchange). The workflow uses whichever works, and the credential is left to the follow-up.
- **Gates:** the usual ones, plus a headless Chrome `?bench` run on `web/` (dev and preview), compared with the earlier start-up and parity numbers.

---

_Generated by Conductor. Review and edit as needed._
