/**
 * The world's tile format, shared by the build (`pipeline/world/build.ts`) and the
 * browser. Units are game metres: x east, y north, z up. Three.js scenes use
 * x = east, y = up, z = south (`-north`).
 *
 * The world is a quadtree of square tiles over a fixed origin. Level 0 tiles are
 * 4096 m across and every level halves them, down to level 3 (512 m). Each tile
 * file holds its terrain (heights and the land, sand, vegetation, urban and
 * wetland distance fields) and, from level 1, the roads and buildings it owns.
 * Tiles travel in packs ([`encodePack`]): the 20 level-0 tiles in one, and the
 * children of each tile in one, gzipped and named by a hash of their bytes.
 * Inside a tile, grids are stored as residuals from a gradient predictor
 * (fields one class at a time) and lines as zigzag varint deltas, which halves
 * the compressed size without changing a single decoded value.
 *
 * Everything here is pure and DOM-free so tests can round-trip it.
 */

/** South-west corner of the world grid, in game metres. */
export const ORIGIN = { x: -12288, y: -8192 } as const
/** Level-0 tiles across (east) and down (north). */
export const ROOT = { cols: 4, rows: 5 } as const
export const ROOT_SIZE = 4096
export const MAX_LEVEL = 3
/** Basemap lng/lat to game metres. */
export const METRES_PER_DEGREE = 111319.490793

/** Terrain cells per tile edge: 33 × 33 vertices, plus a one-sample border for normals. */
export const GRID = 32
export const HEIGHTS = GRID + 3
/** Distance-field samples per tile edge (corner-aligned, so neighbours agree on edges). */
export const FIELD = 65
/** Distance fields per sample: land (coast), sand, vegetation, urban, wetland. */
export const FIELDS = 5

export const tileSize = (level: number) => ROOT_SIZE / 2 ** level
/** Metres a distance-field byte step spans at a level: ±127 steps cover ±8 texels. */
export const fieldRange = (level: number) => (tileSize(level) / (FIELD - 1)) * 8

export const tileKey = (level: number, col: number, row: number) => `${level}/${col}_${row}`
/** The pack holding the children of tile `parent` (or the level-0 tiles: "root"), by its hash. */
export const packUrl = (base: string, parent: string, hash: string) => `${base}/k/${parent === "root" ? "root" : parent.replace("/", "-")}.${hash}.bin`

/** The tile's south-west corner in game metres. */
export const tileOrigin = (level: number, col: number, row: number) => ({
  x: ORIGIN.x + col * tileSize(level),
  y: ORIGIN.y + row * tileSize(level)
})

export const RoadClass = { major: 0, minor: 1, track: 2 } as const
export type RoadClass = (typeof RoadClass)[keyof typeof RoadClass]

export type Road = {
  readonly cls: number
  readonly elevated: boolean
  /** x, y, z per vertex, game metres. */
  readonly points: Float32Array
}

/** A recorded building (see `pipeline/domain/Buildings.ts`): a footprint extruded from its base. */
export type Building = {
  /** Ground height under the building, metres. */
  readonly z: number
  /** Metres from base to roof. A building of unknown height stands one storey, its lower bound. */
  readonly height: number
  /** Whether a source records the height. */
  readonly known: boolean
  /** How the height is known (`HeightKind`). */
  readonly kind: HeightKind
  /** The building's name when a source gives one, else "". */
  readonly name: string
  /** The outer ring, x, y per vertex, game metres, counter-clockwise. */
  readonly footprint: Float32Array
}

/** How a building's height is known, from least to most direct. */
export const HeightKind = {
  /** No source: drawn one storey, its lower bound. */
  unknown: 0,
  /** A place is recorded that high inside it: a lower bound. */
  places: 1,
  /** The height of the real building it is modelled on. */
  counterpart: 2,
  /** A rooftop measured in game. */
  measured: 3,
  /** Recorded with the footprint itself. */
  recorded: 4
} as const
export type HeightKind = (typeof HeightKind)[keyof typeof HeightKind]

/** The height drawn for a footprint whose height no source records: one storey, the least any building is. */
export const UNKNOWN_HEIGHT = 4

export type Tile = {
  readonly level: number
  readonly col: number
  readonly row: number
  /** HEIGHTS² heights in metres, row-major from the south-west, including the border. */
  readonly heights: Float32Array
  readonly minHeight: number
  readonly maxHeight: number
  /** FIELD² × FIELDS signed bytes: distance inside (+) or outside (−) each class. */
  readonly fields: Int8Array
  readonly roads: ReadonlyArray<Road>
  readonly buildings: ReadonlyArray<Building>
}

const MAGIC = 0x4c574c44 // "LWLD"
const VERSION = 4
const PACK_MAGIC = 0x4b50574c // "LWPK"
const PACK_VERSION = 1

/** Little-endian byte writer that grows as needed. */
class Writer {
  private buf = new ArrayBuffer(1 << 16)
  private view = new DataView(this.buf)
  offset = 0
  private ensure(n: number) {
    if (this.offset + n <= this.buf.byteLength) return
    let size = this.buf.byteLength * 2
    while (size < this.offset + n) size *= 2
    const next = new ArrayBuffer(size)
    new Uint8Array(next).set(new Uint8Array(this.buf))
    this.buf = next
    this.view = new DataView(next)
  }
  u8(v: number) { this.ensure(1); this.view.setUint8(this.offset, v); this.offset += 1 }
  i8(v: number) { this.ensure(1); this.view.setInt8(this.offset, v); this.offset += 1 }
  u16(v: number) { this.ensure(2); this.view.setUint16(this.offset, v, true); this.offset += 2 }
  i16(v: number) { this.ensure(2); this.view.setInt16(this.offset, v, true); this.offset += 2 }
  u32(v: number) { this.ensure(4); this.view.setUint32(this.offset, v, true); this.offset += 4 }
  f32(v: number) { this.ensure(4); this.view.setFloat32(this.offset, v, true); this.offset += 4 }
  bytes(b: Uint8Array) { this.ensure(b.length); new Uint8Array(this.buf, this.offset, b.length).set(b); this.offset += b.length }
  /** An unsigned LEB128 varint. */
  varint(v: number) { while (v >= 0x80) { this.u8((v & 0x7f) | 0x80); v >>>= 7 } this.u8(v) }
  /** A signed integer as a zigzag varint. */
  zigzag(v: number) { this.varint(v >= 0 ? v * 2 : -v * 2 - 1) }
  done(): Uint8Array<ArrayBuffer> { return new Uint8Array(this.buf, 0, this.offset).slice() }
}

class Reader {
  private view: DataView
  offset = 0
  constructor(private readonly bytes: Uint8Array) {
    this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  }
  u8() { const v = this.view.getUint8(this.offset); this.offset += 1; return v }
  u16() { const v = this.view.getUint16(this.offset, true); this.offset += 2; return v }
  i16() { const v = this.view.getInt16(this.offset, true); this.offset += 2; return v }
  u32() { const v = this.view.getUint32(this.offset, true); this.offset += 4; return v }
  f32() { const v = this.view.getFloat32(this.offset, true); this.offset += 4; return v }
  varint() { let v = 0, shift = 0, b: number; do { b = this.u8(); v += (b & 0x7f) * 2 ** shift; shift += 7 } while (b & 0x80); return v }
  zigzag() { const v = this.varint(); return v % 2 === 0 ? v / 2 : -(v + 1) / 2 }
  i8s(n: number) { const v = new Int8Array(this.bytes.buffer, this.bytes.byteOffset + this.offset, n).slice(); this.offset += n; return v }
}

const clampInt = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, Math.round(v)))
const TAU = Math.PI * 2

/** The gradient predictor at (i, j) of a `n`-wide grid read by `at`: left + up − up-left inside, the one neighbour on the first row and column. */
const predict = (at: (i: number, j: number) => number, i: number, j: number) =>
  i > 0 && j > 0 ? at(i - 1, j) + at(i, j - 1) - at(i - 1, j - 1) : i > 0 ? at(i - 1, j) : j > 0 ? at(i, j - 1) : 0

/** Heights (16-bit steps) as predictor residuals, zigzagged, low bytes then high bytes. */
const encodeHeights = (q: Uint16Array): Uint8Array => {
  const n = HEIGHTS * HEIGHTS
  const out = new Uint8Array(n * 2)
  const at = (i: number, j: number) => q[j * HEIGHTS + i]!
  for (let j = 0; j < HEIGHTS; j++) for (let i = 0; i < HEIGHTS; i++) {
    const r = (((q[j * HEIGHTS + i]! - predict(at, i, j)) % 65536) + 98304) % 65536 - 32768
    const z = r >= 0 ? r * 2 : -r * 2 - 1
    out[j * HEIGHTS + i] = z & 0xff
    out[n + j * HEIGHTS + i] = z >> 8
  }
  return out
}

const decodeHeights = (bytes: Uint8Array): Uint16Array => {
  const n = HEIGHTS * HEIGHTS
  const q = new Uint16Array(n)
  const at = (i: number, j: number) => q[j * HEIGHTS + i]!
  for (let j = 0; j < HEIGHTS; j++) for (let i = 0; i < HEIGHTS; i++) {
    const z = bytes[j * HEIGHTS + i]! | (bytes[n + j * HEIGHTS + i]! << 8)
    const r = z % 2 === 0 ? z / 2 : -(z + 1) / 2
    q[j * HEIGHTS + i] = (predict(at, i, j) + r + 65536 * 2) % 65536
  }
  return q
}

/** Wraps to a signed byte. */
const i8 = (v: number) => ((((v + 128) % 256) + 256) % 256) - 128
/** Clamps the predictor to a signed byte, as the decoder does. */
const predictByte = (at: (i: number, j: number) => number, i: number, j: number) => Math.max(-128, Math.min(127, predict(at, i, j)))

/** Fields one class at a time, each as predictor residuals (signed bytes, wrapping). */
const encodeFields = (fields: Int8Array): Uint8Array => {
  const out = new Uint8Array(FIELD * FIELD * FIELDS)
  let o = 0
  for (let k = 0; k < FIELDS; k++) {
    const at = (i: number, j: number) => fields[(j * FIELD + i) * FIELDS + k]!
    for (let j = 0; j < FIELD; j++) for (let i = 0; i < FIELD; i++) out[o++] = i8(at(i, j) - predictByte(at, i, j)) & 0xff
  }
  return out
}

const decodeFields = (bytes: Uint8Array): Int8Array => {
  const fields = new Int8Array(FIELD * FIELD * FIELDS)
  let o = 0
  for (let k = 0; k < FIELDS; k++) {
    const at = (i: number, j: number) => fields[(j * FIELD + i) * FIELDS + k]!
    for (let j = 0; j < FIELD; j++) for (let i = 0; i < FIELD; i++) fields[(j * FIELD + i) * FIELDS + k] = i8(predictByte(at, i, j) + ((bytes[o++]! << 24) >> 24))
  }
  return fields
}

/**
 * Encodes a tile. Heights are 16-bit steps between the tile's min and max;
 * road and footprint vertices are 16-bit steps across the tile (plus a margin,
 * since roads and buildings may overhang it by up to half a tile): 6 cm or finer.
 */
export const encodeTile = (tile: Tile): Uint8Array<ArrayBuffer> => {
  const w = new Writer()
  const size = tileSize(tile.level)
  const { x: ox, y: oy } = tileOrigin(tile.level, tile.col, tile.row)
  w.u32(MAGIC)
  w.u8(VERSION)
  w.u8(tile.level)
  w.u16(tile.col)
  w.u16(tile.row)
  w.f32(tile.minHeight)
  w.f32(tile.maxHeight)
  const span = Math.max(1e-3, tile.maxHeight - tile.minHeight)
  w.bytes(encodeHeights(Uint16Array.from(tile.heights, (h) => clampInt(((h - tile.minHeight) / span) * 65535, 0, 65535))))
  w.bytes(encodeFields(tile.fields))
  // Positions: −size/2 … 1.5·size mapped to 0 … 65535.
  const px = (x: number) => clampInt(((x - ox + size / 2) / (size * 2)) * 65535, 0, 65535)
  const py = (y: number) => clampInt(((y - oy + size / 2) / (size * 2)) * 65535, 0, 65535)
  w.u32(tile.roads.length)
  for (const road of tile.roads) {
    const n = road.points.length / 3
    w.u8(road.cls | (road.elevated ? 0x80 : 0))
    w.varint(n)
    let last = [0, 0, 0]
    for (let i = 0; i < n; i++) {
      const p = [px(road.points[i * 3]!), py(road.points[i * 3 + 1]!), clampInt(road.points[i * 3 + 2]! * 10, -32768, 32767)]
      for (let a = 0; a < 3; a++) w.zigzag(p[a]! - last[a]!)
      last = p
    }
  }
  w.u32(tile.buildings.length)
  for (const b of tile.buildings) {
    const n = b.footprint.length / 2
    w.i16(clampInt(b.z * 10, -32768, 32767))
    w.u16(clampInt(b.height * 10, 1, 65535))
    w.u8(b.kind)
    const name = new TextEncoder().encode(b.name).subarray(0, 255)
    w.u8(name.length)
    for (const byte of name) w.u8(byte)
    w.varint(n)
    let last = [0, 0]
    for (let i = 0; i < n; i++) {
      const p = [px(b.footprint[i * 2]!), py(b.footprint[i * 2 + 1]!)]
      for (let a = 0; a < 2; a++) w.zigzag(p[a]! - last[a]!)
      last = p
    }
  }
  return w.done()
}

export const decodeTile = (bytes: Uint8Array): Tile => {
  const r = new Reader(bytes)
  if (r.u32() !== MAGIC) throw new Error("not a world tile")
  const version = r.u8()
  if (version !== VERSION) throw new Error(`world tile version ${version}, expected ${VERSION}`)
  const level = r.u8()
  const col = r.u16()
  const row = r.u16()
  const minHeight = r.f32()
  const maxHeight = r.f32()
  const span = Math.max(1e-3, maxHeight - minHeight)
  const q = decodeHeights(new Uint8Array(r.i8s(HEIGHTS * HEIGHTS * 2).buffer))
  const heights = Float32Array.from(q, (v) => minHeight + (v / 65535) * span)
  const fields = decodeFields(new Uint8Array(r.i8s(FIELD * FIELD * FIELDS).buffer))
  const size = tileSize(level)
  const { x: ox, y: oy } = tileOrigin(level, col, row)
  const ux = (v: number) => ox - size / 2 + (v / 65535) * size * 2
  const uy = (v: number) => oy - size / 2 + (v / 65535) * size * 2
  const roadCount = r.u32()
  const roads: Array<Road> = []
  for (let k = 0; k < roadCount; k++) {
    const flags = r.u8()
    const n = r.varint()
    const points = new Float32Array(n * 3)
    const p = [0, 0, 0]
    for (let i = 0; i < n; i++) {
      for (let a = 0; a < 3; a++) p[a]! += r.zigzag()
      points[i * 3] = ux(p[0]!)
      points[i * 3 + 1] = uy(p[1]!)
      points[i * 3 + 2] = p[2]! / 10
    }
    roads.push({ cls: flags & 0x7f, elevated: (flags & 0x80) !== 0, points })
  }
  const buildingCount = r.u32()
  const buildings: Array<Building> = []
  for (let k = 0; k < buildingCount; k++) {
    const z = r.i16() / 10
    const height = r.u16() / 10
    const kind = r.u8() as HeightKind
    const nameBytes = new Uint8Array(r.u8())
    for (let i = 0; i < nameBytes.length; i++) nameBytes[i] = r.u8()
    const name = new TextDecoder().decode(nameBytes)
    const known = kind !== HeightKind.unknown
    const n = r.varint()
    const footprint = new Float32Array(n * 2)
    const p = [0, 0]
    for (let i = 0; i < n; i++) {
      for (let a = 0; a < 2; a++) p[a]! += r.zigzag()
      footprint[i * 2] = ux(p[0]!)
      footprint[i * 2 + 1] = uy(p[1]!)
    }
    buildings.push({ z, height, known, kind, name, footprint })
  }
  return { level, col, row, heights, minHeight, maxHeight, fields, roads, buildings }
}

/** A pack: encoded tiles behind a count and their lengths (gzip it to ship). */
export const encodePack = (tiles: ReadonlyArray<Uint8Array>): Uint8Array<ArrayBuffer> => {
  const w = new Writer()
  w.u32(PACK_MAGIC)
  w.u8(PACK_VERSION)
  w.u16(tiles.length)
  for (const t of tiles) w.u32(t.length)
  for (const t of tiles) w.bytes(t)
  return w.done()
}

/** The encoded tiles of an (inflated) pack. */
export const decodePack = (bytes: Uint8Array): Array<Uint8Array> => {
  const r = new Reader(bytes)
  if (r.u32() !== PACK_MAGIC) throw new Error("not a world pack")
  const version = r.u8()
  if (version !== PACK_VERSION) throw new Error(`world pack version ${version}, expected ${PACK_VERSION}`)
  const lengths = Array.from({ length: r.u16() }, () => r.u32())
  let at = r.offset
  return lengths.map((n) => bytes.subarray(at, (at += n)))
}

/** Bilinear height at game-metre (x, y) inside a decoded tile. */
export const heightAt = (tile: Tile, x: number, y: number): number => {
  const size = tileSize(tile.level)
  const { x: ox, y: oy } = tileOrigin(tile.level, tile.col, tile.row)
  const step = size / GRID
  // Heights include a one-sample border: index 1 is the tile's west/south edge.
  const fx = Math.max(0, Math.min(HEIGHTS - 1.001, (x - ox) / step + 1))
  const fy = Math.max(0, Math.min(HEIGHTS - 1.001, (y - oy) / step + 1))
  const ix = Math.floor(fx)
  const iy = Math.floor(fy)
  const tx = fx - ix
  const ty = fy - iy
  const h = tile.heights
  const a = h[iy * HEIGHTS + ix]!
  const b = h[iy * HEIGHTS + ix + 1]!
  const c = h[(iy + 1) * HEIGHTS + ix]!
  const d = h[(iy + 1) * HEIGHTS + ix + 1]!
  return (a * (1 - tx) + b * tx) * (1 - ty) + (c * (1 - tx) + d * tx) * ty
}

/** A signed distance field sample (metres, positive inside) at (x, y) for field `k`. */
export const fieldAt = (tile: Tile, k: number, x: number, y: number): number => {
  const size = tileSize(tile.level)
  const { x: ox, y: oy } = tileOrigin(tile.level, tile.col, tile.row)
  const fx = Math.max(0, Math.min(FIELD - 1.001, ((x - ox) / size) * (FIELD - 1)))
  const fy = Math.max(0, Math.min(FIELD - 1.001, ((y - oy) / size) * (FIELD - 1)))
  const ix = Math.floor(fx)
  const iy = Math.floor(fy)
  const tx = fx - ix
  const ty = fy - iy
  const f = tile.fields
  const at = (i: number, j: number) => f[(j * FIELD + i) * FIELDS + k]!
  const v = (at(ix, iy) * (1 - tx) + at(ix + 1, iy) * tx) * (1 - ty) + (at(ix, iy + 1) * (1 - tx) + at(ix + 1, iy + 1) * tx) * ty
  return (v / 127) * fieldRange(tile.level)
}

/** The world manifest (`data/world/3d/world.json`). */
export type Manifest = {
  readonly version: string
  readonly origin: typeof ORIGIN
  readonly root: typeof ROOT
  readonly rootSize: number
  readonly maxLevel: number
  /** Tile keys (`level/col_row`) that exist, per level. */
  readonly tiles: ReadonlyArray<ReadonlyArray<string>>
  /** Pack hashes: "root" (the level-0 tiles) and each tile with children (see [`packUrl`]). */
  readonly packs: Readonly<Record<string, string>>
  readonly bounds: { readonly minX: number; readonly minY: number; readonly maxX: number; readonly maxY: number }
  readonly regions: ReadonlyArray<{ readonly name: string; readonly kind: string; readonly x: number; readonly y: number; readonly importance: number }>
  /** Height range of the whole world. */
  readonly heights: { readonly min: number; readonly max: number }
  readonly counts: Record<string, number>
}

/** A point of interest: id, name, layer index, x, y, z, importance (0 low … 3 landmark). */
export type Poi = readonly [id: string, name: string, layer: number, x: number, y: number, z: number, rank: number]

export type PoiFile = {
  readonly layers: ReadonlyArray<{ readonly id: string; readonly name: string; readonly color: string }>
  readonly pois: ReadonlyArray<Poi>
}

export { TAU }
