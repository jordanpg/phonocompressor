# Workflow

## Core rules

1. **The track's `plan.md` is the source of truth** for what the tasks are and their status. The [project board](https://github.com/users/jordanpg/projects/8) mirrors that status and owns scheduling (priority, size, iteration). If they disagree, update the board to match `plan.md`.
2. **Tests: moderate.** Write tests for engine logic (reader rules, scorer, search, tiling, data format) where they help. They are encouraged, not a gate on starting work. Unit tests can't show how the TTS sounds; experiments on real clips remain the measure of quality.
3. **Measure, don't assume.** A change that affects engine output is checked with `phono eval` (and `phono calibrate` when the reader or scorer changes) before it counts as done.
4. **Never spend credits without asking.** `mise run //tools:synth <exp> --spend` needs the user's explicit go-ahead every time, even mid-track. Dry runs are free and fine.
5. **Small commits.** One logical change per commit, in Conventional Commits format.
6. **Every piece of work has an issue.** Tracks, plan tasks, experiments, bugs and TODOs are GitHub issues on the `phonocompressor` project (see "Issues and the project board").

## Issues and the project board

Tickets are GitHub Issues on `jordanpg/phonocompressor`, tracked on the user project [`phonocompressor` (#8)](https://github.com/users/jordanpg/projects/8), which is linked to the repo. The `gh` CLI needs the `project` scope (`gh auth refresh -h github.com -s project`, run in a normal terminal).

**The repo is public, so issues are public**, even though the board is private. Never put these in an issue, comment or PR:

- secrets (`ELEVENLABS_API_KEY`, fnox config) or account details beyond credit counts;
- the contents of `sample/library.json` or `sample/messages.json` (gitignored reference messages), submitter names, the library URL, or audio clips. Cite library cases by key;
- personal details such as accounts or specific channels and people. Naming Twitch chat as the original use case is fine where it gives context.

Issue, comment and PR text follows the same rule as commits: **no AI attribution lines**.

If the board has a draft item (added by hand in the board UI), convert it to an issue before starting work on it.

### What gets an issue

| Work | Issue | Type | Title |
|---|---|---|---|
| Conductor track | Parent issue. If an issue for the work already exists (e.g. #1), the track uses it. | `Feature`, `Bug`, or `Task` (for refactor and chore tracks) | Track title, e.g. `Ship the WASM web tool` |
| Task in a track's `plan.md` | Sub-issue of the track's issue | `Task` | `<phase>.<task> <description>`, e.g. `1.2 Expose compress() via wasm-bindgen` |
| Experiment | Sub-issue if part of a track, else standalone | `Task` | `exp: <what it probes>`, or `expN: …` once it has a number |
| Bug found outside a track | Standalone | `Bug` | What goes wrong |
| TODO left in code | Standalone | `Task` | What is left to do |

### Board fields

| Field | Values | Set |
|---|---|---|
| Status | Backlog, Ready, In progress, In review, Done | The board sets Backlog when an issue is added; then it follows the lifecycle below |
| Priority | P0, P1, P2 | On every issue. Conductor priority: critical → P0, high → P1, medium/low → P2 |
| Size | XS, S, M, L, XL | Relative size, on every issue when it's created |
| Iteration | 2-week iterations, Iteration 1 started 2026-11-24 | On the board when the user schedules work |
| Sub-issues progress | Automatic | Shows a track's completed tasks |

### Status lifecycle

| Conductor state | Board Status | Issue |
|---|---|---|
| Track created (spec and plan written) | Backlog | Parent and task issues open |
| Track chosen to work on next | Ready | — |
| Task marked `[~]` | In progress (task and its track) | — |
| Task implemented and committed, waiting for the user to verify | In review | — |
| User verified, task marked `[x]` | Done | Closed as completed |
| All tasks done, track complete | Done (track) | Parent closed as completed |
| Track archived or deleted, or task dropped | — | Closed as not planned, with a comment saying why |

### Commands

```sh
# Track issue (at /conductor:new-track), unless one already exists
gh issue create --type Feature --project phonocompressor \
  --title "<track title>" --body "<summary of spec.md; paths to spec.md and plan.md>"

# One sub-issue per plan task
gh issue create --type Task --project phonocompressor --parent <track-issue> \
  --title "1.2 Expose compress() via wasm-bindgen" --body "<task and its acceptance criteria>"

# Set a board field (single-select fields take the option name)
gh project item-edit 8 --owner jordanpg \
  --url https://github.com/jordanpg/phonocompressor/issues/<n> --field Status --value "In progress"
gh project item-edit 8 --owner jordanpg --url <issue-url> --field Priority --value P1
gh project item-edit 8 --owner jordanpg --url <issue-url> --field Size --value S

# Close after verification, or drop
gh issue close <n> --comment "Verified: <what was checked>"
gh issue close <n> --reason "not planned" --comment "<why>"

# What's open on the board
gh project item-list 8 --owner jordanpg --query "-status:Done" --limit 200
```

### Where issue numbers are recorded

- **`tracks.md`:** the track's title cell links its issue: `[Ship the WASM web tool](https://github.com/jordanpg/phonocompressor/issues/1)`. Committed Markdown files don't auto-link `#1`, so use the full URL.
- **`plan.md`:** each task line ends with its issue: `- [ ] Task 1.2: Expose compress() via wasm-bindgen ([#15](https://github.com/jordanpg/phonocompressor/issues/15))`.
- **`metadata.json`:** add `"issue": 1` and `"task_issues": {"1.1": 14, "1.2": 15}`.

## Task lifecycle

1. **Select.** Take the next `[ ]` task in `plan.md`; check its dependencies are done.
2. **Mark in progress.** Change `[ ]` to `[~]`. Set the task's issue (and the track's, on its first task) to **In progress**.
3. **Test first, where it fits.** For engine logic, write a failing test that pins the behaviour (e.g. a reader rule, a tiling case, a score ordering). Skip it for docs, config, experiment definitions and exploratory probes.
4. **Implement.** Make the test pass with the simplest change that does.
5. **Refactor.** Apply the style guides; keep `phono-core` I/O-free.
6. **Verify.** Run the quality gates below. For engine changes, compare `phono eval` before and after, and note the numbers.
7. **Record deviations.** If the work differs from the spec, say why in the track's `spec.md` or `plan.md`. If it changes a design decision or produces experiment results, update `docs/PLAN.md`. New follow-up work becomes a new issue, not a note.
8. **Commit the code** with the `Refs #<task-issue>` and `Track: <track-id>` footers (see below).
9. **Add a change file** if the task changes what the npm package ships: run `knope document-change` and commit the `.changeset/*.md` file it writes, with the code or on its own (see [Change files](#change-files)).
10. **Stop for verification.** Set the task's issue to **In review** and pause after **every task**. Wait for the user to check it before starting the next.
11. **Mark done.** Once the user has verified it: change `[~]` to `[x]` in `plan.md`, commit that separately (`chore(conductor): mark task X.Y complete`, with the `Refs #<task-issue>` and `Track: <track-id>` footers), and close the task's issue with a comment saying what was verified. If the user finds problems, the task goes back to In progress.

## Commits

[Conventional Commits](https://www.conventionalcommits.org/): `type(scope): summary`, imperative mood, lowercase summary, no trailing period, at most about 72 characters.

knope builds the npm package's changelog from these commits (`knope.toml`): every `feat` or `fix` commit, every `!` and every `BREAKING CHANGE:` footer in one of the package's scopes, or with no scope, becomes a line in it. So:

- **`feat` and `fix` are for changes a user would notice** in something the repo ships: the npm package, the web tool, the CLI or the data. Write the summary as that user would read it in a changelog. Internal steps toward such a change (a helper, a test, a refactor, a build or plan change) use `build`, `test`, `refactor`, `perf` or `chore`, even within a feature's track.
- **`feat`, `fix` and `!` always take a scope.** knope counts a commit with no scope towards every package.

**No AI attribution lines.** No `Co-Authored-By`, "Generated with", or similar trailers in commit messages or PR bodies.

| Type | Use for |
|---|---|
| `feat` | New behaviour a user would notice: a reader rule, a CLI command, a profile, a web feature |
| `fix` | A bug fix a user would notice |
| `perf` | Faster or smaller, same output |
| `refactor` | Restructuring, same output |
| `test` | Tests only |
| `exp` | Experiment definitions, results and their write-ups in PLAN.md |
| `docs` | README, PLAN.md, conductor docs |
| `build` | Cargo, uv, mise, data-build changes |
| `ci` | CI configuration |
| `style` | Formatting only |
| `chore` | Everything else, including plan status updates |

| Scope | Counts for the npm package (`knope.toml` `scopes`) |
|---|---|
| `core`, `reader`, `score`, `search`, `g2p`, `model`, `translit` | Yes: the engine, which the package ships compiled to wasm |
| `wasm` | Yes: the binding |
| `package` | Yes: `packages/phonocompressor` (`EngineClient`, its Worker, the package's build) |
| `builder`, `data` | No: the data ships as `phono-data` releases. A data-format change also gets a change file |
| `cli`, `harness`, `web`, `plan`, `conductor` | No |

`build` and `ci` commits may also be scoped by tool or workflow (`mise`, `knope`, `publish-npm`); none of those count.

Examples:

```
feat(reader): read trailing capital as a separate letter
exp: exp10 probe of deunicode/unidecode kana and Han differences
fix(translit): restore Hepburn shi/chi/tsu overrides
build(mise): add fmt and lint tasks
refactor(search): split tiling out of the beam search
```

Reference the issue in a footer: `Refs #15`. Don't use closing keywords (`Closes`, `Fixes`) in commit messages: a task's issue is closed only after the user verifies it, and a closing keyword fires as soon as the commit reaches `main`. If you open a PR, put `Closes #<n>` in the PR body for each issue it finishes. The board's "Pull request merged" workflow then moves them to Done.

Within a Conductor track, add the track id in a `Track:` footer, not in the summary, so it stays out of the changelog:

```
feat(wasm): expose compress() binding

Refs #15
Track: wasm-bundle
```

A breaking change to the data file format or the public engine API gets a `!` (e.g. `feat(data)!: …`) and a `BREAKING CHANGE:` footer. knope puts both the summary and the footer in the package's "Breaking changes", if the scope counts for the package.

### Change files

A change file (`.changeset/<name>.md`) is a changelog entry written by hand. knope adds it to the next release's changelog and deletes it. A task that changes what the npm package ships adds one with `knope document-change`. It asks for the change type and a one-line summary, which becomes the entry's heading; add a longer description below the heading if it helps. Written by hand, the file looks like this:

```markdown
---
phonocompressor: major
---

# Data format 4: mirror phono-data 4.x before upgrading

The engine reads only data format 4 …
```

| Type | Use for |
|---|---|
| `major` | A breaking change: an API change, or a new data format (`FORMAT_VERSION`), since the old `phono.bin` stops loading and users must mirror the new `phono-data` major first. Say so in the description |
| `minor` | New behaviour |
| `patch` | A fix |

Write it for a user of the package: what changed for them, not how. While the version is `0.x`, knope bumps `major` to the next minor (0.1.0 → 0.2.0), and `minor` and `patch` to the next patch.

The commits for the same task still use `feat` and `fix` where they fit, so the release PR's changelog can list a change twice. Tidy it when reviewing the release PR ([docs/RELEASES.md](../docs/RELEASES.md)).

## Code review

Optional; self-review is fine. Before committing, read your own diff with the style guides in mind. Use `/code-review` on larger engine or data-format changes when it would help.

## Quality gates

| Gate | Requirement | Command |
|---|---|---|
| Format | No diffs: rustfmt, ruff, Prettier in `web/` and the engine package | `mise run fmt:check` |
| Lint | Clippy with `-D warnings`; ruff clean; ESLint clean in `web/` and the engine package (warnings are errors) | `mise run lint` |
| Tests | All passing: `cargo test --workspace`, then the harness's pytest | `mise run test` |
| CLI end-to-end | All passing, with a data file built from this commit (the task builds it) | `mise run //crates/cli:e2e` |
| Data build | Still builds, if the builder or data format changed | `mise run data` |
| Engine output | `phono eval` checked before vs. after, on all library entries and the hand-picked 34; regressions explained | `mise run phono eval` |
| Prediction | `phono calibrate` checked, if the reader or scorer changed | `mise run phono calibrate` |
| wasm32 | `phono-core` and `phono-wasm` still build for wasm | `mise run //crates/wasm:check` |
| WASM parity | The binding still gives the CLI's guesses, if the core, `compress --json` or `crates/wasm` changed | `mise run //packages/phonocompressor:e2e` (parity in Node, and a smoke test in headless Chrome: `CHROME_BIN`, or `CHROME_CDP` for a running Chrome) |
| Engine package | Builds; its version equals the Cargo workspace's; the packed tarball has exactly the expected files and passes publint and attw. If the package, the binding or the core changed | `mise run //packages/phonocompressor:check` |
| Web check | svelte-check clean and `vite build` succeeds, if `web/`, the engine package, the binding or the core changed | `mise run //web:check` |
| Web in a browser | If the engine package's client or Worker, or `web/`'s UI, changed: the app works in a browser, and `?bench` on the built app gives the CLI's top guesses with start-up and search times in line with PLAN.md, Phase 3 | `mise run //web:preview`, then open `/?bench` |
| Licensing | No GPL code or data in anything shipped. Crates in the `.wasm` only under a license accepted in `crates/wasm/about.toml`; npm packages bundled into `web/dist` only under one in `ACCEPTED` (`web/vite/npm-notices.ts`). The engine package has no runtime dependencies; a new one must meet the same rule | `mise run //crates/wasm:notices` for the `.wasm`'s crates; `mise run //web:build` for the npm packages it bundles (both fail on a license not accepted); a manual check for other deps (including new dev dependencies and their trees) and data |

The wasm32 gate needs the `wasm32-unknown-unknown` target, which `mise install` adds (`targets` on `rust` in the root `mise.toml`). The wasm-bindgen CLI is pinned in `crates/wasm/mise.toml`; the first `//crates/wasm:*` task installs it, or `mise install --monorepo` does.

`phono eval` needs `sample/library.json` (`mise run //tools:fetch-library`; the URL comes from fnox, so a fresh worktree needs the main checkout's `fnox.toml`), and `calibrate` needs exported clips; both are gitignored and local. Compare `eval`'s summary for all entries and for the hand-picked 34. Re-fetching can add or change entries, so check the fetch's content hash before comparing runs. Over all 298 entries `eval` takes about 10 minutes (release build); `--subset tools/library-keys.tsv` scores only the 34, for a quick check while iterating. `//packages/phonocompressor:e2e` needs `phono.bin` (`mise run data`) and Chrome; `//crates/cli:e2e` builds it itself. If any is missing, say so rather than skipping silently.

In a fresh git worktree, run `git submodule update --init` before the gates: the core's tests read Phoible's feature table from `phoible/`.

To fix formatting: `mise run fmt`.

`mise run ci` runs format, lint, tests, the wasm32 check, the engine package's check and `web/`'s check in turn; GitHub Actions' `checks` job runs it on `main`. `mise run ci:affected` runs the same gates only in the projects changed since `origin/main` and the projects that depend on them; the pre-push hook and CI on pull requests run that. CI's `wasm` job also runs the data build, the CLI's end-to-end tests, the notices license gate, and parity and the smoke test on the packed npm package, on every PR. Engine output and prediction stay local, since they need gitignored files. Run `mise run hooks` once per clone to enable the hooks: pre-commit fixes and checks the staged files (rustfmt, ruff, and Prettier on `web/` and the engine package), pre-push runs `ci:affected`, which includes ESLint, `//packages/phonocompressor:check` and `//web:check` when those projects or what they depend on changed.

## Development commands

Run these from the repo root. Workspace tasks (`data`, `phono`, `fmt`, `fmt:check`, `lint`, `test`, `ci`, `ci:affected`, `hooks`) are in the root `mise.toml`; the harness, each crate, the engine package and the web tool have their own, in `tools/`, `crates/*/`, `packages/phonocompressor/` and `web/`, and their tasks are named by path. `mise tasks --all` lists every task. Inside a project directory, `mise run :<task>` runs that project's task, and root tasks need `//:` (e.g. `mise run //:phono`).

```sh
# Setup (clone with --recurse-submodules first)
mise install --monorepo                      # every project's tools, not just the root's
mise run data                                # build data/generated/phono.bin (~15 s; skipped when up to date)

# Use the engine
mise run phono compress 'bad dream'          # -n top, -m codepoint budget
mise run phono score '҈㌀s' 'hundred thousand apartments'
mise run phono read 'ꀠddꏒꀊm'

# Check
mise run hooks                               # once per clone: staged-file fixes on commit, ci:affected on push
mise run ci                                  # fmt:check, lint, test, wasm32 check, package and web checks (what CI runs on main)
mise run ci:affected                         # the same, in projects changed since origin/main (PRs, pre-push)
mise run phono eval
mise run //crates/cli:e2e                    # CLI end-to-end tests (builds phono.bin if it is out of date)
mise run //crates/wasm:check && mise run //packages/phonocompressor:e2e

# Browser binding
mise run //crates/wasm:build                 # target/wasm-pkg (.wasm, JS glue, .d.ts, notices)
mise run //crates/wasm:serve                 # test page at http://127.0.0.1:8000/ (/?bench times it)

# Engine package (packages/phonocompressor; builds the binding first)
mise run //packages/phonocompressor:build    # dist/: tsc output plus the binding and its notices
mise run //packages/phonocompressor:check    # build, version check, pack check (file list, publint, attw)
mise run //packages/phonocompressor:e2e      # parity (Node) and smoke test (Chrome) on the packed tarball; needs phono.bin

# Web tool (web/; builds the engine package first; dev and preview need phono.bin from `mise run data`)
mise run //web:dev                           # http://localhost:5173/ with hot reload
mise run //web:check                         # svelte-check, tsc for the Vite config, then vite build
mise run //web:preview                       # build, then serve web/dist at http://localhost:4173/ (/?bench)
mise run //web:lint                          # ESLint; //web:fmt and //web:fmt:check run Prettier

# Harness (free)
mise run //tools:fetch-library               # community library to sample/library.json (URL from fnox)
mise run //tools:credits
mise run //tools:synth <exp>                 # dry run: estimated cost
mise run //tools:transcribe <exp>
mise run //tools:report <exp>
mise run //tools:keep <exp>                  # copy its gitignored files to the main checkout

# Harness (spends credits: ask first)
mise run //tools:synth <exp> --spend
```

## Experiments

An experiment is its own task (or track), with an `expN: …` issue. It is done when:

1. `tools/experiments/expN.toml` exists with a `max_credits` cap.
2. The dry run's estimate has been shown to the user and they approved spending.
3. Clips are synthesized, transcribed and reported (`tools/results/expN.md`).
4. Its gitignored files are in the main checkout: `mise run //tools:keep expN`. Case files, exported answers, clips files and reports are written per worktree and are lost when it is deleted; they hold sample text, so they are never committed. The task finds the files `expN.toml` names, those under `data/generated/` with `expN` in their name, and the report. Name any others after the experiment, e.g. `mise run //tools:keep exp13 data/generated/clips-mv2.tsv`. It never overwrites a file that differs: it lists those and fails, for you to compare. Run it again if a file changes later.
5. PLAN.md has a dated write-up: setup, credits spent, results table, and what it decided.
6. The issue is closed with the headline numbers and a pointer to the PLAN.md section. Keep the audio and sample messages out of the issue.

## Workflow diagram

```
select task → mark [~], issue In progress → test (where it fits) → implement → refactor
    → quality gates → commit code (Refs #n, Track: id) → change file, if the package changed
    → issue In review → STOP: user verifies
    → mark [x] + commit plan → close issue (Done)
```
