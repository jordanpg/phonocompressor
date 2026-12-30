# phonocompressor

The [phonocompressor](https://github.com/jordanpg/phonocompressor) engine for web pages. It turns an English phrase into a very short string of Unicode characters that ElevenLabs text-to-speech reads as the phrase: "hundred thousand apartments" becomes `҈㌀s`. The budget is configurable (default 6, spaces included) and is counted in graphemes, as a live chat's character counter counts them, or in codepoints.

The engine is Rust compiled to WebAssembly. `EngineClient` runs it in a module Web Worker, so a search, which takes seconds, never blocks the page. Results are guesses: the TTS doesn't read a string the same way every time, so you get the top few, ranked by predicted fidelity.

Five ElevenLabs models are calibrated; others are rejected:

- `eleven_flash_v2_5` (the default) and `eleven_turbo_v2_5`, which read alike;
- `eleven_flash_v2` and `eleven_turbo_v2`, the English-only models, which also read alike;
- `eleven_multilingual_v2`.

## Install

```sh
npm install phonocompressor
```

The package is ESM only and has no runtime dependencies. It needs a browser with module Workers and WebAssembly, and a bundler that resolves `new URL("./file", import.meta.url)` (see [Bundlers](#bundlers)).

## Use

```ts
import { EngineClient } from "phonocompressor";

// The data file is yours to host (see below). A relative URL resolves against the page.
const engine = new EngineClient("/phono.bin");

const startup = await engine.ready; // rejects if the .wasm or the data file can't load
console.log(`engine ${startup.version} ready in ${Math.round(startup.timings.totalMs)} ms`);

const { guesses, ms } = await engine.request("bad dream", { topN: 5 });
for (const g of guesses) {
  console.log(g.text, g.latin, g.score.toFixed(3), g.closeEnough);
}

engine.terminate(); // stops the Worker; later requests reject
```

`request(phrase, options)` rejects with the engine's message when the phrase or an option is invalid. Every option is optional, and the numbers take any whole number, 0 or more, as the CLI does:

| Option           | Default               | Meaning                                                                         |
| ---------------- | --------------------- | ------------------------------------------------------------------------------- |
| `model`          | `"eleven_flash_v2_5"` | ElevenLabs model id                                                             |
| `budget`         | `6`                   | Length limit in `count`'s unit, spaces included                                 |
| `count`          | `"graphemes"`         | `"graphemes"`, as a chat's counter counts (`Intl.Segmenter`), or `"codepoints"` |
| `maxCodepoints`  | `500`                 | A codepoint cap that holds in either unit                                       |
| `topN`           | `10`                  | How many guesses to return at most                                              |
| `allowedScripts` | the model's           | Scripts the search may use, by name (`latin`, `hangul`, `yi`, …)                |

Each `Guess` has:

| Field                     | Meaning                                                                                                                                                      |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `text`                    | The string to send to the TTS                                                                                                                                |
| `latin`                   | Its transliteration, which the TTS reads as English                                                                                                          |
| `phones`                  | The predicted reading in ARPAbet, word by word (`B AE1 D \| D R IY1 M`)                                                                                      |
| `score`                   | Predicted fidelity to the phrase, 0–1; guesses are ranked by it                                                                                              |
| `closeEnough`             | `score` reaches the model's cut, measured on recorded clips (0.90 on Flash and Turbo). If no guess is close enough, tell the user that no result scores well |
| `graphemes`, `codepoints` | Its length in each unit                                                                                                                                      |

`ready` resolves to a `Startup` with the engine's version, start-up timings (fetch, compile, decode) and download sizes. A first search takes roughly 3–10 seconds for a phrase of 8–24 letters, and longer for a sentence or on a busy machine. Searching the same phrase again is faster, since the engine caches its pronunciation guesses.

## Host the data file

The engine reads a data file, `phono.bin` (5.8 MB, 3.0 MB gzipped). It isn't in this package. Take it from a [`phono-data` release](https://github.com/jordanpg/phonocompressor/releases) and serve it from your own site: GitHub Releases send no CORS headers, so a page can't fetch it from there.

Use the newest release whose major version equals `DATA_FORMAT`:

```ts
import { DATA_FORMAT } from "phonocompressor"; // 3 in this version: use phono-data/v3.x.y
```

The engine rejects a data file of any other format, and `ready` rejects with the reason. With the GitHub CLI, for format 3:

```sh
tag="$(gh release list --repo jordanpg/phonocompressor --limit 100 --json tagName --jq '.[].tagName' \
  | grep -E '^phono-data/v3\.[0-9]+\.[0-9]+$' | sort -V | tail -n 1)"
gh release download "$tag" --repo jordanpg/phonocompressor --dir phono-data
(cd phono-data && sha256sum -c SHA256SUMS)
gunzip -c phono-data/phono.bin.gz > public/phono.bin
```

Serve it compressed (gzip or Brotli) to keep the download near 3 MB. The release's `third-party-notices.html` covers the data (Phoible, CMUdict, `deunicode`). If you redistribute `phono.bin`, ship that file with it.

## Bundlers

The client starts its Worker with `new Worker(new URL("./worker.js", import.meta.url), { type: "module" })`, and the Worker fetches `new URL("./phono_wasm_bg.wasm", import.meta.url)`. A bundler that understands these forms emits the Worker and the `.wasm` as separate files and rewrites the URLs.

Tested with Vite 8.4, installed from the packed tarball with npm into an app with no Vite config: both `vite build` and the dev server work, and the dev server's pre-bundling of the package needs no `optimizeDeps` setting.

## The raw binding

`phonocompressor/binding` exports the wasm-bindgen binding itself (`Engine`, `initSync`, `version` and the same types) for Node or for a host that loads the files its own way. It runs on the calling thread, so in a browser use `EngineClient` instead. In Node 20 or later:

```js
import { readFile } from "node:fs/promises";
import { Engine, initSync, version } from "phonocompressor/binding";

const wasm = new URL("./phono_wasm_bg.wasm", import.meta.resolve("phonocompressor/binding"));
initSync({ module: await readFile(wasm) });

const engine = new Engine(await readFile("phono.bin"));
console.log(version()); // "0.1.0 (data v3)": the engine's version and the data format it reads
console.log(engine.compress("bad dream", { topN: 3 }));
```

`compress` throws an `Error` saying what to change when the phrase or an option is invalid.

## Versions

The package's version is the engine's (the Rust crates' version in the repository). `DATA_FORMAT` is the data format the engine reads. It changes only when the layout of `phono.bin` changes, and a new format means a new major version of `phono-data`.

## License

Apache-2.0 (`LICENSE`). The `.wasm` contains Rust crates under their own licenses. `dist/third-party-notices.html`, also exported as `phonocompressor/third-party-notices.html`, has their notices and the data file's. Ship it with any build that includes the `.wasm`.
