/**
 * Builds the 3D world's streaming tiles into `data/world/3d/` from our own data:
 * the traced basemap (land, landcover, roads with heights) and the places'
 * recorded heights. Nothing here comes from Rockstar's assets; terrain, coast,
 * and roads are interpolated from it. Buildings are only those recorded in
 * `data/buildings/` (see `pipeline/domain/Buildings.ts`); none are invented.
 *
 *   bun pipeline/world/build.ts            # build (skips when inputs are unchanged)
 *   bun pipeline/world/build.ts --force    # rebuild
 *   bun pipeline/world/build.ts --preview  # also write PNG previews to .cache/world/
 *
 * Output:
 *   data/world/3d/world.json         manifest: tiles that exist, regions, version
 *   data/world/3d/k/root.{hash}.bin  the level-0 tiles in one gzipped pack (see pipeline/world/format.ts)
 *   data/world/3d/k/{L}-{c}_{r}.{hash}.bin  the children of tile L/c_r in one gzipped pack
 *   data/world/3d/p/{c}_{r}.json     points of interest per level-1 tile
 */
import { mkdir, rm } from "node:fs/promises"
import {
  type Building,
  encodePack,
  encodeTile,
  FIELD,
  FIELDS,
  fieldRange,
  GRID,
  HEIGHTS,
  type Manifest,
  MAX_LEVEL,
  packUrl,
  METRES_PER_DEGREE,
  ORIGIN,
  type Poi,
  type PoiFile,
  type Road,
  RoadClass,
  ROOT,
  ROOT_SIZE,
  tileKey,
  tileOrigin,
  tileSize
} from "./format.ts"
import { ATLAS_JSON, BASEMAP, CACHE, ROOT as REPO, WORLD_3D } from "../paths.ts"
import { applyHeights, buildingFiles, centreOf, dedupe, heightFiles, loadBuildings, loadHeights, roofEvidence, toWorldBuilding } from "./buildings.ts"
import { type Grid, sample } from "./raster.ts"
import { fields as distanceFields, type HeightSample, heightfield, type Line, type Polygon, rasterMasks } from "./terrain.ts"

const args = new Set(process.argv.slice(2))
const OUT = WORLD_3D
const started = performance.now()
const log = (msg: string) => console.log(`world: ${msg} (${((performance.now() - started) / 1000).toFixed(1)}s)`)

type Feature = { readonly geometry: { readonly type: string; readonly coordinates: any }; readonly properties: Record<string, unknown> }
type Collection = { readonly features: ReadonlyArray<Feature> }
type Place = {
  readonly id: string
  readonly name: string
  readonly category: string
  readonly position: { readonly x: number; readonly y: number; readonly z?: number }
}
type Atlas = {
  readonly version?: string
  readonly layers: ReadonlyArray<{ readonly id: string; readonly name?: string; readonly label?: string; readonly color: string }>
  readonly categories: ReadonlyArray<{ readonly id: string; readonly layer: string; readonly name?: string }>
  readonly regions: ReadonlyArray<{ readonly name: string; readonly kind: string; readonly position: { x: number; y: number }; readonly importance: number }>
  readonly places: ReadonlyArray<Place>
  readonly sources: ReadonlyArray<{ readonly id: string }>
}

const INPUTS = [
  `${BASEMAP}/land.geojson`,
  `${BASEMAP}/landcover.geojson`,
  `${BASEMAP}/roads.geojson`,
  ATLAS_JSON,
  ...["world/build.ts", "world/terrain.ts", "world/raster.ts", "world/format.ts", "world/buildings.ts", "domain/Buildings.ts"].map((f) => `${REPO}/pipeline/${f}`),
  ...buildingFiles(),
  ...heightFiles()
]

/** A hash of every input, so an unchanged world is not rebuilt. */
const inputHash = async () => {
  const hasher = new Bun.CryptoHasher("sha256")
  for (const path of INPUTS) hasher.update(await Bun.file(path).arrayBuffer())
  return hasher.digest("hex").slice(0, 16)
}

const version = await inputHash()
const manifestFile = Bun.file(`${OUT}/world.json`)
if (!args.has("--force") && (await manifestFile.exists())) {
  const existing = (await manifestFile.json()) as Manifest
  if (existing.version === version) {
    console.log(`world: up to date (${version})`)
    process.exit(0)
  }
}

const toMetres = ([lng, lat]: ReadonlyArray<number>) => [lng! * METRES_PER_DEGREE, lat! * METRES_PER_DEGREE] as const
const polygonsOf = (f: Feature): Array<Polygon> =>
  (f.geometry.type === "Polygon" ? [f.geometry.coordinates] : f.geometry.coordinates).map((rings: Array<Array<Array<number>>>) =>
    rings.map((ring) => ring.map(toMetres))
  )

const [landGeo, coverGeo, roadGeo, atlas] = await Promise.all([
  Bun.file(`${BASEMAP}/land.geojson`).json() as Promise<Collection>,
  Bun.file(`${BASEMAP}/landcover.geojson`).json() as Promise<Collection>,
  Bun.file(`${BASEMAP}/roads.geojson`).json() as Promise<Collection>,
  Bun.file(ATLAS_JSON).json() as Promise<Atlas>
])

const land = landGeo.features.flatMap(polygonsOf)
const cover = coverGeo.features.flatMap((f) => polygonsOf(f).map((polygon) => ({ kind: String(f.properties.kind), polygon })))
const lines: Array<Line> = roadGeo.features.map((f) => ({
  cls: (f.properties.class === "major" ? "major" : f.properties.class === "minor" ? "minor" : "track") as Line["cls"],
  z: Number(f.properties.z ?? 0),
  pts: (f.geometry.coordinates as Array<Array<number>>).map(toMetres)
}))
log(`loaded ${land.length} land polygons, ${cover.length} cover polygons, ${lines.length} roads, ${atlas.places.length} places`)

// 1. Class masks and distance fields at 4 m.
const masks = rasterMasks(4, land, cover)
const sdf = distanceFields(masks)
log("masks and distance fields")
const coastAt = (x: number, y: number) => sample(masks.grid, sdf.land, x, y)

// 2. Heights at 16 m. Overpasses and bridges are not ground: a road is raised where it
// crosses another road well below it, or runs over water.
const NOT_GROUND = new Set(["wildlife-land-air", "wildlife-aquatic", "spawn-boat", "spawn-helicopter", "spawn-plane", "spawn-blimp"])
const raised = new Uint8Array(lines.length)
{
  type Seg = { li: number; ax: number; ay: number; bx: number; by: number }
  const cells = new Map<string, Array<Seg>>()
  const C = 64
  lines.forEach((l, li) => {
    for (let i = 1; i < l.pts.length; i++) {
      const [ax, ay] = l.pts[i - 1]!
      const [bx, by] = l.pts[i]!
      const seg = { li, ax, ay, bx, by }
      for (let x = Math.floor(Math.min(ax, bx) / C); x <= Math.floor(Math.max(ax, bx) / C); x++)
        for (let y = Math.floor(Math.min(ay, by) / C); y <= Math.floor(Math.max(ay, by) / C); y++) {
          const k = `${x},${y}`
          const list = cells.get(k) ?? []
          list.push(seg)
          cells.set(k, list)
        }
    }
  })
  const cross = (a: Seg, b: Seg) => {
    const d = (a.bx - a.ax) * (b.by - b.ay) - (a.by - a.ay) * (b.bx - b.ax)
    if (Math.abs(d) < 1e-9) return false
    const t = ((b.ax - a.ax) * (b.by - b.ay) - (b.ay - a.ay) * (b.bx - b.ax)) / d
    const u = ((b.ax - a.ax) * (a.by - a.ay) - (b.ay - a.ay) * (a.bx - a.ax)) / d
    return t > 0.02 && t < 0.98 && u > 0.02 && u < 0.98
  }
  for (const list of cells.values()) {
    for (let i = 0; i < list.length; i++) for (let j = i + 1; j < list.length; j++) {
      const a = list[i]!
      const b = list[j]!
      if (a.li === b.li || !cross(a, b)) continue
      const za = lines[a.li]!.z
      const zb = lines[b.li]!.z
      if (za > zb + 4) raised[a.li] = 1
      else if (zb > za + 4) raised[b.li] = 1
    }
  }
  lines.forEach((l, li) => {
    // Bridges: more than a third of the road over water.
    let wet = 0
    for (const [x, y] of l.pts) if (coastAt(x, y) < -6) wet++
    if (wet * 3 > l.pts.length && l.z > 2.5) raised[li] = 1
  })
}
const roadSamples: Array<HeightSample> = []
lines.forEach((l, li) => {
  if (raised[li]) return
  for (let i = 0; i < l.pts.length; i++) {
    const [x, y] = l.pts[i]!
    const weight = l.cls === "track" ? 1.5 : 2
    roadSamples.push({ x, y, z: l.z, weight })
    if (i === 0) continue
    const [px, py] = l.pts[i - 1]!
    const n = Math.floor(Math.hypot(x - px, y - py) / 12)
    for (let k = 1; k < n; k++) roadSamples.push({ x: px + ((x - px) * k) / n, y: py + ((y - py) * k) / n, z: l.z, weight })
  }
})
const placeSamples: Array<HeightSample> = []
for (const p of atlas.places) {
  if (p.position.z === undefined || NOT_GROUND.has(p.category)) continue
  placeSamples.push({ x: p.position.x, y: p.position.y, z: p.position.z, weight: 0.6 })
}
const terrain = heightfield(16, roadSamples, placeSamples, coastAt)
const groundAt = (x: number, y: number) => sample(terrain.grid, terrain.heights, x, y)
log(`heightfield from ${roadSamples.length} road and ${placeSamples.length} place samples; ${raised.reduce((a, b) => a + b, 0)} raised roads`)

// 3. Roads, with continuous heights: each end takes the mean of the roads meeting there.
const nodeKey = (x: number, y: number) => `${Math.round(x * 2)},${Math.round(y * 2)}`
const nodeZ = new Map<string, { sum: number; n: number }>()
for (const l of lines) {
  for (const p of [l.pts[0]!, l.pts.at(-1)!]) {
    const k = nodeKey(p[0], p[1])
    const e = nodeZ.get(k) ?? { sum: 0, n: 0 }
    e.sum += l.z
    e.n += 1
    nodeZ.set(k, e)
  }
}
const smoothstep = (a: number, b: number, x: number) => {
  const t = Math.max(0, Math.min(1, (x - a) / (b - a)))
  return t * t * (3 - 2 * t)
}
type WorldRoad = { cls: number; elevated: boolean; pts: Array<[number, number, number]> }
const worldRoads: Array<WorldRoad> = []
for (const l of lines) {
  const endZ = (p: readonly [number, number]) => {
    const e = nodeZ.get(nodeKey(p[0], p[1]))
    return e ? e.sum / e.n : l.z
  }
  // Densify to 12 m so draped roads follow the ground.
  const dense: Array<[number, number, number]> = []
  let total = 0
  for (let i = 1; i < l.pts.length; i++) total += Math.hypot(l.pts[i]![0] - l.pts[i - 1]![0], l.pts[i]![1] - l.pts[i - 1]![1])
  const z0 = endZ(l.pts[0]!)
  const z1 = endZ(l.pts.at(-1)!)
  let run = 0
  for (let i = 0; i < l.pts.length; i++) {
    const [x, y] = l.pts[i]!
    if (i > 0) {
      const [px, py] = l.pts[i - 1]!
      const seg = Math.hypot(x - px, y - py)
      const n = Math.floor(seg / 12)
      for (let k = 1; k < n; k++) {
        const t = (run + (seg * k) / n) / (total || 1)
        dense.push([px + ((x - px) * k) / n, py + ((y - py) * k) / n, z0 + (z1 - z0) * t])
      }
      run += seg
    }
    dense.push([x, y, z0 + (z1 - z0) * (run / (total || 1))])
  }
  let elevated = false
  for (const p of dense) {
    const ground = groundAt(p[0], p[1])
    const lift = p[2] - ground
    if (lift > 4.5) elevated = true
    p[2] = ground + smoothstep(1.5, 4.5, lift) * lift
  }
  worldRoads.push({ cls: RoadClass[l.cls], elevated, pts: dense })
}
log(`${worldRoads.filter((r) => r.elevated).length} elevated roads`)


// 5. Which tiles exist: every root tile, and the children of any tile within 1.5 km of land.
const refinable = (level: number, col: number, row: number) => {
  const size = tileSize(level)
  const { x, y } = tileOrigin(level, col, row)
  const steps = 16
  for (let i = 0; i <= steps; i++) for (let j = 0; j <= steps; j++) {
    if (coastAt(x + (size * i) / steps, y + (size * j) / steps) > -1500) return true
  }
  return false
}
const tiles: Array<Array<[number, number]>> = [[]]
for (let c = 0; c < ROOT.cols; c++) for (let r = 0; r < ROOT.rows; r++) tiles[0]!.push([c, r])
for (let level = 1; level <= MAX_LEVEL; level++) {
  tiles[level] = []
  for (const [c, r] of tiles[level - 1]!) {
    if (!refinable(level - 1, c, r)) continue
    for (const [dc, dr] of [[0, 0], [1, 0], [0, 1], [1, 1]] as const) tiles[level]!.push([c * 2 + dc, r * 2 + dr])
  }
}
log(`tiles per level: ${tiles.map((t) => t.length).join(", ")}`)

// 6. Assign roads to tiles. Roads are cut into ≤ 240 m pieces, owned by the tile under their middle.
const simplify = (pts: ReadonlyArray<[number, number, number]>, tolerance: number): Array<[number, number, number]> => {
  if (pts.length < 3) return [...pts]
  const keep = new Uint8Array(pts.length)
  keep[0] = 1
  keep[pts.length - 1] = 1
  const stack: Array<[number, number]> = [[0, pts.length - 1]]
  while (stack.length) {
    const [a, b] = stack.pop()!
    const [ax, ay, az] = pts[a]!
    const [bx, by, bz] = pts[b]!
    let worst = -1
    let index = -1
    for (let i = a + 1; i < b; i++) {
      const [px, py, pz] = pts[i]!
      const dx = bx - ax
      const dy = by - ay
      const len2 = dx * dx + dy * dy || 1e-9
      const t = Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / len2))
      const d = Math.max(Math.hypot(px - ax - t * dx, py - ay - t * dy), Math.abs(pz - (az + (bz - az) * t)) * 2)
      if (d > worst) { worst = d; index = i }
    }
    if (worst > tolerance) {
      keep[index] = 1
      stack.push([a, index], [index, b])
    }
  }
  return pts.filter((_, i) => keep[i])
}
const pieces = (pts: ReadonlyArray<[number, number, number]>, max: number): Array<Array<[number, number, number]>> => {
  const out: Array<Array<[number, number, number]>> = []
  let current: Array<[number, number, number]> = [pts[0]!]
  let run = 0
  for (let i = 1; i < pts.length; i++) {
    run += Math.hypot(pts[i]![0] - pts[i - 1]![0], pts[i]![1] - pts[i - 1]![1])
    current.push(pts[i]!)
    if (run > max && i < pts.length - 1) {
      out.push(current)
      current = [pts[i]!]
      run = 0
    }
  }
  if (current.length > 1) out.push(current)
  return out
}
const ownerOf = (level: number, x: number, y: number) => {
  const size = tileSize(level)
  return `${Math.floor((x - ORIGIN.x) / size)}_${Math.floor((y - ORIGIN.y) / size)}`
}
/** Roads per level: level 0 majors (coarse), level 1 majors and minors, level 2 everything. */
const ROAD_LEVELS: ReadonlyArray<{ level: number; classes: ReadonlyArray<number>; tolerance: number }> = [
  { level: 0, classes: [RoadClass.major], tolerance: 10 },
  { level: 1, classes: [RoadClass.major, RoadClass.minor], tolerance: 3 },
  { level: 2, classes: [RoadClass.major, RoadClass.minor, RoadClass.track], tolerance: 0.6 }
]
const roadsByTile = new Map<string, Array<Road>>()
for (const { level, classes, tolerance } of ROAD_LEVELS) {
  for (const road of worldRoads) {
    if (!classes.includes(road.cls)) continue
    for (const piece of pieces(simplify(road.pts, tolerance), 240)) {
      const mid = piece[Math.floor(piece.length / 2)]!
      const key = `${level}/${ownerOf(level, mid[0], mid[1])}`
      const list = roadsByTile.get(key) ?? []
      list.push({ cls: road.cls, elevated: road.elevated, points: Float32Array.from(piece.flat()) })
      roadsByTile.set(key, list)
    }
  }
}

/** Recorded buildings: level 2 owns all; level 1 the tall or large; level 0 the towers. */
const context = { sources: new Set(atlas.sources.map((s) => s.id)), places: new Set(atlas.places.map((p) => p.id)) }
const recorded = await loadBuildings(context)
const evidence = (await loadHeights(context)).flatMap((file) =>
  file.heights.map((h) => ({ x: h.at[0], y: h.at[1], status: h.status, ...(h.height !== undefined ? { height: h.height } : {}), ...(h.top !== undefined ? { top: h.top } : {}), ...(h.area !== undefined ? { area: h.area } : {}), ...(h.name !== undefined ? { name: h.name } : {}) }))
)
const roofPlaces = atlas.places.flatMap((p) =>
  p.position.z === undefined || NOT_GROUND.has(p.category) || p.category.startsWith("wildlife") ? [] : [{ x: p.position.x, y: p.position.y, z: p.position.z }]
)
// Sources trace the same building more than once: keep one footprint each, then
// give it the best recorded height, then the lower bound the places on it imply.
const { buildings: distinct, dropped } = dedupe(recorded.flatMap((file) => file.buildings.map((b) => toWorldBuilding(b, groundAt))))
const { buildings: measured, raised: fromEvidence, podiums } = applyHeights(distinct, evidence)
const { buildings, raised: fromPlaces } = roofEvidence(measured, roofPlaces, podiums)
const knownHeights = buildings.filter((b) => b.known).length
log(`${distinct.length} recorded buildings (${dropped} duplicates dropped) drawn as ${buildings.length}, ${knownHeights} with a height: ${fromEvidence} from height evidence (towers on podiums count once), ${fromPlaces} from places recorded on them`)
const BUILDING_LEVELS: ReadonlyArray<{ level: number; keep: (b: Building) => boolean }> = [
  { level: 0, keep: (b) => b.known && b.height >= 100 },
  { level: 1, keep: (b) => b.known && b.height >= 30 },
  { level: 2, keep: () => true }
]
const buildingsByTile = new Map<string, Array<Building>>()
for (const { level, keep } of BUILDING_LEVELS) {
  for (const b of buildings) {
    if (!keep(b)) continue
    const key = `${level}/${ownerOf(level, ...centreOf(b))}`
    const list = buildingsByTile.get(key) ?? []
    list.push(b)
    buildingsByTile.set(key, list)
  }
}

// 7. Encode tiles.
await rm(`${OUT}/t`, { recursive: true, force: true })
await rm(`${OUT}/k`, { recursive: true, force: true })
await rm(`${OUT}/p`, { recursive: true, force: true })
let bytes = 0
let worldMin = Infinity
let worldMax = -Infinity
const fieldSources = [sdf.land, sdf.sand, sdf.vegetation, sdf.urban, sdf.wetland]
const tileKeys: Array<Array<string>> = []
const encoded = new Map<string, Uint8Array>()
for (let level = 0; level <= MAX_LEVEL; level++) {
  tileKeys[level] = []
  const size = tileSize(level)
  const step = size / GRID
  const range = fieldRange(level)
  for (const [col, row] of tiles[level]!) {
    const { x: ox, y: oy } = tileOrigin(level, col, row)
    const heights = new Float32Array(HEIGHTS * HEIGHTS)
    let minHeight = Infinity
    let maxHeight = -Infinity
    for (let j = 0; j < HEIGHTS; j++) for (let i = 0; i < HEIGHTS; i++) {
      // Average over the vertex's footprint at coarse levels so distant terrain does not alias.
      const x = ox + (i - 1) * step
      const y = oy + (j - 1) * step
      let h = groundAt(x, y)
      if (step > 32) {
        const r = step / 3
        h = (h * 2 + groundAt(x - r, y) + groundAt(x + r, y) + groundAt(x, y - r) + groundAt(x, y + r)) / 6
      }
      heights[j * HEIGHTS + i] = h
      minHeight = Math.min(minHeight, h)
      maxHeight = Math.max(maxHeight, h)
    }
    worldMin = Math.min(worldMin, minHeight)
    worldMax = Math.max(worldMax, maxHeight)
    const fields = new Int8Array(FIELD * FIELD * FIELDS)
    for (let j = 0; j < FIELD; j++) for (let i = 0; i < FIELD; i++) {
      const x = ox + (i / (FIELD - 1)) * size
      const y = oy + (j / (FIELD - 1)) * size
      for (let k = 0; k < FIELDS; k++) {
        const d = sample(masks.grid, fieldSources[k]!, x, y)
        fields[(j * FIELD + i) * FIELDS + k] = Math.max(-127, Math.min(127, Math.round((d / range) * 127)))
      }
    }
    const key = `${level}/${col}_${row}`
    const tile = {
      level,
      col,
      row,
      heights,
      minHeight,
      maxHeight,
      fields,
      roads: roadsByTile.get(key) ?? [],
      buildings: buildingsByTile.get(key) ?? []
    }
    encoded.set(key, encodeTile(tile))
    tileKeys[level]!.push(key)
  }
  log(`level ${level}: ${tiles[level]!.length} tiles`)
}

// 8. Packs: the level-0 tiles in one (the whole island, for the first frame), then the four
// children of each tile in one (a tile refines only once all four are in). Named by a hash of
// their bytes so they are cached for good.
const packs: Record<string, string> = {}
const parentOf = (key: string) => {
  const [level, rest] = key.split("/") as [string, string]
  const [col, row] = rest.split("_").map(Number) as [number, number]
  return Number(level) === 0 ? "root" : tileKey(Number(level) - 1, col >> 1, row >> 1)
}
const members = new Map<string, Array<string>>()
for (const key of tileKeys.flat()) {
  const parent = parentOf(key)
  members.set(parent, [...(members.get(parent) ?? []), key])
}
await mkdir(`${OUT}/k`, { recursive: true })
for (const [parent, keys] of [...members].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) {
  const gz = new Uint8Array(Bun.gzipSync(encodePack(keys.map((k) => encoded.get(k)!)), { level: 9 }))
  const hash = new Bun.CryptoHasher("sha256").update(gz).digest("hex").slice(0, 16)
  packs[parent] = hash
  bytes += gz.length
  await Bun.write(packUrl(OUT, parent, hash), gz)
}
log(`${members.size} packs`)

// 9. Points of interest, per level-1 tile.
const layerOf = new Map(atlas.categories.map((c) => [c.id, c.layer]))
const layerIndex = new Map(atlas.layers.map((l, i) => [l.id, i]))
const RANK: Record<string, number> = { landmarks: 3, shops: 2, food: 2, activities: 2, "vehicle-services": 2, transit: 1, amenities: 1, robberies: 1, crime: 1, racing: 1, stunts: 1, mysteries: 1, encounters: 0, collectibles: 0, vehicles: 0, wildlife: 0 }
const SKIP_POI = (p: Place) => p.category.startsWith("spawn-") || p.category.startsWith("wildlife") || !p.name
// Names shared by many places ("Bridge", "ATM") are not worth a label from afar.
const nameCounts = new Map<string, number>()
for (const p of atlas.places) nameCounts.set(p.name, (nameCounts.get(p.name) ?? 0) + 1)
const poisByTile = new Map<string, Array<Poi>>()
let poiCount = 0
for (const p of atlas.places) {
  if (SKIP_POI(p)) continue
  const layer = layerOf.get(p.category) ?? ""
  const li = layerIndex.get(layer)
  if (li === undefined) continue
  let rank = RANK[layer] ?? 0
  if (p.category === "landmark-landmarks-other" || /generic|unnamed|\?/i.test(p.name)) rank = Math.min(rank, 1)
  if ((nameCounts.get(p.name) ?? 0) >= 4) rank = 0
  const z = p.position.z ?? groundAt(p.position.x, p.position.y)
  const key = ownerOf(1, p.position.x, p.position.y)
  const list = poisByTile.get(key) ?? []
  list.push([p.id, p.name, li, Math.round(p.position.x * 10) / 10, Math.round(p.position.y * 10) / 10, Math.round(z * 10) / 10, rank])
  poisByTile.set(key, list)
  poiCount++
}
await mkdir(`${OUT}/p`, { recursive: true })
const layers = atlas.layers.map((l) => ({ id: l.id, name: l.name ?? l.label ?? l.id, color: l.color }))
for (const [key, pois] of poisByTile) {
  pois.sort((a, b) => b[6] - a[6])
  const file: PoiFile = { layers, pois }
  await Bun.write(`${OUT}/p/${key}.json`, JSON.stringify(file))
}
log(`${poiCount} points of interest in ${poisByTile.size} files`)

const manifest: Manifest = {
  version,
  origin: ORIGIN,
  root: ROOT,
  rootSize: ROOT_SIZE,
  maxLevel: MAX_LEVEL,
  tiles: tileKeys,
  packs,
  bounds: { minX: -9600, minY: -7936, maxX: 2432, maxY: 9472 },
  regions: atlas.regions.map((r) => ({ name: r.name, kind: r.kind, x: Math.round(r.position.x), y: Math.round(r.position.y), importance: r.importance })),
  heights: { min: Math.round(worldMin * 10) / 10, max: Math.round(worldMax * 10) / 10 },
  counts: { buildings: buildings.length, buildingHeights: knownHeights, roads: worldRoads.length, pois: poiCount, tiles: tileKeys.flat().length, bytes }
}
await Bun.write(`${OUT}/world.json`, JSON.stringify(manifest))
log(`wrote ${tileKeys.flat().length} tiles, ${(bytes / 1e6).toFixed(1)} MB gzipped`)

if (args.has("--preview")) {
  const { encodePng } = await import("../basemap/raster.ts")
  await mkdir(`${CACHE}/world`, { recursive: true })
  const g: Grid = terrain.grid
  const rgb = new Uint8Array(g.w * g.h * 3)
  for (let y = 0; y < g.h; y++) for (let x = 0; x < g.w; x++) {
    const i = (g.h - 1 - y) * g.w + x
    const h = terrain.heights[y * g.w + x]!
    const hx = terrain.heights[y * g.w + Math.min(g.w - 1, x + 1)]! - h
    const hy = terrain.heights[Math.min(g.h - 1, y + 1) * g.w + x]! - h
    const shade = Math.max(0, Math.min(1, 0.6 + (hx - hy) * 0.15))
    const base = h < 0 ? [20, 60 + Math.max(0, 40 + h * 3), 110 + Math.max(0, 60 + h * 4)] : [80 + h * 0.8, 110 + h * 0.5, 70 + h * 0.6]
    for (let k = 0; k < 3; k++) rgb[i * 3 + k] = Math.max(0, Math.min(255, base[k]! * shade))
  }
  await Bun.write(`${CACHE}/world/heights.png`, encodePng(rgb, g.w, g.h))
  log(`preview at ${CACHE}/world/heights.png`)
}
