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
