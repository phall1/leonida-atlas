/**
 * Shortest driving routes over the GTA VI road graph (59k nodes read from the
 * game files), with A* on straight-line distance.
 */
export interface RoadGraphData {
  readonly unit: "dm"
  readonly xy: ReadonlyArray<number>
  readonly offsets: ReadonlyArray<number>
  readonly targets: ReadonlyArray<number>
}

class MinHeap {
  private readonly ids: Array<number> = []
  private readonly keys: Array<number> = []
  get size() {
    return this.ids.length
  }
  push(id: number, key: number) {
    let i = this.ids.length
    this.ids.push(id)
    this.keys.push(key)
    while (i > 0) {
      const parent = (i - 1) >> 1
      if (this.keys[parent]! <= key) break
      this.ids[i] = this.ids[parent]!
      this.keys[i] = this.keys[parent]!
      i = parent
    }
    this.ids[i] = id
    this.keys[i] = key
  }
  pop(): number {
    const top = this.ids[0]!
    const lastId = this.ids.pop()!
    const lastKey = this.keys.pop()!
    const n = this.ids.length
    if (n > 0) {
      let i = 0
      for (;;) {
        const l = 2 * i + 1
        if (l >= n) break
        const r = l + 1
        const c = r < n && this.keys[r]! < this.keys[l]! ? r : l
        if (this.keys[c]! >= lastKey) break
        this.ids[i] = this.ids[c]!
        this.keys[i] = this.keys[c]!
        i = c
      }
      this.ids[i] = lastId
      this.keys[i] = lastKey
    }
    return top
  }
}

export interface RouteResult {
  readonly distance: number
  readonly path: ReadonlyArray<readonly [number, number]>
  /** How far the endpoints are from the nearest road, in metres. */
  readonly offRoad: number
}

export class Roads {
  private readonly x: Float64Array
  private readonly y: Float64Array
  private readonly g: Float64Array
  private readonly prev: Int32Array
  private readonly seenGen: Uint32Array
  private readonly closedGen: Uint32Array
  private gen = 0
  private readonly offsets: Int32Array
  private readonly targets: Int32Array
  private readonly grid = new Map<string, Array<number>>()
  private static readonly CELL = 250

  constructor(private readonly graph: RoadGraphData) {
    const n = graph.xy.length / 2
    this.x = new Float64Array(n)
    this.y = new Float64Array(n)
    this.g = new Float64Array(n)
    this.prev = new Int32Array(n)
    this.seenGen = new Uint32Array(n)
    this.closedGen = new Uint32Array(n)
    for (let i = 0; i < n; i++) {
      this.x[i] = graph.xy[2 * i]! / 10
      this.y[i] = graph.xy[2 * i + 1]! / 10
      const key = this.key(this.x[i]!, this.y[i]!)
      const cell = this.grid.get(key)
      if (cell) cell.push(i)
      else this.grid.set(key, [i])
    }
    // Store both directions in one flat adjacency table, outgoing edges first.
    const counts = new Int32Array(n)
    for (const v of graph.targets) counts[v]!++
    this.offsets = new Int32Array(n + 1)
    for (let u = 0; u < n; u++) this.offsets[u + 1] = this.offsets[u]! + graph.offsets[u + 1]! - graph.offsets[u]! + counts[u]!
    this.targets = new Int32Array(2 * graph.targets.length)
    const cursor = new Int32Array(this.offsets)
    for (let u = 0; u < n; u++) {
      for (let e = graph.offsets[u]!; e < graph.offsets[u + 1]!; e++) {
        this.targets[cursor[u]!] = graph.targets[e]!
        cursor[u]!++
      }
    }
    for (let u = 0; u < n; u++) {
      for (let e = graph.offsets[u]!; e < graph.offsets[u + 1]!; e++) {
        const v = graph.targets[e]!
        this.targets[cursor[v]!] = u
        cursor[v]!++
      }
    }
  }

  get nodeCount() {
    return this.x.length
  }

  private key(x: number, y: number) {
    return `${Math.floor(x / Roads.CELL)}:${Math.floor(y / Roads.CELL)}`
  }

  /** Nearest node that has at least one edge, searched in growing rings. */
  nearestNode(px: number, py: number): { node: number; distance: number } | undefined {
    const cx = Math.floor(px / Roads.CELL)
    const cy = Math.floor(py / Roads.CELL)
    let best = -1
    let bestD = Infinity
    for (let ring = 0; ring <= 40; ring++) {
      for (let i = -ring; i <= ring; i++) {
        for (let j = -ring; j <= ring; j++) {
          if (Math.max(Math.abs(i), Math.abs(j)) !== ring) continue
          for (const node of this.grid.get(`${cx + i}:${cy + j}`) ?? []) {
            if (this.graph.offsets[node + 1]! === this.graph.offsets[node]!) continue
            const d = Math.hypot(this.x[node]! - px, this.y[node]! - py)
            if (d < bestD) {
              bestD = d
              best = node
            }
          }
        }
      }
      // Anything in a further ring is at least ring * CELL away.
      if (best >= 0 && bestD <= ring * Roads.CELL) break
    }
    return best >= 0 ? { node: best, distance: bestD } : undefined
  }

  route(from: { readonly x: number; readonly y: number }, to: { readonly x: number; readonly y: number }): RouteResult | undefined {
    const start = this.nearestNode(from.x, from.y)
    const goal = this.nearestNode(to.x, to.y)
    if (!start || !goal) return undefined
    if (this.gen === 0xffffffff) {
      this.seenGen.fill(0)
      this.closedGen.fill(0)
      this.gen = 0
    }
    const gen = ++this.gen
    const g = this.g
    const prev = this.prev
    const seenGen = this.seenGen
    const closedGen = this.closedGen
    const x = this.x
    const y = this.y
    const offsets = this.offsets
    const targets = this.targets
    const gx = x[goal.node]!
    const gy = y[goal.node]!
    const heap = new MinHeap()
    g[start.node] = 0
    prev[start.node] = -1
    seenGen[start.node] = gen
    heap.push(start.node, Math.hypot(x[start.node]! - gx, y[start.node]! - gy))
    // The graph is directed; follow both directions since edges are listed once per pair.
    while (heap.size > 0) {
      const u = heap.pop()
      if (u === goal.node) break
      if (closedGen[u] === gen) continue
      closedGen[u] = gen
      const ux = x[u]!
      const uy = y[u]!
      const gu = g[u]!
      for (let e: number = offsets[u]!; e < offsets[u + 1]!; e++) {
        const v = targets[e]!
        if (closedGen[v] === gen) continue
        const cost = gu + Math.hypot(ux - x[v]!, uy - y[v]!)
        if (seenGen[v] !== gen || cost < g[v]!) {
          seenGen[v] = gen
          g[v] = cost
          prev[v] = u
          heap.push(v, cost + Math.hypot(x[v]! - gx, y[v]! - gy))
        }
      }
    }
    if (seenGen[goal.node] !== gen) return undefined
    const path: Array<readonly [number, number]> = []
    for (let v = goal.node; v !== -1; v = prev[v]!) path.push([x[v]!, y[v]!])
    path.reverse()
    return { distance: g[goal.node]! + start.distance + goal.distance, path, offRoad: Math.max(start.distance, goal.distance) }
  }
}

/** Douglas–Peucker, so a 900-node route draws as a light polyline. */
export const simplify = (points: ReadonlyArray<readonly [number, number]>, tolerance: number): Array<readonly [number, number]> => {
  if (points.length <= 2) return [...points]
  const keep = new Uint8Array(points.length)
  keep[0] = keep[points.length - 1] = 1
  const stack: Array<[number, number]> = [[0, points.length - 1]]
  while (stack.length > 0) {
    const [a, b] = stack.pop()!
    const [ax, ay] = points[a]!
    const [bx, by] = points[b]!
    const len = Math.hypot(bx - ax, by - ay) || 1
    let max = 0
    let index = -1
    for (let i = a + 1; i < b; i++) {
      const [px, py] = points[i]!
      const d = Math.abs((by - ay) * px - (bx - ax) * py + bx * ay - by * ax) / len
      if (d > max) {
        max = d
        index = i
      }
    }
    if (max > tolerance && index > 0) {
      keep[index] = 1
      stack.push([a, index], [index, b])
    }
  }
  return points.filter((_, i) => keep[i] === 1)
}
