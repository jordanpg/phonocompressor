---
phonocompressor: patch
---

# Symbols in the phrase are never dropped

`@`, `&`, `+` and `%` in the phrase now always count as the words they stand for. On `eleven_multilingual_v2`, which doesn't say `@`, a phrase like `me @ you` used to be compressed as "me you"; now the search spells the "at".
