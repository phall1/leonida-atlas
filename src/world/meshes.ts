/**
 * Geometry built in the browser from decoded tiles: terrain grids with
 * skirts, road ribbons with elevated decks and pillars, recorded buildings
 * and vegetation instances. Plain three.js buffers; materials come from
 * `materials.ts`.
 */
import {
  BufferAttribute,
  BufferGeometry,
  Float32BufferAttribute,
  Matrix4,
  Quaternion,
  ShapeUtils,
  Vector2,
  Vector3
} from "three"
import { type Building, fieldAt, FIELD, FIELDS, fieldRange, heightAt, type Tile, tileOrigin, tileSize } from "./format.ts"
import { toScene } from "./scene.ts"

/** Terrain vertices per tile edge. */
export const VERTS = FIELD

/**
 * A tile's terrain: 65 × 65 vertices on the distance-field samples, so every
 * class boundary is per-vertex exact, plus skirts that hide cracks between
 * levels. Water vertices sit at the water's surface.
 */
export const terrainGeometry = (tile: Tile): BufferGeometry => {
  const size = tileSize(tile.level)
  const { x: ox, y: oy } = tileOrigin(tile.level, tile.col, tile.row)
  const n = VERTS
  const step = size / (n - 1)
  const range = fieldRange(tile.level)
  const ring = 4 * (n - 1)
  const count = n * n + ring
  const position = new Float32Array(count * 3)
  const normal = new Float32Array(count * 3)
  const field = new Float32Array(count * 4)
  const extra = new Float32Array(count * 2)
  const surface = new Float32Array(n * n)
  for (let j = 0; j < n; j++) {
    for (let i = 0; i < n; i++) {
      const k = j * n + i
      const x = ox + i * step
      const y = oy + j * step
      const h = heightAt(tile, x, y)
      const f = (c: number) => (tile.fields[k * FIELDS + c]! / 127) * range
      const land = f(0)
      const wet = land < 0
      const top = wet ? Math.max(h, 0) : h
      surface[k] = top
      const [sx, sy, sz] = toScene(x, y, top)
      position.set([sx, sy, sz], k * 3)
      field.set([land, f(1), f(2), f(3)], k * 4)
      extra.set([f(4), wet ? Math.max(0, -h) : 0], k * 2)
    }
  }
  // Normals from the surface, central differences (one-sided at the edges).
  for (let j = 0; j < n; j++) {
    for (let i = 0; i < n; i++) {
      const k = j * n + i
      const hx0 = i > 0 ? surface[k - 1]! : heightAt(tile, ox - step, oy + j * step)
      const hx1 = i < n - 1 ? surface[k + 1]! : heightAt(tile, ox + size + step, oy + j * step)
      const hy0 = j > 0 ? surface[k - n]! : heightAt(tile, ox + i * step, oy - step)
      const hy1 = j < n - 1 ? surface[k + n]! : heightAt(tile, ox + i * step, oy + size + step)
      // Game y is scene −z.
      const v = new Vector3(-(hx1 - hx0) / (2 * step), 1, (hy1 - hy0) / (2 * step)).normalize()
      normal.set([v.x, v.y, v.z], k * 3)
    }
  }
  // Skirt: the border vertices again, dropped by a few metres.
  const border: Array<number> = []
  for (let i = 0; i < n - 1; i++) border.push(i)
  for (let j = 0; j < n - 1; j++) border.push(j * n + n - 1)
  for (let i = n - 1; i > 0; i--) border.push((n - 1) * n + i)
  for (let j = n - 1; j > 0; j--) border.push(j * n)
  const drop = 2 + size * 0.006
  border.forEach((k, r) => {
    const d = n * n + r
    position.set([position[k * 3]!, position[k * 3 + 1]! - drop, position[k * 3 + 2]!], d * 3)
    normal.set([normal[k * 3]!, normal[k * 3 + 1]!, normal[k * 3 + 2]!], d * 3)
    field.set([field[k * 4]!, field[k * 4 + 1]!, field[k * 4 + 2]!, field[k * 4 + 3]!], d * 4)
    extra.set([extra[k * 2]!, extra[k * 2 + 1]!], d * 2)
  })
  const index: Array<number> = []
  for (let j = 0; j < n - 1; j++) {
    for (let i = 0; i < n - 1; i++) {
      const a = j * n + i
      index.push(a, a + 1, a + n, a + 1, a + n + 1, a + n)
    }
  }
  for (let r = 0; r < ring; r++) {
    const a = border[r]!
    const b = border[(r + 1) % ring]!
    const da = n * n + r
    const db = n * n + ((r + 1) % ring)
    // Both windings: the skirt shows from either side.
    index.push(a, da, b, b, da, db, a, b, da, b, db, da)
  }
  const g = new BufferGeometry()
  g.setAttribute("position", new BufferAttribute(position, 3))
  g.setAttribute("normal", new BufferAttribute(normal, 3))
  g.setAttribute("field", new BufferAttribute(field, 4))
  g.setAttribute("extra", new BufferAttribute(extra, 2))
  g.setIndex(index)
  g.computeBoundingSphere()
  g.computeBoundingBox()
  return g
}

const HALF_WIDTH = [8, 4.6, 2.2]

/**
 * Road ribbons for a tile: one strip per road with mitred joins, lifted just
 * above the ground; elevated roads get deck sides and pillars down to `ground`.
 */
export const roadGeometry = (tile: Tile, ground: (x: number, y: number) => number): BufferGeometry | undefined => {
  if (tile.roads.length === 0) return undefined
  const position: Array<number> = []
  const normal: Array<number> = []
  const road: Array<number> = []
  const index: Array<number> = []
  const vertex = (p: readonly [number, number, number], nx: number, ny: number, nz: number, u: number, v: number, kind: number, half: number) => {
    position.push(p[0], p[1], p[2])
    normal.push(nx, ny, nz)
    road.push(u, v, kind, half)
    return position.length / 3 - 1
  }
  const quad = (a: number, b: number, c: number, d: number) => index.push(a, b, c, b, d, c)
  for (const r of tile.roads) {
    const pts = r.points
    const n = pts.length / 3
    if (n < 2) continue
    const half = HALF_WIDTH[r.cls] ?? 3
    const lift = r.cls === 0 ? 0.32 : 0.26
    let u = 0
    let prevLeft = -1
    let prevRight = -1
    let prevBottomL = -1
    let prevBottomR = -1
    for (let i = 0; i < n; i++) {
      const x = pts[i * 3]!
      const y = pts[i * 3 + 1]!
      const z = pts[i * 3 + 2]!
      if (i > 0) u += Math.hypot(x - pts[i * 3 - 3]!, y - pts[i * 3 - 2]!)
      // Direction: average of the neighbouring segments (game x, y).
      const ax = i > 0 ? x - pts[i * 3 - 3]! : pts[i * 3 + 3]! - x
      const ay = i > 0 ? y - pts[i * 3 - 2]! : pts[i * 3 + 4]! - y
      const bx = i < n - 1 ? pts[i * 3 + 3]! - x : ax
      const by = i < n - 1 ? pts[i * 3 + 4]! - y : ay
      const la = Math.hypot(ax, ay) || 1
      const lb = Math.hypot(bx, by) || 1
      let dx = ax / la + bx / lb
      let dy = ay / la + by / lb
      const ld = Math.hypot(dx, dy) || 1
      dx /= ld
      dy /= ld
      // Mitre, limited so sharp turns do not spike.
      const cosHalf = Math.max(0.5, (ax / la) * dx + (ay / la) * dy)
      const w = half / cosHalf
      const nx = -dy * w
      const ny = dx * w
      const surface = z + lift
      const left = vertex(toScene(x + nx, y + ny, surface), 0, 1, 0, u, -1, r.cls, half)
      const right = vertex(toScene(x - nx, y - ny, surface), 0, 1, 0, u, 1, r.cls, half)
      if (i > 0) quad(prevLeft, prevRight, left, right)
      prevLeft = left
      prevRight = right
      if (r.elevated) {
        const deck = z - ground(x, y)
        const depth = deck > 2.5 ? 1.6 : 0
        // Sides: from the deck edge down 1.6 m, facing out.
        const sl = vertex(toScene(x + nx * 1.02, y + ny * 1.02, surface + 0.8), 0, 0.2, 0, u, 0, 3, half)
        const bl = vertex(toScene(x + nx * 1.02, y + ny * 1.02, surface - depth), 0, 0.2, 0, u, 0, 3, half)
        const sr = vertex(toScene(x - nx * 1.02, y - ny * 1.02, surface + 0.8), 0, 0.2, 0, u, 0, 3, half)
        const br = vertex(toScene(x - nx * 1.02, y - ny * 1.02, surface - depth), 0, 0.2, 0, u, 0, 3, half)
        if (i > 0 && prevBottomL >= 0) {
          quad(prevBottomL - 1, prevBottomL, sl, bl)
          quad(prevBottomR, prevBottomR - 1, br, sr)
          // Underside.
          index.push(prevBottomL, prevBottomR, bl, prevBottomR, br, bl)
        }
        prevBottomL = bl
        prevBottomR = br
        // Pillars every ~36 m where the deck is well above the ground.
        if (deck > 4 && Math.floor(u / 36) !== Math.floor((u - (i > 0 ? Math.hypot(ax, ay) : 0)) / 36)) {
          const g = ground(x, y) - 3
          const top = surface - depth
          const s = 1.3
          const c = [
            [x + s, y + s],
            [x - s, y + s],
            [x - s, y - s],
            [x + s, y - s]
          ] as const
          for (let e = 0; e < 4; e++) {
            const [px, py] = c[e]!
            const [qx, qy] = c[(e + 1) % 4]!
            const mx = (px + qx) / 2 - x
            const my = (py + qy) / 2 - y
            const a = vertex(toScene(px, py, top), mx, 0, -my, u, 0, 4, half)
            const b = vertex(toScene(qx, qy, top), mx, 0, -my, u, 0, 4, half)
            const d1 = vertex(toScene(px, py, g), mx, 0, -my, u, 0, 4, half)
            const d2 = vertex(toScene(qx, qy, g), mx, 0, -my, u, 0, 4, half)
            index.push(a, d1, b, b, d1, d2, a, b, d1, b, d2, d1)
          }
        }
      }
    }
  }
  const g = new BufferGeometry()
  g.setAttribute("position", new Float32BufferAttribute(position, 3))
  g.setAttribute("normal", new Float32BufferAttribute(normal, 3))
  g.setAttribute("road", new Float32BufferAttribute(road, 4))
  g.setIndex(index)
  g.computeBoundingSphere()
  return g
}

/** Sinks a building into the ground so it never floats over a coarser terrain. */
const SINK = 4

/** Whether game-metre (x, y) is inside a footprint ring (x, y pairs). */
export const insideFootprint = (ring: Float32Array, x: number, y: number) => {
  let inside = false
  const n = ring.length / 2
  for (let i = 0, j = n - 1; i < n; j = i++) {
    const [xi, yi, xj, yj] = [ring[i * 2]!, ring[i * 2 + 1]!, ring[j * 2]!, ring[j * 2 + 1]!]
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside
  }
  return inside
}

/**
 * A tile's recorded buildings as one mesh: each footprint extruded from its
 * base to its roof, walls and a flat roof. `building` is (metres along the
 * wall, metres above the base, height, 1 when a source records the height);
 * `tint` is a stable number in [0, 1) per building for its facade; `which`
 * the building's index in the list, to tell which one a ray hit.
 */
export const buildingGeometry = (buildings: ReadonlyArray<Building>): BufferGeometry => {
  const position: Array<number> = []
  const normal: Array<number> = []
  const data: Array<number> = []
  const tint: Array<number> = []
  const which: Array<number> = []
  const index: Array<number> = []
  let seed = 0
  let current = 0
  const vertex = (x: number, y: number, z: number, n: readonly [number, number, number], u: number, up: number, b: Building) => {
    position.push(...toScene(x, y, z))
    normal.push(...n)
    data.push(u, up, b.height, b.known ? 1 : 0)
    tint.push(seed)
    which.push(current)
    return position.length / 3 - 1
  }
  for (const [k, b] of buildings.entries()) {
    current = k
    const ring = b.footprint
    const count = ring.length / 2
    if (count < 3) continue
    // A stable per-building number for the facade's tone and lit windows.
    seed = Math.abs(Math.sin(ring[0]! * 12.9898 + ring[1]! * 78.233) * 43758.5453) % 1
    const bottom = b.z - SINK
    const top = b.z + b.height
    // Walls: one quad per edge, normals outward (the ring is counter-clockwise).
    let u = 0
    for (let i = 0; i < count; i++) {
      const [ax, ay] = [ring[i * 2]!, ring[i * 2 + 1]!]
      const [bx, by] = [ring[((i + 1) % count) * 2]!, ring[((i + 1) % count) * 2 + 1]!]
      const len = Math.hypot(bx - ax, by - ay) || 1
      // Game (dy, −dx) outward; scene z is −north.
      const n = [(by - ay) / len, 0, (bx - ax) / len] as const
      const a0 = vertex(ax, ay, bottom, n, u, -SINK, b)
      const b0 = vertex(bx, by, bottom, n, u + len, -SINK, b)
      const a1 = vertex(ax, ay, top, n, u, b.height, b)
      const b1 = vertex(bx, by, top, n, u + len, b.height, b)
      index.push(a0, b0, a1, a1, b0, b1)
      u += len
    }
    // Roof: the footprint triangulated.
    const contour = Array.from({ length: count }, (_, i) => new Vector2(ring[i * 2]!, ring[i * 2 + 1]!))
    const first = position.length / 3
    for (const p of contour) vertex(p.x, p.y, top, [0, 1, 0], 0, b.height, b)
    for (const [i, j, k] of ShapeUtils.triangulateShape(contour, [])) index.push(first + i!, first + j!, first + k!)
  }
  const g = new BufferGeometry()
  g.setAttribute("position", new Float32BufferAttribute(position, 3))
  g.setAttribute("normal", new Float32BufferAttribute(normal, 3))
  g.setAttribute("building", new Float32BufferAttribute(data, 4))
  g.setAttribute("tint", new Float32BufferAttribute(tint, 1))
  g.setAttribute("which", new Float32BufferAttribute(which, 1))
  g.setIndex(index)
  g.computeBoundingSphere()
  return g
}

// ---- Vegetation ----

const push3 = (out: Array<number>, x: number, y: number, z: number) => out.push(x, y, z)

/** A low-poly palm: a leaning trunk and drooping fronds, about 10 m tall at scale 1. */
export const palmGeometry = (): BufferGeometry => {
  const position: Array<number> = []
  const normal: Array<number> = []
  const color: Array<number> = []
  const sway: Array<number> = []
  const index: Array<number> = []
  const trunkSides = 5
  const rings = 4
  const height = 9.5
  const lean = (t: number) => [t * t * 1.4, t * height] as const
  for (let r = 0; r <= rings; r++) {
    const t = r / rings
    const [ox, oy] = lean(t)
    const radius = 0.28 - t * 0.1
    for (let s = 0; s < trunkSides; s++) {
      const a = (s / trunkSides) * Math.PI * 2
      push3(position, ox + Math.cos(a) * radius, oy, Math.sin(a) * radius)
      push3(normal, Math.cos(a), 0, Math.sin(a))
      const shade = 0.75 + 0.25 * (r % 2)
      push3(color, 0.32 * shade, 0.26 * shade, 0.18 * shade)
      sway.push(t * t * 0.6)
    }
  }
  for (let r = 0; r < rings; r++) {
    for (let s = 0; s < trunkSides; s++) {
      const a = r * trunkSides + s
      const b = r * trunkSides + ((s + 1) % trunkSides)
      index.push(a, a + trunkSides, b, b, a + trunkSides, b + trunkSides)
    }
  }
  const [cx, cy] = lean(1)
  const fronds = 7
  for (let f = 0; f < fronds; f++) {
    const a = (f / fronds) * Math.PI * 2 + 0.3
    const dx = Math.cos(a)
    const dz = Math.sin(a)
    const base = position.length / 3
    const segments = 4
    const length = 4.2
    for (let k = 0; k <= segments; k++) {
      const t = k / segments
      const out = t * length
      const droop = 0.9 * t - 2.2 * t * t
      const width = Math.sin(Math.PI * Math.min(1, t * 1.15)) * 0.9 + 0.05
      const px = cx + dx * out
      const py = cy + droop + 0.2
      const pz = dz * out
      // Left and right edges of the leaf, across the frond.
      push3(position, px - dz * width, py - 0.15 * t, pz + dx * width)
      push3(position, px + dz * width, py - 0.15 * t, pz - dx * width)
      push3(normal, 0, 1, 0)
      push3(normal, 0, 1, 0)
      const g = 0.75 + 0.25 * t
      push3(color, 0.06 * g, 0.15 * g, 0.035 * g)
      push3(color, 0.07 * g, 0.17 * g, 0.04 * g)
      sway.push(0.6 + t, 0.6 + t)
    }
    for (let k = 0; k < segments; k++) {
      const a = base + k * 2
      index.push(a, a + 2, a + 1, a + 1, a + 2, a + 3)
    }
  }
  const g = new BufferGeometry()
  g.setAttribute("position", new Float32BufferAttribute(position, 3))
  g.setAttribute("normal", new Float32BufferAttribute(normal, 3))
  g.setAttribute("color", new Float32BufferAttribute(color, 3))
  g.setAttribute("sway", new Float32BufferAttribute(sway, 1))
  g.setIndex(index)
  return g
}

/** A broadleaf tree: a short trunk under two lumpy crowns, about 9 m tall at scale 1. */
export const treeGeometry = (): BufferGeometry => {
  const position: Array<number> = []
  const normal: Array<number> = []
  const color: Array<number> = []
  const sway: Array<number> = []
  const index: Array<number> = []
  // Trunk: a square post.
  const trunk = [[0.25, 0.25], [-0.25, 0.25], [-0.25, -0.25], [0.25, -0.25]] as const
  for (const [x, z] of trunk) {
    push3(position, x, 0, z)
    push3(position, x * 0.7, 4, z * 0.7)
    push3(normal, x * 4, 0, z * 4)
    push3(normal, x * 4, 0, z * 4)
    push3(color, 0.12, 0.09, 0.06)
    push3(color, 0.12, 0.09, 0.06)
    sway.push(0, 0.1)
  }
  for (let e = 0; e < 4; e++) {
    const a = e * 2
    const b = ((e + 1) % 4) * 2
    index.push(a, b, a + 1, b, b + 1, a + 1)
  }
  // Crowns: icosahedra, jittered.
  const t = (1 + Math.sqrt(5)) / 2
  const ico = [[-1, t, 0], [1, t, 0], [-1, -t, 0], [1, -t, 0], [0, -1, t], [0, 1, t], [0, -1, -t], [0, 1, -t], [t, 0, -1], [t, 0, 1], [-t, 0, -1], [-t, 0, 1]]
  const faces = [[0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8], [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1]]
  const crowns = [[0, 6.2, 0, 3.3], [1.3, 7.6, 0.6, 2.4], [-1.1, 7.2, -0.8, 2.3]] as const
  crowns.forEach(([cx, cy, cz, r], ci) => {
    const base = position.length / 3
    ico.forEach(([x, y, z], vi) => {
      const len = Math.hypot(x!, y!, z!)
      const jitter = 1 + Math.sin(vi * 12.9 + ci * 7.1) * 0.12
      push3(position, cx + (x! / len) * r * jitter, cy + (y! / len) * r * 0.85 * jitter, cz + (z! / len) * r * jitter)
      push3(normal, x! / len, y! / len, z! / len)
      const g = 0.8 + 0.2 * ((y! / len) * 0.5 + 0.5)
      push3(color, 0.045 * g, 0.1 * g, 0.03 * g)
      sway.push(0.25)
    })
    for (const [a, b, c] of faces) index.push(base + a!, base + b!, base + c!)
  })
  const g = new BufferGeometry()
  g.setAttribute("position", new Float32BufferAttribute(position, 3))
  g.setAttribute("normal", new Float32BufferAttribute(normal, 3))
  g.setAttribute("color", new Float32BufferAttribute(color, 3))
  g.setAttribute("sway", new Float32BufferAttribute(sway, 1))
  g.setIndex(index)
  return g
}

/** Deterministic hash of two numbers to [0, 1). */
const hash = (a: number, b: number) => {
  const s = Math.sin(a * 127.1 + b * 311.7) * 43758.5453
  return s - Math.floor(s)
}

export type Plant = { readonly x: number; readonly y: number; readonly z: number; readonly scale: number; readonly turn: number }

/**
 * Where plants grow in a level-3 tile: only inside the vegetation and wetland
 * the basemap traces. `blocked` says whether a point is on a road.
 */
export const plants = (
  tile: Tile,
  blocked: (x: number, y: number) => boolean
): { palms: Array<Plant>; trees: Array<Plant> } => {
  const palms: Array<Plant> = []
  const trees: Array<Plant> = []
  const size = tileSize(tile.level)
  const { x: ox, y: oy } = tileOrigin(tile.level, tile.col, tile.row)
  const spacing = 11
  const cells = Math.floor(size / spacing)
  for (let j = 0; j < cells; j++) {
    for (let i = 0; i < cells; i++) {
      const gx = ox + (i + 0.5) * spacing
      const gy = oy + (j + 0.5) * spacing
      const h1 = hash(gx, gy)
      const h2 = hash(gy * 1.3, gx * 0.7)
      const x = gx + (h1 - 0.5) * spacing * 0.9
      const y = gy + (h2 - 0.5) * spacing * 0.9
      const land = fieldAt(tile, 0, x, y)
      if (land < 2) continue
      const sand = fieldAt(tile, 1, x, y)
      const forest = fieldAt(tile, 2, x, y)
      const urban = fieldAt(tile, 3, x, y)
      const wet = fieldAt(tile, 4, x, y)
      const roll = hash(x * 0.37, y * 0.91)
      // Only where the traced map shows vegetation: streets, beaches and open ground get nothing invented.
      if (urban > 0 || sand > 0 || land < 50 || blocked(x, y)) continue
      let kind: "palm" | "tree" | undefined
      if (forest > 0) kind = roll < 0.85 ? (roll < 0.1 ? "palm" : "tree") : undefined
      else if (wet > 0) kind = roll < 0.18 ? "tree" : undefined
      if (!kind) continue
      const z = heightAt(tile, x, y)
      const scale = kind === "palm" ? 0.8 + hash(x, 3.1) * 0.6 : 0.7 + hash(y, 5.7) * 0.7
      const plant = { x, y, z: z - 0.2, scale, turn: hash(x + 9, y) * Math.PI * 2 }
      if (kind === "palm") palms.push(plant)
      else trees.push(plant)
    }
  }
  return { palms, trees }
}

/** Instance matrices for plants. */
export const plantMatrices = (list: ReadonlyArray<Plant>): Float32Array => {
  const out = new Float32Array(list.length * 16)
  const m = new Matrix4()
  const q = new Quaternion()
  const up = new Vector3(0, 1, 0)
  const s = new Vector3()
  const p = new Vector3()
  list.forEach((plant, i) => {
    p.set(...toScene(plant.x, plant.y, plant.z))
    q.setFromAxisAngle(up, plant.turn)
    s.setScalar(plant.scale)
    m.compose(p, q, s).toArray(out, i * 16)
  })
  return out
}

/** Marks every grid cell inside a footprint. */
const markFootprint = (ring: Float32Array, mark: (x: number, y: number) => void, res: number) => {
  let [minX, minY, maxX, maxY] = [Infinity, Infinity, -Infinity, -Infinity]
  for (let i = 0; i < ring.length; i += 2) {
    minX = Math.min(minX, ring[i]!)
    maxX = Math.max(maxX, ring[i]!)
    minY = Math.min(minY, ring[i + 1]!)
    maxY = Math.max(maxY, ring[i + 1]!)
  }
  for (let x = minX - 2; x <= maxX + 2; x += res) for (let y = minY - 2; y <= maxY + 2; y += res) if (insideFootprint(ring, x, y)) mark(x, y)
}

/** A coarse occupancy grid of a tile's area: its roads and buildings, for placing plants. */
export const occupancy = (tile: Tile, roadsFrom: ReadonlyArray<Tile>) => {
  const size = tileSize(tile.level)
  const { x: ox, y: oy } = tileOrigin(tile.level, tile.col, tile.row)
  const res = 2
  const n = Math.ceil(size / res)
  const grid = new Uint8Array(n * n)
  const mark = (x: number, y: number) => {
    const i = Math.floor((x - ox) / res)
    const j = Math.floor((y - oy) / res)
    if (i >= 0 && j >= 0 && i < n && j < n) grid[j * n + i] = 1
  }
  for (const t of roadsFrom) {
    for (const b of t.buildings) markFootprint(b.footprint, mark, res)
    for (const r of t.roads) {
      const half = (HALF_WIDTH[r.cls] ?? 3) + 1
      const p = r.points
      for (let k = 3; k < p.length; k += 3) {
        const ax = p[k - 3]!
        const ay = p[k - 2]!
        const bx = p[k]!
        const by = p[k + 1]!
        const len = Math.hypot(bx - ax, by - ay)
        if (Math.abs(ax - (ox + size / 2)) > size && Math.abs(ay - (oy + size / 2)) > size) continue
        const steps = Math.ceil(len / res)
        for (let q = 0; q <= steps; q++) {
          const x = ax + ((bx - ax) * q) / steps
          const y = ay + ((by - ay) * q) / steps
          const nx = -(by - ay) / (len || 1)
          const ny = (bx - ax) / (len || 1)
          for (let w = -half; w <= half; w += res * 0.8) mark(x + nx * w, y + ny * w)
        }
      }
    }
  }
  const at = (x: number, y: number) => {
    const i = Math.floor((x - ox) / res)
    const j = Math.floor((y - oy) / res)
    return i >= 0 && j >= 0 && i < n && j < n ? grid[j * n + i]! : 0
  }
  return { blocked: (x: number, y: number) => at(x, y) === 1 }
}
