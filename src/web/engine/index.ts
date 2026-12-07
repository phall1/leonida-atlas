/**
 * Leonida's map engine: one WebGL2 canvas for the world and one 2D canvas for
 * labels and HUD marks, driven by its own gestures with the physics of a
 * native map (see physics.ts): pan with momentum that decays like
 * UIScrollView and rubber-bands at the edge of the world, pinch anchored
 * under the fingers with zoom inertia, two-finger rotate (snapping back to
 * north near it) and tilt, double tap to zoom in, two-finger tap to zoom out,
 * and double-tap-and-drag to zoom with one thumb.
 *
 * It loads the island in two packs (see scripts/build-world.ts): the first
 * view draws from the small one, detail crossfades in with the second.
 *
 * Embedding: create a `MapEngine` on a sized element, call `load()`, drive it
 * with the commands (flyTo, setMarkers, setRoute, setFound, setLayers,
 * setSelected, setTilt, setBearing, setStyle) and listen with `on("tap" | "longPress" |
 * "cameraChanged" | "moveStart" | "moveEnd", fn)`.
 *
 * Positions at this API are game metres; inside, metres from the pack origin.
 */
import { Camera, MAX_PITCH, MAX_ZOOM, MIN_ZOOM, type Padding, type View, scaleAt, wrapAngle } from "./camera.ts"
import { cluster } from "./cluster.ts"
import { type Frame, type Lines, type Mesh, type PlaceSet, Renderer, type Style, TIER_ZOOM } from "./gl.ts"
import { Overlay } from "./labels.ts"
import { loadPack, type Pack } from "./pack.ts"
import { angleDelta, decayOffset, decayVelocity, project, rubberBandInverse, rubberClamp, type Spring, SPRING_SNAPPY, springAt, VelocityTracker } from "./physics.ts"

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
/** A highlighted place; without a colour it takes the theme's signal (what the player asked for). */
export type Marker = { readonly id: string; readonly name: string; readonly x: number; readonly y: number; readonly color?: string; readonly label?: boolean }

/** Where the camera is, in game metres; `moving` while a gesture or animation runs. */
export type CameraState = {
  readonly x: number
  readonly y: number
  readonly zoom: number
  readonly pitch: number
  readonly bearing: number
  readonly moving: boolean
}

/** What the engine tells an embedder; subscribe with `engine.on(type, fn)`. */
export type EngineEvents = {
  readonly tap: { readonly hit: Hit | null; readonly at: GamePoint; readonly touch: boolean }
  readonly longPress: { readonly hit: Hit; readonly x: number; readonly y: number }
  readonly cameraChanged: CameraState
  readonly moveStart: { readonly byUser: boolean }
  readonly moveEnd: CameraState
}

export type EngineOptions = {
  readonly lo: string
  readonly hi: string
  readonly ids: string
  /** The theme's map style (src/web/mapStyle.ts); `setStyle` switches it live. */
  readonly style: Style
  /** The camera's centre stays over this box (game metres); past it, it rubber-bands back. */
  readonly bounds: { readonly minX: number; readonly minY: number; readonly maxX: number; readonly maxY: number }
  readonly padding: () => Padding
  readonly onTap?: (hit: Hit | null, at: GamePoint, touch: boolean) => void
  readonly onHover?: (hit: Hit | null, sx: number, sy: number) => void
  /** A finger held still on a place (a quick peek); the tap that would follow is dropped. */
  readonly onLongPress?: (hit: Hit, sx: number, sy: number) => void
  readonly onFirstFrame?: () => void
  readonly onMoveStart?: (byUser: boolean) => void
  /** Rasterises the category glyphs at a stroke width (the theme's); called again when the theme changes. */
  readonly glyphs?: (categories: ReadonlyArray<{ id: string; layer: string }>, stroke: number) => { atlas: HTMLCanvasElement; cols: number; index: Uint8Array }
}

type Header = {
  readonly origin: { readonly x: number; readonly y: number }
  readonly quant: number
  /** `tone` picks the layer's colour in the theme; `color` (the default theme's) is for packs that predate it. */
  readonly layers: ReadonlyArray<{ readonly id: string; readonly name: string; readonly color: string; readonly tone?: string }>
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

/** Region kinds (city, island, nature, district, neighborhood): when their names show. */
const REGION_ZOOM = [0, 11, 12.3, 12.3, 13.4]
/** The detailed pack crossfades over the light one across this zoom band. */
const HI_FROM = 11.85
const HI_TO = 12.25
const GRID_CELL = 400
/** Results closer than this on screen (CSS px) gather into one disc, below CLUSTER_ZOOM. */
const CLUSTER_PX = 30
const CLUSTER_ZOOM = 15.5

// Physics. Pan decays at UIScrollView's normal rate; zoom and rotation glide less far.
const PAN_RATE = 0.998
const ZOOM_RATE = 0.992
const BEARING_RATE = 0.994
/** Released this close to north (radians, after the glide), the map turns back to it. */
const NORTH_SNAP = 0.14
/** Rotation starts only past this twist, so a pinch doesn't turn the map. */
const ROTATE_START = 0.2
const BOUNCE: Spring = { response: 480, damping: 1 }
/** How far past its limits a pinch may stretch the zoom (zoom levels, rubber-banded). */
const ZOOM_STRETCH = 0.6

const now = () => performance.now()
const ease = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2)
const smoothstep = (a: number, b: number, x: number) => {
  const t = Math.max(0, Math.min(1, (x - a) / (b - a)))
  return t * t * (3 - 2 * t)
}
const reducedMotion = () => globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true

type Listener<K extends keyof EngineEvents> = (event: EngineEvents[K]) => void

export class MapEngine {
  readonly camera = new Camera()
  readonly renderer: Renderer
  readonly overlay: Overlay
  private readonly canvas: HTMLCanvasElement
  private header: Header | null = null
  private style: Style
  private lo: Geometry | null = null
  private hi: Geometry | null = null
  private hiAt = 0
  private sets: Array<{ set: PlaceSet; offset: number; count: number; tier0: number; state: Uint8Array; chunks: Array<Chunk>; at: number }> = []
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
  /** Layers whose highlights (tiers 0 and 1) show from the island view: the few the player narrowed the map to. */
  private early = 0
  private dim = false
  private found = new Set<string>()
  private markers: ReadonlyArray<Marker> = []
  private me: GamePoint | null = null
  private selected: number | null = null
  private selectedAt = 0
  private hovered: Hit | null = null
  /** Each result's state in its cluster: how gathered it is (0 apart, 1 in the disc) and the disc's centre (local metres). */
  private gathered = new Map<string, { c: number; x: number; y: number }>()
  private clusters: Array<{ x: number; y: number; r: number; members: Array<Marker> }> = []

  // Frame loop, resolution and motion.
  /**
   * The display's density (up to 3). On a device that can't hold the frame
   * rate at it (decided once, from measured frame times), the world draws at
   * two thirds of it while it moves and sharpens again at rest; labels stay
   * at full density throughout.
   */
  private dprFull = 1
  private dpr = 1
  private slow = false
  private interval = 1000 / 60
  private lastFrameAt = 0
  private rect = { left: 0, top: 0 }
  private frameRequested = 0
  private sharpenTimer: ReturnType<typeof setTimeout> | undefined
  private firstFrame = false
  private anim: { from: View; to: View; start: number; duration: number; bump: number } | null = null
  /** Momentum after a release: world metres, zoom levels and radians per ms; zoom and turn around the anchor (CSS px). */
  private fling = { vx: 0, vy: 0, vz: 0, vb: 0, ax: 0, ay: 0, north: false }
  private lastStep = 0
  /** A finger is on the map and has moved it. */
  private touching = false
  private lastInput = 0
  private wasMoving = false
  private lastEmitted = ""
  private destroyed = false
  private readonly listeners = new Map<keyof EngineEvents, Set<Listener<keyof EngineEvents>>>()
  private readonly observer: ResizeObserver
  readonly stats = { frames: 0, lastFrameMs: 0 }

  constructor(readonly container: HTMLElement, readonly options: EngineOptions) {
    this.canvas = document.createElement("canvas")
    this.canvas.className = "atlas-gl"
    this.canvas.setAttribute("role", "img")
    this.canvas.setAttribute("aria-label", "Map of Leonida")
    container.appendChild(this.canvas)
    this.renderer = new Renderer(this.canvas)
    this.style = options.style
    this.overlay = new Overlay(container, options.style, () => this.request())
    this.resize()
    this.observer = new ResizeObserver(() => {
      if (this.destroyed) return
      this.resize()
      this.request()
    })
    this.observer.observe(container)
    this.bindGestures()
  }

  // ---------------------------------------------------------------- events

  /** Subscribes to an engine event; returns the unsubscribe. */
  on<K extends keyof EngineEvents>(type: K, fn: Listener<K>): () => void {
    let set = this.listeners.get(type)
    if (!set) this.listeners.set(type, (set = new Set()))
    set.add(fn as Listener<keyof EngineEvents>)
    return () => set.delete(fn as Listener<keyof EngineEvents>)
  }

  private emit<K extends keyof EngineEvents>(type: K, event: EngineEvents[K]) {
    const set = this.listeners.get(type)
    if (set) for (const fn of set) fn(event)
  }

  // ---------------------------------------------------------------- loading

  async load() {
    const lo = await loadPack(this.options.lo)
    if (this.destroyed) return
    this.addLo(lo)
    this.request()
    const idle = (fn: () => void) => ("requestIdleCallback" in globalThis ? requestIdleCallback(fn, { timeout: 1500 }) : setTimeout(fn, 300))
    // The detail pack matters once the camera moves in; at the island's scale the lo pack is the picture.
    // So it waits for the first move (a finger, a fly-to) or a few quiet seconds, and start-up stays light.
    let started = false
    const start = () => {
      if (started || this.destroyed) return
      started = true
      stop()
      clearTimeout(timer)
      idle(() => {
        void loadPack(this.options.hi).then((hi) => {
          if (this.destroyed) return
          this.addHi(hi)
          this.request()
          idle(() => void this.loadIds())
        })
      })
    }
    const stop = this.on("moveStart", start)
    const timer = setTimeout(start, 5000)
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
    this.renderer.setColors(header.layers.map((l) => this.layerColor(l)))
    this.setEarly(this.earlyIds)
    this.renderer.setHeight(pack.bytes("height"), header.height)
    this.rasteriseGlyphs()
    this.lo = this.geometry(pack, header)
    this.addPlaces(pack)
    this.route = this.renderer.lines(new Int16Array(0))
  }

  /** A layer's colour in the current theme. */
  private layerColor(layer: Header["layers"][number] | undefined) {
    if (!layer) return this.style.labels.place.color
    return (layer.tone !== undefined ? this.style.tones[layer.tone] : undefined) ?? layer.color
  }

  private rasteriseGlyphs() {
    const header = this.header
    const glyphs = header && this.options.glyphs?.(header.categories.map((c) => ({ id: c.id, layer: header.layers[c.layer]?.id ?? "" })), this.style.glyphStroke)
    if (!glyphs) return
    this.renderer.setGlyphs(glyphs.atlas, glyphs.cols)
    this.glyphIndex = glyphs.index
  }

  /**
   * Switches the theme live: colours, labels and the glyph atlas are made
   * again; the geometry, the camera and the WebGL context stay as they are.
   */
  setStyle(style: Style) {
    if (style === this.style) return
    this.style = style
    this.overlay.setStyle(style)
    if (this.header) {
      this.renderer.setColors(this.header.layers.map((l) => this.layerColor(l)))
      this.rasteriseGlyphs()
    }
    this.request()
  }

  private addHi(pack: Pack) {
    this.hi = this.geometry(pack, pack.header as unknown as Header)
    this.hiAt = now()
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
    // The first set shows at once; later ones fade in.
    this.sets.push({ set, offset, count, tier0, state, chunks, at: this.sets.length ? now() : 0 })
    this.applyFound()
  }

  private cellKey(x: number, y: number) {
    return (Math.floor(x / GRID_CELL) + 1000) * 4096 + (Math.floor(y / GRID_CELL) + 1000)
  }

  // ---------------------------------------------------------------- app state (commands)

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

  private earlyIds: ReadonlyArray<string> = []

  /** Layers whose highlights show from the island view; the rest wait for a region's zoom. */
  setEarly(ids: ReadonlyArray<string>) {
    this.earlyIds = ids
    let early = 0
    this.header?.layers.forEach((l, i) => {
      if (ids.includes(l.id)) early |= 1 << i
    })
    if (early !== this.early) {
      this.early = early
      this.request()
    }
  }

  /** The zoom from which a place shows, in step with the dot shader. */
  private minZoomOf(g: number) {
    const tier = this.ptier[g]!
    return tier <= 1 && (this.early >>> this.player[g]!) & 1 ? 0 : TIER_ZOOM[tier]!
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
    const keep = new Set(markers.map((m) => m.id))
    for (const id of this.gathered.keys()) if (!keep.has(id)) this.gathered.delete(id)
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

  /** Marks the place the app opened (by id) so it gets a ring, with a few pulses as it opens. */
  setSelected(id: string | null) {
    if (id && !this.idIndex) void this.loadIds().then(() => this.setSelected(id))
    const index = id && this.idIndex ? this.idIndex.get(id) ?? null : null
    if (index !== this.selected) {
      this.selected = index
      this.selectedAt = reducedMotion() ? -1e9 : now()
      this.request()
    }
  }

  // ---------------------------------------------------------------- camera (commands)

  private local(p: GamePoint) {
    const o = this.header?.origin ?? { x: -3584, y: 768 }
    return { x: p.x - o.x, y: p.y - o.y }
  }

  private game(x: number, y: number): GamePoint {
    const o = this.header?.origin ?? { x: -3584, y: 768 }
    return { x: x + o.x, y: y + o.y }
  }

  /** The camera now, in game metres. */
  get view(): CameraState {
    const c = this.camera
    const g = this.game(c.x, c.y)
    return { x: g.x, y: g.y, zoom: c.zoom, pitch: c.pitch, bearing: c.bearing, moving: this.wasMoving }
  }

  /** Straight to the view that fits a game-metre box (no animation). */
  jumpToBounds(box: { minX: number; minY: number; maxX: number; maxY: number }, padding: Padding) {
    const a = this.local({ x: box.minX, y: box.minY })
    const b = this.local({ x: box.maxX, y: box.maxY })
    this.camera.set(this.camera.fit({ minX: a.x, minY: a.y, maxX: b.x, maxY: b.y }, padding))
    this.camera.update()
    this.request()
  }

  flyTo(p: GamePoint, zoom: number, padding: Padding = this.options.padding(), duration = 900, to: { readonly pitch?: number; readonly bearing?: number } = {}) {
    const l = this.local(p)
    this.animateTo(this.camera.centred(l.x, l.y, zoom, padding, to.pitch ?? this.camera.pitch, to.bearing ?? this.camera.bearing), duration)
  }

  fitPoints(points: ReadonlyArray<GamePoint>, padding: Padding = this.options.padding(), maxZoom = 15, duration = 800) {
    if (!points.length) return
    const ls = points.map((p) => this.local(p))
    const box = { minX: Math.min(...ls.map((p) => p.x)), minY: Math.min(...ls.map((p) => p.y)), maxX: Math.max(...ls.map((p) => p.x)), maxY: Math.max(...ls.map((p) => p.y)) }
    const pad = 300
    const view = this.camera.fit({ minX: box.minX - pad, minY: box.minY - pad, maxX: box.maxX + pad, maxY: box.maxY + pad }, padding, maxZoom)
    this.animateTo({ ...view, pitch: this.camera.pitch }, duration)
  }

  zoomBy(delta: number, around?: [number, number], duration = 300) {
    const [sx, sy] = around ?? [this.camera.width / 2, this.camera.height / 2]
    const base = this.anim ? this.anim.to : this.camera.view
    this.camera.update()
    const g = this.camera.unproject(sx, sy)
    const zoom = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, base.zoom + delta))
    const k = scaleAt(zoom) / this.camera.scale
    const x = g[0] + (this.camera.x - g[0]) / k
    const y = g[1] + (this.camera.y - g[1]) / k
    this.animateTo({ x, y, zoom, pitch: this.camera.pitch, bearing: this.camera.bearing }, duration)
  }

  /** Whether the map is tilted, or on its way there. */
  get tilted() {
    return (this.anim ? this.anim.to.pitch : this.camera.pitch) > 0.05
  }

  /** Tilts into 3D (true, or a pitch in radians) or back to flat (false). */
  setTilt(tilt: boolean | number, duration = 700) {
    // Mid-flight (to a place, say), keep flying there and tilt on the way.
    const to = this.anim ? this.anim.to : this.camera.view
    const pitch = tilt === true ? 0.95 : tilt === false ? 0 : Math.max(0, Math.min(MAX_PITCH, tilt))
    const lift = pitch > 0.05 && to.pitch <= 0.05 ? 0.3 : 0
    this.animateTo({ ...to, pitch, zoom: to.zoom + lift }, duration)
  }

  toggleTilt() {
    this.setTilt(!this.tilted)
  }

  /** Turns the map so `bearing` (radians clockwise from north) is up. */
  setBearing(bearing: number, duration = 500) {
    const to = this.anim ? this.anim.to : this.camera.view
    this.animateTo({ ...to, bearing }, duration)
  }

  resetNorth(duration = 500) {
    this.setBearing(0, duration)
  }

  private animateTo(to: View, duration: number) {
    this.stopFling()
    const from = this.camera.view
    const distPx = Math.hypot(to.x - from.x, to.y - from.y) * Math.min(scaleAt(from.zoom), scaleAt(to.zoom))
    const bump = Math.max(0, Math.min(2.5, Math.log2(distPx / Math.max(this.camera.width, 1))))
    this.startMove(false)
    this.anim = { from, to, start: now(), duration: reducedMotion() ? 1 : duration * (1 + bump * 0.15), bump }
    this.request()
  }

  private stopFling() {
    const f = this.fling
    f.vx = f.vy = f.vz = f.vb = 0
    f.north = false
  }

  private startMove(byUser: boolean) {
    this.options.onMoveStart?.(byUser)
    this.emit("moveStart", { byUser })
  }

  // ---------------------------------------------------------------- motion

  /** The centre's soft limits, local metres. */
  private limits() {
    const b = this.options.bounds
    const l0 = this.local({ x: b.minX, y: b.minY })
    const l1 = this.local({ x: b.maxX, y: b.maxY })
    return { minX: l0.x, minY: l0.y, maxX: l1.x, maxY: l1.y, dimX: this.camera.width / this.camera.scale, dimY: this.camera.height / this.camera.scale }
  }

  /** Advances the flight or the glide after a release; true while anything still moves. */
  private stepMotion(t: number) {
    if (this.anim) {
      const a = this.anim
      const k = Math.min(1, (t - a.start) / a.duration)
      const e = ease(k)
      this.camera.set({
        x: a.from.x + (a.to.x - a.from.x) * e,
        y: a.from.y + (a.to.y - a.from.y) * e,
        zoom: a.from.zoom + (a.to.zoom - a.from.zoom) * e - a.bump * Math.sin(Math.PI * e),
        pitch: a.from.pitch + (a.to.pitch - a.from.pitch) * e,
        bearing: a.from.bearing + angleDelta(a.from.bearing, a.to.bearing) * e
      })
      if (k >= 1) this.anim = null
      this.lastStep = t
      return true
    }
    if (this.touching) {
      this.lastStep = t
      return false
    }
    // A stale clock (the first frame after rest) steps one frame, not the whole pause.
    const dt = t - this.lastStep > 100 ? 1000 / 60 : Math.max(0, t - this.lastStep)
    this.lastStep = t
    return this.glide(dt)
  }

  /**
   * One step of the glide: zoom and turn decay around their anchor, then the
   * pan decays per axis; past a limit, a critically damped spring brings
   * each back, carrying whatever speed it had.
   */
  private glide(dt: number) {
    const cam = this.camera
    const f = this.fling
    let moving = false
    // Zoom and turn, around the point the fingers left.
    let dz = 0, db = 0
    if (cam.zoom < MIN_ZOOM || cam.zoom > MAX_ZOOM) {
      const edge = cam.zoom < MIN_ZOOM ? MIN_ZOOM : MAX_ZOOM
      const [x, v] = springAt(BOUNCE, cam.zoom - edge, f.vz, dt)
      dz = edge + (Math.abs(x) < 1e-4 && Math.abs(v) < 1e-6 ? 0 : x) - cam.zoom
      f.vz = Math.abs(x) < 1e-4 ? 0 : v
    } else if (Math.abs(f.vz) > 2e-6) {
      dz = Math.max(MIN_ZOOM - ZOOM_STRETCH, Math.min(MAX_ZOOM + ZOOM_STRETCH, cam.zoom + decayOffset(f.vz, dt, ZOOM_RATE))) - cam.zoom
      f.vz = decayVelocity(f.vz, dt, ZOOM_RATE)
    } else f.vz = 0
    if (f.north) {
      const [x, v] = springAt(SPRING_SNAPPY, cam.bearing, f.vb, dt)
      const done = Math.abs(x) < 1e-4 && Math.abs(v) < 1e-6
      db = (done ? 0 : x) - cam.bearing
      f.vb = done ? 0 : v
      if (done) f.north = false
    } else if (Math.abs(f.vb) > 2e-6) {
      db = decayOffset(f.vb, dt, BEARING_RATE)
      f.vb = decayVelocity(f.vb, dt, BEARING_RATE)
    } else f.vb = 0
    if (dz || db) {
      cam.update()
      const [gx, gy] = cam.unproject(f.ax, f.ay)
      cam.zoom += dz
      cam.bearing = wrapAngle(cam.bearing + db)
      this.keepUnder(gx, gy, f.ax, f.ay)
      moving = true
    }
    // Pan, per axis, with the edges' springs.
    const lim = this.limits()
    const axis = (pos: number, v: number, min: number, max: number): [number, number, boolean] => {
      if (pos < min || pos > max) {
        const edge = pos < min ? min : max
        const [x, nv] = springAt(BOUNCE, pos - edge, v, dt)
        return Math.abs(x) * cam.scale < 0.2 && Math.abs(nv) * cam.scale < 0.01 ? [edge, 0, true] : [edge + x, nv, true]
      }
      if (Math.abs(v) * cam.scale < 0.012) return [pos, 0, false]
      return [pos + decayOffset(v, dt, PAN_RATE), decayVelocity(v, dt, PAN_RATE), true]
    }
    const [x, vx, mx] = axis(cam.x, f.vx, lim.minX, lim.maxX)
    const [y, vy, my] = axis(cam.y, f.vy, lim.minY, lim.maxY)
    cam.x = x
    cam.y = y
    f.vx = vx
    f.vy = vy
    return moving || mx || my || f.vz !== 0 || f.vb !== 0 || f.north
  }

  /** Moves the camera so ground point (gx, gy) is under CSS pixel (sx, sy). */
  private keepUnder(gx: number, gy: number, sx: number, sy: number) {
    this.camera.update()
    const [x, y] = this.camera.unproject(sx, sy)
    this.camera.x += gx - x
    this.camera.y += gy - y
  }

  // ---------------------------------------------------------------- frame

  private resize() {
    const rect = this.container.getBoundingClientRect()
    this.rect = { left: rect.left, top: rect.top }
    this.dprFull = Math.min(globalThis.devicePixelRatio || 1, 3)
    this.camera.width = Math.max(1, rect.width)
    this.camera.height = Math.max(1, rect.height)
    this.dpr = this.dprFull
    this.renderer.resize(this.camera.width, this.camera.height, this.dpr)
    this.overlay.resize(this.camera.width, this.camera.height, this.dprFull)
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
    if (!this.renderer.hasShore) {
      const g = this.header.height
      const m = 1500
      this.renderer.buildShore(this.lo.land, { minX: g.minX - m, minY: g.minY - m, maxX: g.minX + g.w * g.cell + m, maxY: g.minY + g.h * g.cell + m })
    }
    const motion = this.stepMotion(t)
    const moving = motion || (this.touching && t - this.lastInput < 120)
    // Frame pacing while moving: a sustained miss (under ~45 fps) marks the device slow, for good.
    if (moving && this.lastFrameAt && t - this.lastFrameAt < 100) {
      this.interval += (t - this.lastFrameAt - this.interval) * 0.1
      if (this.interval > 22 && this.dprFull > 1.5) this.slow = true
    }
    this.lastFrameAt = t
    const scale = moving && this.slow ? 2 / 3 : 1
    this.dpr = this.dprFull * scale
    this.renderer.target(scale)
    this.camera.update()
    this.declutter()
    const fading = this.draw(t)
    this.renderer.end()
    const gathering = this.labels(t)
    this.stats.frames++
    this.stats.lastFrameMs = now() - start
    if (!this.firstFrame) {
      this.firstFrame = true
      this.options.onFirstFrame?.()
    }
    this.report(moving)
    if (motion || fading || gathering || this.overlay.starved || this.overlay.animating) this.request()
    else if (this.dpr !== this.dprFull) {
      clearTimeout(this.sharpenTimer)
      this.sharpenTimer = setTimeout(() => this.request(), 140)
    }
  }

  /** Tells listeners the camera moved (once a frame at most), and when it comes to rest. */
  private report(moving: boolean) {
    const c = this.camera
    const key = `${c.x.toFixed(2)},${c.y.toFixed(2)},${c.zoom.toFixed(4)},${c.pitch.toFixed(4)},${c.bearing.toFixed(4)}`
    const changed = key !== this.lastEmitted
    this.lastEmitted = key
    const was = this.wasMoving
    this.wasMoving = moving
    if (!this.listeners.size) return
    if (changed) this.emit("cameraChanged", this.view)
    if (was && !moving) this.emit("moveEnd", this.view)
  }

  private tilt() {
    return Math.min(1, this.camera.pitch / 0.8)
  }

  /** Blip radius for a highlight at this zoom, in CSS pixels; in step with the dot shader. */
  private blipRadius(zoom: number) {
    return 7.5 + 5 * Math.max(0, Math.min(1, (zoom - 13) / 3.5))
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

  /** Draws the world; true while a crossfade (detail arriving) is under way. */
  private draw(t: number) {
    const style = this.style
    const r = this.renderer
    const f: Frame = { camera: this.camera, dpr: this.dpr, tilt: this.tilt(), mask: this.mask, early: this.early, dim: this.dim ? 0.16 : 1 }
    const zoom = this.camera.zoom
    const arrive = this.hi ? Math.min(1, (t - this.hiAt) / 400) : 0
    // The detail pack fades over the light one through a band of zoom (and as it arrives), never popping in.
    const hiT = smoothstep(HI_FROM, HI_TO, zoom) * arrive
    const box = this.camera.footprint(80)
    r.begin(f, style)
    const layers: Array<[Geometry, number]> = []
    if (hiT < 1) layers.push([this.lo!, 1])
    if (hiT > 0 && this.hi) layers.push([this.hi, hiT])
    for (const [geo, alpha] of layers) {
      const over = geo === this.hi && hiT < 1 ? alpha : 1
      r.drawMesh(geo.land, style.land, f, style, 0, geo.land.count, over)
      for (const [kind, [first, count]] of Object.entries(geo.coverRanges)) {
        const color = style.cover[kind]
        if (color) r.drawMesh(geo.cover, color, f, style, first, count, over)
      }
    }
    // Roads: every casing under every fill, so crossings join cleanly; the light pack's lines fade out as the detail's fade in.
    const lineAlpha = (geo: Geometry) => (geo === this.hi ? hiT : 1 - hiT)
    const lineClasses = Object.entries(style.lines).filter(([, s]) => zoom >= s.minZoom - 0.4)
    for (const [geo] of layers) {
      for (const [cls, s] of lineClasses) {
        if (!s.casing) continue
        const fade = smoothstep(s.casing.minZoom - 0.5, s.casing.minZoom, zoom)
        if (fade <= 0) continue
        const ranges = this.visibleRanges(geo.lineRanges[cls], box)
        r.drawLines(geo.lines, ranges, s.casing.color, fade * lineAlpha(geo), s.width(zoom) + s.casing.width * fade, f, style, 0, s.lift ?? 0)
      }
    }
    for (const [geo] of layers) {
      for (const [cls, s] of lineClasses) {
        const ranges = this.visibleRanges(geo.lineRanges[cls], box)
        const width = s.width(zoom)
        const appear = smoothstep(s.minZoom - 0.4, s.minZoom + 0.1, zoom)
        if (s.glow && zoom > s.glow.minZoom) r.drawLines(geo.lines, ranges, s.color, s.glow.alpha * appear * lineAlpha(geo), width * s.glow.width, f, style, 0, s.lift ?? 0)
        r.drawLines(geo.lines, ranges, s.color, s.alpha * appear * lineAlpha(geo), width, f, style, s.dash ?? 0, s.lift ?? 0)
      }
    }
    if (this.route && this.routeCount > 1) {
      r.drawLines(this.route, [[0, this.routeCount]], style.route.casing, 1, 9, f, style)
      r.drawLines(this.route, [[0, this.routeCount]], style.route.color, 1, 5, f, style)
    }
    // Places: the dense hi set under the lo set, and in the lo set tier 1 under tier 0.
    // Only the runs on screen whose tier shows at the nearest point's zoom; dense tiers first, highlights on top.
    const near = this.nearZoom()
    const pad = 40 / this.camera.scale
    const view = this.camera.footprint(40)
    let fading = hiT > 0 && arrive < 1
    for (let tier = 3; tier >= 0; tier--) {
      if (near < TIER_ZOOM[tier]! - 0.1 && !(tier <= 1 && this.early)) continue
      for (const s of this.sets) {
        const ranges: Array<[number, number]> = []
        for (const c of s.chunks) {
          if (c.tier !== tier || c.maxX < view.minX - pad || c.minX > view.maxX + pad || c.maxY < view.minY - pad || c.minY > view.maxY + pad) continue
          const last = ranges[ranges.length - 1]
          if (last && last[0] + last[1] === c.first) last[1] += c.count
          else ranges.push([c.first, c.count])
        }
        const appear = s.at ? Math.min(1, (t - s.at) / 400) : 1
        if (appear < 1 && ranges.length) fading = true
        const fs = appear < 1 ? { ...f, dim: f.dim * appear } : f
        r.drawStalks(s.set, fs, ranges)
        r.drawPlaces(s.set, fs, ranges, style)
      }
    }
    return fading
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
    return this.renderer.zs({ camera: this.camera, dpr: this.dpr, tilt: this.tilt(), mask: this.mask, early: this.early, dim: 1 })
  }

  private projectPlace(g: number) {
    return this.camera.project(this.px[g]!, this.py[g]!, this.pz[g]! * this.heightScale())
  }

  /**
   * Results, gathered into count discs where they crowd (below CLUSTER_ZOOM).
   * Each result eases between its own place and its disc's, so zooming in
   * spreads a disc into its results and zooming out gathers them. Returns
   * whether any is still moving.
   */
  private drawMarkers(t: number, dt: number) {
    const o = this.overlay
    const cam = this.camera
    const n = this.markers.length
    const xs = new Float32Array(n), ys = new Float32Array(n)
    const local = this.markers.map((m) => this.local(m))
    local.forEach((l, i) => {
      const p = cam.project(l.x, l.y, 0)
      xs[i] = p ? p[0] : Number.NaN
      ys[i] = p ? p[1] : Number.NaN
    })
    const groups = cam.zoom < CLUSTER_ZOOM && n > 1 ? cluster(xs, ys, CLUSTER_PX) : local.map((_, i) => ({ members: [i], x: xs[i]!, y: ys[i]! }))
    const k = 1 - Math.exp(-dt / 70)
    let moving = false
    this.clusters = []
    const shown: Array<{ m: Marker; p: [number, number] }> = []
    for (const g of groups) {
      const together = g.members.length > 1
      let cx = 0, cy = 0
      for (const i of g.members) {
        cx += local[i]!.x
        cy += local[i]!.y
      }
      cx /= g.members.length
      cy /= g.members.length
      let sum = 0
      for (const i of g.members) {
        const m = this.markers[i]!
        let s = this.gathered.get(m.id)
        if (!s) this.gathered.set(m.id, (s = { c: together ? 1 : 0, x: cx, y: cy }))
        if (together) {
          s.x = cx
          s.y = cy
        }
        const target = together ? 1 : 0
        s.c += (target - s.c) * k
        if (Math.abs(target - s.c) < 0.01) s.c = target
        else moving = true
        sum += s.c
        const own = local[i]!
        const lx = own.x + (s.x - own.x) * s.c, ly = own.y + (s.y - own.y) * s.c
        const p = cam.project(lx, ly, 0)
        if (!p) continue
        o.marker(p[0], p[1], m.color ?? this.style.signal, false, t, 1 - s.c * 0.85, 1 - s.c * 0.3)
        if (s.c < 0.5) shown.push({ m, p })
      }
      if (together) {
        const p = cam.project(cx, cy, 0)
        const a = sum / g.members.length
        if (p) {
          o.cluster(p[0], p[1], g.members.length, this.markers[g.members[0]!]!.color ?? this.style.signal, a)
          if (a > 0.5) this.clusters.push({ x: p[0], y: p[1], r: 18, members: g.members.map((i) => this.markers[i]!) })
        }
      }
    }
    return { moving, shown }
  }

  private lastLabels = 0

  /** Labels and HUD marks; true while results gather or spread. */
  private labels(t: number) {
    const o = this.overlay
    const cam = this.camera
    const header = this.header!
    const zoom = cam.zoom
    const dt = this.lastLabels ? Math.min(50, t - this.lastLabels) : 16
    this.lastLabels = t
    o.begin(t)
    // Results first: they matter most and reserve their space.
    const { moving, shown } = this.drawMarkers(t, dt)
    if (this.me) {
      const l = this.local(this.me)
      const p = cam.project(l.x, l.y, 0)
      if (p) o.me(p[0], p[1], t)
    }
    if (this.selected !== null) {
      const p = this.projectPlace(this.selected)
      if (p) o.selection(p[0], p[1], t - this.selectedAt)
    }
    if (this.hovered && !this.hovered.marker) {
      const p = this.projectPlace(this.hovered.index)
      if (p) o.ring(p[0], p[1], 15, this.hovered.color)
    }
    // Only the top result may overlap; the rest give way to each other.
    shown.forEach(({ m, p }, i) => m.label !== false && o.label({ text: m.name, x: p[0], y: p[1], dy: 12, style: "result", id: `m${m.id}` }, i === 0))
    // Area names, biggest first.
    const regions = [...header.regions].sort((a, b) => a.k - b.k || b.r - a.r)
    for (const r of regions) {
      const minZoom = REGION_ZOOM[r.k] ?? 13
      if (zoom < minZoom || (r.k === 0 && zoom > 15.8) || (r.k >= 3 && zoom > 17)) continue
      const p = cam.project(r.x * header.quant, r.y * header.quant, 0)
      if (!p) continue
      const alpha = Math.min(1, (zoom - minZoom) / 0.5 + 0.001)
      o.label({ text: r.n, x: p[0], y: p[1], style: r.k === 0 ? "city" : r.k <= 3 ? "area" : "minor", alpha: this.dim ? alpha * 0.5 : alpha, id: `r${r.n}${r.x},${r.y}` })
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
          if (o.label({ text: this.names[g] ?? "", x: p[0], y: p[1], dy: r + 1, style: "place", id: `p${g}` })) drawn++
          if (drawn > 60) break
        }
      }
    }
    o.end()
    return moving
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
      if ((this.gathered.get(m.id)?.c ?? 0) > 0.5) continue
      const l = this.local(m)
      const p = cam.project(l.x, l.y, 0)
      if (p && Math.hypot(p[0] - sx, p[1] - sy) <= 10 + slack) {
        return { index: -1, id: m.id, name: m.name, category: "", categoryName: "", layer: "", color: m.color ?? this.style.signal, x: m.x, y: m.y, marker: true }
      }
    }
    const [gx, gy] = cam.unproject(sx, sy)
    const reach = (slack + 16) / cam.scale + (cam.pitch > 0.05 ? 900 * this.heightScale() : 0)
    let best = -1
    let bestD = Infinity
    const zoom = cam.zoom
    this.forEachIn({ minX: gx - reach, minY: gy - reach, maxX: gx + reach, maxY: gy + reach }, (g) => {
      const tier = this.ptier[g]!
      if (zoom < this.minZoomOf(g) + 0.25 || !((this.mask >>> this.player[g]!) & 1) || this.isHidden(g)) return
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

  /** A results disc under a CSS pixel, if any. */
  private clusterAt(sx: number, sy: number, slack: number) {
    return this.clusters.find((c) => Math.hypot(c.x - sx, c.y - sy) <= c.r + slack) ?? null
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
      color: this.layerColor(layer),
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
    const cam = this.camera
    const pointers = new Map<number, { x: number; y: number; x0: number; y0: number }>()
    const track = { x: new VelocityTracker(), y: new VelocityTracker(), zoom: new VelocityTracker(), bearing: new VelocityTracker() }
    /** Bearing without wrapping, for the tracker. */
    let unwrapped = 0
    /** The centre as the fingers ask for it, before the edges' rubber band. */
    const raw = { x: 0, y: 0, zoom: 0 }
    type Pinch = { d0: number; a0: number; zoom0: number; bearing0: number; pitch0: number; my0: number; gx: number; gy: number; mode: "?" | "free" | "tilt"; turning: boolean; mx: number; my: number }
    let pan: { gx: number; gy: number } | null = null
    let pinch: Pinch | null = null
    let tilting: { y0: number; pitch0: number } | null = null
    /** Double-tap-and-drag: the second press of a double tap, dragged up or down to zoom around it. */
    let quick: { y0: number; zoom0: number; sx: number; sy: number; gx: number; gy: number; on: boolean } | null = null
    let down: { x: number; y: number; t: number; moved: boolean; button: number; long: boolean } | null = null
    let twoTap: { t: number; ok: boolean } | null = null
    /** The pinch the fingers just left (they rarely lift together): its release still glides. */
    let pinchLeft: { t: number; mx: number; my: number; turning: boolean; tilt: boolean } | null = null
    let pressTimer: ReturnType<typeof setTimeout> | undefined
    let lastTap: { x: number; y: number; t: number } | null = null
    const point = (e: PointerEvent | WheelEvent | MouseEvent): [number, number] => [e.clientX - this.rect.left, e.clientY - this.rect.top]

    const sample = (t: number) => {
      track.x.add(t, cam.x)
      track.y.add(t, cam.y)
      track.zoom.add(t, cam.zoom)
      track.bearing.add(t, unwrapped)
      this.lastInput = t
    }
    const resetTracks = () => {
      for (const k of [track.x, track.y, track.zoom, track.bearing]) k.reset()
      unwrapped = cam.bearing
    }
    /** Starts following the fingers from where the camera is, undoing any rubber band it shows. */
    const grabRaw = () => {
      const lim = this.limits()
      const undo = (v: number, min: number, max: number, dim: number) => (v < min ? min + rubberBandInverse(v - min, dim) : v > max ? max + rubberBandInverse(v - max, dim) : v)
      raw.x = undo(cam.x, lim.minX, lim.maxX, lim.dimX)
      raw.y = undo(cam.y, lim.minY, lim.maxY, lim.dimY)
      raw.zoom = undo(cam.zoom, MIN_ZOOM, MAX_ZOOM, ZOOM_STRETCH)
    }
    /** The ground point under a CSS pixel with the camera where the fingers put it. */
    const anchorAt = (sx: number, sy: number) => {
      const shown = { x: cam.x, y: cam.y }
      cam.x = raw.x
      cam.y = raw.y
      cam.update()
      const g = cam.unproject(sx, sy)
      cam.x = shown.x
      cam.y = shown.y
      return g
    }
    /** Puts ground point (gx, gy) under (sx, sy), rubber-banding the centre past the world's edge. */
    const follow = (gx: number, gy: number, sx: number, sy: number) => {
      cam.x = raw.x
      cam.y = raw.y
      cam.update()
      const [x, y] = cam.unproject(sx, sy)
      raw.x += gx - x
      raw.y += gy - y
      const lim = this.limits()
      cam.x = rubberClamp(raw.x, lim.minX, lim.maxX, lim.dimX)
      cam.y = rubberClamp(raw.y, lim.minY, lim.maxY, lim.dimY)
    }
    const setZoom = (zoom: number) => {
      raw.zoom = zoom
      cam.zoom = rubberClamp(zoom, MIN_ZOOM, MAX_ZOOM, ZOOM_STRETCH)
    }
    const userMoved = () => {
      this.anim = null
      this.stopFling()
      this.touching = true
      this.startMove(true)
      this.hovered = null
      this.options.onHover?.(null, 0, 0)
    }
    const startPinch = () => {
      const [a, b] = [...pointers.values()]
      if (!a || !b) return
      const mx = (a.x + b.x) / 2, my = (a.y + b.y) / 2
      grabRaw()
      const [gx, gy] = anchorAt(mx, my)
      pinch = { d0: Math.hypot(a.x - b.x, a.y - b.y), a0: Math.atan2(b.y - a.y, b.x - a.x), zoom0: raw.zoom, bearing0: cam.bearing, pitch0: cam.pitch, my0: my, gx, gy, mode: "?", turning: false, mx, my }
      pan = null
      quick = null
    }
    const startPan = (x: number, y: number) => {
      grabRaw()
      const [gx, gy] = anchorAt(x, y)
      pan = { gx, gy }
    }

    el.addEventListener("pointerdown", (e) => {
      if (e.target !== this.canvas && e.target !== this.overlay.canvas) return
      el.setPointerCapture(e.pointerId)
      const [x, y] = point(e)
      pointers.set(e.pointerId, { x, y, x0: x, y0: y })
      // A touch catches the map mid-glide, like a thumb on a spinning list.
      if (this.anim || this.fling.vx || this.fling.vy || this.fling.vz || this.fling.vb || this.fling.north) {
        this.anim = null
        this.stopFling()
      }
      clearTimeout(pressTimer)
      resetTracks()
      sample(e.timeStamp)
      if (pointers.size === 1) {
        const press = { x, y, t: e.timeStamp, moved: false, button: e.button, long: false }
        down = press
        twoTap = null
        if (e.pointerType !== "mouse" && this.options.onLongPress) {
          pressTimer = setTimeout(() => {
            if (down !== press || press.moved || pointers.size !== 1 || quick) return
            const hit = this.pick(press.x, press.y, 18)
            if (!hit) return
            press.long = true
            this.options.onLongPress?.(hit, press.x, press.y)
            this.emit("longPress", { hit, x: press.x, y: press.y })
          }, 450)
        }
        const second = lastTap && e.timeStamp - lastTap.t < 320 && Math.hypot(x - lastTap.x, y - lastTap.y) < 40
        if (e.button === 2 || e.ctrlKey || (e.shiftKey && e.pointerType === "mouse")) tilting = { y0: y, pitch0: cam.pitch }
        else if (second && e.pointerType !== "mouse") {
          grabRaw()
          const [gx, gy] = anchorAt(x, y)
          quick = { y0: y, zoom0: raw.zoom, sx: x, sy: y, gx, gy, on: false }
        } else startPan(x, y)
      } else if (pointers.size === 2) {
        if (down) down.moved = true
        twoTap = { t: e.timeStamp, ok: !!down && e.timeStamp - down.t < 250 }
        clearTimeout(pressTimer)
        userMoved()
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
      if (twoTap?.ok && Math.hypot(x - p.x0, y - p.y0) > 10) twoTap.ok = false
      if (down && !down.moved && Math.hypot(x - down.x, y - down.y) > (e.pointerType === "touch" ? 8 : 4)) {
        down.moved = true
        userMoved()
      }
      if (!down?.moved && pointers.size === 1) return
      if (tilting) {
        cam.set({ pitch: tilting.pitch0 - (y - tilting.y0) * 0.006 })
      } else if (pointers.size === 1 && quick) {
        // One thumb: drag down to zoom in, up to zoom out, around the double-tapped point.
        quick.on = true
        setZoom(quick.zoom0 + (y - quick.y0) * 0.011)
        follow(quick.gx, quick.gy, quick.sx, quick.sy)
      } else if (pointers.size === 1 && pan) {
        follow(pan.gx, pan.gy, x, y)
      } else if (pointers.size >= 2 && pinch) {
        this.twoFingers(pinch, [...pointers.values()], { setZoom, follow, turned: (d) => (unwrapped += d) })
      }
      sample(e.timeStamp)
      this.request()
    })

    const release = (e: PointerEvent, cancelled: boolean) => {
      const t = e.timeStamp
      const f = this.fling
      this.touching = false
      if (cancelled) return
      const left = pinchLeft && t - pinchLeft.t < 120 ? pinchLeft : null
      pinchLeft = null
      if (left?.tilt) return
      if (quick?.on || pinch || pan) {
        const vx = track.x.velocity(t), vy = track.y.velocity(t)
        const fromPinch = pinch ?? left
        const vz = fromPinch || quick ? track.zoom.velocity(t) : 0
        const turning = !!fromPinch?.turning
        const vb = turning ? track.bearing.velocity(t) : 0
        const anchor = fromPinch ? [fromPinch.mx, fromPinch.my] : quick ? [quick.sx, quick.sy] : [cam.width / 2, cam.height / 2]
        f.vx = quick ? 0 : vx
        f.vy = quick ? 0 : vy
        f.vz = vz
        f.vb = vb
        f.ax = anchor[0]!
        f.ay = anchor[1]!
        // Let go near north (after the glide), and it turns the rest of the way.
        if (turning && Math.abs(wrapAngle(cam.bearing + project(vb, BEARING_RATE))) < NORTH_SNAP) {
          f.north = true
          f.ax = cam.width / 2
          f.ay = cam.height / 2
        }
        this.lastStep = t
        this.request()
      }
    }

    const end = (e: PointerEvent) => {
      if (!pointers.has(e.pointerId)) return
      const [x, y] = point(e)
      pointers.delete(e.pointerId)
      const cancelled = e.type === "pointercancel"
      if (pointers.size === 1) {
        // Back to one finger: carry on panning from where it is.
        const [rest] = [...pointers.values()]
        if (pinch) pinchLeft = { t: e.timeStamp, mx: pinch.mx, my: pinch.my, turning: pinch.turning, tilt: pinch.mode === "tilt" }
        pinch = null
        if (rest) startPan(rest.x, rest.y)
        return
      }
      if (pointers.size > 0) return
      clearTimeout(pressTimer)
      const wasTwoTap = twoTap?.ok && e.timeStamp - twoTap.t < 350
      twoTap = null
      const wasTap = down && !down.moved && !down.long && e.timeStamp - down.t < 500 && down.button !== 2
      const wasQuick = quick
      release(e, cancelled)
      pan = null
      pinch = null
      tilting = null
      quick = null
      if (cancelled) {
        down = null
        return
      }
      if (wasTwoTap) {
        lastTap = null
        this.zoomBy(-1, [x, y])
        down = null
        return
      }
      if (wasTap) {
        const touch = e.pointerType !== "mouse"
        // A second tap that didn't drag: zoom in there.
        if (wasQuick) {
          lastTap = null
          this.zoomBy(1, [wasQuick.sx, wasQuick.sy])
          down = null
          return
        }
        const disc = this.clusterAt(x, y, touch ? 10 : 4)
        if (disc) {
          this.fitPoints(disc.members, this.options.padding(), 17, 600)
          down = null
          return
        }
        const hit = this.pick(x, y, touch ? 14 : 6)
        lastTap = hit ? null : { x, y, t: e.timeStamp }
        const [gx, gy] = cam.unproject(x, y)
        const at = this.game(gx, gy)
        this.options.onTap?.(hit, at, touch)
        this.emit("tap", { hit, at, touch })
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
      this.anim = null
      this.stopFling()
      this.startMove(true)
      const delta = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY
      cam.update()
      const [gx, gy] = cam.unproject(x, y)
      cam.set({ zoom: cam.zoom - delta * (e.ctrlKey ? 0.012 : 0.0028) })
      this.keepUnder(gx, gy, x, y)
      this.lastStep = e.timeStamp
      this.request()
    }, { passive: false })
  }

  /**
   * Two fingers: first decide between tilting (both moving up or down
   * together) and the free gesture, where pinch, pan and (past a twist
   * threshold) rotation all follow the fingers at once.
   */
  private twoFingers(pinch: { d0: number; a0: number; zoom0: number; bearing0: number; pitch0: number; my0: number; gx: number; gy: number; mode: "?" | "free" | "tilt"; turning: boolean; mx: number; my: number }, fingers: Array<{ x: number; y: number; x0: number; y0: number }>, h: { setZoom: (z: number) => void; follow: (gx: number, gy: number, sx: number, sy: number) => void; turned: (d: number) => void }) {
    const [a, b] = fingers
    if (!a || !b) return
    const cam = this.camera
    const d = Math.hypot(a.x - b.x, a.y - b.y)
    const angle = Math.atan2(b.y - a.y, b.x - a.x)
    const mx = (a.x + b.x) / 2, my = (a.y + b.y) / 2
    pinch.mx = mx
    pinch.my = my
    if (pinch.mode === "?") {
      const dy0 = a.y - a.y0, dy1 = b.y - b.y0
      const twist = Math.abs(angleDelta(pinch.a0, angle))
      if (Math.sign(dy0) === Math.sign(dy1) && Math.abs(dy0) > 9 && Math.abs(dy1) > 9 && Math.abs(d - pinch.d0) < 14 && Math.abs(a.x - a.x0) < Math.abs(dy0) * 0.7 && Math.abs(b.x - b.x0) < Math.abs(dy1) * 0.7 && twist < 0.12) pinch.mode = "tilt"
      else if (Math.abs(d - pinch.d0) > 8 || twist > 0.08 || Math.hypot(mx - (a.x0 + b.x0) / 2, my - (a.y0 + b.y0) / 2) > 10) pinch.mode = "free"
      else return
    }
    if (pinch.mode === "tilt") {
      cam.set({ pitch: pinch.pitch0 - (my - pinch.my0) * 0.007 })
      return
    }
    h.setZoom(pinch.zoom0 + Math.log2(Math.max(1, d) / Math.max(1, pinch.d0)))
    const twist = angleDelta(pinch.a0, angle)
    if (!pinch.turning && Math.abs(twist) > ROTATE_START) {
      // Rotation engages from here, without a jump.
      pinch.turning = true
      pinch.a0 = angle
      pinch.bearing0 = cam.bearing
    }
    if (pinch.turning) {
      const next = wrapAngle(pinch.bearing0 - angleDelta(pinch.a0, angle))
      h.turned(angleDelta(cam.bearing, next))
      cam.bearing = next
    }
    h.follow(pinch.gx, pinch.gy, mx, my)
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
    this.observer.disconnect()
    clearTimeout(this.sharpenTimer)
    if (this.frameRequested) cancelAnimationFrame(this.frameRequested)
    this.renderer.gl.getExtension("WEBGL_lose_context")?.loseContext()
    this.canvas.remove()
    this.overlay.canvas.remove()
    this.overlay.destroy()
    this.listeners.clear()
  }
}

export { MAX_PITCH, MAX_ZOOM, MIN_ZOOM }
