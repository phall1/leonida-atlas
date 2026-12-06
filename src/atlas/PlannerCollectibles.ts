import { Effect } from "effect"
import type { SqlClient } from "effect/sql"
import type { Confidence } from "../domain/Atlas.ts"
import { placeUrl } from "../domain/Catalogue.ts"
import type { Entity, Relation } from "../domain/Knowledge.ts"
import { distance2d, type Position } from "../domain/World.ts"

/** Entity pages sample at most 40 places. Completion and nearest-stop
 * calculations need every member of the set, from the indexed place table. */
export const collectibleLocations = Effect.fn("Atlas.collectibleLocations")(function*(
  sql: SqlClient.SqlClient, sets: readonly Entity[], position?: Position
) {
  const categories = sets.map((e) => e.id.slice("collectible:".length))
  const distances = new Map<string, number>()
  if (!categories.length) return { entities: sets, distances }
  const rows = yield* sql<{
    category: string; id: string; name: string; x: number; y: number; confidence: Confidence; source: string | null
  }>`SELECT category, id, name, x, y, json_extract(json, '$.confidence') AS confidence,
     json_extract(json, '$.sources[0]') AS source FROM places
     WHERE category IN ${sql.in(categories)} ORDER BY category, id`
  const byCategory = new Map<string, Relation[]>()
  const statuses = { "game-files": "confirmed", community: "community-reported", estimated: "estimated" } as const
  for (const row of rows) {
    const relations = byCategory.get(row.category) ?? []
    const target = `place:${row.id}`
    relations.push({
      rel: "located-at", target, targetName: row.name, targetUrl: placeUrl(row.id),
      status: row.source ? statuses[row.confidence] : "unknown", ...(row.source ? { source: row.source } : {})
    })
    byCategory.set(row.category, relations)
    if (position) distances.set(target, distance2d(row, position))
  }
  const entities = sets.map((set, i) => ({ ...set, relations: byCategory.get(categories[i]!) ?? [] }))
  return { entities, distances }
})
