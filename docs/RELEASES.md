# Releases

How phonocompressor's artifacts are tagged and released, and the contract a client relies on when it
downloads the data. Today the data and the npm package are released; CLI builds will follow under their own tags.

## Tags

Every release is made from a tag `<name>/v<semver>`:

| Artifact | Tag | Released by | Released to |
|---|---|---|---|
| Runtime data (`phono.bin`) | `phono-data/vX.Y.Z` | `.github/workflows/release-data.yml` | a GitHub Release |
| npm package `phonocompressor` | `phonocompressor/vX.Y.Z` | `.github/workflows/publish-npm.yml` | npm, with provenance ([below](#the-npm-package)) |
| CLI (later) | `phono-cli/vX.Y.Z` | not set up yet | a GitHub Release |

- `<name>` is the Cargo or npm package name where there is one. That is the form [dist](https://github.com/axodotdev/cargo-dist) reads as a release of one package in a workspace (`PACKAGE/VERSION`). `@` is not one of its forms. `phono-data` is not a package: it names the data.
- The artifacts release out of step. Retraining the G2P model or bumping `deunicode`, CMUdict or Phoible changes the data without new code, and most code changes need no new data. The data format number ties them: each engine build reads exactly one format (see [Versioning the data](#versioning-the-data)).
- The `.wasm` is code. It ships inside the npm package and with the web tool's deploy, never as a file on a GitHub Release.

Tags matching `refs/tags/phono-data/*` and `refs/tags/phonocompressor/*` are protected by repository ruleset **28262654** ("release tags"): only the repository admin can create, move or delete them. A published tag is never moved. A mistake is fixed by releasing the next version.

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

   Then it creates the release, with release notes listing the inputs.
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

**Versions.** The package's version is the Cargo workspace version (`[workspace.package]` in `Cargo.toml`), since it ships the crates' build: `mise run //packages/phonocompressor:version` fails if `package.json` differs, and `:check` runs that. A release is tagged `phonocompressor/v<that version>`. When `DATA_FORMAT` changes, users must mirror a new `phono-data` major before upgrading, since the old `phono.bin` stops loading; say so in the release notes.

**The workflow** (`.github/workflows/publish-npm.yml`):

- The `build` job checks out the tag with its submodules, fails unless the tag is `phonocompressor/v<package.json's version>`, and runs `mise run //packages/phonocompressor:check` from a clean checkout (no Rust cache on a tag): the binding with the notices license gate, the package build, the version check, and the pack check (file list, publint, attw). It packs the tarball, writes `SHA256SUMS`, runs `npm publish --dry-run` and uploads both as a workflow artifact.
- The `publish` job runs only on a pushed tag. It alone has `id-token: write`, and it checks out no repository code: it downloads the artifact, checks `SHA256SUMS` and runs `npm publish --provenance --access public` with the npm CLI (aube 2.12 documents `--provenance` but not npm trusted publishing). npm authenticates the job by OIDC as the package's trusted publisher, so there is no npm token in the repository.

**Dry runs** run the `build` job only, without publishing. While `package.json`'s version is already on npm, they skip `npm publish --dry-run`, which refuses a published version (on a tag that is an error):
- automatically on pull requests that change the workflow;
- by hand with `gh workflow run publish-npm.yml --ref <branch>`, which needs the workflow on `main`.

CI's `wasm` job already runs parity and the browser smoke test on the packed tarball on every pull request (`//packages/phonocompressor:e2e`), so `main` being green covers what the release workflow doesn't rerun.

### Who can publish

- **The tag:** ruleset 28262654 lets only the repository admin create, move or delete `phonocompressor/*` tags (see [Tags](#tags)).
- **npm:** the package's trusted publisher is GitHub Actions, repository `jordanpg/phonocompressor`, workflow `publish-npm.yml`, with `npm publish` allowed. Its publishing access is "Require two-factor authentication and disallow tokens". So releases come from this workflow, with provenance, or from a maintainer with 2FA. To change the trusted publisher, delete it and add a new one, since npm can't edit one. A new trusted publisher expires unless it publishes within 2 days, so add it just before pushing a tag, and allow `npm publish` (since September 2026 new ones allow only `npm stage publish` by default).

The first version, 0.1.0, was published by hand from a locally checked tarball ([#125](https://github.com/jordanpg/phonocompressor/issues/125)), because npm can't trust a publisher for a package that doesn't exist yet. It has no provenance attestation. Releases from 0.1.1 on come from the workflow.

### Cutting an npm release

1. Bump `[workspace.package].version` in `Cargo.toml` and `packages/phonocompressor/package.json` together (`mise run //packages/phonocompressor:version` checks they match) and merge to `main`. Wait for `main`'s CI to pass: its `wasm` job runs `//packages/phonocompressor:e2e` on the packed tarball, which the release workflow doesn't rerun.
2. Tag the commit on `main` and push the tag on its own:

   ```sh
   git tag -a phonocompressor/v0.1.1 -m "phonocompressor 0.1.1"
   git push origin phonocompressor/v0.1.1
   ```

3. Watch the run (`gh run watch`), then check that the [npm page](https://www.npmjs.com/package/phonocompressor) shows the version with its provenance badge.
4. If `build` fails, fix `main`, delete the tag (`git push origin :refs/tags/phonocompressor/v0.1.1`; only the admin can) and tag again. npm never accepts the same version twice, even after an unpublish. So once `publish` has succeeded, a mistake is fixed by releasing the next version and running `npm deprecate` on the bad one.
