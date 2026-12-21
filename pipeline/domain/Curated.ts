import { Schema } from "effect"
import { Place } from "./Atlas.ts"

/**
 * A hand-curated additions file: `data/curated/<anything>.json`. Places are
 * validated against this on every `bun run data:build`, and their categories
 * must already exist (see `/api/catalog`).
 */
export const CuratedFile = Schema.Struct({
  $schema: Schema.optionalKey(Schema.String),
  places: Schema.Array(Place)
})
