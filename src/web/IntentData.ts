/**
 * The four suggested answers as requests, and their answers precomputed.
 *
 * The app asks the API for a ranking, its leaders in full, the planner or the
 * flamingo hunt. Those answers depend on nothing but the data, so the build
 * renders them once (`scripts/emit-sql.ts`, through the same handlers that
 * serve the API) into small JSON files, which ship as hashed static assets.
 * A tile tap then renders from a file the page already prefetched; the API
 * remains the fallback.
 */
import { Schema } from "effect"
import { EntityDetail, EntityPage } from "../domain/Knowledge.ts"
import { PlannerResult } from "../domain/Planner.ts"
import { PlaceHit } from "../domain/Queries.ts"
import { bearing, compassPoint, distance2d } from "../domain/World.ts"
import { FLAMINGOS, type IntentId, SHELL_BOUNDS } from "./shell.ts"

/** The middle of the island: where a hunt is measured from before the player says where they are. */
export const CENTRE = { x: (SHELL_BOUNDS.minX + SHELL_BOUNDS.maxX) / 2, y: (SHELL_BOUNDS.minY + SHELL_BOUNDS.maxY) / 2 } as const

export const RANKING_QUERY = {
  cars: { type: "vehicle", sort: "speedRating", limit: 15 },
  scores: { type: "robbery", sort: "payoutMax", limit: 15 }
} as const

/** How many of a ranking load in full, for their places on the map and an instant card. */
export const PREVIEWS = { cars: 6, scores: 8 } as const

export const PLAN_LIMIT = 5
export const CHAPTERS = [1, 2, 3, 4, 5] as const

export const huntQuery = (category: string, from: { readonly x: number; readonly y: number }) => ({ x: from.x, y: from.y, radius: 40000, category, limit: 200 })

export const RankingBundle = Schema.Struct({ page: EntityPage, previews: Schema.Array(EntityDetail) })
export type RankingBundle = typeof RankingBundle.Type
export const PlanBundle = Schema.Struct({ chapters: Schema.Array(Schema.Struct({ chapter: Schema.Finite, plan: PlannerResult })) })
export type PlanBundle = typeof PlanBundle.Type
export const HuntBundle = Schema.Struct({ category: Schema.String, hits: Schema.Array(PlaceHit) })
export type HuntBundle = typeof HuntBundle.Type

const search = (query: Record<string, string | number>) => new URLSearchParams(Object.entries(query).map(([k, v]) => [k, String(v)])).toString()

/**
 * Renders the four bundles. `get` answers an API path with its JSON (the
 * encoded form, exactly as the API sends it), so the files decode with the
 * same schemas the client uses for the API.
 */
export const renderIntentBundles = async (get: (path: string) => Promise<unknown>): Promise<Record<IntentId, unknown>> => {
  const ranking = async (intent: "cars" | "scores") => {
    const page = (await get(`/api/entities?${search(RANKING_QUERY[intent])}`)) as { readonly items: ReadonlyArray<{ readonly id: string }> }
    const previews = []
    for (const item of page.items.slice(0, PREVIEWS[intent])) previews.push(await get(`/api/entities/${encodeURIComponent(item.id)}`))
    return { page, previews }
  }
  const chapters = []
  for (const chapter of CHAPTERS) {
    chapters.push({ chapter, plan: await get(`/api/plan?${search({ goal: "chapter-plan", chapter, limit: PLAN_LIMIT })}`) })
  }
  const hits = await get(`/api/nearby?${search(huntQuery(FLAMINGOS.category, CENTRE))}`)
  return {
    cars: await ranking("cars"),
    scores: await ranking("scores"),
    plan: { chapters },
    flamingos: { category: FLAMINGOS.category, hits }
  }
}

/**
 * A hunt bundle is measured from the middle of the island. With the player's
 * position known, the same hits are measured again from there and re-sorted,
 * as `/api/nearby` would answer.
 */
export const measuredFrom = (hits: ReadonlyArray<PlaceHit>, from: { readonly x: number; readonly y: number }): Array<PlaceHit> =>
  hits
    .map((hit) => ({ ...hit, distance: Math.round(distance2d(from, hit.place.position)), direction: compassPoint(bearing(from, hit.place.position)) }))
    .sort((a, b) => a.distance - b.distance)

/** Where the build writes the bundles (under `public/`), one file per intent. */
export const INTENT_BUNDLE_DIR = "/data/intents"
