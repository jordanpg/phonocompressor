# Changelog

Changes to the `phonocompressor` npm package. Its version is the Cargo workspace's. knope writes this
file from change files and conventional commits when a release is prepared (docs/RELEASES.md).

## 0.1.3 (2026-12-30)

### Features

- respell f as ph, y as ee and ck as k
- spell numbers and symbols as words
- finish the Flash v2 and Turbo v2 profile
- search conjoining jamo by default on Flash and Turbo

#### Flash v2 and Turbo v2

`model` now takes `eleven_flash_v2` and `eleven_turbo_v2`, ElevenLabs' English-only models. Where they differ from Flash v2.5, the search follows them: they read Devanagari and Cyrillic by transliteration and say every digit glued to letters. They don't say `@` between other scripts, so the search spells "at" instead.

#### Long messages fit by default

`hangul-jamo` is now among the default scripts on Flash and Turbo, v2 and v2.5, because long messages in 6 graphemes are heard far better with it. Shorter ones sound the same, but most answers change. A search takes somewhat longer. To keep the old set, name the scripts without it in `allowedScripts`.

#### Numbers are spelled out

The search can now spell a number as its words: `17 cats` can come out as "seventeen cats", where it used to need a character for the whole number or a sound-alike. This also covers digits inside a word (`mp3`, `gr8`) and the symbols the model reads aloud (`100%`, `5 @ 6`). Flash and Turbo, v2 and v2.5, read a four-digit number in pairs (`1984` as "nineteen eighty four", `1500` as "fifteen hundred"), so it is spelled that way for them. Messages without digits or those symbols keep their answers.

#### More ways to spell a message

The search can now write `f` as `ph`, `y` as `ee` and `ck` as `k` where that fits better, and may change more letters in messages of 45 letters or more. Some answers sound closer; most stay the same.

### Fixes

- find the best spellings of long messages
- split long runs as ElevenLabs does
- keep answers that differ in a capital the model says

#### A shorter answer no longer hides a better one

Some characters are read as a capital letter, and one at the end of a word is said as the letter's name. The search took such an answer for the same as the plain one and kept only the shorter, so the better answer could be missing.

#### Better answers for long messages, and a faster search

Counting graphemes, the search now finds the cheapest way to write each spelling of your text, where it used to try a limited number. Long messages gain the most, above all with `hangul-jamo` among the scripts: phrases of about 60 letters now fit 6 graphemes. Some answers change in codepoint mode too. A search also takes less time and less memory.

#### Long messages are read as ElevenLabs splits them

Flash v2.5 and Turbo v2.5 cut any run of more than 31 characters without a space, after transliteration: at a punctuation mark if there is one, otherwise even inside a word. The predicted reading now shows that cut, and answers are ranked with it.

#### Symbols in the phrase are never dropped

`@`, `&`, `+` and `%` in the phrase now always count as the words they stand for. On `eleven_multilingual_v2`, which doesn't say `@`, a phrase like `me @ you` used to be compressed as "me you"; now the search spells the "at".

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
