# Implementation Plan: Manage the engine package's versions and changelog with knope

**Track ID:** knope-releases_20261216
**Spec:** [spec.md](./spec.md)
**Issue:** [#128](https://github.com/jordanpg/phonocompressor/issues/128)
**Created:** 2026-12-16
**Status:** [x] Complete

## Overview

First the local part, which works with or without the bot:
- the missing 0.1.0 baseline tag;
- `knope.toml` and the changelog seed;
- commit rules that make conventional commits worth putting in a changelog.

Then Knope Bot. It's tried in a scratch repository first, because its docs don't say whether it handles a `[packages.<name>]` config or whether its tags start workflows. Only then is it installed here, with the rulesets changed and `publish-npm.yml`'s trigger adapted. Docs come last, then the first release through the bot. Every task stops for the user to verify it (`workflow.md`). Admin-only steps (tags, rulesets, app installs, npm settings) are the user's.

## Issues

- Track: [#128 Manage the engine package's versions and changelog with knope](https://github.com/jordanpg/phonocompressor/issues/128), a Task issue. P1, M.
- Each task is a Task sub-issue of the track issue, titled `<phase>.<task> <description>`, P1, sized on the board.

## Phase 1: Baseline, config and commit rules

Knope can prepare a correct release locally, and new commits feed the changelog well.

### Tasks

- [x] Task 1.1: Tag the 0.1.0 baseline and add knope.toml ([#129](https://github.com/jordanpg/phonocompressor/issues/129)):
  - **Find the commit 0.1.0 was published from** (#125). Compare the npm tarball with packs of the candidate commits. The user pushes an annotated `phonocompressor/v0.1.0` tag there. The `publish-npm` run it starts is expected to fail at "already on npm".
  - **`knope.toml`:**
    - `[packages.phonocompressor]` with `versioned_files`: the root `Cargo.toml`, `packages/phonocompressor/package.json`, and `Cargo.lock` once per workspace crate (`dependency`);
    - `changelog = "packages/phonocompressor/CHANGELOG.md"`;
    - `scopes` (spec, Technical Notes);
    - `[github]`.
  - **`CHANGELOG.md`:** seeded with a 0.1.0 entry. Decide whether the tarball ships it. If it does, add it to `files` and the pack check.
  - **mise:**
    - pin knope with the `github:` backend (its tags are `knope/vX.Y.Z`), or document a manual install;
    - add `knope.toml` and `.changeset/` to `[monorepo].affected_ignore`, so they don't select every project.
  - **Check, on a scratch branch:**
    - with one change file, `knope prepare-release` bumps all four files;
    - `//packages/phonocompressor:version` and `cargo metadata --locked` pass;
    - the changelog holds only what came after 0.1.0.

    Then discard the branch.
- [x] Task 1.2: Change the Conductor commit rules (`conductor/workflow.md`) ([#130](https://github.com/jordanpg/phonocompressor/issues/130)):
  - `feat`, `fix` and `!` only for changes a user of a released package would notice, always with a scope;
  - the scope table marks which scopes count for the package;
  - internal steps use `build`/`test`/`refactor`/`chore`;
  - the track id moves from the summary to a footer (`Track: <id>`), next to `Refs #n`, in the rules, examples and lifecycle commands;
  - a task that changes what the package ships adds a change file (`knope document-change`). A data-format change gets a major one, since the old `phono.bin` stops loading;
  - add a line in the workflow diagram.

### Verification

- [x] `knope prepare-release --dry-run` on this branch, with one sample change file, proposes the expected version and changelog entry. The tag `phonocompressor/vX.Y.Z` comes from a scratch run with knope's default `release` workflow, since `knope.toml` has none (spec, Findings from Task 1.1)
- [x] `mise run ci` passes, and `mise run --affected` selects nothing for a change to only `knope.toml` or `.changeset/`

## Phase 2: Knope Bot and publishing

Merging the bot's release PR tags the release and publishes it to npm through the existing workflow.

### Tasks

- [x] Task 2.1: Try Knope Bot in a scratch repository ([#131](https://github.com/jordanpg/phonocompressor/issues/131)). The user approves creating the repository and installing the bot.
  - **Set up a private repository shaped like this one:**
    - a Cargo workspace version, a `package.json` and a `Cargo.lock`;
    - a `[packages.<name>]` knope.toml with `[bot.releases]`;
    - a required CI check;
    - a tag ruleset with the bot as a bypass actor;
    - workflows on `push: tags`, `release: published` and `pull_request: closed` that only log.
  - **Record in `spec.md`:**
    - whether the bot supports the multi-package form, and the tag name it creates;
    - whether it updates `Cargo.lock`;
    - whether CI runs on its PR;
    - which of the three triggers fire;
    - whether a hand edit to the release PR's changelog survives the bot's next update. The commit rules (Task 1.2) let a change appear both as a commit and as a change file, to be tidied in the release PR.
  - **If it can't produce `<name>/vX.Y.Z` tags,** stop: the user picks a fallback (spec, Technical Notes) and the rest of the phase is re-planned.
  - Delete the scratch repository afterwards, with the user's go-ahead.
- [x] Task 2.2: Install Knope Bot here and change the rulesets ([#132](https://github.com/jordanpg/phonocompressor/issues/132)):
  - **`knope.toml`:** `[bot.releases] enabled = true`. Settle `[bot.checks]`: keep it with `skip_labels`, or turn it off, since almost every PR here has a conventional commit.
  - **Install the app** on `jordanpg/phonocompressor` only (user).
  - **Split ruleset 28262654,** since bypass actors apply to a whole ruleset:
    - `phono-data/*` stays admin-only;
    - `phonocompressor/*` allows the admin and the bot (user).
  - **Check** that the bot opens `knope/release` and that ruleset 28203271's required jobs run on it.
  - **Done 2026-12-17:**
    - `[bot.checks]` is kept, with `skip_labels = ["no changelog"]` (the user's choice); the label exists.
    - The bot is installed on this repository only.
    - New ruleset **29769035** ("npm release tags"): `phonocompressor/*`, with the admin role and Knope Bot (app 656474) as bypass actors. Ruleset **28262654**, renamed "data release tags", now covers only `phono-data/*`, admin-only. The new one was created before the old one was narrowed.
    - **Deviation:** the check of the bot's release PR waits for the first releasable change after this branch merges (the user's choice). The bot reads `knope.toml` from `main`, and nothing since 0.1.0 is releasable. Task 2.1 showed the behaviour in a scratch repository; Task 3.2 (or its follow-up issue) checks it here.
- [x] Task 2.3: Adapt `publish-npm.yml` to the bot's release ([#133](https://github.com/jordanpg/phonocompressor/issues/133)):
  - the trigger that Task 2.1 found works;
  - keep the tag-equals-version check, the build from the tag alone, and OIDC only in the publish job, which runs no repository code;
  - update the header comment.

  The trusted publisher keys on the workflow file name, so keep `publish-npm.yml`. A PR dry run passes.

### Verification

- [ ] The `knope/release` PR shows the expected version, changelog and file bumps, and CI passes on it (deferred to the first releasable change after #136 merges, see Task 2.2; shown in the scratch repository in Task 2.1)
- [x] The `publish-npm.yml` dry run passes on the PR that changes it (PR #136, 0594938: build and check passed, `npm publish --dry-run` skipped as 0.1.0 is on npm)

## Phase 3: Docs and first release

### Tasks

- [x] Task 3.1: Document the release flow ([#134](https://github.com/jordanpg/phonocompressor/issues/134)):
  - **`docs/RELEASES.md`:**
    - the tags table ("Released by");
    - cutting an npm release (merge the release PR);
    - change files;
    - who can publish (anyone who can merge to `main`);
    - setting up the trusted publisher again before the first release through the bot;
    - `phono-data` unchanged.
  - **`tech-stack.md`:** the knope decision and the tool row.
  - **README:** a pointer for contributors.
  - **`index.md`** and the `product.md` status.
- [x] ~~Task 3.2: Cut the first release through the bot~~ ([#135](https://github.com/jordanpg/phonocompressor/issues/135), closed as not planned): **moved to follow-up [#137](https://github.com/jordanpg/phonocompressor/issues/137)**, since nothing was releasable when Phase 2 ended. #137 also does Phase 2's deferred check of the bot's release PR.
  - the user sets up the npm trusted publisher again (`publish-npm.yml`, `npm publish` allowed) and merges the release PR within 2 days;
  - check the tag, the GitHub Release, the CHANGELOG, and the npm page with its provenance badge;
  - tick #125's follow-ups if any are left.

  If there is nothing worth releasing when Phase 2 ends, this becomes a follow-up issue.

### Verification

- [ ] The first release through the bot is on npm with provenance, and its tag and Release match `package.json` (follow-up [#137](https://github.com/jordanpg/phonocompressor/issues/137))

## Final Verification

- [x] All acceptance criteria met, except the bot's release PR and first release here, which follow-up #137 checks (spec, Acceptance Criteria)
- [x] `mise run ci` passes locally and in CI (local full run 2026-12-17; CI on PR #136, which must be green to merge)
- [x] Documentation updated
- [x] Ready for review (PR [#136](https://github.com/jordanpg/phonocompressor/pull/136))

---

_Generated by Conductor. Tasks will be marked [~] in progress and [x] complete._
