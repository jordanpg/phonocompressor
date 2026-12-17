# Changelog

Changes to the `phonocompressor` npm package. Its version is the Cargo workspace's. knope writes this
file from change files and conventional commits when a release is prepared (docs/RELEASES.md).

## 0.1.1 (2026-12-17)

### Features

- add a switch to search without space codepoints
- add a grapheme count mode and a codepoint cap (grapheme-count_20261212)
- add combining latin scripts and joining chunk versions (grapheme-count_20261212)
- make generation join-aware (grapheme-count_20261212)
- join conjoining jamo by type (grapheme-count_20261212)
- set combining letter and jamo readings from exp22 (grapheme-count_20261212)
- count the budget in graphemes by default (grapheme-count_20261212)

## 0.1.0 (2026-12-16)

The first release: the engine for web pages, with `EngineClient` and its Worker, the raw binding
(`phonocompressor/binding`) and `DATA_FORMAT` 3. It reads `phono-data` 3.x.
