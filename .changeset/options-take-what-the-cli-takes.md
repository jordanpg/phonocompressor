---
phonocompressor: minor
---

# `budget`, `maxCodepoints` and `topN` take any whole number

They take what `phono compress`'s flags take: any whole number, 0 or more. They were limited to 1–30, 1–500 and 1–50. A fraction, a negative number, `NaN` or `Infinity` is still an error.
