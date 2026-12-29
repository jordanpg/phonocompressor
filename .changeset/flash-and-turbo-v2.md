---
phonocompressor: minor
---

# Flash v2 and Turbo v2

`model` now takes `eleven_flash_v2` and `eleven_turbo_v2`, ElevenLabs' English-only models. Where they differ from Flash v2.5, the search follows them: they read Devanagari and Cyrillic by transliteration, say every digit glued to letters, and read four-digit numbers in pairs (`1984` as "nineteen eighty four", `1500` as "fifteen hundred"). They don't say `@` between other scripts, so the search spells "at" instead.
