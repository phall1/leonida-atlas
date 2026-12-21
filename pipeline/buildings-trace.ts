/**
 * Traces building footprints from the gtadb.org day-map tiles (zoom 6, 0.5 m a
 * pixel) into `data/buildings/gtadb.json`. The map draws every building as a
 * blue-grey shape; this reads those pixels, cleans the mask and traces each
 * shape's outline. The tiles are a colour reference only, cached under
 * `.cache/tiles/day/6/` and never shipped, exactly as the basemap is traced.
 *
 *   bun run buildings:trace [--only x,y] [--preview out.png]
 *
 * Heights are not in the map: every traced footprint is `unknown` here. The
 * world build gives it a height from the evidence in `data/buildings/heights/`
 * when some lies inside it.
 *
 * `--only x,y` traces the one block holding game point (x, y) and, with
 * `--preview`, writes the tiles with the traced outlines over them to check by eye.
 */
import { BunRuntime, BunServices } from "@effect/platform-bun"
import { Effect, Layer } from "effect"
import { FetchHttpClient } from "effect/http"
import jpeg from "jpeg-js"
import { type Building, type BuildingsFile, buildingProblems, footprintProblems } from "./domain/Buildings.ts"
import { type Ring, signedArea, simplifyRing, traceRings } from "./basemap/geometry.ts"
import { blur, closeMask, dropSmall, encodePng, morph, openMask, TILE, WORLD_HALF } from "./basemap/raster.ts"
import { fetchTiles, type TileRef } from "./basemap/tiles.ts"
import { ATLAS_JSON, BASEMAP, BUILDINGS } from "./paths.ts"
import { METRES_PER_DEGREE } from "./world/format.ts"

const ZOOM = 6
const METRES_PER_PIXEL = 32 / 2 ** ZOOM
/** Tiles per block side, and the margin of tiles traced around it so a building on the edge is whole. */
const BLOCK = 16
const MARGIN = 3
/** Smallest footprint kept, m². Smaller shapes are map symbols and text, not buildings. */
const MIN_AREA = 12
const OUT = `${BUILDINGS}/gtadb.json`
/** Narrower than this on average (2 × area / perimeter, metres), a shape is a road or bridge edge, not a building. */
const MIN_WIDTH = 4

/** Below this mean width a shape on a road is a carriageway edge; wider shapes are buildings even where the road graph runs through them (garages, drive-throughs). */
const NARROW = 8

const meanWidth = (ring: ReadonlyArray<readonly [number, number]>) => {
  let [area, perimeter] = [0, 0]
  for (let i = 0; i < ring.length; i++) {
    const [a, b] = [ring[i]!, ring[(i + 1) % ring.length]!]
    area += a[0] * b[1] - b[0] * a[1]
    perimeter += Math.hypot(b[0] - a[0], b[1] - a[1])
  }
  return Math.abs(area) / perimeter
}

const arg = (flag: string) => {
  const i = process.argv.indexOf(flag)
  return i >= 0 ? process.argv[i + 1] : undefined
}

/**
 * The day map's building fill: a grey with a clear blue cast, lighter than
 * water and less saturated. Ground is a near-neutral grey, roads near white.
 */
export const isBuilding = (r: number, g: number, b: number) => {
  const cast = b - r
  return cast >= 24 && cast < 56 && b >= g + 8 && r >= 96 && r <= 200 && b <= 228
}

/** Water, as the basemap classifies it: strongly blue. */
const isWater = (r: number, g: number, b: number) => b - r >= 56 && b >= g - 8

/** Colour (5 bits a channel) → 1 building, 2 water, 0 anything else. */
const lut = (() => {
  const t = new Uint8Array(1 << 15)
  for (let i = 0; i < t.length; i++) {
    const [r, g, b] = [((i >> 10) & 31) * 8 + 4, ((i >> 5) & 31) * 8 + 4, (i & 31) * 8 + 4]
    t[i] = isBuilding(r, g, b) ? 1 : isWater(r, g, b) ? 2 : 0
  }
  return t
})()

type Block = { readonly bx: number; readonly by: number }

/** Decodes the block (plus margin) into a building mask, and optionally its colours. */
const decodeBlock = async (tiles: Map<string, TileRef>, block: Block, keepRgb: boolean) => {
  const span = BLOCK + MARGIN * 2
  const size = span * TILE
  const mask = new Uint8Array(size * size)
  const water = new Uint8Array(size * size)
  const rgb = keepRgb ? new Uint8Array(size * size * 3) : undefined
  const col0 = block.bx * BLOCK - MARGIN
  const row0 = block.by * BLOCK - MARGIN
  for (let r = 0; r < span; r++) {
    for (let c = 0; c < span; c++) {
      const tile = tiles.get(`${row0 + r},${col0 + c}`)
      if (!tile) continue
      const img = jpeg.decode(await Bun.file(tile.file).bytes(), { useTArray: true, formatAsRGBA: false, maxResolutionInMP: 1 })
      for (let y = 0; y < TILE; y++) {
        let o = (r * TILE + y) * size + c * TILE
        let i = y * TILE * 3
        for (let x = 0; x < TILE; x++, o++, i += 3) {
          const kind = lut[((img.data[i]! >> 3) << 10) | ((img.data[i + 1]! >> 3) << 5) | (img.data[i + 2]! >> 3)]!
          mask[o] = kind === 1 ? 1 : 0
          water[o] = kind === 2 ? 1 : 0
          if (rgb) rgb.set([img.data[i]!, img.data[i + 1]!, img.data[i + 2]!], o * 3)
        }
      }
    }
  }
  return { size, mask, water, rgb, px0: col0 * TILE, py0: row0 * TILE }
}

const round = (v: number) => Math.round(v * 100) / 100

/** Drops vertices that sit on the line through their neighbours (within `tolerance` m). */
const dropCollinear = (ring: Ring, tolerance: number): Ring => {
  let out = ring
  for (let changed = true; changed && out.length > 3;) {
    changed = false
    for (let i = 0; i < out.length && out.length > 3; i++) {
      const a = out[(i + out.length - 1) % out.length]!
      const b = out[i]!
      const c = out[(i + 1) % out.length]!
      const len = Math.hypot(c[0] - a[0], c[1] - a[1])
      const off = len === 0 ? 0 : Math.abs((c[0] - a[0]) * (a[1] - b[1]) - (a[0] - b[0]) * (c[1] - a[1])) / len
      if (off < tolerance) {
        out = [...out.slice(0, i), ...out.slice(i + 1)]
        changed = true
      }
    }
  }
  return out
}

/** Footprints (game metres, counter-clockwise, open) whose centre lies in the block's core. */
export const traceBlock = (decoded: Awaited<ReturnType<typeof decodeBlock>>, onRoad: (footprint: ReadonlyArray<readonly [number, number]>) => boolean = () => false) => {
  const { size, px0, py0 } = decoded
  // Shorelines are drawn with a band in the building colour: drop what lies next to water.
  const water = morph(decoded.water, size, size, 4, "dilate")
  const land = decoded.mask.map((v, i) => (v === 1 && water[i] === 0 ? 1 : 0))
  // Text, outlines and the edges of roads and bridges are thin: an opening removes
  // them. A light blur then lets the outline follow the edge, not the JPEG noise.
  const mask = blur(dropSmall(openMask(closeMask(land, size, size, 1), size, size, 3), size, size, 1, MIN_AREA / METRES_PER_PIXEL ** 2), size, size, 1)
  const core = { min: MARGIN * TILE, max: (MARGIN + BLOCK) * TILE }
  const out: Array<Array<readonly [number, number]>> = []
  for (const ring of traceRings(mask, size, size, 0.5)) {
    if (signedArea(ring) <= 0) continue // holes: courtyards are dropped
    let [cx, cy] = [0, 0]
    for (const [x, y] of ring) {
      cx += x
      cy += y
    }
    cx /= ring.length
    cy /= ring.length
    if (cx < core.min || cx >= core.max || cy < core.min || cy >= core.max) continue
    const open = ring.length > 1 && ring[0]![0] === ring.at(-1)![0] && ring[0]![1] === ring.at(-1)![1] ? ring.slice(0, -1) : ring
    const world: Ring = open.map(([x, y]) => [
      -WORLD_HALF + (px0 + x) * METRES_PER_PIXEL,
      WORLD_HALF - (py0 + y) * METRES_PER_PIXEL
    ])
    // Simplify as far as the shape allows: a tolerance that makes it cross itself is too coarse for it.
    // Pixel space has y down, so traced exteriors come out clockwise in game space: turn them.
    // Larger shapes take a coarser tolerance: a straight wall, not the JPEG's ripple along it.
    const coarse = Math.min(2, Math.max(1, Math.sqrt(Math.abs(signedArea(world))) / 40))
    const footprint = [coarse, 1, 0.6, 0.3]
      .map((t) => dropCollinear(simplifyRing(world, t), t / 2).map(([x, y]) => [round(x), round(y)] as const).reverse())
      .find((f) => footprintProblems(f).length === 0)
    if (!footprint || meanWidth(footprint) < MIN_WIDTH || (meanWidth(footprint) < NARROW && onRoad(footprint))) continue
    out.push(footprint)
  }
  return out
}

/** Half the width of a road of each class, metres: the carriageway a building never stands on. */
const ROAD_HALF_WIDTH: Record<string, number> = { major: 7, minor: 4.5, track: 2.5 }

/**
 * Whether a shape lies mostly on the road network (`data/basemap/roads.geojson`):
 * bridges and flyovers share the building colour. Samples the shape on a 2 m grid.
 */
export const roadCover = (lines: ReadonlyArray<{ readonly half: number; readonly points: ReadonlyArray<readonly [number, number]> }>) => {
  const CELL = 32
  const grid = new Map<string, Array<readonly [number, number, number, number, number]>>()
  for (const { half, points } of lines) {
    for (let i = 1; i < points.length; i++) {
      const [a, b] = [points[i - 1]!, points[i]!]
      for (let cx = Math.floor((Math.min(a[0], b[0]) - half) / CELL); cx <= Math.floor((Math.max(a[0], b[0]) + half) / CELL); cx++) {
        for (let cy = Math.floor((Math.min(a[1], b[1]) - half) / CELL); cy <= Math.floor((Math.max(a[1], b[1]) + half) / CELL); cy++) {
          const key = `${cx},${cy}`
          const list = grid.get(key) ?? []
          list.push([a[0], a[1], b[0], b[1], half])
          grid.set(key, list)
        }
      }
    }
  }
  const onCarriageway = (x: number, y: number) =>
    (grid.get(`${Math.floor(x / CELL)},${Math.floor(y / CELL)}`) ?? []).some(([ax, ay, bx, by, half]) => {
      const [dx, dy] = [bx - ax, by - ay]
      const t = Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1)))
      return Math.hypot(x - ax - t * dx, y - ay - t * dy) < half
    })
  return (footprint: ReadonlyArray<readonly [number, number]>) => {
    const xs = footprint.map((p) => p[0])
    const ys = footprint.map((p) => p[1])
    let [inside, covered] = [0, 0]
    for (let x = Math.min(...xs) + 1; x < Math.max(...xs); x += 2) {
      for (let y = Math.min(...ys) + 1; y < Math.max(...ys); y += 2) {
        if (!insideRing(footprint, x, y)) continue
        inside++
        if (onCarriageway(x, y)) covered++
      }
    }
    return inside > 0 && covered / inside > 0.5
  }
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

const loadRoads = async () => {
  const roads = (await Bun.file(`${BASEMAP}/roads.geojson`).json()) as {
    features: Array<{ properties: { class: string }; geometry: { type: string; coordinates: Array<[number, number]> | Array<Array<[number, number]>> } }>
  }
  return roadCover(roads.features.flatMap((f) => {
    const half = ROAD_HALF_WIDTH[f.properties.class] ?? 4
    const parts = f.geometry.type === "MultiLineString" ? (f.geometry.coordinates as Array<Array<[number, number]>>) : [f.geometry.coordinates as Array<[number, number]>]
    return parts.map((line) => ({ half, points: line.map(([lng, lat]) => [lng * METRES_PER_DEGREE, lat * METRES_PER_DEGREE] as const) }))
  }))
}

const idFor = (used: Set<string>, ring: ReadonlyArray<readonly [number, number]>) => {
  const cx = ring.reduce((a, p) => a + p[0], 0) / ring.length
  const cy = ring.reduce((a, p) => a + p[1], 0) / ring.length
  const base = `${cx < 0 ? "w" : "e"}${Math.abs(Math.round(cx))}-${cy < 0 ? "s" : "n"}${Math.abs(Math.round(cy))}`
  let id = `gtadb:${base}`
  for (let k = 2; used.has(id); k++) id = `gtadb:${base}-${k}`
  used.add(id)
  return id
}

const preview = (decoded: Awaited<ReturnType<typeof decodeBlock>>, footprints: ReadonlyArray<ReadonlyArray<readonly [number, number]>>) => {
  const { size, rgb, px0, py0 } = decoded
  const img = rgb!.slice()
  const plot = (x: number, y: number) => {
    const px = Math.round((x + WORLD_HALF) / METRES_PER_PIXEL - px0)
    const py = Math.round((WORLD_HALF - y) / METRES_PER_PIXEL - py0)
    if (px >= 0 && py >= 0 && px < size && py < size) img.set([230, 30, 60], (py * size + px) * 3)
  }
  for (const f of footprints) {
    for (let i = 0; i < f.length; i++) {
      const [a, b] = [f[i]!, f[(i + 1) % f.length]!]
      const steps = Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / (METRES_PER_PIXEL / 2))
      for (let s = 0; s <= steps; s++) plot(a[0] + ((b[0] - a[0]) * s) / steps, a[1] + ((b[1] - a[1]) * s) / steps)
    }
  }
  return encodePng(img, size, size)
}

const main = Effect.gen(function*() {
  const { tiles } = yield* fetchTiles(ZOOM)
  const byKey = new Map(tiles.map((t) => [`${t.row},${t.col}`, t]))
  const only = arg("--only")?.split(",").map(Number)
  const blockOf = (row: number, col: number): Block => ({ bx: Math.floor(col / BLOCK), by: Math.floor(row / BLOCK) })
  const blocks = only
    ? [blockOf(Math.floor((WORLD_HALF - only[1]!) / METRES_PER_PIXEL / TILE), Math.floor((only[0]! + WORLD_HALF) / METRES_PER_PIXEL / TILE))]
    : [...new Map(tiles.map((t) => blockOf(t.row, t.col)).map((b) => [`${b.bx},${b.by}`, b])).values()]
  const onRoad = yield* Effect.promise(loadRoads)
  const footprints: Array<ReadonlyArray<readonly [number, number]>> = []
  for (const [i, block] of blocks.entries()) {
    const decoded = yield* Effect.promise(() => decodeBlock(byKey, block, arg("--preview") !== undefined))
    const traced = traceBlock(decoded, onRoad)
    footprints.push(...traced)
    if (arg("--preview")) yield* Effect.promise(() => Bun.write(arg("--preview")!, preview(decoded, traced)))
    if (i % 10 === 0) console.log(`block ${i + 1}/${blocks.length}: ${footprints.length} footprints`)
  }
  if (only) {
    console.log(`${footprints.length} footprints in the block`)
    return
  }
  // A stable order (north to south, west to east) keeps diffs small between runs.
  const centre = (f: ReadonlyArray<readonly [number, number]>) => [f.reduce((a, p) => a + p[0], 0) / f.length, f.reduce((a, p) => a + p[1], 0) / f.length] as const
  footprints.sort((a, b) => centre(b)[1] - centre(a)[1] || centre(a)[0] - centre(b)[0])
  const used = new Set<string>()
  const buildings: Array<Building> = footprints.map((footprint) => ({ id: idFor(used, footprint), footprint: footprint.map(([x, y]) => [x, y] as const), height: { status: "unknown" } }))
  const file: BuildingsFile = { $schema: "./schema.json", source: "gtadb", buildings }
  const atlas = (yield* Effect.promise(() => Bun.file(ATLAS_JSON).json())) as { sources: Array<{ id: string }>; places: Array<{ id: string }> }
  const problems = buildingProblems(file, { sources: new Set(atlas.sources.map((s) => s.id)), places: new Set(atlas.places.map((p) => p.id)) })
  if (problems.length > 0) throw new Error(`traced footprints fail the contract:\n  ${problems.slice(0, 20).join("\n  ")}`)
  // One building a line: a file this size stays diffable.
  const lines = buildings.map((b) => `    ${JSON.stringify(b)}`).join(",\n")
  yield* Effect.promise(() => Bun.write(OUT, `{\n  "$schema": "./schema.json",\n  "source": "gtadb",\n  "buildings": [\n${lines}\n  ]\n}\n`))
  console.log(`${OUT}: ${buildings.length} footprints`)
})

if (import.meta.main) main.pipe(Effect.provide(Layer.mergeAll(BunServices.layer, FetchHttpClient.layer)), BunRuntime.runMain)
