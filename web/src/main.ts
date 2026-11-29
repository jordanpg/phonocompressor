import { mount } from "svelte";
import App from "./App.svelte";
import { EngineClient } from "./lib/engine/client";

const target = document.getElementById("app");
if (!target) throw new Error("index.html has no #app element");

export default mount(App, { target });

// Placeholder until the UI (task 3.1): start the engine and log one search.
const engine = new EngineClient("phono.bin");
engine.ready
  .then((startup) => {
    console.info("engine ready", JSON.stringify(startup));
    return engine.request("bad dream");
  })
  .then(
    ({ guesses, ms }) =>
      console.info(`compress("bad dream") in ${Math.round(ms)} ms:`, JSON.stringify(guesses[0])),
    (e: unknown) => console.error("engine:", e instanceof Error ? e.message : e),
  );
