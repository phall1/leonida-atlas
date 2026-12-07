/**
 * Recorded buildings for the world build: `data/buildings/*.json`, decoded and
 * checked against the contract in `src/domain/Buildings.ts`. A file with any
 * problem stops the build, so a bad footprint never ships.
 */
import { readdirSync } from "node:fs"
import { Schema } from "effect"
import { type BuildingContext, buildingProblems, BuildingsFile, ringArea } from "../../src/domain/Buildings.ts"
import { type Building, UNKNOWN_HEIGHT } from "../../src/world/format.ts"

export const BUILDINGS_DIR = "data/buildings"

/** The building files, sorted, without the JSON Schema. */
export const buildingFiles = (dir = BUILDINGS_DIR): Array<string> => {
  try {
    return readdirSync(dir).filter((f) => f.endsWith(".json") && f !== "schema.json").sort().map((f) => `${dir}/${f}`)
  } catch {
    return []
  }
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
  return { z: base, height: b.height.value ?? UNKNOWN_HEIGHT, known, footprint: Float32Array.from(ring.flat()) }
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
 * penthouse), stands at least that tall. Drawn to the highest such place, a
 * lower bound, never more. Returns the buildings and how many were raised.
 */
export const roofEvidence = (
  buildings: ReadonlyArray<Building>,
  places: ReadonlyArray<{ readonly x: number; readonly y: number; readonly z: number }>
): { buildings: Array<Building>; raised: number } => {
  const CELL = 64
  const grid = new Map<string, Array<{ x: number; y: number; z: number }>>()
  for (const p of places) {
    const key = `${Math.floor(p.x / CELL)},${Math.floor(p.y / CELL)}`
    grid.set(key, [...(grid.get(key) ?? []), p])
  }
  let raised = 0
  const out = buildings.map((b) => {
    if (b.known) return b
    let [minX, minY, maxX, maxY] = [Infinity, Infinity, -Infinity, -Infinity]
    for (let i = 0; i < b.footprint.length; i += 2) {
      minX = Math.min(minX, b.footprint[i]!)
      maxX = Math.max(maxX, b.footprint[i]!)
      minY = Math.min(minY, b.footprint[i + 1]!)
      maxY = Math.max(maxY, b.footprint[i + 1]!)
    }
    let top = 0
    for (let cx = Math.floor(minX / CELL); cx <= Math.floor(maxX / CELL); cx++) {
      for (let cy = Math.floor(minY / CELL); cy <= Math.floor(maxY / CELL); cy++) {
        for (const p of grid.get(`${cx},${cy}`) ?? []) {
          if (p.z - b.z > top && insideRing(b.footprint, p.x, p.y)) top = p.z - b.z
        }
      }
    }
    if (top < MIN_ROOF_EVIDENCE) return b
    raised++
    return { ...b, height: top, known: true }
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
