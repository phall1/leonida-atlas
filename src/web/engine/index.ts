/**
 * Leonida's map engine: one WebGL2 canvas for the world and one 2D canvas for
 * labels and HUD marks, driven by its own gestures (pan with inertia, pinch
 * around the fingers, two-finger drag to tilt into 3D, wheel, double tap).
 * It loads the island in two packs (see scripts/build-world.ts): the first
 * view draws from the small one, detail arrives with the second.
 *
 * Positions at this API are game metres; inside, metres from the pack origin.
 */
import { Camera, MAX_PITCH, MIN_ZOOM, type Padding, type View, scaleAt } from "./camera.ts"
import { type Frame, type Lines, type Mesh, type PlaceSet, Renderer, type Style } from "./gl.ts"
import { Overlay } from "./labels.ts"
import { loadPack, type Pack } from "./pack.ts"

export type { Padding } from "./camera.ts"
export type GamePoint = { readonly x: number; readonly y: number }
export type Hit = {
  readonly index: number
  readonly name: string
  readonly category: string
  readonly categoryName: string
  readonly layer: string
  readonly color: string
  readonly x: number
  readonly y: number
  readonly marker: boolean
  readonly id?: string
}
export type Marker = { readonly id: string; readonly name: string; readonly x: number; readonly y: number; readonly color: string; readonly label?: boolean }

export type EngineOptions = {
  readonly lo: string
  readonly hi: string
  readonly ids: string
  readonly style: Style
  readonly bounds: { readonly minX: number; readonly minY: number; readonly maxX: number; readonly maxY: number }
  readonly padding: () => Padding
  readonly onTap?: (hit: Hit | null, at: GamePoint, touch: boolean) => void
  readonly onHover?: (hit: Hit | null, sx: number, sy: number) => void
  /** A finger held still on a place (a quick peek); the tap that would follow is dropped. */
  readonly onLongPress?: (hit: Hit, sx: number, sy: number) => void
  readonly onFirstFrame?: () => void
  readonly onMoveStart?: (byUser: boolean) => void
  readonly glyphs?: (categories: ReadonlyArray<{ id: string; layer: string }>) => { atlas: HTMLCanvasElement; cols: number; index: Uint8Array }
}

type Header = {
  readonly origin: { readonly x: number; readonly y: number }
  readonly quant: number
  readonly layers: ReadonlyArray<{ readonly id: string; readonly name: string; readonly color: string }>
  readonly categories: ReadonlyArray<{ readonly id: string; readonly name: string; readonly layer: number }>
  readonly regions: ReadonlyArray<{ readonly n: string; readonly k: number; readonly x: number; readonly y: number; readonly r: number }>
  readonly height: { minX: number; minY: number; cell: number; w: number; h: number; max: number }
  readonly cover: Record<string, [number, number]>
  readonly lines: Record<string, Array<[number, number, number, number, number, number]>>
}

/** A run of places of one tier, near each other (the packs sort by tier, layer, then Z-order). */
type Chunk = { readonly first: number; readonly count: number; readonly tier: number; readonly minX: number; readonly minY: number; readonly maxX: number; readonly maxY: number }
const CHUNK = 256

type Geometry = {
  readonly land: Mesh
  readonly cover: Mesh
  readonly coverRanges: Record<string, [number, number]>
  readonly lines: Lines
  readonly lineRanges: Record<string, Array<[number, number, number, number, number, number]>>
}

/** Where tiers appear (zoom); in step with the dot shader. */
const TIER_ZOOM = [0, 11.6, 12.8, 14.4]
/** Region kinds (city, island, nature, district, neighborhood): when their names show. */
const REGION_ZOOM = [0, 11, 12.3, 12.3, 13.4]
const HI_ZOOM = 12.2
const GRID_CELL = 400

const now = () => performance.now()
const ease = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2)

export class MapEngine {
  readonly camera = new Camera()
  readonly renderer: Renderer
  readonly overlay: Overlay
  private readonly canvas: HTMLCanvasElement
  private header: Header | null = null
  private lo: Geometry | null = null
  private hi: Geometry | null = null
  private sets: Array<{ set: PlaceSet; offset: number; count: number; tier0: number; state: Uint8Array; chunks: Array<Chunk> }> = []
  // Every place, lo then hi: metres from the origin, height in metres, layer, tier, category, name.
  private px = new Float32Array(0)
  private py = new Float32Array(0)
  private pz = new Float32Array(0)
  private player = new Uint8Array(0)
  private ptier = new Uint8Array(0)
  private pcat = new Uint16Array(0)
  private names: Array<string> = []
  private ids: Array<string> | null = null
  private idIndex: Map<string, number> | null = null
  private idsLoading: Promise<void> | null = null
  private grid = new Map<number, Array<number>>()
  private glyphIndex: Uint8Array = new Uint8Array(0)
  private route: Lines | null = null
  private routeCount = 0

  // What the app asked for.
  private mask = 0xffffffff
  private dim = false
  private found = new Set<string>()
  private markers: ReadonlyArray<Marker> = []
  private me: GamePoint | null = null
  private selected: number | null = null
  private hovered: Hit | null = null

  // Frame loop and motion.
  private dpr = 1
  private frameRequested = 0
  private firstFrame = false
  private anim: { from: View; to: View; start: number; duration: number; bump: number } | null = null
  private velocity: { x: number; y: number; t: number } | null = null
  private destroyed = false
  readonly stats = { frames: 0, lastFrameMs: 0 }

  constructor(readonly container: HTMLElement, readonly options: EngineOptions) {
    this.canvas = document.createElement("canvas")
    this.canvas.className = "atlas-gl"
    this.canvas.setAttribute("role", "img")
    this.canvas.setAttribute("aria-label", "Map of Leonida")
    container.appendChild(this.canvas)
    this.renderer = new Renderer(this.canvas)
    this.overlay = new Overlay(container)
    this.resize()
    new ResizeObserver(() => {
      if (this.destroyed) return
      this.resize()
      this.request()
    }).observe(container)
    this.bindGestures()
  }

  // ---------------------------------------------------------------- loading

  async load() {
    const lo = await loadPack(this.options.lo)
    if (this.destroyed) return
    this.addLo(lo)
    this.request()
    const idle = (fn: () => void) => ("requestIdleCallback" in globalThis ? requestIdleCallback(fn, { timeout: 1500 }) : setTimeout(fn, 300))
    idle(() => {
      void loadPack(this.options.hi).then((hi) => {
        if (this.destroyed) return
        this.addHi(hi)
        this.request()
        idle(() => void this.loadIds())
      })
    })
  }

  private loadIds() {
    this.idsLoading ??= loadPack(this.options.ids).then((pack) => {
      this.ids = new TextDecoder().decode(pack.bytes("placeIds")).split("\n")
      this.idIndex = new Map(this.ids.map((id, i) => [id, i]))
      this.applyFound()
    })
    return this.idsLoading
  }

  private geometry(pack: Pack, header: Pick<Header, "cover" | "lines">): Geometry {
    const r = this.renderer
    return {
      land: r.mesh(pack.int16("landPos"), pack.indices("landIndex")),
      cover: r.mesh(pack.int16("coverPos"), pack.indices("coverIndex")),
      coverRanges: header.cover,
      lines: r.lines(pack.int16("linePos")),
      lineRanges: header.lines
    }
  }

  private addLo(pack: Pack) {
    const header = pack.header as unknown as Header
    this.header = header
    this.renderer.quant = header.quant
    this.renderer.setColors(header.layers.map((l) => l.color))
    this.renderer.setHeight(pack.bytes("height"), header.height)
    const glyphs = this.options.glyphs?.(header.categories.map((c) => ({ id: c.id, layer: header.layers[c.layer]?.id ?? "" })))
    if (glyphs) {
      this.renderer.setGlyphs(glyphs.atlas, glyphs.cols)
      this.glyphIndex = glyphs.index
    }
    this.lo = this.geometry(pack, header)
    this.addPlaces(pack)
    this.route = this.renderer.lines(new Int16Array(0))
  }

  private addHi(pack: Pack) {
    this.hi = this.geometry(pack, pack.header as unknown as Header)
    this.addPlaces(pack)
  }

  private addPlaces(pack: Pack) {
    const header = this.header!
    const pos = pack.int16("placePos")
    const attr = pack.uint16("placeAttr")
    const count = pos.length / 3
    const offset = this.px.length
    const grow = <T extends Float32Array | Uint8Array | Uint16Array>(a: T, make: (n: number) => T) => {
      const next = make(offset + count)
      next.set(a)
      return next
    }
    this.px = grow(this.px, (n) => new Float32Array(n))
    this.py = grow(this.py, (n) => new Float32Array(n))
    this.pz = grow(this.pz, (n) => new Float32Array(n))
    this.player = grow(this.player, (n) => new Uint8Array(n))
    this.ptier = grow(this.ptier, (n) => new Uint8Array(n))
    this.pcat = grow(this.pcat, (n) => new Uint16Array(n))
    const state = new Uint8Array(count * 4)
    let tier0 = 0
    for (let i = 0; i < count; i++) {
      const g = offset + i
      this.px[g] = pos[i * 3]! * header.quant
      this.py[g] = pos[i * 3 + 1]! * header.quant
      this.pz[g] = pos[i * 3 + 2]! * 0.1
      this.player[g] = attr[i * 2]! & 255
      this.ptier[g] = attr[i * 2]! >> 8
      this.pcat[g] = attr[i * 2 + 1]!
      if (this.ptier[g] === 0) tier0++
      state[i * 4 + 1] = this.glyphIndex[this.pcat[g]!] ?? 0
      const cell = this.cellKey(this.px[g]!, this.py[g]!)
      const list = this.grid.get(cell)
      if (list) list.push(g)
      else this.grid.set(cell, [g])
    }
    this.names.push(...new TextDecoder().decode(pack.bytes("placeNames")).split("\n"))
    const set = this.renderer.places(pos, attr, state)
    const chunks: Array<Chunk> = []
    for (let i = 0; i < count;) {
      const tier = this.ptier[offset + i]!
      let n = 0
      let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity
      while (i + n < count && n < CHUNK && this.ptier[offset + i + n] === tier) {
        const g = offset + i + n
        minX = Math.min(minX, this.px[g]!); maxX = Math.max(maxX, this.px[g]!)
        minY = Math.min(minY, this.py[g]!); maxY = Math.max(maxY, this.py[g]!)
        n++
      }
      chunks.push({ first: i, count: n, tier, minX, minY, maxX, maxY })
      i += n
    }
    this.sets.push({ set, offset, count, tier0, state, chunks })
    this.applyFound()
  }

  private cellKey(x: number, y: number) {
    return (Math.floor(x / GRID_CELL) + 1000) * 4096 + (Math.floor(y / GRID_CELL) + 1000)
  }

  // ---------------------------------------------------------------- app state

  /** Layer ids to show; null shows every layer. */
  setLayers(visible: ReadonlyArray<string> | null) {
    if (!this.header) {
      queueMicrotask(() => this.header && this.setLayers(visible))
      return
    }
    let mask = 0
    this.header.layers.forEach((l, i) => {
      if (!visible || visible.includes(l.id)) mask |= 1 << i
    })
    if (mask !== this.mask) {
      this.mask = mask
      this.request()
    }
  }

  setDim(dim: boolean) {
    if (dim === this.dim) return
    this.dim = dim
    this.request()
  }

  setFound(ids: ReadonlyArray<string>) {
    this.found = new Set(ids)
    if (ids.length && !this.idIndex) void this.loadIds()
    this.applyFound()
  }

  private applyFound() {
    if (!this.idIndex) return
    for (const s of this.sets) {
      for (let i = 0; i < s.count; i++) s.state[i * 4] = s.state[i * 4]! & ~1
      for (const id of this.found) {
        const g = this.idIndex.get(id)
        if (g !== undefined && g >= s.offset && g < s.offset + s.count) s.state[(g - s.offset) * 4] = s.state[(g - s.offset) * 4]! | 1
      }
      this.renderer.updateState(s.set, s.state)
    }
    this.request()
  }

  setMarkers(markers: ReadonlyArray<Marker>) {
    this.markers = markers
    this.request()
  }

  setMe(me: GamePoint | null) {
    this.me = me
    this.request()
  }

  setRoute(points: ReadonlyArray<readonly [number, number]>) {
    if (!this.header || !this.route) return
    const { origin, quant } = this.header
    const data = new Int16Array(points.length * 3)
    points.forEach(([x, y], i) => {
      data[i * 3] = Math.round((x - origin.x) / quant)
      data[i * 3 + 1] = Math.round((y - origin.y) / quant)
      data[i * 3 + 2] = 0
    })
    this.renderer.updateLines(this.route, data)
    this.routeCount = points.length
    this.request()
  }

  /** Marks the place the app opened (by id) so it gets a ring. */
  setSelected(id: string | null) {
    const index = id && this.idIndex ? this.idIndex.get(id) ?? null : null
    if (index !== this.selected) {
      this.selected = index
      this.request()
    }
  }

  // ---------------------------------------------------------------- camera

  private local(p: GamePoint) {
    const o = this.header?.origin ?? { x: -3584, y: 768 }
    return { x: p.x - o.x, y: p.y - o.y }
  }

  private game(x: number, y: number): GamePoint {
    const o = this.header?.origin ?? { x: -3584, y: 768 }
    return { x: x + o.x, y: y + o.y }
  }

  /** Straight to the view that fits a game-metre box (no animation). */
  jumpToBounds(box: { minX: number; minY: number; maxX: number; maxY: number }, padding: Padding) {
    const a = this.local({ x: box.minX, y: box.minY })
    const b = this.local({ x: box.maxX, y: box.maxY })
    this.camera.set(this.camera.fit({ minX: a.x, minY: a.y, maxX: b.x, maxY: b.y }, padding))
    this.camera.update()
    this.request()
  }

  flyTo(p: GamePoint, zoom: number, padding: Padding, duration = 900) {
    const l = this.local(p)
    this.animateTo(this.camera.centred(l.x, l.y, zoom, padding), duration)
  }

  fitPoints(points: ReadonlyArray<GamePoint>, padding: Padding, maxZoom = 15, duration = 800) {
    if (!points.length) return
    const ls = points.map((p) => this.local(p))
    const box = { minX: Math.min(...ls.map((p) => p.x)), minY: Math.min(...ls.map((p) => p.y)), maxX: Math.max(...ls.map((p) => p.x)), maxY: Math.max(...ls.map((p) => p.y)) }
    const pad = 300
    const view = this.camera.fit({ minX: box.minX - pad, minY: box.minY - pad, maxX: box.maxX + pad, maxY: box.maxY + pad }, padding, maxZoom)
    this.animateTo({ ...view, pitch: this.camera.pitch }, duration)
  }

  zoomBy(delta: number, around?: [number, number], duration = 260) {
    const [sx, sy] = around ?? [this.camera.width / 2, this.camera.height / 2]
    const g = this.camera.unproject(sx, sy)
    const zoom = Math.max(MIN_ZOOM, Math.min(19.5, this.camera.zoom + delta))
    const k = scaleAt(zoom) / this.camera.scale
    const x = g[0] + (this.camera.x - g[0]) / k
    const y = g[1] + (this.camera.y - g[1]) / k
    this.animateTo({ x, y, zoom, pitch: this.camera.pitch }, duration)
  }

  /** Whether the map is tilted, or on its way there. */
  get tilted() {
    return (this.anim ? this.anim.to.pitch : this.camera.pitch) > 0.05
  }

  toggleTilt() {
    // Mid-flight (to a place, say), keep flying there and tilt on the way.
    const to = this.anim ? this.anim.to : this.camera.view
    const tilted = this.tilted
    this.animateTo({ ...to, pitch: tilted ? 0 : 0.95, zoom: tilted ? to.zoom : to.zoom + 0.3 }, 700)
  }

  private animateTo(to: View, duration: number) {
    this.velocity = null
    const from = this.camera.view
    const reduce = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches
    const distPx = Math.hypot(to.x - from.x, to.y - from.y) * Math.min(scaleAt(from.zoom), scaleAt(to.zoom))
    const bump = Math.max(0, Math.min(2.5, Math.log2(distPx / Math.max(this.camera.width, 1))))
    this.options.onMoveStart?.(false)
    this.anim = { from, to, start: now(), duration: reduce ? 1 : duration * (1 + bump * 0.15), bump }
    this.request()
  }

  private stepMotion(t: number) {
    if (this.anim) {
      const a = this.anim
      const k = Math.min(1, (t - a.start) / a.duration)
      const e = ease(k)
      this.camera.set({
        x: a.from.x + (a.to.x - a.from.x) * e,
        y: a.from.y + (a.to.y - a.from.y) * e,
        zoom: a.from.zoom + (a.to.zoom - a.from.zoom) * e - a.bump * Math.sin(Math.PI * e),
        pitch: a.from.pitch + (a.to.pitch - a.from.pitch) * e
      })
      if (k >= 1) this.anim = null
      return true
    }
    if (this.velocity) {
      const v = this.velocity
      const dt = Math.min(0.05, (t - v.t) / 1000)
      v.t = t
      this.camera.x -= v.x * dt
      this.camera.y -= v.y * dt
      const decay = Math.exp(-dt / 0.33)
      v.x *= decay
      v.y *= decay
      if (Math.hypot(v.x, v.y) * this.camera.scale < 12) this.velocity = null
      return true
    }
    return false
  }

  private clampCamera() {
    const b = this.options.bounds
    const l0 = this.local({ x: b.minX, y: b.minY })
    const l1 = this.local({ x: b.maxX, y: b.maxY })
    this.camera.x = Math.max(l0.x, Math.min(l1.x, this.camera.x))
    this.camera.y = Math.max(l0.y, Math.min(l1.y, this.camera.y))
  }

  // ---------------------------------------------------------------- frame

  private resize() {
    const rect = this.container.getBoundingClientRect()
    this.dpr = Math.min(globalThis.devicePixelRatio || 1, 2)
    this.camera.width = Math.max(1, rect.width)
    this.camera.height = Math.max(1, rect.height)
    this.renderer.resize(this.camera.width, this.camera.height, this.dpr)
    this.overlay.resize(this.camera.width, this.camera.height, this.dpr)
    this.camera.update()
  }

  request() {
    if (this.frameRequested || this.destroyed) return
    this.frameRequested = requestAnimationFrame((t) => {
      this.frameRequested = 0
      this.frame(t)
    })
  }

  /** Draws one frame now (benchmarks call this directly). */
  frame(t = now()) {
    if (!this.header || !this.lo) return
    if (!this.renderer.ready()) return this.request()
    const start = now()
    const moving = this.stepMotion(t)
    this.clampCamera()
    this.camera.update()
    this.declutter()
    this.draw()
    this.labels()
    this.stats.frames++
    this.stats.lastFrameMs = now() - start
    if (!this.firstFrame) {
      this.firstFrame = true
      this.options.onFirstFrame?.()
    }
    if (moving || this.overlay.starved) this.request()
  }

  private tilt() {
    return Math.min(1, this.camera.pitch / 0.8)
  }

  /** Blip radius for a highlight at this zoom, in CSS pixels; in step with the dot shader. */
  private blipRadius(zoom: number) {
    return 6.5 + 6 * Math.max(0, Math.min(1, (zoom - 10.5) / 4.5))
  }

  /**
   * Highlights never pile up: in their order (most important layers first),
   * each blip shows only if no shown blip is closer than 1.6 radii on screen.
   * The rest wait for the next zoom level. Results the app highlighted win.
   */
  private declutter() {
    const s = this.sets[0]
    if (!s || !s.tier0) return
    const zoom = this.camera.zoom
    const r = this.blipRadius(zoom) * 1.6
    const taken = new Map<number, Array<number>>()
    const key = (x: number, y: number) => Math.floor(x / r) * 8192 + Math.floor(y / r)
    let changed = false
    const occupy = (x: number, y: number) => {
      const k = key(x, y)
      const list = taken.get(k)
      if (list) list.push(x, y)
      else taken.set(k, [x, y])
    }
    const free = (x: number, y: number) => {
      const cx = Math.floor(x / r), cy = Math.floor(y / r)
      for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) {
        const list = taken.get((cx + dx) * 8192 + cy + dy)
        if (!list) continue
        for (let i = 0; i < list.length; i += 2) if (Math.hypot(list[i]! - x, list[i + 1]! - y) < r) return false
      }
      return true
    }
    for (const m of this.markers) {
      const l = this.local(m)
      const p = this.camera.project(l.x, l.y, 0)
      if (p) occupy(p[0], p[1])
    }
    const w = this.camera.width, h = this.camera.height
    for (let g = 0; g < s.tier0; g++) {
      let hidden = 0
      if ((this.mask >>> this.player[g]!) & 1) {
        const p = this.projectPlace(g)
        if (p && p[0] > -40 && p[1] > -40 && p[0] < w + 40 && p[1] < h + 40) {
          if (free(p[0], p[1])) occupy(p[0], p[1])
          else hidden = 2
        }
      }
      const before = s.state[g * 4]!
      const after = (before & ~2) | hidden
      if (after !== before) {
        s.state[g * 4] = after
        changed = true
      }
    }
    if (changed) this.renderer.updateState(s.set, s.state)
  }

  private isHidden(g: number) {
    const s = this.sets[0]
    return !!s && g < s.tier0 && (s.state[g * 4]! & 2) === 2
  }

  private visibleRanges(ranges: ReadonlyArray<readonly [number, number, number, number, number, number]> | undefined, box: { minX: number; minY: number; maxX: number; maxY: number }) {
    if (!ranges) return []
    const out: Array<[number, number]> = []
    for (const [first, count, x0, y0, x1, y1] of ranges) {
      if (x1 < box.minX || x0 > box.maxX || y1 < box.minY || y0 > box.maxY) continue
      const last = out[out.length - 1]
      // Neighbouring cells sit next to each other in the stream (a break vertex apart): one draw.
      if (last && last[0] + last[1] + 1 === first) last[1] += count + 1
      else out.push([first, count])
    }
    return out
  }

  private draw() {
    const { style } = this.options
    const r = this.renderer
    const f: Frame = { camera: this.camera, dpr: this.dpr, tilt: this.tilt(), mask: this.mask, dim: this.dim ? 0.16 : 1 }
    const zoom = this.camera.zoom
    const geo = zoom >= HI_ZOOM && this.hi ? this.hi : this.lo!
    const box = this.camera.footprint(80)
    r.begin(f, style)
    r.drawMesh(geo.land, style.land, f, style)
    for (const [kind, [first, count]] of Object.entries(geo.coverRanges)) {
      const color = style.cover[kind]
      if (color) r.drawMesh(geo.cover, color, f, style, first, count)
    }
    for (const [cls, s] of Object.entries(style.lines)) {
      if (zoom < s.minZoom) continue
      const ranges = this.visibleRanges(geo.lineRanges[cls], box)
      const width = s.width(zoom)
      if (cls === "major" && zoom > 11.5) r.drawLines(geo.lines, ranges, s.color, 0.07, width * 2.8, f, style, 0, s.lift ?? 0)
      r.drawLines(geo.lines, ranges, s.color, s.alpha, width, f, style, s.dash ?? 0, s.lift ?? 0)
    }
    if (this.route && this.routeCount > 1) {
      r.drawLines(this.route, [[0, this.routeCount]], "#05090c", 1, 9, f, style)
      r.drawLines(this.route, [[0, this.routeCount]], "#f472b6", 1, 5, f, style)
    }
    // Places: the dense hi set under the lo set, and in the lo set tier 1 under tier 0.
    // Only the runs on screen whose tier shows at the nearest point's zoom; dense tiers first, highlights on top.
    const near = this.nearZoom()
    const pad = 40 / this.camera.scale
    const view = this.camera.footprint(40)
    for (let tier = 3; tier >= 0; tier--) {
      if (near < TIER_ZOOM[tier]! - 0.1) continue
      for (const s of this.sets) {
        const ranges: Array<[number, number]> = []
        for (const c of s.chunks) {
          if (c.tier !== tier || c.maxX < view.minX - pad || c.minX > view.maxX + pad || c.maxY < view.minY - pad || c.minY > view.maxY + pad) continue
          const last = ranges[ranges.length - 1]
          if (last && last[0] + last[1] === c.first) last[1] += c.count
          else ranges.push([c.first, c.count])
        }
        r.drawStalks(s.set, f, ranges)
        r.drawPlaces(s.set, f, ranges)
      }
    }
  }

  /** The zoom at the bottom of the screen, the nearest ground when tilted. */
  private nearZoom() {
    const cam = this.camera
    if (cam.pitch <= 0.05) return cam.zoom
    const [x, y] = cam.unproject(cam.width / 2, cam.height)
    const m = cam.matrix
    const w = m[3]! * x + m[7]! * y + m[15]!
    return cam.zoom + Math.log2(cam.distance / Math.max(1, w))
  }

  private heightScale() {
    return this.renderer.zs({ camera: this.camera, dpr: this.dpr, tilt: this.tilt(), mask: this.mask, dim: 1 })
  }

  private projectPlace(g: number) {
    return this.camera.project(this.px[g]!, this.py[g]!, this.pz[g]! * this.heightScale())
  }

  private labels() {
    const o = this.overlay
    const cam = this.camera
    const header = this.header!
    const zoom = cam.zoom
    o.begin()
    const t = now()
    // Results first: they matter most and reserve their space.
    const shownMarkers: Array<{ m: Marker; p: [number, number] }> = []
    for (const m of this.markers) {
      const l = this.local(m)
      const p = cam.project(l.x, l.y, 0)
      if (!p) continue
      o.marker(p[0], p[1], m.color, false, t)
      shownMarkers.push({ m, p })
    }
    if (this.me) {
      const l = this.local(this.me)
      const p = cam.project(l.x, l.y, 0)
      if (p) o.me(p[0], p[1], t)
    }
    if (this.selected !== null) {
      const p = this.projectPlace(this.selected)
      if (p) o.ring(p[0], p[1], 16, "#ffffff")
    }
    if (this.hovered && !this.hovered.marker) {
      const p = this.projectPlace(this.hovered.index)
      if (p) o.ring(p[0], p[1], 15, this.hovered.color)
    }
    // Only the top result may overlap; the rest give way to each other.
    shownMarkers.forEach(({ m, p }, i) => m.label !== false && o.label({ text: m.name, x: p[0], y: p[1], dy: 12, style: "result" }, i === 0))
    // Area names, biggest first.
    const regions = [...header.regions].sort((a, b) => a.k - b.k || b.r - a.r)
    for (const r of regions) {
      const minZoom = REGION_ZOOM[r.k] ?? 13
      if (zoom < minZoom || (r.k === 0 && zoom > 15.8) || (r.k >= 3 && zoom > 17)) continue
      const p = cam.project(r.x * header.quant, r.y * header.quant, 0)
      if (!p) continue
      const alpha = Math.min(1, (zoom - minZoom) / 0.5 + 0.001)
      o.label({ text: r.n, x: p[0], y: p[1], style: r.k === 0 ? "city" : r.k <= 3 ? "area" : "minor", alpha: this.dim ? alpha * 0.5 : alpha })
    }
    // Place names: highlights from zoom 13, everything once close.
    if (!this.dim && zoom >= 13) {
      const box = cam.footprint(0)
      const candidates: Array<number> = []
      this.forEachIn(box, (g) => {
        const tier = this.ptier[g]!
        const at = tier === 0 ? 13 : tier === 1 ? 15 : 16.2
        if (zoom >= at && ((this.mask >>> this.player[g]!) & 1) && !this.isHidden(g)) candidates.push(g)
      })
      if (candidates.length <= 1500) {
        const cx = cam.x, cy = cam.y
        candidates.sort((a, b) => this.ptier[a]! - this.ptier[b]! || ((this.px[a]! - cx) ** 2 + (this.py[a]! - cy) ** 2) - ((this.px[b]! - cx) ** 2 + (this.py[b]! - cy) ** 2))
        let drawn = 0
        for (const g of candidates) {
          const p = this.projectPlace(g)
          if (!p) continue
          const r = this.ptier[g] === 0 || zoom > 15.6 ? 12 : 5
          if (o.label({ text: this.names[g] ?? "", x: p[0], y: p[1], dy: r + 1, style: "place" })) drawn++
          if (drawn > 60) break
        }
      }
    }
  }

  private forEachIn(box: { minX: number; minY: number; maxX: number; maxY: number }, fn: (g: number) => void) {
    const x0 = Math.floor(box.minX / GRID_CELL), x1 = Math.floor(box.maxX / GRID_CELL)
    const y0 = Math.floor(box.minY / GRID_CELL), y1 = Math.floor(box.maxY / GRID_CELL)
    if ((x1 - x0 + 1) * (y1 - y0 + 1) > 4000) return
    for (let x = x0; x <= x1; x++) for (let y = y0; y <= y1; y++) {
      const list = this.grid.get((x + 1000) * 4096 + (y + 1000))
      if (list) for (const g of list) fn(g)
    }
  }

  // ---------------------------------------------------------------- picking

  /** The place or result under a CSS pixel, within `slack` pixels of its mark. */
  pick(sx: number, sy: number, slack: number): Hit | null {
    if (!this.header) return null
    const cam = this.camera
    for (const m of this.markers) {
      const l = this.local(m)
      const p = cam.project(l.x, l.y, 0)
      if (p && Math.hypot(p[0] - sx, p[1] - sy) <= 10 + slack) {
        return { index: -1, id: m.id, name: m.name, category: "", categoryName: "", layer: "", color: m.color, x: m.x, y: m.y, marker: true }
      }
    }
    const [gx, gy] = cam.unproject(sx, sy)
    const reach = (slack + 16) / cam.scale + (cam.pitch > 0.05 ? 900 * this.heightScale() : 0)
    let best = -1
    let bestD = Infinity
    const zoom = cam.zoom
    this.forEachIn({ minX: gx - reach, minY: gy - reach, maxX: gx + reach, maxY: gy + reach }, (g) => {
      const tier = this.ptier[g]!
      if (zoom < TIER_ZOOM[tier]! + 0.25 || !((this.mask >>> this.player[g]!) & 1) || this.isHidden(g)) return
      const p = this.projectPlace(g)
      if (!p) return
      const r = tier === 0 ? 11 : zoom > 15.6 ? 9 : 4
      const d = Math.hypot(p[0] - sx, p[1] - sy) - r - (tier === 0 ? 2 : 0)
      if (d <= slack && d < bestD) {
        bestD = d
        best = g
      }
    })
    return best >= 0 ? this.hit(best) : null
  }

  private hit(g: number): Hit {
    const header = this.header!
    const cat = header.categories[this.pcat[g]!]
    const layer = header.layers[this.player[g]!]
    const at = this.game(this.px[g]!, this.py[g]!)
    return {
      index: g,
      name: this.names[g] ?? "",
      category: cat?.id ?? "",
      categoryName: cat?.name ?? "",
      layer: layer?.id ?? "",
      color: layer?.color ?? "#e2e8f0",
      x: at.x,
      y: at.y,
      marker: false,
      ...(this.ids ? { id: this.ids[g] } : {})
    }
  }

  /** The id of a hit, loading the id table if it isn't here yet. */
  async idOf(hit: Hit): Promise<string | undefined> {
    if (hit.id) return hit.id
    await this.loadIds()
    return this.ids?.[hit.index]
  }

  // ---------------------------------------------------------------- gestures

  private bindGestures() {
    const el = this.container
    el.style.touchAction = "none"
    const pointers = new Map<number, { x: number; y: number; x0: number; y0: number; type: string }>()
    let pan: { gx: number; gy: number } | null = null
    let pinch: { d0: number; zoom0: number; pitch0: number; my0: number; gx: number; gy: number; mode: "?" | "zoom" | "tilt" } | null = null
    let tilting: { y0: number; pitch0: number } | null = null
    let samples: Array<{ t: number; x: number; y: number }> = []
    let down: { x: number; y: number; t: number; moved: boolean; button: number; long: boolean } | null = null
    let pressTimer: ReturnType<typeof setTimeout> | undefined
    let lastTap: { x: number; y: number; t: number } | null = null
    const point = (e: PointerEvent | WheelEvent | MouseEvent): [number, number] => {
      const r = el.getBoundingClientRect()
      return [e.clientX - r.left, e.clientY - r.top]
    }
    const keepUnder = (gx: number, gy: number, sx: number, sy: number) => {
      this.camera.update()
      const [x, y] = this.camera.unproject(sx, sy)
      this.camera.x += gx - x
      this.camera.y += gy - y
    }
    const userMoved = () => {
      this.anim = null
      this.velocity = null
      this.options.onMoveStart?.(true)
      this.hovered = null
      this.options.onHover?.(null, 0, 0)
    }
    const startPinch = () => {
      const [a, b] = [...pointers.values()]
      if (!a || !b) return
      const mx = (a.x + b.x) / 2, my = (a.y + b.y) / 2
      this.camera.update()
      const [gx, gy] = this.camera.unproject(mx, my)
      pinch = { d0: Math.hypot(a.x - b.x, a.y - b.y), zoom0: this.camera.zoom, pitch0: this.camera.pitch, my0: my, gx, gy, mode: "?" }
      pan = null
    }
    const startPan = (x: number, y: number) => {
      this.camera.update()
      const [gx, gy] = this.camera.unproject(x, y)
      pan = { gx, gy }
      samples = [{ t: now(), x: this.camera.x, y: this.camera.y }]
    }

    el.addEventListener("pointerdown", (e) => {
      if (e.target !== this.canvas && e.target !== this.overlay.canvas) return
      el.setPointerCapture(e.pointerId)
      const [x, y] = point(e)
      pointers.set(e.pointerId, { x, y, x0: x, y0: y, type: e.pointerType })
      this.anim = null
      this.velocity = null
      clearTimeout(pressTimer)
      if (pointers.size === 1) {
        const press = { x, y, t: now(), moved: false, button: e.button, long: false }
        down = press
        if (e.pointerType !== "mouse" && this.options.onLongPress) {
          pressTimer = setTimeout(() => {
            if (down !== press || press.moved || pointers.size !== 1) return
            const hit = this.pick(press.x, press.y, 18)
            if (!hit) return
            press.long = true
            this.options.onLongPress?.(hit, press.x, press.y)
          }, 450)
        }
        if (e.button === 2 || e.ctrlKey || (e.shiftKey && e.pointerType === "mouse")) tilting = { y0: y, pitch0: this.camera.pitch }
        else startPan(x, y)
      } else if (pointers.size === 2) {
        if (down) down.moved = true
        clearTimeout(pressTimer)
        startPinch()
      }
    })

    el.addEventListener("pointermove", (e) => {
      const [x, y] = point(e)
      const p = pointers.get(e.pointerId)
      if (!p) {
        if (e.pointerType === "mouse" && this.options.onHover) this.hover(x, y)
        return
      }
      p.x = x
      p.y = y
      if (down && !down.moved && Math.hypot(x - down.x, y - down.y) > (e.pointerType === "touch" ? 8 : 4)) {
        down.moved = true
        userMoved()
      }
      if (!down?.moved && pointers.size === 1) return
      if (tilting) {
        this.camera.set({ pitch: tilting.pitch0 - (y - tilting.y0) * 0.006 })
      } else if (pointers.size === 1 && pan) {
        keepUnder(pan.gx, pan.gy, x, y)
        const t = now()
        samples.push({ t, x: this.camera.x, y: this.camera.y })
        while (samples.length > 2 && t - samples[0]!.t > 100) samples.shift()
      } else if (pointers.size >= 2 && pinch) {
        const [a, b] = [...pointers.values()]
        if (!a || !b) return
        const d = Math.hypot(a.x - b.x, a.y - b.y)
        const mx = (a.x + b.x) / 2, my = (a.y + b.y) / 2
        if (pinch.mode === "?") {
          const dy0 = a.y - a.y0, dy1 = b.y - b.y0
          if (Math.abs(d - pinch.d0) > 14) pinch.mode = "zoom"
          else if (Math.sign(dy0) === Math.sign(dy1) && Math.abs(dy0) > 10 && Math.abs(dy1) > 10 && Math.abs(a.x - a.x0) < Math.abs(dy0)) pinch.mode = "tilt"
        }
        if (pinch.mode === "tilt") {
          this.camera.set({ pitch: pinch.pitch0 - (my - pinch.my0) * 0.007 })
        } else {
          this.camera.set({ zoom: pinch.zoom0 + Math.log2(Math.max(1, d) / Math.max(1, pinch.d0)) })
          keepUnder(pinch.gx, pinch.gy, mx, my)
        }
      }
      this.request()
    })

    const end = (e: PointerEvent) => {
      if (!pointers.has(e.pointerId)) return
      const [x, y] = point(e)
      pointers.delete(e.pointerId)
      if (pointers.size === 1) {
        // Back to one finger: carry on panning from where it is.
        const [rest] = [...pointers.values()]
        pinch = null
        if (rest) startPan(rest.x, rest.y)
        return
      }
      if (pointers.size > 0) return
      clearTimeout(pressTimer)
      const wasTap = down && !down.moved && !down.long && now() - down.t < 500 && down.button !== 2
      if (pan && down?.moved && samples.length >= 2) {
        const a = samples[0]!, b = samples[samples.length - 1]!
        const dt = (b.t - a.t) / 1000
        if (dt > 0 && now() - b.t < 60) this.velocity = { x: -(b.x - a.x) / dt, y: -(b.y - a.y) / dt, t: now() }
        this.request()
      }
      pan = null
      pinch = null
      tilting = null
      if (wasTap) {
        const touch = e.pointerType !== "mouse"
        const hit = this.pick(x, y, touch ? 14 : 6)
        const double = lastTap && now() - lastTap.t < 320 && Math.hypot(x - lastTap.x, y - lastTap.y) < 30
        if (double && !hit) {
          lastTap = null
          this.zoomBy(1, [x, y])
          return
        }
        lastTap = { x, y, t: now() }
        const [gx, gy] = this.camera.unproject(x, y)
        this.options.onTap?.(hit, this.game(gx, gy), touch)
      }
      down = null
    }
    el.addEventListener("pointerup", end)
    el.addEventListener("pointercancel", end)
    el.addEventListener("pointerleave", (e) => {
      if (e.pointerType === "mouse" && !pointers.size && this.hovered) {
        this.hovered = null
        this.options.onHover?.(null, 0, 0)
        this.request()
      }
    })
    el.addEventListener("contextmenu", (e) => e.preventDefault())
    el.addEventListener("dblclick", (e) => {
      if (e.target !== this.canvas && e.target !== this.overlay.canvas) return
      const [x, y] = point(e)
      if (!this.pick(x, y, 6)) this.zoomBy(e.shiftKey ? -1 : 1, [x, y])
    })
    el.addEventListener("wheel", (e) => {
      e.preventDefault()
      const [x, y] = point(e)
      userMoved()
      const delta = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY
      const [gx, gy] = (this.camera.update(), this.camera.unproject(x, y))
      this.camera.set({ zoom: this.camera.zoom - delta * (e.ctrlKey ? 0.012 : 0.0028) })
      keepUnder(gx, gy, x, y)
      this.request()
    }, { passive: false })
  }

  private hoverFrame = 0
  private hover(x: number, y: number) {
    if (this.hoverFrame) return
    this.hoverFrame = requestAnimationFrame(() => {
      this.hoverFrame = 0
      const hit = this.pick(x, y, 5)
      const same = hit?.index === this.hovered?.index && hit?.marker === this.hovered?.marker
      this.hovered = hit
      this.canvas.style.cursor = hit ? "pointer" : ""
      this.options.onHover?.(hit, x, y)
      if (!same) this.request()
    })
  }

  destroy() {
    this.destroyed = true
    if (this.frameRequested) cancelAnimationFrame(this.frameRequested)
    this.renderer.gl.getExtension("WEBGL_lose_context")?.loseContext()
    this.canvas.remove()
    this.overlay.canvas.remove()
  }
}

export { MAX_PITCH }
