// The `?bench` mode: times the parity phrases at the defaults once the engine is ready. Its
// result is also left on `window.benchResult` for automated runs (a headless browser polls it).

import type { Startup, StartupSizes, StartupTimings } from "phonocompressor";
import type { EngineState } from "./engine-state.svelte";

/** The distinct phrases in packages/phonocompressor/test/cases.json. */
export const BENCH_PHRASES = [
  "bad dream",
  "hundred thousand apartments",
  "good morning everyone",
  "zorblax is here",
] as const;

/** Runs per phrase. The first is cold; later ones reuse the engine's G2P cache. */
export const BENCH_RUNS = 3;

export interface BenchEntry {
  phrase: string;
  /** Time inside `compress` for each run, rounded to whole milliseconds. */
  ms: number[];
  /** The last run's top guess, or null when there was none. */
  top: string | null;
}

export interface BenchResult {
  userAgent: string;
  startup: StartupTimings & { pageReadyMs: number };
  sizes: StartupSizes;
  phrases: BenchEntry[];
}

declare global {
  interface Window {
    /** Set when `?bench` finishes: the timings, or the error that stopped it. */
    benchResult?: BenchResult | { error: string };
  }
}

const message = (e: unknown): string => (e instanceof Error ? e.message : String(e));

export class BenchState {
  /** Phrases done so far, in order. Replaced as each finishes, never mutated. */
  entries = $state.raw<BenchEntry[]>([]);
  /** The whole result, once every phrase is done. */
  result = $state.raw<BenchResult | undefined>();
  /** Why the benchmark stopped, if a search failed. A load failure is the page's to show. */
  error = $state<string | undefined>();

  readonly #engine: EngineState;

  /** Starts the benchmark as soon as the engine is ready. */
  constructor(engine: EngineState) {
    this.#engine = engine;
    engine.client.ready.then(
      (start) =>
        this.#run(start).catch((e: unknown) => {
          this.error = message(e);
          engine.status = "The benchmark failed.";
          window.benchResult = { error: this.error };
        }),
      (e: unknown) => {
        window.benchResult = { error: message(e) };
      },
    );
  }

  async #run(start: Startup): Promise<void> {
    const engine = this.#engine;
    for (const phrase of BENCH_PHRASES) {
      const entry: BenchEntry = { phrase, ms: [], top: null };
      for (let i = 1; i <= BENCH_RUNS; i++) {
        engine.status = `Benchmark: "${phrase}", run ${i} of ${BENCH_RUNS}…`;
        const { guesses, ms } = await engine.client.request(phrase);
        entry.ms.push(Math.round(ms));
        entry.top = guesses[0]?.text ?? null;
      }
      this.entries = [...this.entries, entry];
    }
    this.result = {
      userAgent: navigator.userAgent,
      startup: { ...start.timings, pageReadyMs: start.pageReadyMs },
      sizes: start.sizes,
      phrases: this.entries,
    };
    engine.status = "Benchmark done.";
    window.benchResult = this.result;
  }
}
