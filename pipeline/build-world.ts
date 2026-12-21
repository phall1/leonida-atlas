/**
 * Builds the 2D map's geometry for the GPU renderer: the whole island in two
 * binary packs (plus the place ids), written to `data/world/map/`.
 *
 * - `lo`: what the first view needs — simplified land, cover and the main
 *   roads, area names, and the highlight places (tiers 0 and 1) with their
 *   names and ids. A few hundred KB, fetched with the page.
 * - `hi`: full-detail land, every road, track and path (in grid cells, so the
 *   renderer draws only what is on screen), and the rest of the places.
 *   Fetched once the first view is up.
 *
 * A pack is `[u32 header length][header JSON][sections]`; each section is a
 * typed array at a 4-byte-aligned offset the header names. Positions are
 * Int16 in half metres from the centre of the map (`WORLD.origin`), heights
 * Int16 in decimetres. Polylines are one vertex stream with break vertices
 * (x = -32768) between lines, drawn as instanced segments.
 *
 * `data/world/map/meta.json` records the packs' file names (content hashes, so
 * they are cached forever) and sizes.
 *
 *   bun pipeline/build-world.ts
 */
import earcut from "earcut"
import { mkdir, readdir, rm } from "node:fs/promises"
import { type Pt, simplifyLine, simplifyRing } from "./basemap/geometry.ts"
import { ATLAS_JSON, BASEMAP, MAP_PACKS } from "./paths.ts"

type Position = { readonly x: number; readonly y: number; readonly z?: number }
type Atlas = {
  readonly layers: ReadonlyArray<{ readonly id: string; readonly name: string; readonly color: string; readonly tone: string }>
  readonly categories: ReadonlyArray<{ readonly id: string; readonly layer: string; readonly name: string }>
  readonly regions: ReadonlyArray<{ readonly name: string; readonly kind: string; readonly position: Position; readonly importance: number }>
  readonly places: ReadonlyArray<{ readonly id: string; readonly name: string; readonly category: string; readonly position: Position }>
}
type Geometry = { readonly type: string; readonly coordinates: any }
type Collection = { readonly features: ReadonlyArray<{ readonly properties: Record<string, unknown>; readonly geometry: Geometry }> }

const outDir = MAP_PACKS
const metaFile = `${MAP_PACKS}/meta.json`
const METRES_PER_DEGREE = 111_319.490_793 // keep in sync with domain/World.ts
/** The traced island's extent in game metres (`data/basemap/meta.json` bounds); the packs are centred on it. */
const ISLAND_BOUNDS = { minX: -9600, minY: -7936, maxX: 2432, maxY: 9472 } as const
const ORIGIN = { x: (ISLAND_BOUNDS.minX + ISLAND_BOUNDS.maxX) / 2, y: (ISLAND_BOUNDS.minY + ISLAND_BOUNDS.maxY) / 2 }
const QUANT = 0.5 // metres per Int16 unit
const BREAK = -32768
const GRID = 32 // hi roads are bucketed in GRID x GRID cells

// What a player wants first, then detail by zoom.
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

const COVER_KINDS = ["urban", "vegetation", "sand", "wetland"] as const
const ROAD_CLASSES = ["coast", "major", "minor", "track", "path"] as const
const HEIGHT_CELL = 100 // metres per heightfield texel
const REGION_KINDS = ["city", "island", "nature", "district", "neighborhood"] as const

/** Grid step in Int16 units: the lo pack snaps to 2 m, which a zoomed-out view cannot tell apart and which compresses far better. */
let snap = 1
const q = (metres: number) => Math.max(-32767, Math.min(32767, Math.round(metres / QUANT / snap) * snap))
const fromDegrees = ([lng, lat]: ReadonlyArray<number>): Pt => [lng! * METRES_PER_DEGREE - ORIGIN.x, lat! * METRES_PER_DEGREE - ORIGIN.y]
const read = async (file: string) => (await Bun.file(`${BASEMAP}/${file}`).json()) as Collection

/** A binary pack under construction: named typed-array sections and a JSON header. */
class Pack {
  readonly sections: Array<{ name: string; type: string; data: ArrayBufferView; delta: number }> = []
  readonly header: Record<string, unknown> = {}
  /**
   * With `delta` (the stride), values are stored as differences from the value
   * one stride before, wrapping at the type's width: the reader's running sum
   * restores them exactly, and nearby coordinates compress far better.
   */
  add(name: string, data: Int16Array | Uint8Array | Uint16Array | Uint32Array, delta = 0) {
    if (delta) {
      const out = new (data.constructor as Int16ArrayConstructor)(data.length)
      for (let i = 0; i < data.length; i++) out[i] = data[i]! - (i >= delta ? data[i - delta]! : 0)
      data = out
    }
    this.sections.push({ name, type: data.constructor.name, data, delta })
  }
  bytes() {
    const sections: Record<string, { offset: number; length: number; type: string; delta?: number }> = {}
    let offset = 0
    for (const s of this.sections) {
      sections[s.name] = { offset, length: s.data.byteLength / (s.data as Int16Array).BYTES_PER_ELEMENT, type: s.type, ...(s.delta ? { delta: s.delta } : {}) }
      offset += Math.ceil(s.data.byteLength / 4) * 4
    }
    let json = new TextEncoder().encode(JSON.stringify({ ...this.header, sections }))
    const pad = (4 - (json.byteLength % 4)) % 4
    json = new TextEncoder().encode(JSON.stringify({ ...this.header, sections }) + " ".repeat(pad))
    const out = new Uint8Array(4 + json.byteLength + offset)
    new DataView(out.buffer).setUint32(0, json.byteLength, true)
    out.set(json, 4)
    let at = 4 + json.byteLength
    for (const s of this.sections) {
      out.set(new Uint8Array(s.data.buffer, s.data.byteOffset, s.data.byteLength), at)
      at += Math.ceil(s.data.byteLength / 4) * 4
    }
    return out
  }
}

/** Triangulates polygons (outer ring + holes, in metres) into Int16 vertices and Uint32 indices. */
const triangulate = (polygons: ReadonlyArray<ReadonlyArray<ReadonlyArray<Pt>>>) => {
  const verts: Array<number> = []
  const index: Array<number> = []
  for (const rings of polygons) {
    const flat: Array<number> = []
    const holes: Array<number> = []
    rings.forEach((ring, i) => {
      if (i > 0) holes.push(flat.length / 2)
      for (const [x, y] of ring) flat.push(q(x), q(y))
    })
    const base = verts.length / 2
    for (const t of earcut(flat, holes)) index.push(base + t)
    verts.push(...flat)
  }
  return { verts: Int16Array.from(verts), index: indexArray(index, verts.length / 2) }
}

const indexArray = (index: ReadonlyArray<number>, vertices: number) => (vertices <= 65536 ? Uint16Array.from(index) : Uint32Array.from(index))

const polygonsOf = (g: Geometry): Array<Array<Array<Pt>>> =>
  g.type === "Polygon" ? [g.coordinates.map((r: Array<Array<number>>) => r.map(fromDegrees))] :
  g.type === "MultiPolygon" ? g.coordinates.map((p: Array<Array<Array<number>>>) => p.map((r) => r.map(fromDegrees))) : []

const ringArea = (ring: ReadonlyArray<Pt>) => {
  let a = 0
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) a += (ring[j]![0] + ring[i]![0]) * (ring[j]![1] - ring[i]![1])
  return Math.abs(a / 2)
}

/** Simplifies each polygon's rings (closing point dropped) and drops the small ones. */
const simplifyPolygons = (polygons: ReadonlyArray<Array<Array<Pt>>>, tolerance: number, minArea: number) => {
  const out: Array<Array<Array<Pt>>> = []
  for (const rings of polygons) {
    const kept = rings
      .map((r) => (tolerance > 0 ? simplifyRing(r.slice(0, -1), tolerance) : r.slice(0, -1)))
      .filter((r, i) => r.length >= 3 && (i === 0 || ringArea(r) >= minArea / 4))
    if (kept.length && ringArea(kept[0]!) >= minArea) out.push(kept)
  }
  return out
}

type Line = { readonly pts: ReadonlyArray<Pt>; readonly z: number }

/** Polylines as one Int16 [x, y, z] stream with break vertices between lines. */
const stream = (lines: ReadonlyArray<Line>) => {
  const out: Array<number> = []
  for (const line of lines) {
    if (line.pts.length < 2) continue
    if (out.length) out.push(BREAK, 0, 0)
    for (const [x, y] of line.pts) out.push(q(x), q(y), snap > 1 ? 0 : Math.round(line.z * 10))
  }
  return out
}

const land = (await read("land.geojson")).features.flatMap((f) => polygonsOf(f.geometry))
const cover = (await read("landcover.geojson")).features.map((f) => ({ kind: String(f.properties.kind), polygons: polygonsOf(f.geometry) }))
const roads = (await read("roads.geojson")).features.map((f) => ({
  cls: f.properties.class === "major" ? "major" : f.properties.class === "track" ? "track" : "minor",
  z: Number(f.properties.z ?? 0),
  pts: (f.geometry.coordinates as Array<Array<number>>).map(fromDegrees)
}))
const paths = (await read("paths.geojson")).features.flatMap((f) =>
  (f.geometry.type === "MultiLineString" ? f.geometry.coordinates : [f.geometry.coordinates]).map((c: Array<Array<number>>) => ({ cls: "path", z: 0, pts: c.map(fromDegrees) }))
)
const atlas = (await Bun.file(ATLAS_JSON).json()) as Atlas

const layerIndex = new Map(atlas.layers.map((l, i) => [l.id, i]))
const categoryIndex = new Map(atlas.categories.map((c, i) => [c.id, i]))
const layerOfCategory = new Map(atlas.categories.map((c) => [c.id, c.layer]))

/** Z-order of a position on a 128 m grid, so consecutive places are near each other. */
const morton = (p: Position) => {
  const x = Math.max(0, Math.min(255, Math.floor((p.x - ORIGIN.x + 16384) / 128)))
  const y = Math.max(0, Math.min(255, Math.floor((p.y - ORIGIN.y + 16384) / 128)))
  let m = 0
  for (let i = 0; i < 8; i++) m |= (((x >> i) & 1) << (2 * i)) | (((y >> i) & 1) << (2 * i + 1))
  return m
}

/** Places sorted by tier (then layer), so the lo pack holds a prefix of the global order. */
const places = atlas.places
  .map((p) => {
    const layer = layerOfCategory.get(p.category) ?? ""
    return { ...p, layer, tier: tierOf(p.category, layer) }
  })
  .filter((p) => layerIndex.has(p.layer) && categoryIndex.has(p.category))
  .map((p) => ({ ...p, cell: morton(p.position) }))
  .sort((a, b) => a.tier - b.tier || layerIndex.get(a.layer)! - layerIndex.get(b.layer)! || a.cell - b.cell || a.id.localeCompare(b.id))
const loPlaces = places.filter((p) => p.tier <= 1)
const hiPlaces = places.filter((p) => p.tier > 1)

/** Places: Int16 [x, y, z] and Uint8 [layer, tier] + Uint16 category, plus their names and ids. */
const addPlaces = (pack: Pack, list: typeof places, withIds: boolean) => {
  const pos = new Int16Array(list.length * 3)
  const attr = new Uint16Array(list.length * 2)
  list.forEach((p, i) => {
    pos[i * 3] = q(p.position.x - ORIGIN.x)
    pos[i * 3 + 1] = q(p.position.y - ORIGIN.y)
    pos[i * 3 + 2] = Math.round((p.position.z ?? 0) * 10)
    attr[i * 2] = layerIndex.get(p.layer)! | (p.tier << 8)
    attr[i * 2 + 1] = categoryIndex.get(p.category)!
  })
  pack.add("placePos", pos, 3)
  pack.add("placeAttr", attr)
  pack.add("placeNames", new TextEncoder().encode(list.map((p) => p.name.replace(/\n/g, " ")).join("\n")))
  if (withIds) pack.add("placeIds", new TextEncoder().encode(list.map((p) => p.id).join("\n")))
}

const addPolygons = (pack: Pack, name: string, polygons: ReadonlyArray<Array<Array<Pt>>>) => {
  const { verts, index } = triangulate(polygons)
  pack.add(`${name}Pos`, verts, 2)
  pack.add(`${name}Index`, index, 1)
}

/** Cover polygons grouped by kind into one mesh; the header gives each kind's index range. */
const addCover = (pack: Pack, tolerance: number, minArea: number) => {
  const verts: Array<number> = []
  const index: Array<number> = []
  const ranges: Record<string, [number, number]> = {}
  for (const kind of COVER_KINDS) {
    const polys = simplifyPolygons(cover.filter((c) => c.kind === kind).flatMap((c) => c.polygons), tolerance, minArea)
    const t = triangulate(polys)
    const base = verts.length / 2
    const start = index.length
    for (const i of t.index) index.push(base + i)
    for (const v of t.verts) verts.push(v)
    ranges[kind] = [start, index.length - start]
  }
  pack.add("coverPos", Int16Array.from(verts), 2)
  pack.add("coverIndex", indexArray(index, verts.length / 2), 1)
  pack.header.cover = ranges
}

const span = { minX: ISLAND_BOUNDS.minX - 2000 - ORIGIN.x, minY: ISLAND_BOUNDS.minY - 2000 - ORIGIN.y, maxX: ISLAND_BOUNDS.maxX + 2000 - ORIGIN.x, maxY: ISLAND_BOUNDS.maxY + 2000 - ORIGIN.y }
/** A line cut into runs of at most 24 vertices that share their end points. */
const pieces = (line: Line): Array<Line> => {
  const out: Array<Line> = []
  for (let i = 0; i < line.pts.length - 1; i += 23) out.push({ ...line, pts: line.pts.slice(i, i + 24) })
  return out
}

const cellOf = (line: Line) => {
  const [x, y] = line.pts[Math.floor(line.pts.length / 2)]!
  const cx = Math.min(GRID - 1, Math.max(0, Math.floor(((x - span.minX) / (span.maxX - span.minX)) * GRID)))
  const cy = Math.min(GRID - 1, Math.max(0, Math.floor(((y - span.minY) / (span.maxY - span.minY)) * GRID)))
  return cy * GRID + cx
}

/**
 * Lines of each class in one stream; with `cells`, sorted into grid cells, and
 * the header lists per class and cell [first vertex, vertex count, bbox].
 */
const addLines = (pack: Pack, lines: ReadonlyArray<Line & { cls: string }>, cells: boolean, name = "line") => {
  const all: Array<number> = []
  const ranges: Record<string, Array<[number, number, number, number, number, number]>> = {}
  for (const cls of ROAD_CLASSES) {
    const ofClass = lines.filter((l) => l.cls === cls)
    const buckets = cells ? Array.from({ length: GRID * GRID }, () => [] as Array<Line>) : [ofClass as Array<Line>]
    // Long lines (whole highways, the coast) are cut into short pieces, so each cell holds only what lies in it.
    if (cells) for (const l of ofClass) for (const piece of pieces(l)) buckets[cellOf(piece)]!.push(piece)
    ranges[cls] = []
    for (const bucket of buckets) {
      if (!bucket.length) continue
      let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity
      for (const l of bucket) for (const [x, y] of l.pts) {
        minX = Math.min(minX, x); minY = Math.min(minY, y); maxX = Math.max(maxX, x); maxY = Math.max(maxY, y)
      }
      if (all.length) all.push(BREAK, 0, 0)
      const first = all.length / 3
      const s = stream(bucket)
      for (const v of s) all.push(v)
      ranges[cls].push([first, s.length / 3, Math.round(minX), Math.round(minY), Math.round(maxX), Math.round(maxY)])
    }
  }
  pack.add(`${name}Pos`, Int16Array.from(all), 3)
  pack.header[name === "line" ? "lines" : `${name}s`] = ranges
}

const length = (pts: ReadonlyArray<Pt>) => {
  let d = 0
  for (let i = 1; i < pts.length; i++) d += Math.hypot(pts[i]![0] - pts[i - 1]![0], pts[i]![1] - pts[i - 1]![1])
  return d
}

const simplifyLines = <L extends Line>(lines: ReadonlyArray<L>, tolerance: number) =>
  lines.map((l) => ({ ...l, pts: tolerance > 0 ? simplifyLine(l.pts, tolerance) : l.pts }))

/** Chains road pieces of a class that meet end to start, so the stream has fewer breaks. */
const chain = <L extends Line & { cls: string }>(lines: ReadonlyArray<L>): Array<L> => {
  const key = (p: Pt) => `${Math.round(p[0] * 2)},${Math.round(p[1] * 2)}`
  const byStart = new Map<string, Array<number>>()
  lines.forEach((l, i) => {
    const k = `${l.cls}|${key(l.pts[0]!)}`
    const list = byStart.get(k) ?? []
    list.push(i)
    byStart.set(k, list)
  })
  const used = new Uint8Array(lines.length)
  const out: Array<L> = []
  lines.forEach((l, i) => {
    if (used[i]) return
    used[i] = 1
    const pts = [...l.pts]
    for (;;) {
      const next = (byStart.get(`${l.cls}|${key(pts[pts.length - 1]!)}`) ?? []).find((j) => !used[j] && lines[j]!.z === l.z)
      if (next === undefined) break
      used[next] = 1
      pts.push(...lines[next]!.pts.slice(1))
    }
    out.push({ ...l, pts })
  })
  return out
}

/** Land outlines as lines, for the coast. */
const coastOf = (polygons: ReadonlyArray<Array<Array<Pt>>>) =>
  polygons.flatMap((rings) => rings.map((r) => ({ cls: "coast", z: 0, pts: [...r, r[0]!] })))

/**
 * Ground height on a HEIGHT_CELL grid: the lowest road through each cell (so
 * bridges don't count), filled in between by relaxation and smoothed. Uint8,
 * scaled to the highest cell; the renderer lifts the ground and shades the
 * relief with it.
 */
const heightfield = () => {
  const w = Math.ceil((span.maxX - span.minX) / HEIGHT_CELL)
  const h = Math.ceil((span.maxY - span.minY) / HEIGHT_CELL)
  const known = new Float32Array(w * h).fill(Infinity)
  for (const r of roads) {
    for (const [x, y] of r.pts) {
      const cx = Math.floor((x - span.minX) / HEIGHT_CELL)
      const cy = Math.floor((y - span.minY) / HEIGHT_CELL)
      if (cx < 0 || cy < 0 || cx >= w || cy >= h) continue
      known[cy * w + cx] = Math.min(known[cy * w + cx]!, Math.max(0, r.z))
    }
  }
  let field = new Float32Array(w * h)
  for (let i = 0; i < field.length; i++) field[i] = Number.isFinite(known[i]!) ? known[i]! : 0
  for (let pass = 0; pass < 400; pass++) {
    const next = new Float32Array(w * h)
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const i = y * w + x
      if (Number.isFinite(known[i]!)) { next[i] = known[i]!; continue }
      const l = field[y * w + Math.max(0, x - 1)]!, r = field[y * w + Math.min(w - 1, x + 1)]!
      const d = field[Math.max(0, y - 1) * w + x]!, u = field[Math.min(h - 1, y + 1) * w + x]!
      next[i] = (l + r + d + u) / 4
    }
    field = next
  }
  const smooth = new Float32Array(w * h)
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    let sum = 0
    let n = 0
    for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) {
      const xx = x + dx, yy = y + dy
      if (xx < 0 || yy < 0 || xx >= w || yy >= h) continue
      sum += field[yy * w + xx]!
      n++
    }
    smooth[y * w + x] = sum / n
  }
  let max = 1
  for (const v of smooth) max = Math.max(max, v)
  const out = new Uint8Array(w * h)
  for (let i = 0; i < out.length; i++) out[i] = Math.round((smooth[i]! / max) * 255)
  return { data: out, grid: { minX: span.minX, minY: span.minY, cell: HEIGHT_CELL, w, h, max: Math.round(max * 10) / 10 } }
}

const regions = atlas.regions
  .filter((r) => (REGION_KINDS as ReadonlyArray<string>).includes(r.kind))
  .map((r) => ({ n: r.name, k: REGION_KINDS.indexOf(r.kind as (typeof REGION_KINDS)[number]), x: q(r.position.x - ORIGIN.x), y: q(r.position.y - ORIGIN.y), r: r.importance }))

const lo = new Pack()
lo.header.lod = "lo"
lo.header.origin = ORIGIN
lo.header.quant = QUANT
lo.header.layers = atlas.layers.map((l) => ({ id: l.id, name: l.name, color: l.color, tone: l.tone }))
lo.header.categories = atlas.categories.map((c) => ({ id: c.id, name: c.name, layer: layerIndex.get(c.layer) ?? 0 }))
lo.header.regions = regions
lo.header.regionKinds = REGION_KINDS
lo.header.places = loPlaces.length
const terrain = heightfield()
lo.header.height = terrain.grid
lo.add("height", terrain.data)
snap = 4
const loLand = simplifyPolygons(land, 12, 5000)
addPolygons(lo, "land", loLand)
addCover(lo, 16, 20000)
addLines(lo, [
  ...coastOf(loLand),
  ...simplifyLines(chain(roads.filter((r) => r.cls === "major")), 8).filter((l) => length(l.pts) > 40)
], false)
snap = 1
addPlaces(lo, loPlaces, false)

snap = 1
const hi = new Pack()
hi.header.lod = "hi"
hi.header.grid = { size: GRID, ...span }
hi.header.places = hiPlaces.length
hi.header.placeOffset = loPlaces.length
const hiLand = simplifyPolygons(land, 0.75, 0)
addPolygons(hi, "land", hiLand)
addCover(hi, 1, 0)
addLines(hi, [...coastOf(hiLand), ...simplifyLines(chain([...roads, ...paths]), 0.5)], true)
addPlaces(hi, hiPlaces, false)

/** Every place id (in pack order), only needed to open a place: fetched on the first tap. */
const ids = new Pack()
ids.header.lod = "ids"
ids.header.placeOffset = 0
ids.add("placeIds", new TextEncoder().encode(places.map((p) => p.id).join("\n")))

await mkdir(outDir, { recursive: true })
for (const old of await readdir(outDir)) await rm(`${outDir}/${old}`)
const files: Record<string, { file: string; bytes: number; gzip: number }> = {}
for (const [name, pack] of [["lo", lo], ["hi", hi], ["ids", ids]] as const) {
  const bytes = pack.bytes()
  const hash = new Bun.CryptoHasher("sha256").update(bytes).digest("hex").slice(0, 12)
  const file = `${name}.${hash}.bin`
  await Bun.write(`${outDir}/${file}`, bytes)
  files[name] = { file, bytes: bytes.byteLength, gzip: Bun.gzipSync(bytes).byteLength }
}
await Bun.write(metaFile, JSON.stringify({ origin: ORIGIN, quant: QUANT, ...files }, null, 2) + "\n")
for (const [name, f] of Object.entries(files)) console.log(`world ${name}: ${f.file} ${(f.bytes / 1e3).toFixed(0)} KB, ${(f.gzip / 1e3).toFixed(0)} KB gzipped`)
console.log(`places: ${loPlaces.length} lo, ${hiPlaces.length} hi`)
