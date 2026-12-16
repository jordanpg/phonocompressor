// Uses the package the way the README says to: EngineClient with a self-hosted phono.bin. No
// bundler config, so the smoke test shows what a consumer gets by default.
import { DATA_FORMAT, EngineClient } from "phonocompressor";

async function run() {
  const params = new URLSearchParams(location.search);
  const phrase = params.get("phrase") ?? "bad dream";
  const options = JSON.parse(params.get("options") ?? "{}");
  const engine = new EngineClient("./phono.bin");
  try {
    const startup = await engine.ready;
    const { guesses, ms } = await engine.request(phrase, options);
    return {
      version: startup.version,
      dataFormat: DATA_FORMAT,
      startup: startup.timings,
      guesses,
      ms,
    };
  } finally {
    engine.terminate();
  }
}

run()
  .then(
    (result) => (window.smokeResult = result),
    (e) => (window.smokeResult = { error: String(e instanceof Error ? e.message : e) }),
  )
  .finally(() => {
    document.querySelector("#out").textContent = JSON.stringify(window.smokeResult, null, 1);
  });
