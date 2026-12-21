/**
 * The default theme's tone colours, which fill the API's legacy `color` field
 * on layers and categories (`build/taxonomy.ts`). The themes themselves belong
 * to the client (`atlas-theme`); this is the one piece of them the data needs.
 * `test/tones.test.ts` checks it against the default theme file while one is
 * in the repository.
 */
import type { Tone } from "./Atlas.ts"

/** The default theme's id: its tones are the ones recorded here. */
export const DEFAULT_THEME = "night"

export const DEFAULT_TONES: Readonly<Record<Tone, string>> = {
  brass: "#c4ab7c",
  clay: "#d39c87",
  sea: "#82b4af",
  slate: "#96a9c4",
  sage: "#93b394",
  dusk: "#bf9db6",
  bone: "#bdb6a8"
}
