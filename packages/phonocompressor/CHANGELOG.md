# Changelog

Changes to the `phonocompressor` npm package. Its version is the Cargo workspace's. knope writes this
file from change files and conventional commits when a release is prepared (docs/RELEASES.md).

## 0.1.2 (2026-12-17)

### Features

#### `budget`, `maxCodepoints` and `topN` take any whole number

They take what `phono compress`'s flags take: any whole number, 0 or more. They were limited to 1–30, 1–500 and 1–50. A fraction, a negative number, `NaN` or `Infinity` is still an error.

### Fixes

- Keep the spelled tiler's bound from overflowing on a huge budget

## 0.1.1 (2026-12-17)

No changes from 0.1.0. The first version published by CI, with a provenance attestation.

## 0.1.0 (2026-12-16)

The first release: the engine for web pages, with `EngineClient` and its Worker, the raw binding
(`phonocompressor/binding`) and `DATA_FORMAT` 3. It reads `phono-data` 3.x.
