/**
 * Procedural city blocks for the world build. Buildings line the streets of the
 * traced urban landcover, facing the road they stand on, and fill the blocks
 * behind. Their heights follow what the data implies: dense clusters of places
 * make a downtown, and places recorded well above the ground stand on roofs.
 *
 * Deterministic: the same inputs always give the same city.
 */
import { type Building, ORIGIN, Style } from "../../src/world/format.ts"
import { cellAt, type Grid, toCell } from "./raster.ts"
import type { Line } from "./terrain.ts"

/** Mulberry32: a small seeded generator. */
export const rng = (seed: number) => () => {
  seed = (seed + 0x6d2b79f5) | 0
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed)
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296
}

type Segment = { ax: number; ay: number; bx: number; by: number; half: number }

/** Spatial hash of road segments for nearest-road queries. */
export class Segments {
  private readonly cells = new Map<number, Array<Segment>>()
  constructor(private readonly size: number) {}
  private key(cx: number, cy: number) { return cx * 73856093 ^ cy * 19349663 }
  add(s: Segment) {
    const x0 = Math.floor(Math.min(s.ax, s.bx) / this.size)
    const x1 = Math.floor(Math.max(s.ax, s.bx) / this.size)
    const y0 = Math.floor(Math.min(s.ay, s.by) / this.size)
    const y1 = Math.floor(Math.max(s.ay, s.by) / this.size)
    for (let x = x0; x <= x1; x++) for (let y = y0; y <= y1; y++) {
      const k = this.key(x, y)
      let list = this.cells.get(k)
      if (!list) this.cells.set(k, (list = []))
      list.push(s)
    }
  }
  /** The nearest segment within the 3×3 neighbourhood, with its distance and direction. */
  nearest(x: number, y: number): { d: number; angle: number; half: number } | undefined {
    const cx = Math.floor(x / this.size)
    const cy = Math.floor(y / this.size)
    let best: { d: number; angle: number; half: number } | undefined
    for (let i = -1; i <= 1; i++) for (let j = -1; j <= 1; j++) {
      for (const s of this.cells.get(this.key(cx + i, cy + j)) ?? []) {
        const dx = s.bx - s.ax
        const dy = s.by - s.ay
        const len2 = dx * dx + dy * dy || 1e-9
        const t = Math.max(0, Math.min(1, ((x - s.ax) * dx + (y - s.ay) * dy) / len2))
        const d = Math.hypot(x - s.ax - t * dx, y - s.ay - t * dy)
        if (!best || d < best.d) best = { d, angle: Math.atan2(dy, dx), half: s.half }
      }
    }
    return best
  }
}

export const roadHalfWidth = (cls: Line["cls"]) => (cls === "major" ? 9 : cls === "minor" ? 5 : 2.5)

export type CityInput = {
  /** The mask grid (fine, e.g. 4 m). */
  readonly grid: Grid
  readonly urban: Uint8Array
  readonly land: Uint8Array
  readonly roads: Uint8Array
  readonly lines: ReadonlyArray<Line>
  /** Ground height in metres. */
  readonly ground: (x: number, y: number) => number
  /** Signed distance to the coast in metres (positive on land). */
  readonly coast: (x: number, y: number) => number
  /** Signed distance to sand in metres. */
  readonly sand: (x: number, y: number) => number
  /** Place density in [0, 1], 1 at the densest downtown. */
  readonly density: (x: number, y: number) => number
  /** Rooftop evidence: height above ground recorded within ~40 m, or 0. */
  readonly rooftop: (x: number, y: number) => number
  /** The skyline envelope: how tall buildings get around here, from nearby rooftop evidence. */
  readonly skyline: (x: number, y: number) => number
}

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v))

/** Corners of a rotated rectangle. */
const corners = (x: number, y: number, w: number, d: number, a: number) => {
  const c = Math.cos(a)
  const s = Math.sin(a)
  const hw = w / 2
  const hd = d / 2
  return [
    [x + c * hw - s * hd, y + s * hw + c * hd],
    [x - c * hw - s * hd, y - s * hw + c * hd],
    [x - c * hw + s * hd, y - s * hw - c * hd],
    [x + c * hw + s * hd, y + s * hw - c * hd]
  ] as const
}

export const generateCity = (input: CityInput): Array<Building> => {
  const { grid } = input
  const random = rng(0x1e0a1da)
  // 0 free, 1 blocked (not urban, road or water), 2 built.
  const occupied = new Uint8Array(grid.w * grid.h)
  for (let i = 0; i < occupied.length; i++) occupied[i] = input.urban[i] && input.land[i] && !input.roads[i] ? 0 : 1
  const segments = new Segments(64)
  for (const l of input.lines) {
    if (l.cls === "track") continue
    for (let i = 1; i < l.pts.length; i++) {
      const [ax, ay] = l.pts[i - 1]!
      const [bx, by] = l.pts[i]!
      segments.add({ ax, ay, bx, by, half: roadHalfWidth(l.cls) })
    }
  }

  /** Whether a rectangle (plus `pad` metres) is entirely on free cells. */
  const fits = (x: number, y: number, w: number, d: number, a: number, pad: number) => {
    const c = Math.cos(a)
    const s = Math.sin(a)
    const step = grid.res * 0.7
    for (let u = -w / 2 - pad; u <= w / 2 + pad + 1e-6; u += step) {
      for (let v = -d / 2 - pad; v <= d / 2 + pad + 1e-6; v += step) {
        if (cellAt(grid, occupied, x + c * u - s * v, y + s * u + c * v, 1) !== 0) return false
      }
    }
    return true
  }
  const stamp = (x: number, y: number, w: number, d: number, a: number) => {
    const c = Math.cos(a)
    const s = Math.sin(a)
    const step = grid.res * 0.5
    for (let u = -w / 2; u <= w / 2; u += step) {
      for (let v = -d / 2; v <= d / 2; v += step) {
        const [cx, cy] = toCell(grid, x + c * u - s * v, y + s * u + c * v)
        const ix = Math.floor(cx)
        const iy = Math.floor(cy)
        if (ix >= 0 && iy >= 0 && ix < grid.w && iy < grid.h) occupied[iy * grid.w + ix] = 2
      }
    }
  }

  const out: Array<Building> = []
  const place = (x: number, y: number, w: number, d: number, a: number) => {
    const density = input.density(x, y)
    const roof = input.rooftop(x, y)
    const coast = input.coast(x, y)
    const nearBeach = coast < 500 || input.sand(x, y) > -250
    const sky = input.skyline(x, y)
    // Heights: modest by density, lifted toward the skyline envelope the rooftops imply.
    const spread = Math.exp((random() - 0.5) * 0.9)
    let height = (4 + density * density * 30) * spread
    if (density < 0.2) height = 4 + random() * (density < 0.08 ? 4 : 7)
    if (sky > 20 && random() < 0.25 + Math.min(0.6, sky / 300)) height = Math.max(height, sky * (0.35 + random() * 0.7))
    if (roof > 0) height = Math.max(height, roof + 2 + random() * 6)
    // Big footprints stay low unless the data says otherwise (warehouses, malls).
    const area = w * d
    if (area > 1800 && roof === 0 && sky < 40) height = Math.min(height, 9 + random() * 6)
    height = clamp(height, 3.5, 320)
    // Towers are slender: trim a footprint that is too fat for its height.
    let style: number
    if (height > 45) style = nearBeach && random() < 0.75 ? Style.condo : Style.glass
    else if (height > 16) style = nearBeach && random() < 0.6 ? Style.condo : random() < 0.5 ? Style.concrete : Style.glass
    else if (area > 1400) style = Style.industrial
    else if (nearBeach && density > 0.15) style = Style.deco
    else style = density < 0.3 ? Style.house : random() < 0.4 ? Style.deco : Style.concrete
    const [p0, p1, p2, p3] = corners(x, y, w, d, a)
    const z = Math.min(input.ground(p0[0], p0[1]), input.ground(p1[0], p1[1]), input.ground(p2[0], p2[1]), input.ground(p3[0], p3[1]), input.ground(x, y))
    out.push({ x, y, z, width: w, depth: d, height, angle: a, style })
    stamp(x, y, w, d, a)
  }

  /** Frontage and depth for a lot, by how dense the district is. */
  const lot = (density: number, sky = 0) => {
    if (sky > 60) return { w: 22 + random() * 26, d: 22 + random() * 22, gap: 3 + random() * 4, set: 3 + random() * 2 }
    if (density < 0.2) return { w: 9 + random() * 6, d: 9 + random() * 6, gap: 4 + random() * 5, set: 5 + random() * 4 }
    if (density < 0.5) return { w: 12 + random() * 14, d: 12 + random() * 14, gap: 3 + random() * 4, set: 3 + random() * 3 }
    return { w: 18 + random() * 26, d: 18 + random() * 24, gap: 3 + random() * 3, set: 2 + random() * 2 }
  }

  // 1. Street frontage: walk both sides of every urban road, continuously along its length.
  for (const l of input.lines) {
    if (l.cls === "track") continue
    const half = roadHalfWidth(l.cls)
    const cum = [0]
    for (let i = 1; i < l.pts.length; i++) cum.push(cum[i - 1]! + Math.hypot(l.pts[i]![0] - l.pts[i - 1]![0], l.pts[i]![1] - l.pts[i - 1]![1]))
    const total = cum.at(-1)!
    if (total < 10) continue
    const at = (t: number) => {
      let i = 1
      while (i < cum.length - 1 && cum[i]! < t) i++
      const [ax, ay] = l.pts[i - 1]!
      const [bx, by] = l.pts[i]!
      const seg = cum[i]! - cum[i - 1]! || 1e-9
      const u = (t - cum[i - 1]!) / seg
      return { x: ax + (bx - ax) * u, y: ay + (by - ay) * u, tx: (bx - ax) / seg, ty: (by - ay) / seg }
    }
    for (const side of [-1, 1]) {
      let t = 3 + random() * 5
      while (t < total - 3) {
        const p = at(t)
        if (cellAt(grid, input.urban, p.x - p.ty * side * 15, p.y + p.tx * side * 15, 0) === 0) {
          t += 10
          continue
        }
        const { w, d, gap, set } = lot(input.density(p.x, p.y), input.skyline(p.x, p.y))
        const mid = at(Math.min(total, t + w / 2))
        const angle = Math.atan2(mid.ty, mid.tx)
        let placed = false
        for (const scale of [1, 0.75, 0.55]) {
          const off = half + set + (d * scale) / 2
          const cx = mid.x - mid.ty * side * off
          const cy = mid.y + mid.tx * side * off
          if (fits(cx, cy, w * scale, d * scale, angle, 1)) {
            place(cx, cy, w * scale, d * scale, angle)
            t += w * scale + gap
            placed = true
            break
          }
        }
        if (!placed) t += 4
      }
    }
  }

  // 2. Block interiors: every free cell, in a shuffled order, tries a lot aligned with the nearest street.
  const free: Array<number> = []
  for (let i = 0; i < occupied.length; i++) if (occupied[i] === 0) free.push(i)
  for (let k = free.length - 1; k > 0; k--) {
    const j = Math.floor(random() * (k + 1))
    ;[free[k], free[j]] = [free[j]!, free[k]!]
  }
  for (const [pass, scales] of [[0, [1, 0.8, 0.6, 0.45]], [1, [0.6, 0.45, 0.35]]] as const) {
  for (const i of free) {
    if (occupied[i] !== 0) continue
    const x = (i % grid.w + 0.5) * grid.res + ORIGIN.x
    const y = (Math.floor(i / grid.w) + 0.5) * grid.res + ORIGIN.y
    const near = segments.nearest(x, y)
    if (!near || near.d > 160) continue
    const { w, d } = lot(input.density(x, y), input.skyline(x, y))
    for (const scale of scales) {
      if (w * scale < 6 + pass || d * scale < 6 + pass) break
      if (fits(x, y, w * scale, d * scale, near.angle, 1)) {
        place(x, y, w * scale, d * scale, near.angle)
        break
      }
    }
  }
  }
  return out
}
