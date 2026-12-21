/**
 * Road graph → merged polylines. Undirected edges are deduplicated, then chains
 * through degree-2 nodes are merged until a junction, a dead end, or a change
 * of properties (gps / one-way).
 */

export interface RoadGraphRegion {
  readonly nodes: ReadonlyArray<readonly [number, number, number, ReadonlyArray<number>]>
}

export type RoadClass = "major" | "minor" | "track"

export interface RoadLine {
  readonly coords: Array<[number, number]>
  readonly gps: boolean
  readonly oneway: boolean
  readonly class: RoadClass
  readonly z: number
  readonly length: number
}

interface Edge {
  readonly a: number
  readonly b: number
  readonly gps: boolean
  readonly oneway: boolean
  divided: boolean
  used: boolean
}

const finite = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v)

/** Validates the untrusted region shape and returns only well-formed nodes/edges. */
export const parseRegion = (raw: unknown): RoadGraphRegion => {
  const nodes = (raw as { nodes?: unknown })?.nodes
  if (!Array.isArray(nodes)) throw new Error("road graph region has no nodes array")
  return {
    nodes: nodes.map((n: unknown, i) => {
      if (!Array.isArray(n) || !finite(n[0]) || !finite(n[1]) || !finite(n[2]) || !Array.isArray(n[3])) {
        throw new Error(`malformed road node ${i}`)
      }
      const edges = (n[3] as Array<unknown>).filter((e): e is number => Number.isInteger(e) && (e as number) >= 0)
      return [n[0], n[1], n[2], edges] as const
    })
  }
}

/**
 * Class from the signals the graph actually carries: `noGps` links are tracks
 * (off the sat-nav network); a chain made mostly of one-way links that each
 * have an antiparallel one-way twin running alongside is one carriageway of a
 * divided road (highway / boulevard) → major; everything else → minor.
 */
const classify = (gps: boolean, dividedShare: number): RoadClass =>
  !gps ? "track" : dividedShare >= 0.5 ? "major" : "minor"

const TWIN_RADIUS = 45 // m between carriageway centrelines (midpoint to midpoint)

/** Flags one-way GPS edges that have an antiparallel, laterally offset one-way twin nearby. */
const markDivided = (nodes: RoadGraphRegion["nodes"], edges: ReadonlyArray<Edge>) => {
  const cand = edges.filter((e) => e.oneway && e.gps)
  const mid = (e: Edge) => [(nodes[e.a]![0] + nodes[e.b]![0]) / 2, (nodes[e.a]![1] + nodes[e.b]![1]) / 2] as const
  const dir = (e: Edge) => {
    const dx = nodes[e.b]![0] - nodes[e.a]![0]
    const dy = nodes[e.b]![1] - nodes[e.a]![1]
    const len = Math.hypot(dx, dy) || 1
    return [dx / len, dy / len] as const
  }
  const cell = (x: number, y: number) => `${Math.floor(x / TWIN_RADIUS)}:${Math.floor(y / TWIN_RADIUS)}`
  const hash = new Map<string, Array<Edge>>()
  for (const e of cand) {
    const [x, y] = mid(e)
    const k = cell(x, y)
    const list = hash.get(k)
    if (list) list.push(e)
    else hash.set(k, [e])
  }
  for (const e of cand) {
    const [x, y] = mid(e)
    const [ux, uy] = dir(e)
    const cx = Math.floor(x / TWIN_RADIUS)
    const cy = Math.floor(y / TWIN_RADIUS)
    search: for (let i = -1; i <= 1; i++) {
      for (let j = -1; j <= 1; j++) {
        for (const f of hash.get(`${cx + i}:${cy + j}`) ?? []) {
          if (f === e || f.a === e.a || f.a === e.b || f.b === e.a || f.b === e.b) continue
          const [vx, vy] = dir(f)
          if (ux * vx + uy * vy > -0.85) continue
          const [mx, my] = mid(f)
          const dx = mx - x
          const dy = my - y
          if (Math.hypot(dx, dy) > TWIN_RADIUS) continue
          const lateral = Math.abs(dx * uy - dy * ux)
          if (lateral < 3) continue
          e.divided = true
          break search
        }
      }
    }
  }
}

export const buildRoads = (region: RoadGraphRegion): Array<RoadLine> => {
  const nodes = region.nodes
  const n = nodes.length
  const directed = new Map<string, boolean>() // "a:b" → gps
  for (let i = 0; i < n; i++) {
    for (const code of nodes[i]![3]) {
      const t = code >> 1
      if (t < 0 || t >= n || t === i) continue
      directed.set(`${i}:${t}`, (code & 1) === 0)
    }
  }
  const edges: Array<Edge> = []
  const incident: Array<Array<number>> = Array.from({ length: n }, () => [])
  const seen = new Set<string>()
  for (const [key, gpsAB] of directed) {
    const [a, b] = key.split(":").map(Number) as [number, number]
    const ukey = a < b ? `${a}:${b}` : `${b}:${a}`
    if (seen.has(ukey)) continue
    seen.add(ukey)
    const back = directed.get(`${b}:${a}`)
    const edge: Edge = { a, b, gps: gpsAB || back === true, oneway: back === undefined, divided: false, used: false }
    incident[a]!.push(edges.length)
    incident[b]!.push(edges.length)
    edges.push(edge)
  }

  markDivided(nodes, edges)

  const same = (e: Edge, f: Edge) => e.gps === f.gps && e.oneway === f.oneway
  const other = (e: Edge, node: number) => (e.a === node ? e.b : e.a)
  /** A node we can pass through: exactly two incident edges with matching properties. */
  const passThrough = (node: number, from: Edge): Edge | undefined => {
    const inc = incident[node]!
    if (inc.length !== 2) return undefined
    const next = edges[inc[0]!] === from ? edges[inc[1]!]! : edges[inc[0]!]!
    return !next.used && same(from, next) ? next : undefined
  }

  const lines: Array<RoadLine> = []
  const walk = (start: Edge, startNode: number) => {
    const path = [startNode]
    let edge: Edge | undefined = start
    let node = startNode
    while (edge) {
      edge.used = true
      node = other(edge, node)
      path.push(node)
      if (node === startNode) break
      edge = passThrough(node, edge)
    }
    return path
  }
  const emit = (path: Array<number>, e: Edge) => {
    let z = 0
    let length = 0
    let divided = 0
    const coords: Array<[number, number]> = []
    for (let k = 0; k < path.length; k++) {
      const p = nodes[path[k]!]!
      z += p[2]
      coords.push([p[0], p[1]])
      if (k === 0) continue
      const seg = Math.hypot(p[0] - coords[k - 1]![0], p[1] - coords[k - 1]![1])
      length += seg
      if (edgeBetween(path[k - 1]!, path[k]!)?.divided) divided += seg
    }
    const share = length > 0 ? divided / length : 0
    lines.push({ coords, gps: e.gps, oneway: e.oneway, class: classify(e.gps, share), z: z / path.length, length })
  }
  const edgeBetween = (a: number, b: number) => {
    for (const i of incident[a]!) if (other(edges[i]!, a) === b) return edges[i]
    return undefined
  }

  // Start chains at nodes that are not pass-through for the given edge, extending backwards first.
  for (const e of edges) {
    if (e.used) continue
    // Walk backwards from e.a to find the chain head.
    let head = e.a
    let via = e
    const visited = new Set<Edge>([e])
    for (;;) {
      const prev = passThrough(head, via)
      if (!prev || visited.has(prev)) break
      visited.add(prev)
      head = other(prev, head)
      via = prev
    }
    emit(walk(via, head), via)
  }
  return lines
}
