# Releases

How phonocompressor's artifacts are tagged and released, and the contract a client relies on when it
downloads the data. Today the data and the npm package are released; CLI builds will follow under their own tags.

## Tags

Every release is made from a tag `<name>/v<semver>`:

| Artifact | Tag | Released by | Released to |
|---|---|---|---|
| Runtime data (`phono.bin`) | `phono-data/vX.Y.Z` | `.github/workflows/release-data.yml` | a GitHub Release |
| npm package `phonocompressor` | `phonocompressor/vX.Y.Z` | Knope Bot's release PR makes the tag; `.github/workflows/publish-npm.yml` publishes it | npm, with provenance ([below](#the-npm-package)) |
| CLI (later) | `phono-cli/vX.Y.Z` | not set up yet | a GitHub Release |

- `<name>` is the Cargo or npm package name where there is one. That is the form [dist](https://github.com/axodotdev/cargo-dist) reads as a release of one package in a workspace (`PACKAGE/VERSION`). `@` is not one of its forms. `phono-data` is not a package: it names the data.
- The artifacts release out of step. Retraining the G2P model or bumping `deunicode`, CMUdict or Phoible changes the data without new code, and most code changes need no new data. The data format number ties them: each engine build reads exactly one format (see [Versioning the data](#versioning-the-data)).
- The `.wasm` is code. It ships inside the npm package and with the web tool's deploy, never as a file on a GitHub Release.

Release tags are protected by repository rulesets:

- `refs/tags/phono-data/*`: ruleset **28262654** ("data release tags"). Only the repository admin can create, move or delete them.
- `refs/tags/phonocompressor/*`: ruleset **29769035** ("npm release tags"). Only the admin and Knope Bot (a GitHub App, which creates them when its release PR is merged) can.

A published tag is never moved. A mistake is fixed by releasing the next version.

## Versioning the data

`phono-data/vX.Y.Z`:

- **X (major)** is the data format, `FORMAT_VERSION` in `crates/core/src/data.rs` (`phono-build --format-version` prints it). It changes when the layout of `phono.bin` changes. An engine rejects a file of any other format, so a new major needs a new engine build. The release workflow fails if the tag's major isn't the format the tagged commit builds.
- **Y (minor)** is a content change: `phono.bin` differs from the previous release (a different `unpacked_sha256`). Examples: new overrides, a retrained model, a newer input.
- **Z (patch)** is a rebuild with the same `phono.bin`: only the notices or the manifest changed.

A new major starts at `X.0.0`. The first release was `phono-data/v2.0.0`. Data format 3 (a smaller G2P table layout, #3) started at `phono-data/v3.0.0` on 2026-11-29.

`phono.bin` is byte-reproducible: two builds from the same commit are identical (`mise run //crates/builder:repro` checks this), so its checksum identifies the data.

## Cutting a data release

1. Make sure `main` holds what you mean to release and CI is green. The release workflow builds from the tag alone and doesn't use data from any earlier build.
2. Build the release locally and compare its data with the latest release to pick the version:

   ```sh
   mise run //crates/builder:release-data 3.1.0 --out target/phono-data-next
   gh release download phono-data/v3.0.0 -p manifest.json -O - | jq -r '.files[0].unpacked_sha256'
   jq -r '.files[0].unpacked_sha256' target/phono-data-next/manifest.json
   ```

   - **Same checksum:** bump the patch, or don't release.
   - **Different checksum:** bump the minor.
   - **A new format:** start the next major at `.0.0`.

   `release-data` refuses a dirty tree and a major that isn't the current format.
3. Tag the commit on `main` and push the tag on its own. GitHub starts no workflow when more than three tags are pushed at once.

   ```sh
   git tag -a phono-data/v3.1.0 -m "phono-data 3.1.0"
   git push origin phono-data/v3.1.0
   ```

4. Watch the run (`gh run watch`). The `build` job:
   - checks out the tag with its submodules;
   - runs `//crates/builder:repro`, which builds twice and fails if the builds differ;
   - runs `//crates/builder:release-data <version>`;
   - checks `SHA256SUMS`.

   The `publish` job runs no repository code. It downloads the build's files and checks:
   - the checksums;
   - that the manifest's version matches the tag;
   - that `source.commit` is the tagged commit and the tree was clean.

   Then it creates the release, with release notes listing the inputs. The release isn't marked Latest: Latest is kept for the npm package, whose release PR depends on it ([below](#the-latest-release)).
5. If the run fails before publishing, fix `main`, delete the tag (`git push origin :refs/tags/phono-data/v3.1.0`; only the admin can) and tag again. Once a release is published, leave it: release the next version instead.

**Dry runs** build the same files and upload them as a workflow artifact, without creating a release:
- automatically on pull requests that touch the workflow, `crates/builder/`, `crates/core/`, `crates/wasm/notices.mjs`, `Cargo.lock` or the submodules;
- by hand with `gh workflow run release-data.yml --ref <branch>`, which needs the workflow on `main`.

A pull request's run builds GitHub's merge commit, so its `source.commit` is that commit.

## Release contents

| File | What it is |
|---|---|
| `phono.bin.gz` | `phono.bin` gzipped at level 9, with no file name and a zero timestamp |
| `manifest.json` | the version, the format, where the data came from, and every file's size and SHA-256 |
| `third-party-notices.html` | the data's notices: the Phoible citation and CC BY 4.0, and the CMUdict and `deunicode` licenses |
| `SHA256SUMS` | checksums of the other three files, for `sha256sum -c` |

`phono.bin` holds:
- the Phoible feature table;
- the CMUdict lexicon;
- the transliteration table (`deunicode` plus the exp10 overrides);
- the G2P model trained on CMUdict.

Anyone redistributing the data must ship `third-party-notices.html` with it.

To check a release by hand:

```sh
gh release download phono-data/v3.0.0 --repo jordanpg/phonocompressor --dir phono-data
cd phono-data && sha256sum -c SHA256SUMS
gunzip -k phono.bin.gz && sha256sum phono.bin   # equals files[0].unpacked_sha256
```

To reproduce one, check out the tag (with submodules) and run `mise run //crates/builder:release-data X.Y.Z`. Its `phono.bin` has the same SHA-256. The `.gz` bytes match too unless zlib's output changed.

## Manifest schema

`manifest.json`, schema 1. This one is from the dry run on PR #68, so `source.commit` is that PR's merge commit:

```json
{
  "schema": 1,
  "name": "phono-data",
  "version": "2.0.0",
  "format": 2,
  "source": {
    "repository": "https://github.com/jordanpg/phonocompressor",
    "commit": "959a30f511ca8b68c7305148fbf5429b0fbe9187",
    "dirty": false
  },
  "inputs": {
    "deunicode": {
      "version": "1.6.2"
    },
    "cmudict": {
      "repository": "https://github.com/cmusphinx/cmudict",
      "commit": "74790861f652b15e4ac49015a90074ad62a27690"
    },
    "phoible": {
      "repository": "https://github.com/phoible/dev",
      "commit": "5f82b9c3fbb0b5c630de20e254c5fdad645e3e56"
    }
  },
  "files": [
    {
      "name": "phono.bin.gz",
      "size": 7238096,
      "sha256": "b16cc688c346c467b9f5a66c782148598f3c60f7a07d817fb89eca4a2147a907",
      "unpacked_name": "phono.bin",
      "unpacked_size": 12642247,
      "unpacked_sha256": "292d99dccfd89d220d2c15576bac0f18eed57cea9452e4810c2bdaecbf536d69"
    },
    {
      "name": "third-party-notices.html",
      "size": 6265,
      "sha256": "297091210f41b501407dd82041b334af41c6113b7a3f7fbf56c2b432f5dc7efe"
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `schema` | Version of this layout. It is bumped only when a field changes meaning or is removed. Added fields don't bump it, so readers ignore fields they don't know. |
| `name` | Always `phono-data`. |
| `version` | `X.Y.Z`, the tag without `phono-data/v`. |
| `format` | The data format, equal to `X`. An engine loads the file only if this equals its `FORMAT_VERSION`. |
| `source.repository`, `source.commit` | Where the files were built from. For a release, the commit is the tagged commit. |
| `source.dirty` | Whether the tree had uncommitted changes. Always `false` in a release; `true` only in a local `--allow-dirty` build. |
| `inputs` | What the data was built from: the `deunicode` crate version, and the CMUdict and Phoible submodule commits. |
| `files[]` | One entry per file except `manifest.json` and `SHA256SUMS`: `name`, `size` in bytes and `sha256` (lowercase hex). |
| `files[].unpacked_*` | For a compressed file: the name, size and SHA-256 of its contents once unpacked. |

Clients find the data by name (`unpacked_name == "phono.bin"`), not by position in `files`.

## Using a release from the web

This is the contract for the web tool ([#1](https://github.com/jordanpg/phonocompressor/issues/1)) and any other browser client.

**Mirror the files; don't fetch them from GitHub.** Browsers can't read GitHub Release assets:
- neither the `github.com/.../releases/download/...` URL nor the `release-assets.githubusercontent.com` host it redirects to sends `Access-Control-Allow-Origin`;
- assets come as `application/octet-stream`;
- the unauthenticated API allows 60 requests an hour per IP.

So the site's deploy does the fetching:
1. Pick the newest `phono-data` release whose major equals the format of the `.wasm` it deploys. The npm package exports it as `DATA_FORMAT`, and the binding's `version()` reports it, e.g. `0.1.0 (data v3)`.
2. Download that release and check it with `sha256sum -c SHA256SUMS`.
3. Serve it from the site's own origin, for example:

   ```
   data/manifest.json                 the mirrored release's manifest (fetched by clients, not cached)
   data/2.0.0/phono.bin.gz            the release files, under their version (cacheable forever)
   data/2.0.0/third-party-notices.html
   ```

   Serve `phono.bin.gz` as a plain file. If the server adds `Content-Encoding: gzip`, the browser unpacks it before the client's own `DecompressionStream` does. Link the notices page from the tool.

Since the deploy only mirrors data that its `.wasm` reads, `data/manifest.json` always has the format the deployed engine expects.

**The client:**

1. **Fetch the manifest.** On start, fetch `data/manifest.json` without the HTTP cache. Load the copy kept in browser storage (`phono.bin` and its manifest), if there is one. If the manifest can't be fetched, use the stored copy, provided its format is the engine's.
2. **Decide whether to download:**

   | Stored copy | Action |
   |---|---|
   | None, or a different `format` from the served manifest | Download now, without asking. The stored file can't be loaded anyway. |
   | Same format, same `unpacked_sha256` | Keep it. Store the new manifest if the version changed (a patch release). |
   | Same format, newer `version`, different `unpacked_sha256` | Keep using the stored copy and offer the update. Download only when the user accepts. |
   | Same format, version not newer | Keep it. |

   "Newer" compares `X.Y.Z` numerically.
3. **Download and verify.**
   - Fetch `data/<version>/phono.bin.gz` and unpack it with `DecompressionStream('gzip')`.
   - Check the size against `unpacked_size` and the SHA-256 (`crypto.subtle.digest`) against `unpacked_sha256`. Reject the file on any mismatch.
   - Only then replace the stored copy with the new bytes and their manifest.
   - `new Engine(bytes)` also rejects a file whose format isn't its own, which guards against a bad mirror.

The client checks the unpacked file rather than the `.gz`. Its checksum depends only on the data, not on the compressor.

## The npm package

`phonocompressor` on npm is the engine for web pages: the binding's `.wasm` and glue, `EngineClient` and its Worker, and the crates' `third-party-notices.html` (`packages/phonocompressor`; its README is the user documentation). It doesn't contain `phono.bin`: a site mirrors a `phono-data` release as above, picking the major that equals the package's `DATA_FORMAT`.

**Versions.** The package's version is the Cargo workspace version (`[workspace.package]` in `Cargo.toml`), since it ships the crates' build: `mise run //packages/phonocompressor:version` fails if `package.json` differs, and `:check` runs that. A release is tagged `phonocompressor/v<that version>`. [knope](https://knope.tech) bumps them together (`knope.toml`): the workspace `Cargo.toml`, `package.json` and the four crates' entries in `Cargo.lock`. It also writes [`packages/phonocompressor/CHANGELOG.md`](../packages/phonocompressor/CHANGELOG.md). When `DATA_FORMAT` changes, users must mirror a new `phono-data` major before upgrading, since the old `phono.bin` stops loading; the change file for it says so.

The CLI (`phono-cli`) shares the workspace version, so its crate version moves with the npm package's. It isn't released yet.

**The workflow** (`.github/workflows/publish-npm.yml`):

- The `build` job checks out the tag with its submodules, fails unless the tag is `phonocompressor/v<package.json's version>`, and runs `mise run //packages/phonocompressor:check` from a clean checkout (no Rust cache on a tag): the binding with the notices license gate, the package build, the version check, and the pack check (file list, publint, attw). It packs the tarball, writes `SHA256SUMS`, runs `npm publish --dry-run` and uploads both as a workflow artifact.
- The `publish` job runs only on a pushed tag. It alone has `id-token: write`, and it checks out no repository code: it downloads the artifact, checks `SHA256SUMS` and runs `npm publish --provenance --access public` with the npm CLI (aube 2.12 documents `--provenance` but not npm trusted publishing). npm authenticates the job by OIDC as the package's trusted publisher, so there is no npm token in the repository.

**Dry runs** run the `build` job only, without publishing. While `package.json`'s version is already on npm, they skip `npm publish --dry-run`, which refuses a published version (on a tag that is an error):
- automatically on pull requests that change the workflow;
- by hand with `gh workflow run publish-npm.yml --ref <branch>`, which needs the workflow on `main`.

CI's `wasm` job already runs parity and the browser smoke test on the packed tarball on every pull request (`//packages/phonocompressor:e2e`), so `main` being green covers what the release workflow doesn't rerun.

### Who can publish

- **The tag:** Knope Bot creates it when its release PR is merged, so anyone who can merge to `main` can release. Ruleset 29769035 lets only the bot and the repository admin create, move or delete `phonocompressor/*` tags (see [Tags](#tags)).
- **npm:** the package's trusted publisher is GitHub Actions, repository `jordanpg/phonocompressor`, workflow `publish-npm.yml`, with `npm publish` allowed. Its publishing access is "Require two-factor authentication and disallow tokens". So releases come from this workflow, with provenance, or from a maintainer with 2FA. To change the trusted publisher, delete it and add a new one, since npm can't edit one. A new trusted publisher expires unless it publishes within 2 days, so add it just before merging the release PR, and allow `npm publish` (since September 2026 new ones allow only `npm stage publish` by default). The one added on 2026-12-16 was never used, so set it up again before the first release through the bot.

The first version, 0.1.0, was published by hand from a locally checked tarball ([#125](https://github.com/jordanpg/phonocompressor/issues/125)), because npm can't trust a publisher for a package that doesn't exist yet. It has no provenance attestation. Its tag, `phonocompressor/v0.1.0`, was added afterwards on fa61e71, the commit whose package files it was packed from, so knope's changelog starts after it. It also has a GitHub Release, added on 2026-12-17. Releases from 0.1.1 on come from the workflow.

### Change files and the changelog

knope builds each release's changelog from two sources since the last `phonocompressor/v*` tag:

- **Change files** in `.changeset/`, written for the package's users. Add one with `knope document-change` in any pull request that changes what the package ships. Its type is `major` (a breaking change, including a new `DATA_FORMAT`), `minor` (new behaviour) or `patch` (a fix). knope deletes it at the release.
- **Conventional commits** in the package's scopes (`scopes` in `knope.toml`): every `feat`, `fix`, `!` and `BREAKING CHANGE:` footer. Commits with no scope count too.

`conductor/workflow.md` (Commits) has the rules: which scopes count, and when to use `feat` and `fix`. A change can appear twice, once from its commit and once from its change file; tidy that in the release PR (below).

While the version is `0.x`, knope reads it as `0.<major>.<minor>`: a breaking change bumps 0.1.x to 0.2.0, and a feature or a fix bumps the last number.

Knope Bot also adds a "Require changes to be documented" check to each ready pull request, which passes when the PR has a change file or a conventional commit. It isn't required. The `no changelog` label skips it. The repository allows only merge commits (squash and rebase merging are off), so the bot judges a PR by its commits, not its title: with squash allowed, it also wants a conventional-commit title.

### Cutting an npm release

[Knope Bot](https://knope.tech/reference/knope-bot-github-app/features/) keeps a pull request from the branch `knope/release` ("Release packages") open whenever there is something to release. It holds the next version in every versioned file and the new changelog entry, and its body previews the release notes. The bot rebuilds it, as one force-pushed commit, each time `main` changes. CI runs on it like on any pull request.

1. **Review the release PR:** the version, the changelog entry and the file bumps.
2. **Tidy the changelog, last thing before merging:** remove duplicates and fix wording in `packages/phonocompressor/CHANGELOG.md`, in a commit on `knope/release`. Do it after the last change to `main`: the bot's next rebuild drops edits made before it.
3. **For the first release through the bot:** set up the npm trusted publisher again (see [Who can publish](#who-can-publish)), and merge within 2 days.
4. **Merge it** once CI passes. The bot creates the tag `phonocompressor/vX.Y.Z` on the merge commit and a GitHub Release, and the tag push starts `publish-npm.yml`.
5. **Fix the Release's notes if you tidied the changelog:** the bot writes them from the change files and commits, not from the edited changelog (`gh release edit phonocompressor/vX.Y.Z --notes-file <file>`).
6. **Watch the run** (`gh run watch`), then check that the [npm page](https://www.npmjs.com/package/phonocompressor) shows the version with its provenance badge.

If the run fails:

- **A flaky step:** rerun it (`gh run rerun <id> --failed`). It builds from the same tag.
- **Anything else:** the tag stays; don't move or delete it. Fix `main` and add a `patch` change file, so the bot proposes the next version. Edit the failed version's GitHub Release to say it was never published to npm.
- **The tag isn't the version in the files** (the build fails at "tag … doesn't match package.json's version"): that tag can never publish. The admin deletes it and its GitHub Release, then releases the files' version by hand (below). This happened once: the bot tagged 0.1.2 for a release PR that held 0.1.1, after the Latest release was changed while the PR was open.

npm never accepts the same version twice, even after an unpublish. So once `publish` has succeeded, a mistake is fixed by releasing the next version and running `npm deprecate` on the bad one.

**Without the bot,** the admin can release by hand: run `knope prepare-release` on a branch, merge it through a pull request, then tag the merge commit and push the tag on its own. Once it is published, create its GitHub Release, marked Latest, so the bot's next release PR starts after it:

```sh
git tag -a phonocompressor/v0.1.1 -m "phonocompressor 0.1.1"
git push origin phonocompressor/v0.1.1
# after publish-npm has published it:
gh release create phonocompressor/v0.1.1 --verify-tag --latest \
  --title "phonocompressor 0.1.1 (2026-12-17)" --notes-file <notes>
```

### The Latest release

Knope Bot takes the repository's **Latest** GitHub Release as the previous release, not the newest `phonocompressor/v*` tag (seen 2026-12-17, [#137](https://github.com/jordanpg/phonocompressor/issues/137); its docs don't say). While `phono-data/v3.0.0` was Latest, its first release PR listed every package commit since that data release, including ones already in 0.1.0. The knope CLI uses the tag and wasn't affected. So:

- The npm package's releases are Latest. The bot marks its own releases Latest; a hand-made release needs `--latest`.
- `release-data.yml` creates `phono-data` releases with `--latest=false`. A data release made Latest would make the bot's next changelog start at the data tag.
- Don't change which release is Latest while a release PR is open. The bot works the release out again when it is merged.

