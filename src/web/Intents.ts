/**
 * The four answers as data: which words mean which intent, and how a
 * ranked entity reads as one row (a vehicle once, with its rating and spawn
 * count; a score with its take and security). Pure, so it is tested.
 */
import type { Entity, Fact } from "../domain/Knowledge.ts"
import type { PlannerCandidate } from "../domain/Planner.ts"
import { chapterOf } from "./Entities.ts"
import type { IntentId } from "./shell.ts"

/** Typed words that mean one of the intents, so "fast car" ranks cars instead of matching every place with "car" in it. */
const INTENT_WORDS: ReadonlyArray<readonly [RegExp, IntentId]> = [
  [/^(the\s+)?(fast|fastest|quickest|best|top)(\s+(sports?|super|hyper))?\s+(car|cars|ride|rides)$|^(hyper|super)\s?cars?$/i, "cars"],
  [/^(the\s+)?(biggest|best|top)\s+(scores?|heists?|robber(y|ies)|jobs?|takes?)$|^rob\s+something$|^robbery\s+targets?$/i, "scores"],
  [/^(cocaine\s+)?flamingos?$/i, "flamingos"],
  [/^what\s+(can|should)\s+i\s+do(\s+now)?\??$|^plan(\s+by\s+chapter)?$/i, "plan"]
]

export const intentFor = (query: string): IntentId | null => {
  const q = query.trim().replace(/\s+/g, " ")
  return INTENT_WORDS.find(([re]) => re.test(q))?.[1] ?? null
}

export const INTENT_TITLE: Record<IntentId, string> = {
  cars: "Fastest cars",
  scores: "Robbery targets",
  flamingos: "Flamingos",
  plan: "Plan by chapter"
}

/** A suggestion under the search, in plain words; the flamingo hunt shows its progress. */
export const suggestionLabel = (id: IntentId, flamingos: { readonly found: number; readonly total: number }) =>
  id === "flamingos" ? `Flamingos (${flamingos.found}/${flamingos.total})` : INTENT_TITLE[id]

const fact = (entity: Entity, key: string): Fact | undefined => entity.facts.find((f) => f.key === key && f.value !== null)
const num = (entity: Entity, key: string) => {
  const v = fact(entity, key)?.value
  return typeof v === "number" ? v : null
}
const str = (entity: Entity, key: string) => {
  const v = fact(entity, key)?.value
  return typeof v === "string" ? v : null
}

/** $1,250 → "$1,250"; $135,000 → "$135k"; $1,200,000 → "$1.2M". */
export const money = (n: number) =>
  n >= 1_000_000 ? `$${(n / 1_000_000).toFixed(n % 1_000_000 === 0 ? 0 : 1)}M` : n >= 10_000 ? `$${Math.round(n / 1000)}k` : `$${n.toLocaleString("en-US")}`

export const takeOf = (entity: Entity): string | null => {
  const min = num(entity, "payoutMin")
  const max = num(entity, "payoutMax")
  if (min !== null && max !== null) return min === max ? money(max) : `${money(min)}–${money(max).slice(1)}`
  if (max !== null) return `up to ${money(max)}`
  return null
}

export type VehicleRow = {
  readonly id: string
  readonly name: string
  readonly kind: string | null
  readonly speed: number | null
  readonly spawns: number | null
  readonly chapter: number | null
}

export const vehicleRow = (entity: Entity): VehicleRow => ({
  id: entity.id,
  name: entity.name,
  kind: str(entity, "vehicleClass"),
  speed: num(entity, "speedRating"),
  spawns: num(entity, "spawnCount"),
  chapter: chapterOf(entity).chapter
})

export type Security = "high" | "medium" | "low"

export type ScoreRow = {
  readonly id: string
  readonly name: string
  readonly kind: string | null
  readonly security: Security | null
  readonly take: string | null
  readonly chapter: number | null
}

const security = (value: string | null): Security | null => {
  const v = value?.toLowerCase()
  return v === "high" || v === "medium" || v === "low" ? v : null
}

export const scoreRow = (entity: Entity): ScoreRow => ({
  id: entity.id,
  name: entity.name,
  kind: str(entity, "targetKind"),
  security: security(str(entity, "securityLevel")),
  take: takeOf(entity),
  chapter: chapterOf(entity).chapter
})

/**
 * One row per entity, in rank order: a ranking that repeats a name (two
 * records of one model, say) keeps the first.
 */
export const uniqueByName = <A extends { readonly name: string }>(rows: ReadonlyArray<A>): ReadonlyArray<A> => {
  const seen = new Set<string>()
  return rows.filter((r) => {
    const key = r.name.toLowerCase()
    if (seen.has(key)) return false
    seen.add(key)
    return true
  })
}

/** 0–10 ratings worth a bar on a vehicle card, in reading order. */
const RATINGS: ReadonlyArray<readonly [string, string]> = [
  ["speedRating", "Speed"],
  ["accelerationRating", "Acceleration"],
  ["brakingRating", "Braking"],
  ["asphaltHandlingRating", "Handling"],
  ["tractionRating", "Traction"],
  ["offRoadHandlingRating", "Off-road"]
]

export const ratingsOf = (entity: Entity) =>
  RATINGS.flatMap(([key, label]) => {
    const f = fact(entity, key)
    return typeof f?.value === "number" ? [{ key, label, value: f.value, status: f.status }] : []
  })

export const RATING_KEYS = new Set(RATINGS.map(([key]) => key))

/** The planner's sections, named for players; anything unnamed keeps the planner's kind. */
export const PLAN_SECTION: Record<string, string> = {
  missions: "Missions that pay",
  "gross-takes": "Scores open to you",
  hypercar: "Hypercars",
  truck: "Trucks",
  storage: "Garages"
}

/** The one number that matters for a planner candidate, by section. */
export const candidateValue = (kind: string, c: PlannerCandidate): string | null => {
  const n = (key: string) => {
    const v = c.facts.find((f) => f.key === key)?.value
    return typeof v === "number" ? v : null
  }
  switch (kind) {
    case "missions": {
      const cash = n("cashReward")
      return cash !== null ? money(cash) : null
    }
    case "gross-takes": {
      const min = n("payoutMin")
      const max = n("payoutMax")
      return max !== null ? (min !== null && min !== max ? `${money(min)}–${money(max).slice(1)}` : money(max)) : null
    }
    case "hypercar": {
      const speed = n("speedRating")
      return speed !== null ? `${speed.toFixed(1)} speed` : null
    }
    case "truck": {
      const seats = n("seats")
      return seats !== null ? `${seats} seats` : null
    }
    case "storage": {
      const bays = n("vehicleCapacity")
      const price = n("price")
      return [bays !== null ? `${bays} ${bays === 1 ? "bay" : "bays"}` : null, price !== null ? money(price) : null].filter(Boolean).join(", ") || null
    }
    default:
      return null
  }
}
