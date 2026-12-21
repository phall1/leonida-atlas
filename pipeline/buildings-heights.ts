/**
 * Height evidence for the 3D world (`data/buildings/heights/`, contract in
 * `pipeline/domain/Buildings.ts`), from two sources that record heights:
 *
 *   gtamaplib.json  measured: points on rooftops triangulated from two in-game
 *                   camera views by gtamaplib (public domain). Kept only when
 *                   the two rays met within 5 m. Absolute elevation (`top`).
 *   osm.json        estimated: gtadb pairs a game building with the real Florida
 *                   building it is modelled on; OpenStreetMap records that real
 *                   building's height or floors (ODbL). The game copy is taken
 *                   to stand as tall, and says so. The real building's plan
 *                   area comes along, so a tower on a podium the map draws as
 *                   one shape stands as a tower, not a slab.
 *
 *   bun run buildings:heights            # needs `bun run data:fetch` first
 *
 * The OpenStreetMap lookup runs one Overpass query for the real buildings at
 * gtadb's points and caches it in .cache/sources/osm/counterparts.json.
 */
import { mkdir } from "node:fs/promises"
import { type HeightEvidence, type HeightsFile, heightProblems } from "./domain/Buildings.ts"
import { ATLAS_JSON, BUILDINGS } from "./paths.ts"
import { cacheDir } from "./sources.ts"

const OUT = `${BUILDINGS}/heights`
/** Farther apart than this, the two rays of a triangulation did not agree on one point. */
const MAX_MISS = 5
/** A floor, for a building OpenStreetMap gives floors but no height. */
const STOREY = 3.5

const slug = (v: string) => v.toLowerCase().normalize("NFKD").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "")
const uniqueId = (used: Set<string>, source: string, base: string) => {
  let id = `${source}:${base}`
  for (let k = 2; used.has(id); k++) id = `${source}:${base}-${k}`
  used.add(id)
  return id
}

/** gtamaplib's `landmarks = { "Name": (x, y, z),  # d=… via A & B }` block: live (uncommented) triangulated points. */
export const parseGtamaplib = (python: string): Array<{ name: string; x: number; y: number; z: number; miss: number; via: string }> => {
  const block = /^landmarks = \{\n([\s\S]*?)^\}/m.exec(python)?.[1] ?? ""
  const line = /^\s*"([^"]+)":\s*\(([-\d.]+),\s*([-\d.]+),\s*([-\d.]+)\),\s*#\s*d=([\d.]+)\s+via\s+(.+)$/
  return block.split("\n").flatMap((l) => {
    const m = line.exec(l)
    return m ? [{ name: m[1]!, x: Number(m[2]), y: Number(m[3]), z: Number(m[4]), miss: Number(m[5]), via: m[6]!.trim() }] : []
  })
}

/**
 * Points that are not a building's roof: signs, masts, cranes, chimneys,
 * bridges, ships, terrain, trees and survey pins. A height from one of these
 * would raise whatever footprint it stands over.
 */
export const NOT_A_ROOF =
  /billboard|sign\b|smokestack|chimney|crane|mast|antenna|radio tower|transmitter|wdna|pylon|pole|lamppost|parassol|tower #|water tower|prison tower|atct|terminal tower|silos?\b|bridge|causeway|skyway|ship|blimp|jet ski|wheel|sphere|arrow|hill|mount|ridge|valley|quarry|tree|pin [a-d]\d|kc\d|conveyor|lifeguard|sculpture|statue|flag|signal|park$|pile|nuclear|sugar mill|wheelabrator|reworld|wastewater|scooters|unknown/i

const gtamaplib = async (): Promise<HeightsFile> => {
  const points = parseGtamaplib(await Bun.file(`${cacheDir}gtamaplib/gtamapdata.py`).text())
  const used = new Set<string>()
  const heights: Array<HeightEvidence> = points
    .filter((p) => p.miss <= MAX_MISS && p.z > 0 && !NOT_A_ROOF.test(p.name))
    .map((p) => ({
      id: uniqueId(used, "gtamaplib", slug(p.name)),
      at: [p.x, p.y] as const,
      top: Math.round(p.z * 10) / 10,
      status: "community-reported" as const,
      // gtamaplib names its points after the real buildings, so the label goes in the note, not `name`.
      note: `Point "${p.name}" triangulated from two in-game views (${p.via}); the rays met within ${p.miss.toFixed(1)} m.`
    }))
  return { $schema: "../schema-heights.json", source: "gtamaplib", heights }
}

type Landmark = { id: string; name: string; game: readonly [number, number]; real: string; lat: number; lng: number }

/** gtadb landmarks that have both a game position and a real-world counterpart. */
const landmarks = async (): Promise<Array<Landmark>> => {
  const raw = (await Bun.file(`${cacheDir}gtadb/landmarks.json`).json()) as Record<string, Array<any>>
  return Object.entries(raw).flatMap(([id, l]) =>
    Array.isArray(l[1]) && l[1].length === 2 && Array.isArray(l[4]) && l[4].length === 2
      ? [{ id, name: String(l[0]), game: [Number(l[1][0]), Number(l[1][1])] as const, real: String(l[3]), lat: Number(l[4][0]), lng: Number(l[4][1]) }]
      : []
  )
}

type OsmBuilding = { id: string; height?: number; levels?: number; ring: Array<readonly [number, number]> }

const metres = (v: unknown) => {
  if (typeof v !== "string") return undefined
  const m = /^([\d.]+)\s*(m|ft|')?$/.exec(v.trim())
  if (!m) return undefined
  const n = Number(m[1])
  return Number.isFinite(n) && n > 0 ? (m[2] === "ft" || m[2] === "'" ? n * 0.3048 : n) : undefined
}

/** The real buildings (with a height or floors) at the landmarks' points: one Overpass query, cached. */
const counterparts = async (points: ReadonlyArray<Landmark>): Promise<Array<OsmBuilding>> => {
  const file = `${cacheDir}osm/counterparts.json`
  if (!(await Bun.file(file).exists())) {
    const around = points.map((p) => `way(around:15,${p.lat},${p.lng})["building"];relation(around:15,${p.lat},${p.lng})["building"];`).join("\n")
    const query = `[out:json][timeout:300];\n(\n${around}\n);\nout tags geom;`
    const response = await fetch("https://overpass-api.de/api/interpreter", {
      method: "POST",
      headers: { "content-type": "application/x-www-form-urlencoded", "user-agent": "leonida-atlas-build/1.0" },
      body: `data=${encodeURIComponent(query)}`
    })
    if (!response.ok) throw new Error(`Overpass: HTTP ${response.status}`)
    await mkdir(`${cacheDir}osm`, { recursive: true })
    await Bun.write(file, await response.text())
  }
  const raw = (await Bun.file(file).json()) as { elements: Array<any> }
  return raw.elements.flatMap((e) => {
    const geometry = e.type === "way" ? e.geometry : e.members?.find((m: any) => m.role === "outer")?.geometry
    if (!Array.isArray(geometry) || geometry.length < 3) return []
    const height = metres(e.tags?.height)
    const levels = metres(e.tags?.["building:levels"])
    if (height === undefined && levels === undefined) return []
    return [{ id: `${e.type}/${e.id}`, ...(height !== undefined ? { height } : {}), ...(levels !== undefined ? { levels } : {}), ring: geometry.map((p: any) => [p.lon, p.lat] as const) }]
  })
}

const insideRing = (ring: ReadonlyArray<readonly [number, number]>, x: number, y: number) => {
  let inside = false
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const [xi, yi] = ring[i]!
    const [xj, yj] = ring[j]!
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside
  }
  return inside
}

/** Plan area of a lon/lat ring, m². */
const planArea = (ring: ReadonlyArray<readonly [number, number]>, lat: number) => {
  let a = 0
  for (let i = 0; i < ring.length; i++) {
    const [x0, y0] = ring[i]!
    const [x1, y1] = ring[(i + 1) % ring.length]!
    a += x0 * y1 - x1 * y0
  }
  return (Math.abs(a / 2) * 111_320 * 111_320) * Math.cos((lat * Math.PI) / 180)
}

/** gtadb's game name ("Heath Tower, Downtown, Vice City") without the area; none for unnamed ("?, …"). */
const gameName = (label: string) => {
  const first = label.split(",")[0]!.trim()
  return first === "" || first.startsWith("?") ? undefined : first
}

const osm = async (): Promise<HeightsFile> => {
  const points = await landmarks()
  const buildings = await counterparts(points)
  const used = new Set<string>()
  const heights: Array<HeightEvidence> = []
  for (const p of points) {
    // The real building the landmark's point stands in; the tallest when parts overlap.
    const real = buildings.filter((b) => insideRing(b.ring, p.lng, p.lat)).sort((a, b) => (b.height ?? 0) - (a.height ?? 0))[0]
    if (!real) continue
    const value = real.height ?? real.levels! * STOREY
    if (value < 3 || value > 600) continue
    const area = planArea(real.ring, p.lat)
    const how = real.height !== undefined ? `${real.height.toFixed(1)} m tall` : `${real.levels} floors (× ${STOREY} m)`
    heights.push({
      id: uniqueId(used, "osm", slug(p.id)),
      at: [Math.round(p.game[0] * 100) / 100, Math.round(p.game[1] * 100) / 100] as const,
      height: Math.round(value * 10) / 10,
      area: Math.round(area),
      status: "estimated",
      note: `Modelled on ${p.real} (gtadb ${p.id}); that building is ${how} in OpenStreetMap (${real.id}). The game's copy is taken to stand as tall.`,
      ...(gameName(p.name) ? { name: gameName(p.name)! } : {})
    })
  }
  return { $schema: "../schema-heights.json", source: "osm", heights }
}

const write = async (file: HeightsFile) => {
  const atlas = (await Bun.file(ATLAS_JSON).json()) as { sources: Array<{ id: string }>; places: Array<{ id: string }> }
  const problems = heightProblems(file, { sources: new Set(atlas.sources.map((s) => s.id)), places: new Set(atlas.places.map((p) => p.id)) })
  if (problems.length > 0) throw new Error(`${file.source}: ${problems.slice(0, 20).join("\n  ")}`)
  const lines = file.heights.map((h) => `    ${JSON.stringify(h)}`).join(",\n")
  await mkdir(OUT, { recursive: true })
  await Bun.write(`${OUT}/${file.source}.json`, `{\n  "$schema": "../schema-heights.json",\n  "source": "${file.source}",\n  "heights": [\n${lines}\n  ]\n}\n`)
  console.log(`${OUT}/${file.source}.json: ${file.heights.length} heights`)
}

if (import.meta.main) {
  await write(await gtamaplib())
  await write(await osm())
}
