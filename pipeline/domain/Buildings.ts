import { Schema } from "effect"
import { Verification } from "./Knowledge.ts"

/**
 * Building footprints: `data/buildings/<source>.json`. The 3D world draws only
 * buildings recorded here; nothing is generated. A file belongs to one
 * registered source (`pipeline/sources.ts`) and every building carries how its
 * height is known, with the same statuses as any other fact.
 *
 * Coordinates are game metres (x east, y north), like every place. A traced
 * GeoJSON file converts with `bun run buildings:import`.
 */

/** A vertex in game metres. */
export const Vertex = Schema.Tuple([Schema.Finite, Schema.Finite])
export type Vertex = typeof Vertex.Type

export const BuildingHeight = Schema.Struct({
  /** Metres from the ground to the roof. Absent when the status is `unknown`. */
  value: Schema.optionalKey(Schema.Finite),
  status: Verification,
  /** How it was measured, when it was. */
  note: Schema.optionalKey(Schema.String)
})
export type BuildingHeight = typeof BuildingHeight.Type

export const Building = Schema.Struct({
  /** `<source>:<slug>`, unique across all files. */
  id: Schema.String,
  /** The outer ring, at least three vertices, not closed (the last vertex is not the first). */
  footprint: Schema.Array(Vertex),
  height: BuildingHeight,
  /** Ground height under the building in metres; taken from the terrain when absent. */
  base: Schema.optionalKey(Schema.Finite),
  name: Schema.optionalKey(Schema.String),
  /** The place this building is, when it is one (a place id from `/api/v1/places`). */
  place: Schema.optionalKey(Schema.String)
})
export type Building = typeof Building.Type

export const BuildingsFile = Schema.Struct({
  $schema: Schema.optionalKey(Schema.String),
  /** The registered source every building in this file comes from. */
  source: Schema.String,
  buildings: Schema.Array(Building)
})
export type BuildingsFile = typeof BuildingsFile.Type

/** Generous bounds around the land (the basemap reaches x ≈ −9600), in game metres. */
export const LEONIDA_BOUNDS = { minX: -10000, maxX: 8000, minY: -8500, maxY: 12000 } as const

/** Tallest plausible building, metres. */
export const MAX_HEIGHT = 600

/** Signed area of a ring (positive counter-clockwise). */
export const ringArea = (ring: ReadonlyArray<Vertex>) => {
  let a = 0
  for (let i = 0; i < ring.length; i++) {
    const [x0, y0] = ring[i]!
    const [x1, y1] = ring[(i + 1) % ring.length]!
    a += x0 * y1 - x1 * y0
  }
  return a / 2
}

const segmentsCross = (a: Vertex, b: Vertex, c: Vertex, d: Vertex) => {
  const orient = (p: Vertex, q: Vertex, r: Vertex) => Math.sign((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]))
  return orient(a, b, c) * orient(a, b, d) < 0 && orient(c, d, a) * orient(c, d, b) < 0
}

/** Whether two non-adjacent edges of the ring cross. */
export const selfIntersects = (ring: ReadonlyArray<Vertex>) => {
  const n = ring.length
  for (let i = 0; i < n; i++) {
    for (let j = i + 2; j < n; j++) {
      if (i === 0 && j === n - 1) continue
      if (segmentsCross(ring[i]!, ring[(i + 1) % n]!, ring[j]!, ring[(j + 1) % n]!)) return true
    }
  }
  return false
}

/** What a building file must know about the rest of the atlas. */
export type BuildingContext = {
  readonly sources: ReadonlySet<string>
  readonly places: ReadonlySet<string>
}

/**
 * Every problem with a buildings file, as readable lines; empty when it is
 * sound. `seen` collects ids across files so duplicates are caught.
 */
export const buildingProblems = (file: BuildingsFile, context: BuildingContext, seen: Map<string, string> = new Map()): Array<string> => {
  const problems: Array<string> = []
  if (!context.sources.has(file.source)) problems.push(`unknown source "${file.source}" (register it in pipeline/sources.ts)`)
  for (const b of file.buildings) problems.push(...buildingProblemsOf(b, file.source, context, seen))
  return problems
}

const buildingProblemsOf = (b: Building, source: string, context: BuildingContext, seen: Map<string, string>): Array<string> => {
  const problems: Array<string> = []
  const say = (message: string) => problems.push(`${b.id}: ${message}`)
  if (!b.id.startsWith(`${source}:`) || !/^[a-z0-9-]+:[a-z0-9][a-z0-9-]*$/.test(b.id)) say(`ids look like "${source}:<slug>"`)
  if (seen.has(b.id)) say("duplicate id")
  seen.set(b.id, source)
  problems.push(...footprintProblems(b.footprint).map((p) => `${b.id}: ${p}`))
  const { value, status } = b.height
  if (status === "unknown" && value !== undefined) say("a height with status unknown has no value")
  if (status !== "unknown" && value === undefined) say(`a height with status ${status} needs a value`)
  if (value !== undefined && (value <= 0 || value > MAX_HEIGHT)) say(`height ${value} m outside 0 … ${MAX_HEIGHT}`)
  if (b.place !== undefined && !context.places.has(b.place)) say(`unknown place "${b.place}"`)
  return problems
}

/** Problems with a footprint ring alone. */
export const footprintProblems = (ring: ReadonlyArray<Vertex>): Array<string> => {
  if (ring.length < 3) return ["a footprint needs at least three vertices"]
  const problems: Array<string> = []
  const [first, last] = [ring[0]!, ring.at(-1)!]
  if (first[0] === last[0] && first[1] === last[1]) problems.push("leave the ring open: the last vertex repeats the first")
  const outside = ring.some(([x, y]) => x < LEONIDA_BOUNDS.minX || x > LEONIDA_BOUNDS.maxX || y < LEONIDA_BOUNDS.minY || y > LEONIDA_BOUNDS.maxY)
  if (outside) problems.push("footprint outside Leonida")
  if (Math.abs(ringArea(ring)) < 4) problems.push("footprint smaller than 4 m²")
  if (selfIntersects(ring)) problems.push("footprint crosses itself")
  return problems
}

/**
 * Height evidence: `data/buildings/heights/<source>.json`. A measured or
 * derived height at a point, kept apart from footprints because it comes from
 * other sources. The world build gives a footprint of unknown height the best
 * evidence that lies on it (by status, then the tallest), so a height is never
 * guessed and always carries where it came from.
 */
export const HeightEvidence = Schema.Struct({
  /** `<source>:<slug>`, unique across all files. */
  id: Schema.String,
  /** A point on the building, game metres. */
  at: Vertex,
  /** Metres from the ground to the roof. */
  height: Schema.optionalKey(Schema.Finite),
  /** Metres above sea level of a measured point on the roof. */
  top: Schema.optionalKey(Schema.Finite),
  /** Plan area of the part this height belongs to, m², when known: a tower on a wider podium. */
  area: Schema.optionalKey(Schema.Finite),
  status: Verification,
  /** How it is known: the method, and what it was measured on. */
  note: Schema.String,
  /** The building's name in the game, when the source gives one. */
  name: Schema.optionalKey(Schema.String)
})
export type HeightEvidence = typeof HeightEvidence.Type

export const HeightsFile = Schema.Struct({
  $schema: Schema.optionalKey(Schema.String),
  source: Schema.String,
  heights: Schema.Array(HeightEvidence)
})
export type HeightsFile = typeof HeightsFile.Type

/** Every problem with a heights file, as readable lines; empty when it is sound. */
export const heightProblems = (file: HeightsFile, context: BuildingContext, seen: Map<string, string> = new Map()): Array<string> => {
  const problems: Array<string> = []
  if (!context.sources.has(file.source)) problems.push(`unknown source "${file.source}" (register it in pipeline/sources.ts)`)
  for (const h of file.heights) {
    const say = (message: string) => problems.push(`${h.id}: ${message}`)
    if (!h.id.startsWith(`${file.source}:`) || !/^[a-z0-9-]+:[a-z0-9][a-z0-9-]*$/.test(h.id)) say(`ids look like "${file.source}:<slug>"`)
    if (seen.has(h.id)) say("duplicate id")
    seen.set(h.id, file.source)
    if ((h.height === undefined) === (h.top === undefined)) say("give exactly one of height (above the ground) or top (above sea level)")
    if (h.height !== undefined && (h.height <= 0 || h.height > MAX_HEIGHT)) say(`height ${h.height} m outside 0 … ${MAX_HEIGHT}`)
    if (h.top !== undefined && (h.top <= 0 || h.top > MAX_HEIGHT + 100)) say(`top ${h.top} m outside 0 … ${MAX_HEIGHT + 100}`)
    if (h.status === "unknown") say("evidence of unknown status is not evidence: leave it out")
    if (h.note.trim().length < 8) say("say how the height is known in note")
    if (h.area !== undefined && h.area < 4) say(`area ${h.area} m² is too small for a building`)
    const [x, y] = h.at
    if (x < LEONIDA_BOUNDS.minX || x > LEONIDA_BOUNDS.maxX || y < LEONIDA_BOUNDS.minY || y > LEONIDA_BOUNDS.maxY) say("point outside Leonida")
  }
  return problems
}
