# Specification: Manage the engine package's versions and changelog with knope

**Track ID:** knope-releases_20261216
**Type:** Chore
**Created:** 2026-12-16
**Status:** Complete (2026-12-17; the first release through the bot is follow-up [#137](https://github.com/jordanpg/phonocompressor/issues/137))
**Issue:** [#128 Manage the engine package's versions and changelog with knope](https://github.com/jordanpg/phonocompressor/issues/128)

## Summary

Use [knope](https://knope.tech) to bump the version of the `phonocompressor` npm package and the Cargo workspace together and to write the package's CHANGELOG. The changelog is built from change files (`.changeset/*.md`) and from conventional commits. Knope Bot keeps a release PR open, and merging it creates the `phonocompressor/vX.Y.Z` tag and its GitHub Release, which then publish the package to npm. The Conductor commit rules change so that conventional commits are worth putting in a changelog. `phono-data` releases stay manual.

## Context

- Releases are tagged `<name>/vX.Y.Z` (`docs/RELEASES.md`). Two artifacts are released today:
  - **`phono-data`:** its version comes from the data. The major is the data format, and the minor or patch depends on whether `phono.bin`'s checksum changed. Commits can't tell which.
  - **The `phonocompressor` npm package:** its version is the Cargo `[workspace.package]` version. `//packages/phonocompressor:version` fails if `package.json` differs. `publish-npm.yml` publishes on a `phonocompressor/v*` tag push, with provenance through npm trusted publishing.
- **0.1.0** was published to npm by hand (#125), and **no `phonocompressor/v0.1.0` tag exists** (checked 2026-12-16). Knope reads conventional commits since a package's last release tag. Without that tag, the first changelog would draw on the whole history.
- **Tags:** ruleset 28262654 lets only the repository admin create, move or delete `phono-data/*` and `phonocompressor/*` tags. Ruleset 28203271 requires CI's two jobs on `main`.
- **Commits:** PRs land as merge commits, so every commit reaches `main`. Most are small per-task steps. About 107 of roughly 290 non-merge commits are `chore(conductor):`. Summaries end with the track id, e.g. `(engine-package_20261213)`.
- **`Cargo.lock`:** it lists all four workspace crates at the workspace version. `release-data.yml` and `pages.yml` build with `--locked`.
- **The CLI:** `phono-cli` shares the workspace version but isn't released yet (`phono-cli/vX.Y.Z` is planned, via dist).

## Decisions taken (2026-12-16)

- **knope**, with change files plus conventional commits. Knope can ignore conventional commits only globally (`[changes] ignore_conventional_commits`), not per package, so they stay on and the commit rules change instead.
- **Knope Bot** may manage a release PR and create the package's tags. The tag ruleset may change to allow this.
- **`phono-data` stays manual.** It isn't a knope package.
- **`phono-cli` is left out** unless it takes only a few config lines. It doesn't: as a second knope package it would share every versioned file with `phonocompressor`, and it would get its own tags and GitHub Releases, without binaries until dist is set up.
- The user installs the knope CLI locally.

## Acceptance Criteria

- [x] **Baseline.** `phonocompressor/v0.1.0` tags the commit that 0.1.0 was published from, and `packages/phonocompressor/CHANGELOG.md` starts with a 0.1.0 entry.
- [x] **knope.toml.** `[packages.phonocompressor]` versions `Cargo.toml` (`[workspace.package]`), `packages/phonocompressor/package.json`, and the four workspace crates' entries in `Cargo.lock`. After a scratch `knope prepare-release`:
  - `//packages/phonocompressor:version` passes;
  - `cargo metadata --locked` succeeds;
  - the changelog lists only changes since 0.1.0.

  `scopes` limit the package's conventional commits to the scopes that change what it ships.
- [x] **Commit rules.** `conductor/workflow.md` says:
  - `feat`, `fix` and `!` are only for changes a user of a released package would notice, and always take a scope;
  - the track id moves from the summary to a footer;
  - a PR that changes what the package ships adds a change file (`knope document-change`), including a breaking one for a data-format change.
- [x] **Knope Bot.** Checked in a scratch repository (Task 2.1); here, the release PR and its merge are checked at the first release (#137).
  - The bot is installed on the repository with `[bot.releases]` enabled.
  - Its `knope/release` PR shows the next version and changelog, and CI's required jobs run on it.
  - Merging it creates `phonocompressor/vX.Y.Z` and its GitHub Release.
  - Ruleset 28262654 lets the bot create `phonocompressor/*` tags. `phono-data/*` stays admin-only. (Done by a split: new ruleset 29769035 for `phonocompressor/*`; 28262654 keeps `phono-data/*`.)
- [x] **Publishing.** (The trigger is unchanged: the bot's tag push starts it, shown in Task 2.1. The dry run passed on PR #136.) The bot's release starts `publish-npm.yml`. The workflow still checks that the tag equals the package version, builds from the tag alone, and keeps OIDC in the job that runs no repository code. A dry run passes.
- [x] **Docs.**
  - `docs/RELEASES.md` covers: cutting an npm release (merge the release PR), change files, setting up the trusted publisher again before the first release through the bot, and `phono-data` unchanged.
  - `tech-stack.md` records the knope decision.
  - The `product.md`/`index.md` status is updated.

## Dependencies

- #125 (0.1.0 on npm, `publish-npm.yml`, the trusted publisher) and the tag rulesets.
- Admin-only steps the user does: pushing the `phonocompressor/v0.1.0` tag, installing Knope Bot, changing rulesets, setting up the npm trusted publisher again.
- No incomplete tracks.

## Out of Scope

- `phono-data` versioning and its release workflow (unchanged).
- `phono-cli` releases, and a knope package for the CLI. When the CLI ships with dist, a follow-up adds them.
- `web/` (deployed to Pages, unversioned) and `tools/` (private harness).
- Switching PRs to squash merges.
- Rewriting a changelog for history before 0.1.0.

## Technical Notes

- **Things the docs don't settle (checked 2026-12-16, knope 0.24.0):**
  - **Multi-package configs:** the bot's docs (Features, bot-workflow tutorial) don't say whether it supports `[packages.<name>]`. Its examples use the single `[package]` form, whose tags are `vX.Y.Z`. Only the multi-package form gives `{name}/v{version}`.
  - **How the bot tags:** the docs say only that merging the PR "will create a GitHub release" and a tag. They don't say whether that tag starts `on: push: tags` workflows.
  - **The recommended trigger:** the tutorial recommends `on: pull_request: types: [closed]` filtered to `head_ref == 'knope/release'`, and warns that `on: release` is "much more picky".
  - **CI on the bot's PR:** nothing says whether workflows run on its PR, or how rulesets affect it.
  - **`Cargo.lock` and the bot:** the CLI updates it through `versioned_files` with `dependency`; nothing says whether the bot does too.

  Task 2.1 settles these in a scratch repository before anything changes here. If the bot can't produce `phonocompressor/v*` tags, the user chooses a fallback:
  - knope's CLI in a workflow that opens the release PR (knope's workflow-dispatch recipe, with a GitHub App token so tags start workflows);
  - or a local `knope prepare-release` plus a hand-pushed tag.
- **Trusted publisher:** it is tied to the workflow file name (`publish-npm.yml`), so changing the trigger doesn't affect it. It expires unless it publishes within 2 days of being added, so set it up again just before the first release through the bot.
- **The bot's documentation check** passes if a PR has any conventional commit, which almost every PR here does. Task 2.2 decides whether to keep it (with `skip_labels`) or turn it off.
- **Pushing `phonocompressor/v0.1.0`** starts `publish-npm.yml`, whose build fails at "already on npm". That run is expected and harmless, since publish never starts.
- **Scope mapping (draft):**
  - The package counts `core`, `reader`, `score`, `search`, `g2p`, `model`, `translit`, `wasm` and a new `package` scope.
  - Not `builder`, `cli`, `harness`, `web`, `data`, `plan` or `conductor`.
  - Unscoped commits always count, so `feat`/`fix` need a scope.
- **knope in mise:** it isn't in mise's registry (2026.12.7). Its GitHub tags are `knope/vX.Y.Z`. Pin it with the `github:` backend if that installs cleanly; otherwise document the manual install.

## Findings from Task 1.1 (2026-12-16, knope 0.24.0)

- **Baseline commit:** fa61e71, the #126 merge. The npm tarball's SHA-1 (`3f796633…`) equals local packs from the #126 branch and from #125 (packed at 6adf149). No file the package is built from changed between fa61e71 and #127's merge, so fa61e71 is the first commit on `main` with 0.1.0's content.
- **knope in mise:** the `github:` backend works with `version_prefix = "knope/v"` (root `mise.toml`). Without it, mise looks up a tag that doesn't exist.
- **`package.json` is versioned by `regex`:** knope's own `package.json` support writes the file without its final newline, which fails Prettier (`fmt:check`). The regex form only replaces the version.
- **`Cargo.lock`:** four `{ path = "Cargo.lock", dependency = "phono-*" }` entries bump every workspace crate. `cargo metadata --locked` passes after `knope prepare-release`.
- **No `release` workflow (deviation):** `knope.toml` defines `document-change` and `prepare-release` only, since the bot cuts releases. Phase 1's dry run is `knope prepare-release --dry-run`. The tag name `phonocompressor/vX.Y.Z` was checked in a scratch clone with knope's default `release` workflow.
- **`CHANGELOG.md`:** it isn't shipped in the tarball (`aube pack` doesn't add it on its own) and is in the package's `.prettierignore`, since knope writes it from commit summaries.
- **0.x bumps:** knope treats `0.x.y` as `0.<major>.<minor>`, so a breaking change makes 0.2.0, and a feature or fix makes 0.1.1.

## Findings from Task 2.1 (2026-12-17, Knope Bot in a scratch repository)

The scratch repository was shaped like this one: a Cargo workspace version with two crates, a `package.json` versioned by regex, `Cargo.lock`, a `[packages.probepkg]` knope.toml with `[bot.releases]`, a ruleset requiring CI's `checks` job on `main`, and a tag ruleset on `probepkg/*` with the admin role and Knope Bot (app 656474) as bypass actors. A `feat(core)` commit and a `minor` change file were merged through a PR.

- **Multi-package form: supported.** The bot opened `knope/release` ("Release packages"). Merging it created the tag `probepkg/v0.1.1` (lightweight, on the merge commit) and a GitHub Release `probepkg 0.1.1 (<date>)`, both by `knope-bot[bot]`. The tag ruleset let the bot through as a bypass actor.
- **Versioned files: all bumped** as by the CLI: the workspace `Cargo.toml`, both `Cargo.lock` entries, `package.json` through the regex (its final newline kept), the changelog. The change file was deleted.
- **CI on the bot's PR: it runs.** The required `checks` job ran on each push to `knope/release` and passed, so the PR could merge under the required-checks ruleset. The bot's "Require changes to be documented" check ran on ordinary PRs, not on its own.
- **Triggers: all three fire.** `push: tags` (actor `knope-bot[bot]`, `GITHUB_REF` the tag, the merge commit's SHA), `release: published` (actor `knope-bot[bot]`), and `pull_request: closed` on `knope/release` (actor: whoever merged). So `publish-npm.yml`'s existing `push: tags: ["phonocompressor/v*"]` trigger works as it is.
- **Hand edits to the release PR:**
  - The bot rebuilds the PR from scratch (one force-pushed commit) whenever `main` changes, so an edit made earlier is lost.
  - An edit pushed to `knope/release` after the last change on `main` survives and lands in `CHANGELOG.md` on merge.
  - The GitHub Release's notes are generated by the bot from the changes, not from the edited changelog: the edit doesn't reach them. They can be edited after the release (`gh release edit`).

  So duplicates (Task 1.2) are tidied just before merging the release PR, in `CHANGELOG.md`, and in the Release's notes after it is created.


## After the merge (2026-12-17, follow-up #137)

- **Knope Bot missed the baseline tag.** Right after #136 merged, the bot opened release PR #138 proposing 0.1.1 with seven package-scope `feat` commits that are all ancestors of `phonocompressor/v0.1.0`: every one in the last ~100 commits on `main` (2dcd695 onward; 99 non-merge commits). The knope CLI with the same tag finds nothing to release. The scratch repository couldn't show this, since nothing before its baseline tag was a `feat` or `fix`.
- Two differences from the bot's own releases could explain it: the tag is annotated (its ref points at a tag object, not the commit), and it had no GitHub Release. A GitHub Release `phonocompressor 0.1.0 (2026-12-16)` was added, not Latest: #138 was rebuilt unchanged. Its commits start exactly after `phono-data/v3.0.0`, then the **Latest** release, and the knope CLI without the package tag walks the whole history instead. So the bot takes the Latest release as the previous release. 0.1.0 was then marked Latest.
- #138 was merged at 0.1.1, but the bot tagged and released **0.1.2** on the merge commit, presumably working the release out again with the new Latest. `publish-npm` refused it (tag ≠ `package.json`); nothing was published. The admin deleted the 0.1.2 tag and Release. The CHANGELOG's 0.1.1 entry (the seven features already in 0.1.0) was replaced with a note that nothing changed; 0.1.1 is released by hand with a Latest GitHub Release, and `release-data.yml` creates data releases with `--latest=false`.

---

_Generated by Conductor. Review and edit as needed._
