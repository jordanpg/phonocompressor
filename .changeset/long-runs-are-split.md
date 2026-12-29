---
phonocompressor: patch
---

# Long messages are read as ElevenLabs splits them

Flash v2.5 and Turbo v2.5 cut any run of more than 31 characters without a space, after transliteration: at a punctuation mark if there is one, otherwise even inside a word. The predicted reading now shows that cut, and answers are ranked with it.
