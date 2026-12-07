import { ORIGIN } from "../../src/world/format.ts"
/**
 * Terrain for the world build: class masks and distance fields from the traced
 * basemap, and a heightfield interpolated from sparse heights (road z, place z,
 * the coast at sea level).
 */
import { blurField, distanceTo, fillPolygon, type Grid, pushPull, type Ring, signedDistance, strokeLine, toCell, worldGrid } from "./raster.ts"

export type Polygon = ReadonlyArray<Ring>
export type Line = { readonly cls: "major" | "minor" | "track"; readonly z: number; readonly pts: ReadonlyArray<readonly [number, number]> }
export type HeightSample = { readonly x: number; readonly y: number; readonly z: number; readonly weight: number }

export type Masks = {
  readonly grid: Grid
  readonly land: Uint8Array
  readonly sand: Uint8Array
  readonly vegetation: Uint8Array
  readonly urban: Uint8Array
  readonly wetland: Uint8Array
}

export const rasterMasks = (res: number, land: ReadonlyArray<Polygon>, cover: ReadonlyArray<{ kind: string; polygon: Polygon }>): Masks => {
  const grid = worldGrid(res)
  const make = () => new Uint8Array(grid.w * grid.h)
  const masks = { grid, land: make(), sand: make(), vegetation: make(), urban: make(), wetland: make() }
  for (const p of land) fillPolygon(grid, masks.land, p)
  for (const { kind, polygon } of cover) {
    const target = (masks as unknown as Record<string, Uint8Array>)[kind]
    if (target) fillPolygon(grid, target, polygon)
  }
  // Cover never extends into the sea.
  for (const k of ["sand", "vegetation", "urban", "wetland"] as const) {
    const m = masks[k]
    for (let i = 0; i < m.length; i++) if (!masks.land[i]) m[i] = 0
  }
  return masks
}

/** Fraction of cells set in a mask: for the build log. */
export const coverage = (m: Uint8Array) => {
  let n = 0
  for (const v of m) n += v
  return n / m.length
}

export const fields = (m: Masks) => ({
  land: signedDistance(m.grid, m.land),
  sand: signedDistance(m.grid, m.sand),
  vegetation: signedDistance(m.grid, m.vegetation),
  urban: signedDistance(m.grid, m.urban),
  wetland: signedDistance(m.grid, m.wetland)
})

/** Grey-scale erosion or dilation with a square window of radius `r` cells (separable, van Herk-style naive). */
const morph = (g: Grid, f: Float32Array, r: number, op: "min" | "max"): Float32Array => {
  const pick = op === "min" ? Math.min : Math.max
  const tmp = new Float32Array(f.length)
  const out = new Float32Array(f.length)
  for (let y = 0; y < g.h; y++) {
    for (let x = 0; x < g.w; x++) {
      let v = f[y * g.w + x]!
      for (let k = Math.max(0, x - r); k <= Math.min(g.w - 1, x + r); k++) v = pick(v, f[y * g.w + k]!)
      tmp[y * g.w + x] = v
    }
  }
  for (let x = 0; x < g.w; x++) {
    for (let y = 0; y < g.h; y++) {
      let v = tmp[y * g.w + x]!
      for (let k = Math.max(0, y - r); k <= Math.min(g.h - 1, y + r); k++) v = pick(v, tmp[k * g.w + x]!)
      out[y * g.w + x] = v
    }
  }
  return out
}

const smoothstep = (a: number, b: number, x: number) => {
  const t = Math.max(0, Math.min(1, (x - a) / (b - a)))
  return t * t * (3 - 2 * t)
}

/** Per-cell lowest sample and summed weight; samples under −0.5 m go to the seabed instead. */
const lowest = (grid: Grid, samples: ReadonlyArray<HeightSample>) => {
  const n = grid.w * grid.h
  const low = new Float32Array(n).fill(Infinity)
  const weight = new Float32Array(n)
  const seabed = new Float32Array(n).fill(Infinity)
  for (const s of samples) {
    const [cx, cy] = toCell(grid, s.x, s.y)
    const ix = Math.floor(cx)
    const iy = Math.floor(cy)
    if (ix < 0 || iy < 0 || ix >= grid.w || iy >= grid.h) continue
    const i = iy * grid.w + ix
    if (s.z < -0.5) {
      seabed[i] = Math.min(seabed[i]!, s.z)
      continue
    }
    low[i] = Math.min(low[i]!, s.z)
    weight[i]! += s.weight
  }
  return { low, weight, seabed }
}

/**
 * The ground heightfield at `res` metres.
 *
 * 1. Roads are the most trustworthy ground (overpasses and bridges are left out
 *    by the caller). Each cell takes its lowest road sample; push-pull fills
 *    the gaps into a road terrain.
 * 2. Places refine it: near roads a place counts only within a few metres of
 *    the road terrain (rooftops, masts and birds are above the ground, caves
 *    below it); far from roads (the hills) places are the terrain.
 * 3. A closing fills pits narrower than ~80 m; a light blur smooths.
 * 4. The coast pins the sea level: land rises gently from the shore and the
 *    sea floor falls away with distance offshore, unless underwater samples
 *    say otherwise.
 */
export const heightfield = (
  res: number,
  roads: ReadonlyArray<HeightSample>,
  places: ReadonlyArray<HeightSample>,
  landDistance: (x: number, y: number) => number
): { grid: Grid; heights: Float32Array; lake: Int32Array; levels: Array<number> } => {
  const grid = worldGrid(res)
  const n = grid.w * grid.h
  const dist = new Float32Array(n)
  for (let iy = 0; iy < grid.h; iy++) {
    for (let ix = 0; ix < grid.w; ix++) dist[iy * grid.w + ix] = landDistance((ix + 0.5) * res + ORIGIN.x, (iy + 0.5) * res + ORIGIN.y)
  }
  // The sea is the water reachable from the edge of the world; other water is a lake with its own level.
  const sea = new Uint8Array(n)
  {
    const queue: Array<number> = []
    for (let x = 0; x < grid.w; x++) queue.push(x, (grid.h - 1) * grid.w + x)
    for (let y = 0; y < grid.h; y++) queue.push(y * grid.w, y * grid.w + grid.w - 1)
    while (queue.length) {
      const i = queue.pop()!
      if (sea[i] || dist[i]! >= 0) continue
      sea[i] = 1
      const x = i % grid.w
      if (x > 0) queue.push(i - 1)
      if (x < grid.w - 1) queue.push(i + 1)
      if (i >= grid.w) queue.push(i - grid.w)
      if (i < n - grid.w) queue.push(i + grid.w)
    }
  }
  /** Sea cells: measured floor, or one that falls away from the shore. Lakes: left to interpolation. */
  const pin = (i: number, seabed: Float32Array, values: Float32Array, known: Float32Array) => {
    const d = dist[i]!
    if (d < 0 && !sea[i]) return true
    if (d < 0) {
      values[i] = Number.isFinite(seabed[i]!) ? seabed[i]! : -Math.min(1.5 + -d * 0.045, 28)
      known[i] = Number.isFinite(seabed[i]!) ? 2 : 0.6
      return true
    }
    return false
  }
  // 1. Road terrain.
  const road = lowest(grid, roads)
  const roadValues = new Float32Array(n)
  const roadKnown = new Float32Array(n)
  const nearRoad = new Uint8Array(n)
  for (let i = 0; i < n; i++) {
    if (pin(i, road.seabed, roadValues, roadKnown)) continue
    if (Number.isFinite(road.low[i]!)) {
      roadValues[i] = road.low[i]!
      roadKnown[i] = Math.min(4, road.weight[i]!)
    } else if (dist[i]! < 24) {
      roadValues[i] = 0.6
      roadKnown[i] = 0.3
    }
  }
  const roadTerrain = pushPull(grid, roadValues, roadKnown)
  // Cells within ~250 m of a road sample.
  const reach = Math.ceil(250 / res)
  const hasRoad = new Float32Array(n)
  for (let i = 0; i < n; i++) hasRoad[i] = Number.isFinite(road.low[i]!) ? 1 : 0
  const roadNear = blurField(grid, hasRoad, Math.ceil(reach / 2), 2)
  for (let i = 0; i < n; i++) nearRoad[i] = roadNear[i]! > 0.002 ? 1 : 0
  // 2. Places, filtered against the road terrain where roads are near.
  const accepted: Array<HeightSample> = []
  for (const p of places) {
    const [cx, cy] = toCell(grid, p.x, p.y)
    const ix = Math.floor(cx)
    const iy = Math.floor(cy)
    if (ix < 0 || iy < 0 || ix >= grid.w || iy >= grid.h) continue
    const i = iy * grid.w + ix
    if (p.z < -0.5 || !nearRoad[i] || Math.abs(p.z - roadTerrain[i]!) < 6) accepted.push(p)
  }
  const all = lowest(grid, [...roads, ...accepted])
  const values = new Float32Array(n)
  const known = new Float32Array(n)
  for (let i = 0; i < n; i++) {
    if (pin(i, all.seabed, values, known)) continue
    if (Number.isFinite(all.low[i]!)) {
      values[i] = all.low[i]!
      known[i] = Math.min(4, all.weight[i]!)
    } else if (dist[i]! < 24) {
      values[i] = 0.6
      known[i] = 0.3
    }
  }
  let h = pushPull(grid, values, known)
  // 3. Closing: dilate then erode, filling narrow pits on land.
  const closed = morph(grid, morph(grid, h, 2, "max"), 2, "min")
  for (let i = 0; i < n; i++) if (dist[i]! > 0) h[i] = Math.max(h[i]!, closed[i]!)
  h = blurField(grid, h, 1, 2)
  // Sparse samples make tents and dimples: smooth more where samples are few.
  const has = new Float32Array(n)
  for (let i = 0; i < n; i++) has[i] = Number.isFinite(all.low[i]!) ? 1 : 0
  const cover = blurField(grid, has, 4, 2)
  const broad = blurField(grid, h, 5, 3)
  for (let i = 0; i < n; i++) {
    if (dist[i]! <= 0) continue
    const keep = Math.min(1, cover[i]! * 3)
    h[i] = broad[i]! * (1 - keep) + h[i]! * keep
  }
  /** The level of a lake within two cells of land cell `i`, if any: its shore stays above it. */
  const nearLake = (i: number): number | undefined => {
    const x = i % grid.w
    const y = Math.floor(i / grid.w)
    for (let dy = -2; dy <= 2; dy++) for (let dx = -2; dx <= 2; dx++) {
      const xx = x + dx
      const yy = y + dy
      if (xx < 0 || yy < 0 || xx >= grid.w || yy >= grid.h) continue
      const l = lake[yy * grid.w + xx]!
      if (l >= 0) return levels[l]
    }
    return undefined
  }
  // Lakes: each lies flat at the lowest height of its shore.
  const lake = new Int32Array(n).fill(-1)
  const levels: Array<number> = []
  for (let s0 = 0; s0 < n; s0++) {
    if (dist[s0]! >= 0 || sea[s0] || lake[s0] !== -1) continue
    const id = levels.length
    let level = Infinity
    const stack = [s0]
    lake[s0] = id
    while (stack.length) {
      const i = stack.pop()!
      const x = i % grid.w
      for (const j of [x > 0 ? i - 1 : -1, x < grid.w - 1 ? i + 1 : -1, i - grid.w, i + grid.w]) {
        if (j < 0 || j >= n) continue
        if (dist[j]! >= 0) { level = Math.min(level, h[j]!); continue }
        if (lake[j] === -1 && !sea[j]) { lake[j] = id; stack.push(j) }
      }
    }
    levels.push(Number.isFinite(level) ? Math.max(0, level - 0.4) : 0)
  }
  for (let i = 0; i < n; i++) if (lake[i]! >= 0) h[i] = levels[lake[i]!]!
  // 4. The coast.
  for (let i = 0; i < n; i++) {
    const d = dist[i]!
    if (lake[i]! >= 0) continue
    if (d >= 0) {
      // Beach profile: from 0.3 m at the waterline, the land takes over within ~80 m.
      const beach = 0.3 + d * 0.025
      const t = smoothstep(0, 80, d)
      const shore = nearLake(i)
      h[i] = shore === undefined ? Math.max(0.25, beach * (1 - t) + Math.max(h[i]!, beach) * t) : Math.max(h[i]!, shore + 0.3)
    } else {
      // Under water: never above −0.4 m, deepening smoothly from the shore.
      h[i] = Math.min(h[i]!, -0.4 - Math.min(-d * 0.02, 3))
    }
  }
  const smooth = blurField(grid, h, 1, 1)
  for (let i = 0; i < n; i++) if (lake[i]! < 0) h[i] = smooth[i]!
  return { grid, heights: h, lake, levels }
}

/** Marks road surfaces (with a margin) on a mask: where buildings may not stand. */
export const roadMask = (grid: Grid, lines: ReadonlyArray<Line>): Uint8Array => {
  const m = new Uint8Array(grid.w * grid.h)
  for (const l of lines) strokeLine(grid, m, l.pts, l.cls === "major" ? 10 : l.cls === "minor" ? 5.5 : 3)
  return m
}

export { distanceTo }
