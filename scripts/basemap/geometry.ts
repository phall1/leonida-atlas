/**
 * Raster → vector: marching squares, ring nesting, simplification and GeoJSON
 * assembly. Rings are arrays of [x, y] points.
 *
 * The marching-squares case table and fragment stitching follow d3-contour
 * (https://github.com/d3/d3-contour, ISC, Copyright 2012-2026 Mike Bostock),
 * re-implemented with Maps and a fast hole-assignment step so it scales to
 * multi-million-pixel masks.
 */

export type Pt = [number, number]
export type Ring = Array<Pt>

const CASES: ReadonlyArray<ReadonlyArray<readonly [Pt, Pt]>> = [
  [],
  [[[1.0, 1.5], [0.5, 1.0]]],
  [[[1.5, 1.0], [1.0, 1.5]]],
  [[[1.5, 1.0], [0.5, 1.0]]],
  [[[1.0, 0.5], [1.5, 1.0]]],
  [[[1.0, 1.5], [0.5, 1.0]], [[1.0, 0.5], [1.5, 1.0]]],
  [[[1.0, 0.5], [1.0, 1.5]]],
  [[[1.0, 0.5], [0.5, 1.0]]],
  [[[0.5, 1.0], [1.0, 0.5]]],
  [[[1.0, 1.5], [1.0, 0.5]]],
  [[[0.5, 1.0], [1.0, 0.5]], [[1.5, 1.0], [1.0, 1.5]]],
  [[[1.5, 1.0], [1.0, 0.5]]],
  [[[0.5, 1.0], [1.5, 1.0]]],
  [[[1.0, 1.5], [1.5, 1.0]]],
  [[[0.5, 1.0], [1.0, 1.5]]],
  []
]

interface Fragment {
  start: number
  end: number
  ring: Ring
}

/**
 * Traces iso-rings of `values` (w × h, row-major) at `threshold` with linear
 * interpolation. Output coordinates are in pixel-edge space: pixel (i, j)
 * covers [i, i + 1] × [j, j + 1]. Exterior rings have positive `signedArea`.
 */
export const traceRings = (values: ArrayLike<number>, w: number, h: number, threshold: number): Array<Ring> => {
  const rings: Array<Ring> = []
  const byStart = new Map<number, Fragment>()
  const byEnd = new Map<number, Fragment>()
  const above = (i: number) => (values[i]! >= threshold ? 1 : 0)
  const index = (p: Pt) => p[0] * 2 + p[1] * (w + 1) * 4
  let x = 0
  let y = 0

  const stitch = (line: readonly [Pt, Pt]) => {
    const start: Pt = [line[0][0] + x, line[0][1] + y]
    const end: Pt = [line[1][0] + x, line[1][1] + y]
    const si = index(start)
    const ei = index(end)
    let f = byEnd.get(si)
    if (f) {
      const g = byStart.get(ei)
      if (g) {
        byEnd.delete(f.end)
        byStart.delete(g.start)
        if (f === g) {
          f.ring.push(end)
          rings.push(f.ring)
        } else {
          const merged = { start: f.start, end: g.end, ring: f.ring.concat(g.ring) }
          byStart.set(merged.start, merged)
          byEnd.set(merged.end, merged)
        }
      } else {
        byEnd.delete(f.end)
        f.ring.push(end)
        f.end = ei
        byEnd.set(ei, f)
      }
      return
    }
    f = byStart.get(ei)
    if (f) {
      const g = byEnd.get(si)
      if (g) {
        byStart.delete(f.start)
        byEnd.delete(g.end)
        if (f === g) {
          f.ring.push(end)
          rings.push(f.ring)
        } else {
          const merged = { start: g.start, end: f.end, ring: g.ring.concat(f.ring) }
          byStart.set(merged.start, merged)
          byEnd.set(merged.end, merged)
        }
      } else {
        byStart.delete(f.start)
        f.ring.unshift(start)
        f.start = si
        byStart.set(si, f)
      }
      return
    }
    const nf = { start: si, end: ei, ring: [start, end] }
    byStart.set(si, nf)
    byEnd.set(ei, nf)
  }
  const run = (c: number) => {
    const lines = CASES[c]!
    for (let k = 0; k < lines.length; k++) stitch(lines[k]!)
  }

  // First row (y = -1).
  x = y = -1
  let t0 = 0
  let t1 = above(0)
  let t2 = 0
  let t3 = 0
  run(t1 << 1)
  while (++x < w - 1) {
    t0 = t1
    t1 = above(x + 1)
    run(t0 | (t1 << 1))
  }
  run(t1)
  // Intermediate rows.
  while (++y < h - 1) {
    x = -1
    t1 = above(y * w + w)
    t2 = above(y * w)
    run((t1 << 1) | (t2 << 2))
    while (++x < w - 1) {
      t0 = t1
      t1 = above(y * w + w + x + 1)
      t3 = t2
      t2 = above(y * w + x + 1)
      run(t0 | (t1 << 1) | (t2 << 2) | (t3 << 3))
    }
    run(t1 | (t2 << 3))
  }
  // Last row.
  x = -1
  t2 = above(y * w)
  run(t2 << 2)
  while (++x < w - 1) {
    t3 = t2
    t2 = above(y * w + x + 1)
    run((t2 << 2) | (t3 << 3))
  }
  run(t2 << 3)

  // Linear interpolation of vertices sitting on grid lines.
  const valid = (v: number | undefined) => (v === undefined || Number.isNaN(v) ? -Infinity : v)
  const smooth1 = (p: number, v0: number, v1: number) => {
    const d = (threshold - v0) / (v1 - v0)
    return Number.isFinite(d) ? p + d - 0.5 : p
  }
  for (const ring of rings) {
    for (const point of ring) {
      const px = point[0]
      const py = point[1]
      const xt = px | 0
      const yt = py | 0
      const v1 = valid(values[yt * w + xt])
      if (px > 0 && px < w && xt === px) point[0] = smooth1(px, valid(values[yt * w + xt - 1]), v1)
      if (py > 0 && py < h && yt === py) point[1] = smooth1(py, valid(values[(yt - 1) * w + xt]), v1)
    }
  }
  return rings
}

/** Shoelace area, sign per d3-contour convention (positive = exterior in pixel space). */
export const signedArea = (ring: Ring): number => {
  const n = ring.length
  let a = ring[n - 1]![1] * ring[0]![0] - ring[n - 1]![0] * ring[0]![1]
  for (let i = 1; i < n; i++) a += ring[i - 1]![1] * ring[i]![0] - ring[i - 1]![0] * ring[i]![1]
  return a / 2
}

interface Indexed {
  readonly ring: Ring
  readonly area: number
  readonly minX: number
  readonly minY: number
  readonly maxX: number
  readonly maxY: number
  bands?: Map<number, Array<number>>
}

const indexRing = (ring: Ring, area: number): Indexed => {
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity
  for (const [x, y] of ring) {
    if (x < minX) minX = x
    if (y < minY) minY = y
    if (x > maxX) maxX = x
    if (y > maxY) maxY = y
  }
  return { ring, area, minX, minY, maxX, maxY }
}

/** Even-odd point-in-ring with a lazily built per-row edge index. */
const contains = (e: Indexed, px: number, py: number): boolean => {
  if (!e.bands) {
    const bands = new Map<number, Array<number>>()
    const r = e.ring
    for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
      const lo = Math.floor(Math.min(r[i]![1], r[j]![1]))
      const hi = Math.floor(Math.max(r[i]![1], r[j]![1]))
      for (let b = lo; b <= hi; b++) {
        const list = bands.get(b)
        if (list) list.push(i)
        else bands.set(b, [i])
      }
    }
    e.bands = bands
  }
  const r = e.ring
  let inside = false
  for (const i of e.bands.get(Math.floor(py)) ?? []) {
    const j = i === 0 ? r.length - 1 : i - 1
    const [xi, yi] = r[i]!
    const [xj, yj] = r[j]!
    if ((yi > py) !== (yj > py) && px < ((xj - xi) * (py - yi)) / (yj - yi) + xi) inside = !inside
  }
  return inside
}

/** Groups traced rings into polygons: [exterior, ...holes]. */
export const nestRings = (rings: ReadonlyArray<Ring>): Array<Array<Ring>> => {
  const exteriors: Array<Indexed> = []
  const holes: Array<Indexed> = []
  for (const ring of rings) {
    if (ring.length < 4) continue
    const a = signedArea(ring)
    if (a > 0) exteriors.push(indexRing(ring, a))
    else if (a < 0) holes.push(indexRing(ring, -a))
  }
  exteriors.sort((a, b) => a.area - b.area)
  const polygons = new Map<Indexed, Array<Ring>>(exteriors.map((e) => [e, [e.ring]]))
  for (const hole of holes) {
    const [px, py] = hole.ring[0]!
    const parent = exteriors.find((e) =>
      e.area > hole.area && e.minX <= hole.minX && e.minY <= hole.minY && e.maxX >= hole.maxX &&
      e.maxY >= hole.maxY && contains(e, px, py)
    )
    if (parent) polygons.get(parent)!.push(hole.ring)
  }
  return [...polygons.values()]
}

const sqSegDist = (p: Pt, a: Pt, b: Pt) => {
  let x = a[0], y = a[1]
  let dx = b[0] - x, dy = b[1] - y
  if (dx !== 0 || dy !== 0) {
    const t = ((p[0] - x) * dx + (p[1] - y) * dy) / (dx * dx + dy * dy)
    if (t > 1) { x = b[0]; y = b[1] }
    else if (t > 0) { x += dx * t; y += dy * t }
  }
  dx = p[0] - x
  dy = p[1] - y
  return dx * dx + dy * dy
}

/** Iterative Douglas–Peucker over an open polyline. */
export const simplifyLine = (pts: ReadonlyArray<Pt>, tolerance: number): Array<Pt> => {
  const n = pts.length
  if (n <= 2) return pts.slice()
  const keep = new Uint8Array(n)
  keep[0] = keep[n - 1] = 1
  const sq = tolerance * tolerance
  const stack: Array<number> = [0, n - 1]
  while (stack.length) {
    const last = stack.pop()!
    const first = stack.pop()!
    let maxD = 0
    let idx = -1
    for (let i = first + 1; i < last; i++) {
      const d = sqSegDist(pts[i]!, pts[first]!, pts[last]!)
      if (d > maxD) { maxD = d; idx = i }
    }
    if (idx >= 0 && maxD > sq) {
      keep[idx] = 1
      stack.push(first, idx, idx, last)
    }
  }
  return pts.filter((_, i) => keep[i] === 1)
}

/** Simplifies a closed ring (first point need not repeat); splits at the farthest vertex. */
export const simplifyRing = (ring: Ring, tolerance: number): Ring => {
  const p0 = ring[0]!
  let far = 0
  let best = -1
  for (let i = 1; i < ring.length; i++) {
    const d = (ring[i]![0] - p0[0]) ** 2 + (ring[i]![1] - p0[1]) ** 2
    if (d > best) { best = d; far = i }
  }
  const a = simplifyLine(ring.slice(0, far + 1), tolerance)
  const b = simplifyLine([...ring.slice(far), p0], tolerance)
  return [...a, ...b.slice(1, -1)]
}

const round6 = (v: number) => Math.round(v * 1e6) / 1e6

/**
 * Converts pixel-space polygons to GeoJSON lng/lat polygons: transform, simplify
 * (metres), drop small rings, enforce RFC 7946 winding (exterior CCW).
 */
export const toGeoPolygons = (
  polygons: ReadonlyArray<Array<Ring>>,
  toWorld: (p: Pt) => Pt,
  toLngLat: (p: Pt) => Pt,
  opts: { readonly tolerance: number; readonly minExterior: number; readonly minHole: number }
): Array<Array<Array<Pt>>> => {
  const out: Array<Array<Array<Pt>>> = []
  const finish = (ring: Ring, ccw: boolean): Array<Pt> | undefined => {
    const simple = simplifyRing(ring, opts.tolerance)
    if (simple.length < 3) return undefined
    // signedArea > 0 means clockwise in y-up world space.
    const isCcw = signedArea(simple) < 0
    if (isCcw !== ccw) simple.reverse()
    const coords: Array<Pt> = []
    for (const p of simple) {
      const [lng, lat] = toLngLat(p)
      const q: Pt = [round6(lng), round6(lat)]
      const prev = coords[coords.length - 1]
      if (!prev || prev[0] !== q[0] || prev[1] !== q[1]) coords.push(q)
    }
    if (coords.length < 3) return undefined
    coords.push([coords[0]![0], coords[0]![1]])
    return coords
  }
  for (const polygon of polygons) {
    const world = polygon.map((ring) => ring.map(toWorld))
    if (Math.abs(signedArea(world[0]!)) < opts.minExterior) continue
    const exterior = finish(world[0]!, true)
    if (!exterior) continue
    const rings = [exterior]
    for (const hole of world.slice(1)) {
      if (Math.abs(signedArea(hole)) < opts.minHole) continue
      const h = finish(hole, false)
      if (h) rings.push(h)
    }
    out.push(rings)
  }
  return out
}
