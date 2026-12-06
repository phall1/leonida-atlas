/**
 * Builds the map's vector tiles into `public/tiles/{z}/{x}/{y}.pbf` with
 * tippecanoe: the traced basemap (land, cover, roads, paths), area names and
 * every place, in one tileset. The web map reads nothing else to draw.
 *
 * Places get a tier, and each tier a minimum zoom, so the first view shows a
 * few hundred highlights and detail arrives as you zoom in. `src/web/tiles.json`
 * records `inputs` (a hash of the inputs and this script, to know when to
 * rebuild) and `version` (a hash of the tiles themselves); the map adds the
 * version to tile URLs, so tiles can be cached forever, and a rebuild that
 * changes no tile keeps browser caches.
 *
 *   bun scripts/build-tiles.ts           rebuild when the inputs changed
 *   bun scripts/build-tiles.ts --force   rebuild anyway
 *
 * Run by `bun run assets`. Without tippecanoe on PATH it fails if the tiles
 * are stale, rather than deploy a map that disagrees with the data.
 */
import { mkdir, rm } from "node:fs/promises"
import { GLYPHS } from "../src/web/icons.ts"
import { TILE_BOUNDS } from "../src/web/shell.ts"

type Position = { readonly x: number; readonly y: number }
type Atlas = {
  readonly layers: ReadonlyArray<{ readonly id: string; readonly color: string }>
  readonly categories: ReadonlyArray<{ readonly id: string; readonly layer: string; readonly name: string }>
  readonly regions: ReadonlyArray<{ readonly name: string; readonly kind: string; readonly position: Position; readonly importance: number }>
  readonly places: ReadonlyArray<{ readonly id: string; readonly name: string; readonly category: string; readonly position: Position }>
}
type Feature = { readonly type: "Feature"; readonly properties: Record<string, unknown>; readonly geometry: unknown }
type Collection = { readonly features: ReadonlyArray<Feature> }

const root = new URL("../", import.meta.url).pathname
const outDir = `${root}public/tiles`
const metaFile = `${root}src/web/tiles.json`
const METRES_PER_DEGREE = 111_319.490_793 // keep in sync with src/domain/World.ts
const MAX_ZOOM = 16

/**
 * Tier 0 is what a player wants to see first: the big scores, guns, mods,
 * rare cars and animals, hideouts. Tier 1 arrives at zoom 12, tier 2 at 13,
 * tier 3 (thousands of spawns, stops, pumps and minor landmarks) at 15.
 */
const TIER_0 = new Set([
  "big-banks", "banks", "high-end-jewelry-stores", "contacts", "gun-stores", "mod-shops", "pay-n-spray", "purchasable-garages",
  "standout-vehicles", "spawn-hyper", "wildlife-legendary", "kentons-treasures", "landmark-safehouses", "landmark-airports",
  "landmark-racetracks", "presidential-bunkers", "ufo-abduction"
])
const TIER_3 = new Set([
  "bus-stops", "fuel-pumps", "electric-chargers", "atms", "landmark-landmarks-other", "wildlife-land-air", "wildlife-aquatic", "wildlife-pets",
  "spawn-boat", "spawn-trailer", "spawn-industrial", "spawn-pickup", "spawn-van", "spawn-quad-bike", "spawn-bicycle", "spawn-sedan", "spawn-suv",
  "spawn-utility", "spawn-bus", "spawn-law-enforcement", "spawn-truck", "spawn-other", "spawn-drone", "spawn-compact", "spawn-motorcycle", "spawn-off-road"
])
const TIER_2_LAYERS = new Set(["food", "transit", "encounters", "amenities", "landmarks", "wildlife", "vehicles"])
const tierOf = (category: string, layer: string) =>
  TIER_0.has(category) ? 0 : TIER_3.has(category) ? 3 : TIER_2_LAYERS.has(layer) ? 2 : 1
const TIER_MINZOOM = [0, 12, 13, 15] as const

/** Area names: cities and big islands from the start, then districts, then neighbourhoods. */
const LABEL_MINZOOM: Record<string, number | undefined> = { city: 0, island: 11, nature: 12, district: 12, neighborhood: 13 }

const INPUT_FILES = ["src/web/icons.ts", "src/web/shell.ts", "public/basemap/land.geojson", "public/basemap/landcover.geojson", "public/basemap/roads.geojson", "public/basemap/paths.geojson", "data/atlas.json", "scripts/build-tiles.ts"]

const hashInputs = async () => {
  const hasher = new Bun.CryptoHasher("sha256")
  for (const file of INPUT_FILES) hasher.update(await Bun.file(`${root}${file}`).arrayBuffer())
  return hasher.digest("hex").slice(0, 12)
}

const lngLat = (p: Position) => [Math.round((p.x / METRES_PER_DEGREE) * 1e7) / 1e7, Math.round((p.y / METRES_PER_DEGREE) * 1e7) / 1e7]
const point = (p: Position, properties: Record<string, unknown>, minzoom: number) =>
  ({ type: "Feature", tippecanoe: { minzoom }, properties, geometry: { type: "Point", coordinates: lngLat(p) } })

const readCollection = async (file: string) => (await Bun.file(`${root}public/basemap/${file}`).json()) as Collection
const seq = (features: Iterable<unknown>) => {
  const lines: Array<string> = []
  for (const f of features) lines.push(JSON.stringify(f))
  return lines.join("\n") + "\n"
}
const withMinzoom = (f: Feature, minzoom: number, properties: Record<string, unknown>) => ({ ...f, tippecanoe: { minzoom }, properties })

const build = async (inputs: string) => {
  const atlas = (await Bun.file(`${root}data/atlas.json`).json()) as Atlas
  const categories = new Map(atlas.categories.map((c) => [c.id, c]))
  const tmp = `${root}.cache/tiles-build`
  await rm(tmp, { recursive: true, force: true })
  await mkdir(tmp, { recursive: true })

  const land = await readCollection("land.geojson")
  const cover = await readCollection("landcover.geojson")
  const roads = await readCollection("roads.geojson")
  const paths = await readCollection("paths.geojson")
  const roadZoom: Record<string, number> = { major: 0, minor: 12, track: 13 }

  const places = atlas.places.flatMap((p) => {
    const category = categories.get(p.category)
    if (!category) return []
    const tier = tierOf(p.category, category.layer)
    // Highlights carry their blip: a category glyph where there is one, else the layer's.
    const icon = tier === 0 ? { i: GLYPHS[`c:${p.category}`] ? `c:${p.category}` : `l:${category.layer}` } : {}
    return [point(p.position, { id: p.id, n: p.name, c: p.category, cn: category.name, l: category.layer, t: tier, ...icon }, TIER_MINZOOM[tier])]
  })
  const labels = atlas.regions.flatMap((r) => {
    const minzoom = LABEL_MINZOOM[r.kind]
    return minzoom === undefined ? [] : [point(r.position, { n: r.name, k: r.kind, r: r.importance }, minzoom)]
  })

  const files: Record<string, string> = {
    land: seq(land.features.map((f) => withMinzoom(f, 0, {}))),
    cover: seq(cover.features.map((f) => withMinzoom(f, 0, { k: f.properties.kind }))),
    roads: seq(roads.features.map((f) => withMinzoom(f, roadZoom[String(f.properties.class)] ?? 12, { c: f.properties.class }))),
    paths: seq(paths.features.map((f) => withMinzoom(f, 14, {}))),
    places: seq(places),
    labels: seq(labels)
  }
  for (const [name, body] of Object.entries(files)) await Bun.write(`${tmp}/${name}.geojsonl`, body)

  await rm(outDir, { recursive: true, force: true })
  const args = [
    "tippecanoe", "-e", outDir, "--force", "--quiet", "-Z", "9", "-z", String(MAX_ZOOM),
    "--no-tile-compression", "--no-feature-limit", "--no-tile-size-limit", "--drop-rate=1",
    // Low zooms: coarser grid, so the whole-island tiles stay small.
    "--low-detail=10", "--full-detail=12", "--minimum-detail=8", "--simplification=2", "--detect-shared-borders",
    "--no-tiny-polygon-reduction-at-maximum-zoom", "--buffer=8", "--coalesce", "--reorder",
    ...Object.keys(files).flatMap((name) => ["-L", `${name}:${tmp}/${name}.geojsonl`])
  ]
  const proc = Bun.spawnSync(args, { stdout: "inherit", stderr: "inherit" })
  if (proc.exitCode !== 0) throw new Error(`tippecanoe exited with ${proc.exitCode}`)
  await rm(`${outDir}/metadata.json`, { force: true })
  // Sea tiles inside the map's source bounds are empty files: the map asks for them, and a missing
  // file would get the site's HTML back.
  let empty = 0
  for (let z = 9; z <= MAX_ZOOM; z++) {
    const n = 2 ** z
    const tx = (x: number) => Math.floor(((x / METRES_PER_DEGREE + 180) / 360) * n)
    const ty = (y: number) => {
      const r = (y / METRES_PER_DEGREE) * Math.PI / 180
      return Math.floor(((1 - Math.log(Math.tan(r) + 1 / Math.cos(r)) / Math.PI) / 2) * n)
    }
    for (let x = tx(TILE_BOUNDS.minX); x <= tx(TILE_BOUNDS.maxX); x++) {
      for (let y = ty(TILE_BOUNDS.maxY); y <= ty(TILE_BOUNDS.minY); y++) {
        const file = Bun.file(`${outDir}/${z}/${x}/${y}.pbf`)
        if (await file.exists()) continue
        await Bun.write(file, new Uint8Array(0))
        empty++
      }
    }
  }
  await rm(tmp, { recursive: true, force: true })

  const glob = new Bun.Glob("*/*/*.pbf")
  let count = 0
  let bytes = 0
  const content = new Bun.CryptoHasher("sha256")
  for (const file of [...glob.scanSync(outDir)].sort()) {
    const data = await Bun.file(`${outDir}/${file}`).arrayBuffer()
    content.update(file).update(data)
    count++
    bytes += data.byteLength
  }
  const version = content.digest("hex").slice(0, 12)
  const colors = Object.fromEntries(atlas.layers.map((l) => [l.id, l.color]))
  const meta = { version, inputs, minzoom: 9, maxzoom: MAX_ZOOM, tiles: count, bytes, places: places.length, labels: labels.length, colors }
  await Bun.write(metaFile, JSON.stringify(meta, null, 2) + "\n")
  console.log(`tiles ${version}: ${count} tiles (${empty} empty sea tiles), ${(bytes / 1e6).toFixed(2)} MB, ${places.length} places, ${labels.length} labels`)
}

const inputs = await hashInputs()
const current = (await Bun.file(metaFile).exists()) ? ((await Bun.file(metaFile).json()) as { inputs?: string }).inputs : undefined
if (current === inputs && !process.argv.includes("--force")) {
  console.log(`tiles ${inputs}: up to date`)
} else if (!Bun.which("tippecanoe")) {
  console.error(`tiles are stale (${current ?? "none"} != ${inputs}) and tippecanoe is not installed. Install it (brew install tippecanoe, apt install tippecanoe) and run bun scripts/build-tiles.ts.`)
  process.exit(1)
} else {
  await build(inputs)
}
