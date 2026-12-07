/**
 * Builds the 3D world's streaming tiles into `public/3d/` from our own data:
 * the traced basemap (land, landcover, roads with heights) and the places'
 * recorded heights. Nothing here comes from Rockstar's assets; terrain, coast,
 * city blocks and buildings are interpolated or generated procedurally.
 *
 *   bun scripts/world/build.ts            # build (skips when inputs are unchanged)
 *   bun scripts/world/build.ts --force    # rebuild
 *   bun scripts/world/build.ts --preview  # also write PNG previews to .cache/world/
 *
 * Output:
 *   public/3d/world.json         manifest: tiles that exist, regions, version
 *   public/3d/t/{L}/{c}_{r}.bin  gzipped tiles (see src/world/format.ts)
 *   public/3d/p/{c}_{r}.json     points of interest per level-1 tile
 */
import { mkdir, rm } from "node:fs/promises"
import {
  type Building,
  encodeTile,
  FIELD,
  FIELDS,
  fieldRange,
  GRID,
  HEIGHTS,
  type Manifest,
  MAX_LEVEL,
  METRES_PER_DEGREE,
  ORIGIN,
  type Poi,
  type PoiFile,
  type Road,
  RoadClass,
  ROOT,
  ROOT_SIZE,
  tileOrigin,
  tileSize
} from "../../src/world/format.ts"
import { generateCity, rng } from "./city.ts"
import { blurField, cellAt, type Grid, sample, worldGrid } from "./raster.ts"
import { fields as distanceFields, type HeightSample, heightfield, type Line, type Polygon, rasterMasks, roadMask } from "./terrain.ts"

const args = new Set(process.argv.slice(2))
const OUT = "public/3d"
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
}

const INPUTS = [
  "public/basemap/land.geojson",
  "public/basemap/landcover.geojson",
  "public/basemap/roads.geojson",
  "data/atlas.json",
  "scripts/world/build.ts",
  "scripts/world/terrain.ts",
  "scripts/world/city.ts",
  "scripts/world/raster.ts",
  "src/world/format.ts"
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
  Bun.file("public/basemap/land.geojson").json() as Promise<Collection>,
  Bun.file("public/basemap/landcover.geojson").json() as Promise<Collection>,
  Bun.file("public/basemap/roads.geojson").json() as Promise<Collection>,
  Bun.file("data/atlas.json").json() as Promise<Atlas>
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
const roadsMask = roadMask(masks.grid, lines)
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

// 4. Density and rooftop evidence for the city.
const densityGrid = worldGrid(32)
const counts = new Float32Array(densityGrid.w * densityGrid.h)
const EXCLUDE_DENSITY = (c: string) => c.startsWith("wildlife") || c.startsWith("spawn-boat") || c === "meteorites" || c === "doubloons"
for (const p of atlas.places) {
  if (EXCLUDE_DENSITY(p.category)) continue
  const ix = Math.floor((p.position.x - ORIGIN.x) / 32)
  const iy = Math.floor((p.position.y - ORIGIN.y) / 32)
  if (ix >= 0 && iy >= 0 && ix < densityGrid.w && iy < densityGrid.h) counts[iy * densityGrid.w + ix]! += 1
}
const blurred = blurField(densityGrid, counts, 4, 3)
const urbanValues: Array<number> = []
for (let iy = 0; iy < densityGrid.h; iy++) for (let ix = 0; ix < densityGrid.w; ix++) {
  const x = (ix + 0.5) * 32 + ORIGIN.x
  const y = (iy + 0.5) * 32 + ORIGIN.y
  if (cellAt(masks.grid, masks.urban, x, y) && blurred[iy * densityGrid.w + ix]! > 0) urbanValues.push(blurred[iy * densityGrid.w + ix]!)
}
urbanValues.sort((a, b) => a - b)
const densityTop = urbanValues[Math.floor(urbanValues.length * 0.995)] ?? 1
const densityAt = (x: number, y: number) => Math.min(1, Math.max(0, sample(densityGrid, blurred, x, y) / densityTop)) ** 0.8

const roofs = new Map<string, Array<{ x: number; y: number; e: number }>>()
const roofKey = (cx: number, cy: number) => `${cx},${cy}`
let roofCount = 0
for (const p of atlas.places) {
  const z = p.position.z
  if (z === undefined || NOT_GROUND.has(p.category) || p.category.startsWith("wildlife")) continue
  if (!cellAt(masks.grid, masks.urban, p.position.x, p.position.y)) continue
  const e = z - groundAt(p.position.x, p.position.y)
  if (e < 9 || e > 260) continue
  const k = roofKey(Math.floor(p.position.x / 40), Math.floor(p.position.y / 40))
  const list = roofs.get(k) ?? []
  list.push({ x: p.position.x, y: p.position.y, e })
  roofs.set(k, list)
  roofCount++
}
const rooftopAt = (x: number, y: number) => {
  let best = 0
  const cx = Math.floor(x / 40)
  const cy = Math.floor(y / 40)
  for (let i = -1; i <= 1; i++) for (let j = -1; j <= 1; j++) {
    for (const r of roofs.get(roofKey(cx + i, cy + j)) ?? []) if (Math.hypot(r.x - x, r.y - y) < 28) best = Math.max(best, r.e)
  }
  return best
}
const roofList = [...roofs.values()].flat()
/** The skyline envelope: each rooftop says buildings around it reach about its height, fading over ~350 m. */
const skylineAt = (x: number, y: number) => {
  let best = 0
  for (const r of roofList) {
    if (r.e < 20) continue
    const d2 = (r.x - x) ** 2 + (r.y - y) ** 2
    if (d2 > 900 * 900) continue
    best = Math.max(best, r.e * Math.exp(-d2 / (350 * 350)))
  }
  return best
}
log(`${roofCount} places recorded above the ground in urban areas`)

const buildings = generateCity({
  grid: masks.grid,
  urban: masks.urban,
  land: masks.land,
  roads: roadsMask,
  lines,
  ground: groundAt,
  coast: coastAt,
  sand: (x, y) => sample(masks.grid, sdf.sand, x, y),
  density: densityAt,
  rooftop: rooftopAt,
  skyline: skylineAt
})
log(`${buildings.length} buildings, tallest ${Math.max(...buildings.map((b) => b.height)).toFixed(0)} m`)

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

// 6. Assign roads and buildings to tiles. Roads are cut into ≤ 240 m pieces, owned by the tile under their middle.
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
/** Buildings: level 2 owns all; level 1 the taller half of the skyline; level 0 the towers. */
const BUILDING_LEVELS: ReadonlyArray<{ level: number; min: (b: Building) => boolean }> = [
  { level: 0, min: (b) => b.height >= 40 || b.width * b.depth >= 3000 },
  { level: 1, min: (b) => b.height >= 12 || b.width * b.depth >= 900 },
  { level: 2, min: () => true }
]
const buildingsByTile = new Map<string, Array<Building>>()
for (const { level, min } of BUILDING_LEVELS) {
  for (const b of buildings) {
    if (!min(b)) continue
    const key = `${level}/${ownerOf(level, b.x, b.y)}`
    const list = buildingsByTile.get(key) ?? []
    list.push(b)
    buildingsByTile.set(key, list)
  }
}

// 7. Encode tiles.
await rm(`${OUT}/t`, { recursive: true, force: true })
await rm(`${OUT}/p`, { recursive: true, force: true })
let bytes = 0
let worldMin = Infinity
let worldMax = -Infinity
const fieldSources = [sdf.land, sdf.sand, sdf.vegetation, sdf.urban, sdf.wetland]
const tileKeys: Array<Array<string>> = []
for (let level = 0; level <= MAX_LEVEL; level++) {
  await mkdir(`${OUT}/t/${level}`, { recursive: true })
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
    const gz = Bun.gzipSync(encodeTile(tile), { level: 9 })
    bytes += gz.length
    await Bun.write(`${OUT}/t/${key}.bin`, new Uint8Array(gz))
    tileKeys[level]!.push(key)
  }
  log(`level ${level}: ${tiles[level]!.length} tiles`)
}

// 8. Points of interest, per level-1 tile.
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
  bounds: { minX: -9600, minY: -7936, maxX: 2432, maxY: 9472 },
  regions: atlas.regions.map((r) => ({ name: r.name, kind: r.kind, x: Math.round(r.position.x), y: Math.round(r.position.y), importance: r.importance })),
  heights: { min: Math.round(worldMin * 10) / 10, max: Math.round(worldMax * 10) / 10 },
  counts: { buildings: buildings.length, roads: worldRoads.length, pois: poiCount, tiles: tileKeys.flat().length, bytes }
}
await Bun.write(`${OUT}/world.json`, JSON.stringify(manifest))
log(`wrote ${tileKeys.flat().length} tiles, ${(bytes / 1e6).toFixed(1)} MB gzipped`)

if (args.has("--preview")) {
  const { encodePng } = await import("../basemap/raster.ts")
  await mkdir(".cache/world", { recursive: true })
  const g: Grid = terrain.grid
  const rgb = new Uint8Array(g.w * g.h * 3)
  const random = rng(1)
  for (let y = 0; y < g.h; y++) for (let x = 0; x < g.w; x++) {
    const i = (g.h - 1 - y) * g.w + x
    const h = terrain.heights[y * g.w + x]!
    const hx = terrain.heights[y * g.w + Math.min(g.w - 1, x + 1)]! - h
    const hy = terrain.heights[Math.min(g.h - 1, y + 1) * g.w + x]! - h
    const shade = Math.max(0, Math.min(1, 0.6 + (hx - hy) * 0.15))
    const base = h < 0 ? [20, 60 + Math.max(0, 40 + h * 3), 110 + Math.max(0, 60 + h * 4)] : [80 + h * 0.8, 110 + h * 0.5, 70 + h * 0.6]
    for (let k = 0; k < 3; k++) rgb[i * 3 + k] = Math.max(0, Math.min(255, base[k]! * shade))
  }
  for (const b of buildings) {
    const x = Math.floor((b.x - ORIGIN.x) / 16)
    const y = g.h - 1 - Math.floor((b.y - ORIGIN.y) / 16)
    if (x < 0 || y < 0 || x >= g.w || y >= g.h) continue
    const v = Math.min(255, 120 + b.height * 2)
    rgb.set([v, v * 0.9, v * 0.8 * random()], (y * g.w + x) * 3)
  }
  await Bun.write(".cache/world/heights.png", encodePng(rgb, g.w, g.h))
  log("preview at .cache/world/heights.png")
}
