/**
 * Builds the vector basemap for the web map into `public/basemap/`:
 *
 *   land.geojson       land polygons (water = holes / absence)
 *   landcover.geojson  urban / vegetation / sand / wetland polygons
 *   roads.geojson      merged road-graph polylines {gps, oneway, class, z}
 *   paths.geojson      navmesh path network {kind: "path"}
 *   meta.json          build info, bounds, counts, sizes
 *   leonida.pmtiles    all four layers as vector tiles (when tippecanoe exists)
 *
 *   bun scripts/build-basemap.ts [--zoom 3] [--preview /path/preview.png] [--no-pmtiles]
 *
 * Land and landcover are traced from the gtadb.org day-map raster tiles (cached
 * under .cache/tiles/day/<z>/, used only as a colour reference and never
 * shipped). Roads and paths come from the game-file dumps fetched by
 * `bun run data:fetch`. Output coordinates: lng = x / 111319.49, lat = y / 111319.49.
 */
import { BunRuntime, BunServices } from "@effect/platform-bun"
import { Console, Effect, FileSystem, Layer, Path } from "effect"
import { FetchHttpClient } from "effect/http"
import { nestRings, type Pt, simplifyLine, toGeoPolygons, traceRings } from "./basemap/geometry.ts"
import { dot, fillPolygon, makeCanvas, strokeLine } from "./basemap/preview.ts"
import {
  blur,
  closeMask,
  Cls,
  type Crop,
  cropTo,
  decodeClasses,
  decodeRgbPreview,
  dropSmall,
  encodePng,
  extract,
  type Grid,
  gridFor,
  keepTouching,
  morph,
  openMask,
  pixelToWorld
} from "./basemap/raster.ts"
import { buildRoads, parseRegion } from "./basemap/roads.ts"
import { fetchTiles } from "./basemap/tiles.ts"
import { cacheDir } from "./sources.ts"

const METRES_PER_DEGREE = 111_319.490_793 // keep in sync with src/domain/World.ts

const argValue = (flag: string) => {
  const i = process.argv.indexOf(flag)
  return i >= 0 ? process.argv[i + 1] : undefined
}
const zoom = Number(argValue("--zoom") ?? 3)
const previewFile = argValue("--preview")
const wantPmtiles = !process.argv.includes("--no-pmtiles")
const outDir = new URL("../public/basemap/", import.meta.url).pathname

const round6 = (v: number) => Math.round(v * 1e6) / 1e6
const toLngLat = ([x, y]: Pt): Pt => [x / METRES_PER_DEGREE, y / METRES_PER_DEGREE]
const lngLat6 = (x: number, y: number): Pt => [round6(x / METRES_PER_DEGREE), round6(y / METRES_PER_DEGREE)]

type Geometry =
  | { type: "Polygon"; coordinates: Array<Array<Pt>> }
  | { type: "MultiPolygon"; coordinates: Array<Array<Array<Pt>>> }
  | { type: "LineString"; coordinates: Array<Pt> }
interface Feature {
  type: "Feature"
  properties: Record<string, string | number | boolean>
  geometry: Geometry
}
const collection = (features: ReadonlyArray<Feature>) => ({ type: "FeatureCollection", features })

const timed = <A>(label: string, f: () => A) =>
  Effect.gen(function*() {
    const t = performance.now()
    const a = f()
    yield* Console.log(`  ${label}: ${((performance.now() - t) / 1000).toFixed(1)}s`)
    return a
  })

// ---------------------------------------------------------------------------
// Raster → masks

interface Masks {
  readonly crop: Crop
  readonly land: Uint8Array
  readonly cover: Record<"urban" | "vegetation" | "sand" | "wetland", Uint8Array>
}

const pixelsFor = (grid: Grid, m2: number) => Math.max(1, Math.round(m2 / grid.metresPerPixel ** 2))

/** Swamp detector: dense interleaving of water and vegetation inside land. */
const wetlandZone = (water: Uint8Array, w: number, h: number, grid: Grid): Uint8Array => {
  const edges = new Uint8Array(w * h)
  for (let y = 0; y < h - 1; y++) {
    for (let x = 0; x < w - 1; x++) {
      const i = y * w + x
      edges[i] = water[i] !== water[i + 1] || water[i] !== water[i + w] ? 1 : 0
    }
  }
  const r = Math.round(160 / grid.metresPerPixel) // ~320 m window
  const density = blur(edges, w, h, r)
  const wet = blur(water, w, h, r)
  const zone = new Uint8Array(w * h)
  // Shorelines, rivers and city canals score ≲ 4.5 transitions per window row;
  // swamps (many interleaved channels and ponds) score ≳ 7.
  const minDensity = 7 / (2 * r + 1)
  for (let i = 0; i < w * h; i++) zone[i] = density[i]! >= minDensity && wet[i]! > 0.08 && wet[i]! < 0.75 ? 1 : 0
  const tidy = openMask(closeMask(zone, w, h, Math.round(r / 2)), w, h, Math.round(r / 4))
  return dropSmall(tidy, w, h, 1, pixelsFor(grid, 250_000))
}

const buildMasks = (grid: Grid, classes: Uint8Array): Masks => {
  const n = grid.size
  const crop = cropTo(classes, n, (c) => c !== Cls.water, 16)
  const cls = extract(classes, n, crop)
  const { w, h } = crop
  const size = w * h
  const is = (pred: (c: number) => boolean) => {
    const m = new Uint8Array(size)
    for (let i = 0; i < size; i++) m[i] = pred(cls[i]!) ? 1 : 0
    return m
  }

  // Land: drop thin white/grey bridges & piers over water (urban-coloured
  // strips under ~5 px), keep thin green/sand spits, fill pinholes.
  const rawLand = is((c) => c !== Cls.water)
  const natural = is((c) => c === Cls.vegetation || c === Cls.sand)
  const opened = openMask(rawLand, w, h, 2)
  let land: Uint8Array = new Uint8Array(size)
  for (let i = 0; i < size; i++) land[i] = opened[i]! | (rawLand[i]! & natural[i]!)
  land = closeMask(land, w, h, 1)
  dropSmall(land, w, h, 1, pixelsFor(grid, 400))
  dropSmall(land, w, h, 0, pixelsFor(grid, 400))

  const and = (a: Uint8Array, b: Uint8Array, notC?: Uint8Array, notD?: Uint8Array) => {
    const m = new Uint8Array(size)
    for (let i = 0; i < size; i++) m[i] = a[i]! & b[i]! & (notC ? 1 - notC[i]! : 1) & (notD ? 1 - notD[i]! : 1)
    return m
  }
  const minCover = pixelsFor(grid, 2000)
  const tidy = (m: Uint8Array) => (dropSmall(m, w, h, 1, minCover), dropSmall(m, w, h, 0, minCover / 2), m)

  // Urban = pale grey ground + darker building blocks; opening removes roads.
  const urbanRaw = and(is((c) => c === Cls.urban || c === Cls.other), land)
  const urban = tidy(and(closeMask(openMask(urbanRaw, w, h, 3), w, h, 3), land))
  const vegRaw = and(closeMask(is((c) => c === Cls.vegetation), w, h, 3), land, urban)
  const zone = wetlandZone(is((c) => c === Cls.water), w, h, grid)
  const wetland = tidy(and(openMask(vegRaw, w, h, 1), zone))
  const vegetation = tidy(and(openMask(vegRaw, w, h, 1), land, wetland))
  // Sand = beaches: pale-yellow areas connected to the shore (highway lines on
  // the reference map share the colour, so inland blobs are dropped).
  const nearWater = morph(is((c) => c === Cls.water), w, h, Math.round(40 / grid.metresPerPixel), "dilate")
  const sandRaw = and(openMask(closeMask(is((c) => c === Cls.sand), w, h, 2), w, h, 1), land, urban, vegetation)
  const sand = tidy(keepTouching(sandRaw, w, h, nearWater))
  return { crop, land, cover: { urban, vegetation, sand, wetland } }
}

const vectorise = (
  grid: Grid,
  crop: Crop,
  mask: Uint8Array,
  opts: { blur: number; tolerance: number; minExterior: number; minHole: number }
) => {
  const field = blur(mask, crop.w, crop.h, opts.blur)
  const rings = traceRings(field, crop.w, crop.h, 0.5)
  const polygons = nestRings(rings)
  return toGeoPolygons(
    polygons,
    ([px, py]) => pixelToWorld(grid, crop.x0 + px, crop.y0 + py),
    toLngLat,
    opts
  )
}

const polygonFeatures = (polys: Array<Array<Array<Pt>>>, properties: Feature["properties"]): Array<Feature> =>
  polys.map((coordinates) => ({ type: "Feature", properties, geometry: { type: "Polygon", coordinates } }))

// ---------------------------------------------------------------------------
// Roads & paths

const roadFeatures = (raw: unknown): Array<Feature> => {
  const regions = (raw as { regions?: unknown })?.regions
  if (!regions || typeof regions !== "object") throw new Error("road graph has no regions")
  return Object.values(regions).flatMap((region) =>
    buildRoads(parseRegion(region)).map((line): Feature => {
      const coords = simplifyLine(line.coords, 0.5).map(([x, y]) => lngLat6(x, y))
      return {
        type: "Feature",
        properties: { gps: line.gps, oneway: line.oneway, class: line.class, z: Math.round(line.z * 10) / 10 },
        geometry: { type: "LineString", coordinates: coords }
      }
    })
  )
}

const isTriple = (p: unknown): p is [number, number, number] =>
  Array.isArray(p) && p.length >= 2 && Number.isFinite(p[0]) && Number.isFinite(p[1])

const pathFeatures = (raw: unknown): Array<Feature> => {
  const shapes = (raw as { shapes?: unknown })?.shapes
  if (!Array.isArray(shapes)) throw new Error("road-shapes has no shapes array")
  return shapes.flatMap((s: unknown): Array<Feature> => {
    const { from, to, via } = s as { from?: unknown; to?: unknown; via?: unknown }
    const pts = [from, ...(Array.isArray(via) ? via : []), to].filter(isTriple)
    if (pts.length < 2) return []
    const coords = simplifyLine(pts.map((p): Pt => [p[0], p[1]]), 0.5).map(([x, y]) => lngLat6(x, y))
    return [{ type: "Feature", properties: { kind: "path" }, geometry: { type: "LineString", coordinates: coords } }]
  })
}

// ---------------------------------------------------------------------------
// Preview

const known: ReadonlyArray<readonly [string, number, number]> = [
  ["Vice Regal Hotel", 1409, 2803],
  ["Port Gellhorn", -6500, 3967]
]

/** Even-odd point-in-polygon over GeoJSON polygons (lng/lat). */
const onLand = (features: ReadonlyArray<Feature>, p: Pt) =>
  features.some((f) => {
    if (f.geometry.type !== "Polygon") return false
    let inside = false
    for (const ring of f.geometry.coordinates) {
      for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
        const [xi, yi] = ring[i]!
        const [xj, yj] = ring[j]!
        if ((yi > p[1]) !== (yj > p[1]) && p[0] < ((xj - xi) * (p[1] - yi)) / (yj - yi) + xi) inside = !inside
      }
    }
    return inside
  })

const coverColour = {
  urban: [205, 200, 222],
  vegetation: [120, 170, 110],
  sand: [232, 214, 160],
  wetland: [90, 150, 140]
} as const satisfies Record<string, readonly [number, number, number]>
const roadColour = { major: [230, 120, 40], minor: [255, 255, 255], track: [140, 90, 60] } as const

const renderPreview = async (
  grid: Grid,
  tiles: Parameters<typeof decodeRgbPreview>[1],
  bounds: { minX: number; minY: number; maxX: number; maxY: number },
  layers: { land: Array<Feature>; landcover: Array<Feature>; roads: Array<Feature>; paths: Array<Feature> }
) => {
  const factor = 2 // reference sampling (8 m/px at z3)
  const ref = await decodeRgbPreview(grid, tiles, factor)
  const mpp = grid.metresPerPixel * factor
  const w = Math.ceil((bounds.maxX - bounds.minX) / mpp)
  const h = Math.ceil((bounds.maxY - bounds.minY) / mpp)
  const project = (p: ReadonlyArray<number>): [number, number] => [
    (p[0]! * METRES_PER_DEGREE - bounds.minX) / mpp,
    (bounds.maxY - p[1]! * METRES_PER_DEGREE) / mpp
  ]
  const c = makeCanvas(w, h, project, [40, 110, 160])
  for (const f of layers.land) if (f.geometry.type === "Polygon") fillPolygon(c, f.geometry.coordinates, [215, 215, 200])
  for (const f of layers.landcover) {
    if (f.geometry.type !== "Polygon") continue
    fillPolygon(c, f.geometry.coordinates, coverColour[f.properties.kind as keyof typeof coverColour])
  }
  for (const f of layers.paths) if (f.geometry.type === "LineString") strokeLine(c, f.geometry.coordinates, [200, 60, 200], 0.8)
  for (const cls of ["track", "minor", "major"] as const) {
    for (const f of layers.roads) {
      if (f.geometry.type === "LineString" && f.properties.class === cls) strokeLine(c, f.geometry.coordinates, roadColour[cls], 0.9)
    }
  }
  for (const [, x, y] of known) dot(c, lngLat6(x, y), [255, 0, 0], 4)
  // Side-by-side: vectors | reference raster, same scale.
  const W = w * 2 + 8
  const out = new Uint8Array(W * h * 3)
  const ox = Math.round((bounds.minX + 16384) / mpp)
  const oy = Math.round((16384 - bounds.maxY) / mpp)
  for (let y = 0; y < h; y++) {
    out.set(c.rgb.subarray(y * w * 3, (y + 1) * w * 3), y * W * 3)
    const sy = oy + y
    if (sy < 0 || sy >= ref.size) continue
    for (let x = 0; x < w; x++) {
      const sx = ox + x
      if (sx < 0 || sx >= ref.size) continue
      out.set(ref.rgb.subarray((sy * ref.size + sx) * 3, (sy * ref.size + sx) * 3 + 3), (y * W + w + 8 + x) * 3)
    }
  }
  return encodePng(out, W, h)
}

// ---------------------------------------------------------------------------

const runTippecanoe = (dir: string, files: Record<string, string>) =>
  Effect.tryPromise(async () => {
    const out = `${dir}/leonida.pmtiles`
    const args = [
      "tippecanoe", "-o", out, "--force", "--quiet",
      "-Z9", "-z16",
      "--no-feature-limit", "--no-tile-size-limit",
      "--detect-shared-borders", "--simplification=2",
      "--name=Leonida basemap", "--attribution=Derived from GTAVIMap road data and gtadb.org map imagery",
      ...Object.entries(files).flatMap(([layer, file]) => ["-L", `${layer}:${file}`])
    ]
    const proc = Bun.spawn(args, { stdout: "pipe", stderr: "pipe" })
    const [code, stderr] = await Promise.all([proc.exited, new Response(proc.stderr).text()])
    if (code !== 0) throw new Error(`tippecanoe exited ${code}: ${stderr.slice(0, 2000)}`)
    return out
  })

const program = Effect.gen(function*() {
  const fs = yield* FileSystem.FileSystem
  const path = yield* Path.Path
  const grid = gridFor(zoom)
  yield* Console.log(`Basemap: tile zoom ${zoom} (${grid.metresPerPixel} m/px, ${grid.size}² px)`)

  const { tiles, fetched } = yield* fetchTiles(zoom)
  yield* Console.log(`  tiles: ${tiles.length} (${fetched} downloaded)`)
  const classes = yield* Effect.promise(() => decodeClasses(grid, tiles))
  const masks = yield* timed("masks", () => buildMasks(grid, classes))

  const landPolys = yield* timed("land vectors", () =>
    vectorise(grid, masks.crop, masks.land, { blur: 1, tolerance: 4, minExterior: 400, minHole: 400 }))
  const land = polygonFeatures(landPolys, { kind: "land" })
  const landcover = yield* timed("landcover vectors", () =>
    (["vegetation", "sand", "wetland", "urban"] as const).flatMap((kind) =>
      polygonFeatures(
        vectorise(grid, masks.crop, masks.cover[kind], { blur: 2, tolerance: 6, minExterior: 2000, minHole: 1000 }),
        { kind }
      )
    ))

  const roadGraph: unknown = JSON.parse(yield* fs.readFileString(path.join(cacheDir, "gtavimap/road-graph.json")))
  const roadShapes: unknown = JSON.parse(yield* fs.readFileString(path.join(cacheDir, "gtavimap/road-shapes.json")))
  const roads = yield* timed("roads", () => roadFeatures(roadGraph))
  const paths = pathFeatures(roadShapes)

  // Land extent in world metres.
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity
  for (const f of land) {
    if (f.geometry.type !== "Polygon") continue
    for (const [lng, lat] of f.geometry.coordinates[0]!) {
      const x = lng * METRES_PER_DEGREE
      const y = lat * METRES_PER_DEGREE
      minX = Math.min(minX, x)
      maxX = Math.max(maxX, x)
      minY = Math.min(minY, y)
      maxY = Math.max(maxY, y)
    }
  }
  const bounds = { minX: Math.floor(minX), minY: Math.floor(minY), maxX: Math.ceil(maxX), maxY: Math.ceil(maxY) }

  yield* fs.makeDirectory(outDir, { recursive: true })
  const outputs = { land, landcover, roads, paths }
  const sizes: Record<string, number> = {}
  for (const [name, features] of Object.entries(outputs)) {
    const body = JSON.stringify(collection(features))
    yield* fs.writeFileString(path.join(outDir, `${name}.geojson`), body)
    sizes[`${name}.geojson`] = Buffer.byteLength(body)
  }

  const counts = {
    land: land.length,
    landHoles: land.reduce((s, f) => s + (f.geometry.type === "Polygon" ? f.geometry.coordinates.length - 1 : 0), 0),
    ...Object.fromEntries(
      (["urban", "vegetation", "sand", "wetland"] as const).map((k) => [k, landcover.filter((f) => f.properties.kind === k).length])
    ),
    roads: roads.length,
    roadsByClass: Object.fromEntries(
      (["major", "minor", "track"] as const).map((k) => [k, roads.filter((f) => f.properties.class === k).length])
    ),
    paths: paths.length
  }

  const checks = known.map(([name, x, y]) => ({ name, x, y, onLand: onLand(land, lngLat6(x, y)) }))
  for (const c of checks) yield* Console.log(`  check ${c.name} (${c.x}, ${c.y}): ${c.onLand ? "land" : "WATER"}`)

  if (wantPmtiles && Bun.which("tippecanoe")) {
    const pm = yield* runTippecanoe(
      outDir,
      Object.fromEntries(Object.keys(outputs).map((k) => [k, path.join(outDir, `${k}.geojson`)]))
    )
    sizes["leonida.pmtiles"] = Number((yield* fs.stat(pm)).size)
  } else if (wantPmtiles) {
    yield* Console.log("  tippecanoe not found; skipping leonida.pmtiles")
  }

  const meta = {
    builtAt: new Date().toISOString(),
    tileZoom: zoom,
    metresPerPixel: grid.metresPerPixel,
    metresPerDegree: METRES_PER_DEGREE,
    bounds,
    counts,
    sizes,
    pmtiles: sizes["leonida.pmtiles"] !== undefined
      ? { file: "leonida.pmtiles", layers: Object.keys(outputs), minzoom: 9, maxzoom: 16 }
      : null,
    sources: {
      land: "traced from gtadb.org day-map raster tiles (rolux/gtadb.org), imagery not redistributed",
      roads: "GTAVIMap road-graph (levels.rpf)",
      paths: "GTAVIMap road-shapes (navmeshes.rpf)"
    }
  }
  const metaBody = JSON.stringify(meta)
  yield* fs.writeFileString(path.join(outDir, "meta.json"), metaBody)

  if (previewFile) {
    const png = yield* Effect.promise(() => renderPreview(grid, tiles, bounds, outputs))
    yield* fs.writeFile(previewFile, png)
    yield* Console.log(`  preview: ${previewFile}`)
  }

  const total = Object.values(sizes).reduce((a, b) => a + b, 0) + metaBody.length
  yield* Console.log(`  counts: ${JSON.stringify(counts)}`)
  yield* Console.log(
    `  sizes: ${Object.entries(sizes).map(([k, v]) => `${k} ${(v / 1e6).toFixed(2)} MB`).join(", ")} (total ${(total / 1e6).toFixed(2)} MB)`
  )
})

program.pipe(
  Effect.provide(Layer.mergeAll(BunServices.layer, FetchHttpClient.layer)),
  BunRuntime.runMain
)
