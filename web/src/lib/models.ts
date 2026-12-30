/** The ElevenLabs models the engine is calibrated for (its `ModelProfile`s), its default first. */
export const MODELS = [
  { id: "eleven_flash_v2_5", name: "Flash v2.5" },
  { id: "eleven_turbo_v2_5", name: "Turbo v2.5" },
  { id: "eleven_flash_v2", name: "Flash v2 (English only)" },
  { id: "eleven_turbo_v2", name: "Turbo v2 (English only)" },
  { id: "eleven_multilingual_v2", name: "Multilingual v2" },
] as const;

export type ModelId = (typeof MODELS)[number]["id"];

export const DEFAULT_MODEL: ModelId = MODELS[0].id;

/** The name to show for a model id. */
export const modelName = (id: string): string => MODELS.find((m) => m.id === id)?.name ?? id;
