/**
 * Rasters over the world grid for the world build: polygon fills, line
 * buffers, exact Euclidean distance transforms and bilinear sampling.
 */
import { ORIGIN, ROOT, ROOT_SIZE } from "../../src/world/format.ts"

export type Grid = {
  /** Metres per cell. */
  readonly res: number
  readonly w: number
  readonly h: number
}

export const worldGrid = (res: number): Grid => ({
  res,
  w: Math.round((ROOT.cols * ROOT_SIZE) / res),
  h: Math.round((ROOT.rows * ROOT_SIZE) / res)
})

/** Cell coordinates (fractional; cell centres at .5) of a game-metre point. */
export const toCell = (g: Grid, x: number, y: number): [number, number] => [(x - ORIGIN.x) / g.res, (y - ORIGIN.y) / g.res]

export type Ring = ReadonlyArray<readonly [number, number]>

/** Even-odd scanline fill of one polygon (outer ring and holes, game metres). */
export const fillPolygon = (g: Grid, mask: Uint8Array, rings: ReadonlyArray<Ring>, value = 1) => {
  let minY = Infinity
  let maxY = -Infinity
  const cells = rings.map((r) => r.map(([x, y]) => toCell(g, x, y)))
  for (const r of cells) for (const [, y] of r) { minY = Math.min(minY, y); maxY = Math.max(maxY, y) }
  const xs: Array<number> = []
  for (let row = Math.max(0, Math.floor(minY)); row <= Math.min(g.h - 1, Math.ceil(maxY)); row++) {
    const sy = row + 0.5
    xs.length = 0
    for (const r of cells) {
      for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
        const [xi, yi] = r[i]!
        const [xj, yj] = r[j]!
        if ((yi > sy) !== (yj > sy)) xs.push(xi + ((sy - yi) * (xj - xi)) / (yj - yi))
      }
    }
    xs.sort((a, b) => a - b)
    for (let k = 0; k + 1 < xs.length; k += 2) {
      const a = Math.max(0, Math.ceil(xs[k]! - 0.5))
      const b = Math.min(g.w - 1, Math.floor(xs[k + 1]! - 0.5))
      if (b >= a) mask.fill(value, row * g.w + a, row * g.w + b + 1)
    }
  }
}

/** Marks every cell within `half` metres of a polyline. */
export const strokeLine = (g: Grid, mask: Uint8Array, pts: ReadonlyArray<readonly [number, number]>, half: number, value = 1) => {
  const r = half / g.res
  for (let i = 1; i < pts.length; i++) {
    const [ax, ay] = toCell(g, pts[i - 1]![0], pts[i - 1]![1])
    const [bx, by] = toCell(g, pts[i]![0], pts[i]![1])
    const x0 = Math.max(0, Math.floor(Math.min(ax, bx) - r))
    const x1 = Math.min(g.w - 1, Math.ceil(Math.max(ax, bx) + r))
    const y0 = Math.max(0, Math.floor(Math.min(ay, by) - r))
    const y1 = Math.min(g.h - 1, Math.ceil(Math.max(ay, by) + r))
    const dx = bx - ax
    const dy = by - ay
    const len2 = dx * dx + dy * dy || 1e-9
    for (let y = y0; y <= y1; y++) {
      for (let x = x0; x <= x1; x++) {
        const px = x + 0.5 - ax
        const py = y + 0.5 - ay
        const t = Math.max(0, Math.min(1, (px * dx + py * dy) / len2))
        const ex = px - t * dx
        const ey = py - t * dy
        if (ex * ex + ey * ey <= r * r) mask[y * g.w + x] = value
      }
    }
  }
}

const INF = 1e20

/** Felzenszwalb & Huttenlocher's 1D squared distance transform, in place over a strided line. */
const edt1d = (f: Float64Array, d: Float64Array, v: Int32Array, z: Float64Array, n: number) => {
  let k = 0
  v[0] = 0
  z[0] = -INF
  z[1] = INF
  for (let q = 1; q < n; q++) {
    let s = (f[q]! + q * q - (f[v[k]!]! + v[k]! * v[k]!)) / (2 * q - 2 * v[k]!)
    while (s <= z[k]!) {
      k--
      s = (f[q]! + q * q - (f[v[k]!]! + v[k]! * v[k]!)) / (2 * q - 2 * v[k]!)
    }
    k++
    v[k] = q
    z[k] = s
    z[k + 1] = INF
  }
  k = 0
  for (let q = 0; q < n; q++) {
    while (z[k + 1]! < q) k++
    const dq = q - v[k]!
    d[q] = dq * dq + f[v[k]!]!
  }
}

/** Distance in cells from every cell to the nearest cell where `mask` equals `target`. */
export const distanceTo = (g: Grid, mask: Uint8Array, target: number): Float32Array => {
  const n = Math.max(g.w, g.h)
  const f = new Float64Array(n)
  const d = new Float64Array(n)
  const v = new Int32Array(n)
  const z = new Float64Array(n + 1)
  const grid = new Float64Array(g.w * g.h)
  for (let i = 0; i < grid.length; i++) grid[i] = mask[i] === target ? 0 : INF
  for (let x = 0; x < g.w; x++) {
    for (let y = 0; y < g.h; y++) f[y] = grid[y * g.w + x]!
    edt1d(f, d, v, z, g.h)
    for (let y = 0; y < g.h; y++) grid[y * g.w + x] = d[y]!
  }
  const out = new Float32Array(g.w * g.h)
  for (let y = 0; y < g.h; y++) {
    for (let x = 0; x < g.w; x++) f[x] = grid[y * g.w + x]!
    edt1d(f, d, v, z, g.w)
    for (let x = 0; x < g.w; x++) out[y * g.w + x] = Math.sqrt(d[x]!)
  }
  return out
}

/**
 * Signed distance in metres: positive inside the mask, negative outside, zero on
 * the boundary between a cell inside and one outside.
 */
export const signedDistance = (g: Grid, mask: Uint8Array): Float32Array => {
  const toIn = distanceTo(g, mask, 1)
  const toOut = distanceTo(g, mask, 0)
  const out = new Float32Array(g.w * g.h)
  for (let i = 0; i < out.length; i++) out[i] = (mask[i] ? toOut[i]! - 0.5 : -(toIn[i]! - 0.5)) * g.res
  return out
}

/** Bilinear sample of a cell-centred field at game metres (x, y), clamped at the edges. */
export const sample = (g: Grid, field: ArrayLike<number>, x: number, y: number): number => {
  const fx = Math.max(0, Math.min(g.w - 1.0001, (x - ORIGIN.x) / g.res - 0.5))
  const fy = Math.max(0, Math.min(g.h - 1.0001, (y - ORIGIN.y) / g.res - 0.5))
  const ix = Math.floor(fx)
  const iy = Math.floor(fy)
  const tx = fx - ix
  const ty = fy - iy
  const i = iy * g.w + ix
  return (field[i]! * (1 - tx) + field[i + 1]! * tx) * (1 - ty) + (field[i + g.w]! * (1 - tx) + field[i + g.w + 1]! * tx) * ty
}

/** The value of the cell containing (x, y), or `fallback` outside the grid. */
export const cellAt = (g: Grid, field: ArrayLike<number>, x: number, y: number, fallback = 0): number => {
  const cx = Math.floor((x - ORIGIN.x) / g.res)
  const cy = Math.floor((y - ORIGIN.y) / g.res)
  if (cx < 0 || cy < 0 || cx >= g.w || cy >= g.h) return fallback
  return field[cy * g.w + cx]!
}

/** Separable box blur of radius `r` cells, repeated `passes` times (≈ Gaussian). */
export const blurField = (g: Grid, field: Float32Array, r: number, passes = 2): Float32Array => {
  let src = Float32Array.from(field)
  let dst = new Float32Array(field.length)
  const line = new Float32Array(Math.max(g.w, g.h))
  const run = (n: number, get: (i: number) => number, set: (i: number, v: number) => void) => {
    for (let i = 0; i < n; i++) line[i] = get(i)
    let acc = 0
    for (let i = -r; i <= r; i++) acc += line[Math.max(0, Math.min(n - 1, i))]!
    for (let i = 0; i < n; i++) {
      set(i, acc / (2 * r + 1))
      acc += line[Math.min(n - 1, i + r + 1)]! - line[Math.max(0, i - r)]!
    }
  }
  for (let p = 0; p < passes; p++) {
    for (let y = 0; y < g.h; y++) run(g.w, (i) => src[y * g.w + i]!, (i, v) => { dst[y * g.w + i] = v })
    ;[src, dst] = [dst, src]
    for (let x = 0; x < g.w; x++) run(g.h, (i) => src[i * g.w + x]!, (i, v) => { dst[i * g.w + x] = v })
    ;[src, dst] = [dst, src]
  }
  return src
}

/**
 * Fills unknown cells (weight 0) from known ones by push-pull: average down a
 * pyramid by weight, then pull coarse values into the gaps on the way back up.
 * Known cells keep their value in proportion to their weight.
 */
export const pushPull = (g: Grid, values: Float32Array, weights: Float32Array): Float32Array => {
  type Level = { w: number; h: number; v: Float32Array; k: Float32Array }
  const levels: Array<Level> = [{ w: g.w, h: g.h, v: values, k: weights }]
  while (levels.at(-1)!.w > 1 || levels.at(-1)!.h > 1) {
    const a = levels.at(-1)!
    const w = Math.ceil(a.w / 2)
    const h = Math.ceil(a.h / 2)
    const v = new Float32Array(w * h)
    const k = new Float32Array(w * h)
    for (let y = 0; y < a.h; y++) {
      for (let x = 0; x < a.w; x++) {
        const i = y * a.w + x
        const j = (y >> 1) * w + (x >> 1)
        v[j]! += a.v[i]! * a.k[i]!
        k[j]! += a.k[i]!
      }
    }
    for (let j = 0; j < v.length; j++) {
      if (k[j]! > 0) v[j] = v[j]! / k[j]!
      // Confidence saturates, so dense regions do not swamp the pull.
      k[j] = Math.min(1, k[j]!)
    }
    levels.push({ w, h, v, k })
  }
  for (let l = levels.length - 2; l >= 0; l--) {
    const a = levels[l]!
    const c = levels[l + 1]!
    const out = new Float32Array(a.w * a.h)
    for (let y = 0; y < a.h; y++) {
      for (let x = 0; x < a.w; x++) {
        // Bilinear from the coarse level (cell centres).
        const fx = Math.max(0, Math.min(c.w - 1, (x + 0.5) / 2 - 0.5))
        const fy = Math.max(0, Math.min(c.h - 1, (y + 0.5) / 2 - 0.5))
        const ix = Math.min(c.w - 1, Math.floor(fx))
        const iy = Math.min(c.h - 1, Math.floor(fy))
        const ix1 = Math.min(c.w - 1, ix + 1)
        const iy1 = Math.min(c.h - 1, iy + 1)
        const tx = fx - ix
        const ty = fy - iy
        const coarse =
          (c.v[iy * c.w + ix]! * (1 - tx) + c.v[iy * c.w + ix1]! * tx) * (1 - ty) +
          (c.v[iy1 * c.w + ix]! * (1 - tx) + c.v[iy1 * c.w + ix1]! * tx) * ty
        const i = y * a.w + x
        const k = Math.min(1, a.k[i]!)
        out[i] = a.v[i]! * k + coarse * (1 - k)
      }
    }
    a.v = out
  }
  return levels[0]!.v
}
