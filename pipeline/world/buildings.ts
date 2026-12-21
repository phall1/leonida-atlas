/**
 * Recorded buildings for the world build: `data/buildings/*.json`, decoded and
 * checked against the contract in `pipeline/domain/Buildings.ts`. A file with any
 * problem stops the build, so a bad footprint never ships.
 */
import { readdirSync } from "node:fs"
import { Schema } from "effect"
import { type BuildingContext, buildingProblems, BuildingsFile, heightProblems, HeightsFile, ringArea } from "../domain/Buildings.ts"
import type { Verification } from "../domain/Knowledge.ts"
import { BUILDINGS } from "../paths.ts"
import { type Building, HeightKind, UNKNOWN_HEIGHT } from "./format.ts"

export const BUILDINGS_DIR = BUILDINGS
export const HEIGHTS_DIR = `${BUILDINGS}/heights`

/** The data files in a directory, sorted, without JSON Schemas. */
const dataFiles = (dir: string): Array<string> => {
  try {
    return readdirSync(dir).filter((f) => f.endsWith(".json") && !f.startsWith("schema")).sort().map((f) => `${dir}/${f}`)
  } catch {
    return []
  }
}

/** The building files, sorted. */
export const buildingFiles = (dir = BUILDINGS_DIR): Array<string> => dataFiles(dir)

/** The height evidence files, sorted. */
export const heightFiles = (dir = HEIGHTS_DIR): Array<string> => dataFiles(dir)

/** Decodes and checks every heights file; throws with every problem found. */
export const loadHeights = async (context: BuildingContext, files = heightFiles()): Promise<Array<HeightsFile>> => {
  const seen = new Map<string, string>()
  const problems: Array<string> = []
  const out: Array<HeightsFile> = []
  for (const path of files) {
    const decoded = Schema.decodeUnknownExit(HeightsFile)(await Bun.file(path).json())
    if (decoded._tag === "Failure") {
      problems.push(`${path}: ${String(decoded.cause)}`)
      continue
    }
    problems.push(...heightProblems(decoded.value, context, seen).map((p) => `${path}: ${p}`))
    out.push(decoded.value)
  }
  if (problems.length > 0) throw new Error(`heights:\n  ${problems.join("\n  ")}`)
  return out
}

/** Decodes and checks every file; throws with every problem found. */
export const loadBuildings = async (context: BuildingContext, files = buildingFiles()): Promise<Array<BuildingsFile>> => {
  const seen = new Map<string, string>()
  const problems: Array<string> = []
  const out: Array<BuildingsFile> = []
  for (const path of files) {
    const decoded = Schema.decodeUnknownExit(BuildingsFile)(await Bun.file(path).json())
    if (decoded._tag === "Failure") {
      problems.push(`${path}: ${String(decoded.cause)}`)
      continue
    }
    problems.push(...buildingProblems(decoded.value, context, seen).map((p) => `${path}: ${p}`))
    out.push(decoded.value)
  }
  if (problems.length > 0) throw new Error(`buildings:\n  ${problems.join("\n  ")}`)
  return out
}

/** A recorded building as the tiles carry it: counter-clockwise, standing on the ground. */
export const toWorldBuilding = (
  b: BuildingsFile["buildings"][number],
  ground: (x: number, y: number) => number
): Building => {
  const ring = ringArea(b.footprint) < 0 ? [...b.footprint].reverse() : b.footprint
  const base = b.base ?? Math.min(...ring.map(([x, y]) => ground(x, y)))
  const known = b.height.value !== undefined
  return {
    z: base,
    height: b.height.value ?? UNKNOWN_HEIGHT,
    known,
    kind: known ? HeightKind.recorded : HeightKind.unknown,
    name: b.name ?? "",
    footprint: Float32Array.from(ring.flat())
  }
}

/** A footprint's centroid (vertex mean is enough to pick a tile). */
export const centreOf = (b: Building): readonly [number, number] => {
  let [x, y] = [0, 0]
  const n = b.footprint.length / 2
  for (let i = 0; i < n; i++) {
    x += b.footprint[i * 2]!
    y += b.footprint[i * 2 + 1]!
  }
  return [x / n, y / n]
}

/** Below this, a place inside a footprint is at street level and says nothing about height. */
export const MIN_ROOF_EVIDENCE = 4

/**
 * Heights the places imply: a building no source gives a height, with a place
 * recorded inside its footprint well above its base (a rooftop collectible, a
 * penthouse), stands at least that tall. A place belongs to the smallest
 * footprint containing it, and a podium (`skip`, whose tower already stands
 * on it) or a complex over MAX_BLOCK takes none. Drawn to the highest such
 * place, a lower bound, never more. Returns the buildings and how many were raised.
 */
export const roofEvidence = (
  buildings: ReadonlyArray<Building>,
  places: ReadonlyArray<{ readonly x: number; readonly y: number; readonly z: number }>,
  skip: ReadonlySet<Building> = new Set()
): { buildings: Array<Building>; raised: number } => {
  const index = indexOf(buildings)
  const top = new Map<number, number>()
  for (const p of places) {
    const owner = index
      .near(p.x, p.y)
      .filter((i) => insideRing(buildings[i]!.footprint, p.x, p.y))
      .sort((a, b) => footprintArea(buildings[a]!) - footprintArea(buildings[b]!))[0]
    if (owner === undefined) continue
    const b = buildings[owner]!
    if (b.known || skip.has(b) || footprintArea(b) > MAX_BLOCK) continue
    top.set(owner, Math.max(top.get(owner) ?? 0, p.z - b.z))
  }
  let raised = 0
  const out = buildings.map((b, i) => {
    const height = top.get(i) ?? 0
    if (height < MIN_ROOF_EVIDENCE) return b
    raised++
    return { ...b, height, known: true, kind: HeightKind.places }
  })
  return { buildings: out, raised }
}

/** Whether (x, y) is inside a ring of x, y pairs. */
const insideRing = (ring: Float32Array, x: number, y: number) => {
  let inside = false
  const n = ring.length / 2
  for (let i = 0, j = n - 1; i < n; j = i++) {
    const [xi, yi, xj, yj] = [ring[i * 2]!, ring[i * 2 + 1]!, ring[j * 2]!, ring[j * 2 + 1]!]
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside
  }
  return inside
}

const footprintArea = (b: Building) => {
  let a = 0
  const n = b.footprint.length / 2
  for (let i = 0; i < n; i++) {
    const j = (i + 1) % n
    a += b.footprint[i * 2]! * b.footprint[j * 2 + 1]! - b.footprint[j * 2]! * b.footprint[i * 2 + 1]!
  }
  return Math.abs(a / 2)
}

const boundsOf = (b: Building) => {
  let [minX, minY, maxX, maxY] = [Infinity, Infinity, -Infinity, -Infinity]
  for (let i = 0; i < b.footprint.length; i += 2) {
    minX = Math.min(minX, b.footprint[i]!)
    maxX = Math.max(maxX, b.footprint[i]!)
    minY = Math.min(minY, b.footprint[i + 1]!)
    maxY = Math.max(maxY, b.footprint[i + 1]!)
  }
  return { minX, minY, maxX, maxY }
}

/** A spatial index of footprints by 64 m cell. */
const indexOf = (buildings: ReadonlyArray<Building>) => {
  const CELL = 64
  const grid = new Map<string, Array<number>>()
  buildings.forEach((b, i) => {
    const { minX, minY, maxX, maxY } = boundsOf(b)
    for (let cx = Math.floor(minX / CELL); cx <= Math.floor(maxX / CELL); cx++) {
      for (let cy = Math.floor(minY / CELL); cy <= Math.floor(maxY / CELL); cy++) {
        const key = `${cx},${cy}`
        const list = grid.get(key) ?? []
        list.push(i)
        grid.set(key, list)
      }
    }
  })
  return {
    near: (x: number, y: number) => grid.get(`${Math.floor(x / CELL)},${Math.floor(y / CELL)}`) ?? [],
    add: (b: Building, i: number) => {
      const { minX, minY, maxX, maxY } = boundsOf(b)
      for (let cx = Math.floor(minX / CELL); cx <= Math.floor(maxX / CELL); cx++) {
        for (let cy = Math.floor(minY / CELL); cy <= Math.floor(maxY / CELL); cy++) {
          const key = `${cx},${cy}`
          grid.set(key, [...(grid.get(key) ?? []), i])
        }
      }
    }
  }
}

/**
 * One footprint per building when several sources trace the same one: a
 * footprint with a recorded height first, then the larger, wins; a footprint
 * that overlaps one already kept (either centre inside the other, or half its
 * corners inside it) is dropped. Returns the kept buildings and how many went.
 */
export const dedupe = (buildings: ReadonlyArray<Building>): { buildings: Array<Building>; dropped: number } => {
  const order = [...buildings].sort((a, b) => Number(b.known) - Number(a.known) || footprintArea(b) - footprintArea(a))
  const kept: Array<Building> = []
  const index = indexOf([])
  for (const b of order) {
    const [cx, cy] = centreOf(b)
    const n = b.footprint.length / 2
    const clash = new Set<number>()
    for (let i = 0; i <= n; i++) {
      const [x, y] = i === n ? [cx, cy] : [b.footprint[i * 2]!, b.footprint[i * 2 + 1]!]
      for (const k of index.near(x, y)) clash.add(k)
    }
    const overlaps = [...clash].some((k) => {
      const other = kept[k]!
      if (insideRing(other.footprint, cx, cy)) return true
      const [ox, oy] = centreOf(other)
      if (insideRing(b.footprint, ox, oy)) return true
      let corners = 0
      for (let i = 0; i < n; i++) if (insideRing(other.footprint, b.footprint[i * 2]!, b.footprint[i * 2 + 1]!)) corners++
      return corners * 2 >= n
    })
    if (overlaps) continue
    index.add(b, kept.length)
    kept.push(b)
  }
  return { buildings: kept, dropped: buildings.length - kept.length }
}

/** A height at a point, as the world build reads the evidence files. */
export type HeightAt = {
  readonly x: number
  readonly y: number
  /** Metres above the ground. */
  readonly height?: number
  /** Metres above sea level. */
  readonly top?: number
  /** Plan area of the part this height belongs to, m², when known. */
  readonly area?: number
  readonly status: Verification
  /** The building's name in the game, when the evidence gives one. */
  readonly name?: string
}

/** Within this of a footprint's edge, a point no footprint contains counts as on it: triangulated roof corners sit on the edge. */
export const EDGE_TOLERANCE = 4

/** A footprint this many times the plan area its evidence gives is a podium with a tower on it, not one block. */
export const PODIUM_RATIO = 2.2

/**
 * Larger than this (m²), a footprint is a complex the map draws as one shape
 * (a terminal, an arena with its towers): a height at one point on it, with
 * no plan area to say which part is tall, does not raise the whole of it.
 */
export const MAX_BLOCK = 7000

const RANK: Record<Verification, number> = { confirmed: 4, "community-reported": 3, estimated: 2, speculative: 1, unknown: 0 }

const edgeDistance = (ring: Float32Array, x: number, y: number) => {
  let best = Infinity
  const n = ring.length / 2
  for (let i = 0; i < n; i++) {
    const j = (i + 1) % n
    const [ax, ay, bx, by] = [ring[i * 2]!, ring[i * 2 + 1]!, ring[j * 2]!, ring[j * 2 + 1]!]
    const [dx, dy] = [bx - ax, by - ay]
    const t = Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1)))
    best = Math.min(best, Math.hypot(x - ax - t * dx, y - ay - t * dy))
  }
  return best
}

/**
 * The footprint shrunk to `area` about the point (x, y): the tower part of a
 * podium the map draws as one shape. It keeps the map's outline and
 * orientation, stands where the evidence is, and is moved toward the
 * footprint's centre until it fits inside.
 */
export const towerPart = (b: Building, x: number, y: number, area: number): Float32Array => {
  const s = Math.sqrt(area / footprintArea(b))
  const [cx, cy] = centreOf(b)
  const n = b.footprint.length / 2
  let [px, py] = [x, y]
  let ring = new Float32Array(b.footprint.length)
  for (let step = 0; step < 8; step++) {
    for (let i = 0; i < n; i++) {
      ring[i * 2] = px + (b.footprint[i * 2]! - cx) * s
      ring[i * 2 + 1] = py + (b.footprint[i * 2 + 1]! - cy) * s
    }
    let fits = true
    for (let i = 0; i < n && fits; i++) fits = insideRing(b.footprint, ring[i * 2]!, ring[i * 2 + 1]!) || edgeDistance(b.footprint, ring[i * 2]!, ring[i * 2 + 1]!) < 1
    if (fits) return ring
    px += (cx - px) * 0.3
    py += (cy - py) * 0.3
  }
  return ring
}

/**
 * Gives each footprint no source records a height to the evidence on it. A
 * point belongs to the smallest footprint containing it, else to the nearest
 * within EDGE_TOLERANCE; evidence putting the roof less than MIN_ROOF_EVIDENCE
 * above the base is at street level and ignored. On one footprint the highest
 * status wins, then the tallest.
 *
 * When the evidence knows the plan area of its part and the footprint is
 * PODIUM_RATIO times larger, the map has drawn a podium and its tower as one
 * shape: the footprint keeps its unknown height and each such part becomes a
 * tower of its own (`towerPart`), as tall as the best evidence within its reach.
 * Without a plan area, a footprint over MAX_BLOCK keeps its unknown height.
 * Footprints that keep theirs this way come back as `podiums`, which places
 * do not raise either.
 */
export const applyHeights = (
  buildings: ReadonlyArray<Building>,
  evidence: ReadonlyArray<HeightAt>
): { buildings: Array<Building>; raised: number; podiums: Set<Building> } => {
  const index = indexOf(buildings)
  const on = new Map<number, Array<HeightAt & { height: number; rank: number }>>()
  const kindOf = (e: { rank: number }) => (e.rank >= RANK["community-reported"] ? HeightKind.measured : HeightKind.counterpart)
  const nameOf = (b: Building, found: ReadonlyArray<HeightAt>) => b.name || found.find((e) => e.name)?.name || ""
  for (const e of evidence) {
    const near = index.near(e.x, e.y)
    const containing = near.filter((i) => insideRing(buildings[i]!.footprint, e.x, e.y)).sort((a, b) => footprintArea(buildings[a]!) - footprintArea(buildings[b]!))
    const onEdge = near
      .map((i) => ({ i, d: edgeDistance(buildings[i]!.footprint, e.x, e.y) }))
      .filter((c) => c.d <= EDGE_TOLERANCE)
      .sort((a, b) => a.d - b.d)
    const target = containing[0] ?? onEdge[0]?.i
    if (target === undefined || buildings[target]!.known) continue
    const height = e.height ?? e.top! - buildings[target]!.z
    if (height < MIN_ROOF_EVIDENCE) continue
    on.set(target, [...(on.get(target) ?? []), { ...e, height, rank: RANK[e.status] }])
  }
  const better = (a: { rank: number; height: number }, b: { rank: number; height: number }) => b.rank - a.rank || b.height - a.height
  let raised = 0
  const out: Array<Building> = []
  const podiums = new Set<Building>()
  buildings.forEach((b, i) => {
    const found = on.get(i)
    if (!found) {
      out.push(b)
      return
    }
    const size = footprintArea(b)
    const towers: Array<{ x: number; y: number; area: number }> = []
    for (const e of found) {
      if (e.area === undefined || size < e.area * PODIUM_RATIO) continue
      if (towers.some((t) => Math.hypot(t.x - e.x, t.y - e.y) < Math.sqrt(t.area) / 2)) continue
      towers.push({ x: e.x, y: e.y, area: e.area })
    }
    if (towers.length === 0) {
      if (size > MAX_BLOCK) {
        out.push(b)
        podiums.add(b)
        return
      }
      raised++
      const top = [...found].sort(better)[0]!
      out.push({ ...b, height: top.height, known: true, kind: kindOf(top), name: nameOf(b, found) })
      return
    }
    raised++
    out.push(b)
    podiums.add(b)
    for (const t of towers) {
      const reach = Math.sqrt(t.area)
      const near = found.filter((e) => Math.hypot(e.x - t.x, e.y - t.y) <= reach).sort(better)
      out.push({ z: b.z, height: near[0]!.height, known: true, kind: kindOf(near[0]!), name: nameOf(b, near), footprint: towerPart(b, t.x, t.y, t.area) })
    }
  })
  return { buildings: out, raised, podiums }
}
