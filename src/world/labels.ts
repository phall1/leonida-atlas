/**
 * Labels over the 3D world: region names from afar, then places from the
 * open data as you come closer, each a pin and a name that fades with
 * distance. A small pool of DOM nodes is re-used every frame. Placement is
 * greedy by priority in screen space: the selected place first, then regions,
 * then places by rank and nearness; a label that would overlap one already
 * placed waits. Labels that were on screen last frame keep a small bonus, so
 * two of about the same priority don't flicker in turn.
 */
import { type Camera, Vector3 } from "three"
import { type Manifest, type Poi, type PoiFile, ROOT_SIZE } from "./format.ts"
import { toScene } from "./scene.ts"
import { fetchPois } from "./stream.ts"

type Candidate = {
  readonly id: string
  readonly name: string
  readonly kind: "region" | "poi"
  /** The place's layer id; "" for regions. */
  readonly layer: string
  readonly color: string
  readonly rank: number
  readonly position: Vector3
  readonly sub: string
}

/**
 * The label filter: the place layers in groups that share a tone (DESIGN.md,
 * "Category colour"), so seven chips cover the sixteen layers.
 */
export const LABEL_GROUPS = [
  { id: "collect", name: "Collectibles & stunts", tone: "brass", layers: ["collectibles", "stunts", "racing"] },
  { id: "crime", name: "Robberies & crime", tone: "clay", layers: ["robberies", "crime"] },
  { id: "shops", name: "Shops & food", tone: "sea", layers: ["shops", "food", "amenities"] },
  { id: "vehicles", name: "Vehicles & transit", tone: "slate", layers: ["vehicle-services", "vehicles", "transit"] },
  { id: "outdoors", name: "Activities & wildlife", tone: "sage", layers: ["activities", "wildlife"] },
  { id: "mysteries", name: "Encounters & mysteries", tone: "dusk", layers: ["encounters", "mysteries"] },
  { id: "landmarks", name: "Landmarks", tone: "bone", layers: ["landmarks"] }
] as const

export type LabelGroup = (typeof LABEL_GROUPS)[number]["id"]

const groupOf = (layer: string) => LABEL_GROUPS.find((g) => (g.layers as ReadonlyArray<string>).includes(layer))

/** A layer's colour: its tone in the theme, else the colour the data gives. */
export const layerColor = (layer: string, fallback: string) => {
  const group = groupOf(layer)
  return group ? `var(--tone-${group.tone})` : fallback
}

const L1 = ROOT_SIZE / 2
/** Label geometry, in CSS pixels; world.css draws the same. */
const POI = { height: 22, pad: 9, dot: 6, gap: 6 } as const
const REGION = { height: 24, size: 13, tracking: 0.22 } as const
/** Empty space kept round every label. */
const MARGIN = 3

type Box = readonly [x: number, y: number, w: number, h: number]
type Placement = { readonly c: Candidate; readonly x: number; readonly y: number; readonly alpha: number; readonly score: number; readonly box: Box }

/** How far (metres) a place of each rank (0 to 3) shows. */
const REACH = [140, 380, 900, 2600] as const

/** Within the view, with a little slack at the edges, and in front of the camera. */
const onScreen = (v: Vector3) => v.z <= 1 && Math.abs(v.x) <= 1.1 && Math.abs(v.y) <= 1.1

const hide = (el: HTMLDivElement) => {
  if (el.style.display === "none") return
  el.style.display = "none"
  delete el.dataset.id
}

const overlaps = (a: Box, b: Box) =>
  a[0] < b[0] + b[2] + MARGIN && a[0] + a[2] + MARGIN > b[0] && a[1] < b[1] + b[3] + MARGIN && a[1] + a[3] + MARGIN > b[1]

/**
 * Greedy placement: each candidate, best first, takes its box unless it
 * overlaps one already taken or one of the `blocked` boxes (the HUD).
 */
export const declutter = <T extends { readonly box: Box }>(sorted: ReadonlyArray<T>, max: number, blocked: ReadonlyArray<Box> = []): Array<T> => {
  const placed: Array<T> = []
  for (const c of sorted) {
    if (placed.length >= max) break
    if (blocked.some((b) => overlaps(c.box, b)) || placed.some((p) => overlaps(c.box, p.box))) continue
    placed.push(c)
  }
  return placed
}

/** The HUD's panels and buttons: labels don't go under them. */
const HUD = ".top, .tools, .time, .card, .filters, .hint, .drone-tip, .disclaimer"

export class Labels {
  readonly element: HTMLDivElement
  private readonly pool: Array<HTMLDivElement> = []
  private readonly regions: Array<Candidate>
  private readonly pois = new Map<string, Array<Candidate>>()
  private readonly loading = new Set<string>()
  private readonly v = new Vector3()
  private readonly eye = new Vector3()
  private readonly widths = new Map<string, number>()
  private readonly measure: CanvasRenderingContext2D | null
  private readonly font: string
  private layers: PoiFile["layers"] = []
  private frame = 0
  private shown = new Set<string>()
  private placed: Array<{ box: Box; id: string; kind: string }> = []
  /** Layers whose labels are hidden by the filter. */
  private hidden = new Set<string>()
  private blocked: Array<Box> = []
  /** The place the card is open for, drawn highlighted and placed first. */
  selected: string | null = null

  constructor(private readonly manifest: Manifest, private readonly base: string, size = matchMedia("(pointer: coarse)").matches ? 18 : 34) {
    this.element = document.createElement("div")
    this.element.className = "labels"
    for (let i = 0; i < size; i++) {
      const el = document.createElement("div")
      el.className = "label"
      el.innerHTML = `<i></i><span></span>`
      el.style.display = "none"
      this.element.appendChild(el)
      this.pool.push(el)
    }
    this.font = getComputedStyle(document.documentElement).getPropertyValue("--font-text").trim() || "ui-sans-serif, system-ui, sans-serif"
    this.measure = document.createElement("canvas").getContext("2d")
    this.regions = manifest.regions
      .filter((r) => r.kind !== "state")
      .map((r) => ({
        id: `region:${r.name}`,
        name: r.name,
        kind: "region" as const,
        layer: "",
        color: "var(--text)",
        rank: r.importance,
        position: new Vector3(...toScene(r.x, r.y, 30)),
        sub: r.kind
      }))
  }

  /** Hides the labels of these groups (LABEL_GROUPS ids); the others show. */
  setHidden(groups: ReadonlyArray<string>) {
    this.hidden = new Set(LABEL_GROUPS.filter((g) => groups.includes(g.id)).flatMap((g) => g.layers))
  }

  /** The text's width in CSS pixels, measured once per name. */
  private textWidth(text: string, region: boolean) {
    const key = `${region ? "R" : "P"}${text}`
    const known = this.widths.get(key)
    if (known !== undefined) return known
    let width: number
    if (this.measure) {
      this.measure.font = region ? `700 ${REGION.size}px ${this.font}` : `600 12px ${this.font}`
      width = this.measure.measureText(region ? text.toUpperCase() : text).width
    } else width = text.length * (region ? 10 : 6.6)
    if (region) width += text.length * REGION.size * REGION.tracking
    width = Math.ceil(width)
    this.widths.set(key, width)
    return width
  }

  /** The level-1 POI files around a point, loaded on first need. */
  private want(gx: number, gy: number, radius: number) {
    const { origin } = this.manifest
    for (let x = gx - radius; x <= gx + radius; x += L1) {
      for (let y = gy - radius; y <= gy + radius; y += L1) {
        const key = `${Math.floor((x - origin.x) / L1)}_${Math.floor((y - origin.y) / L1)}`
        if (this.pois.has(key) || this.loading.has(key)) continue
        this.loading.add(key)
        void fetchPois(this.base, key).then((file) => {
          this.loading.delete(key)
          if (!file) {
            this.pois.set(key, [])
            return
          }
          this.layers = file.layers
          this.pois.set(key, file.pois.map((p) => this.candidate(p)))
        })
      }
    }
  }

  private candidate([id, name, layer, x, y, z, rank]: Poi): Candidate {
    const l = this.layers[layer]
    const layerId = l?.id ?? ""
    return { id, name, kind: "poi", layer: layerId, color: layerColor(layerId, l?.color ?? "var(--muted)"), rank, position: new Vector3(...toScene(x, y, z)), sub: l?.name ?? "" }
  }

  /** The label's box on screen, for a point at (x, y). Places sit right of their pin; regions are centred. */
  private box(c: Candidate, x: number, y: number): Box {
    if (c.kind === "region") {
      const w = Math.min(this.textWidth(c.name, true), 320)
      return [x - w / 2, y - REGION.height / 2, w, REGION.height]
    }
    const w = POI.dot + POI.gap + Math.min(this.textWidth(c.name, false), 180) + POI.pad * 2 + 2
    return [x - POI.dot, y - POI.height / 2, w + POI.dot, POI.height]
  }

  update(camera: Camera, width: number, height: number, altitude: number) {
    this.frame++
    camera.updateMatrixWorld()
    this.eye.setFromMatrixPosition(camera.matrixWorld)
    // Game coordinates of the eye, for which POI files to load.
    const close = altitude < 5000
    if (close && this.frame % 10 === 0) this.want(this.eye.x - 3584, -this.eye.z + 768, altitude < 1500 ? L1 : L1 * 1.5)
    const picked: Array<Placement> = []
    const consider = (c: Candidate) => {
      const p = this.placement(c, camera, width, height, altitude)
      if (p) picked.push(p)
    }
    for (const r of this.regions) consider(r)
    if (close) for (const list of this.pois.values()) for (const c of list) consider(c)
    picked.sort((a, b) => b.score - a.score)
    // The HUD moves rarely: measure it a few times a second.
    if (this.frame % 15 === 1) this.blocked = hudBoxes(this.element)
    const placed = declutter(picked, this.pool.length, this.blocked)
    this.placed = placed.map((p) => ({ box: p.box, id: p.c.id, kind: p.c.kind }))
    this.shown = new Set(placed.map((p) => p.c.id))
    placed.forEach((p, i) => this.draw(this.pool[i]!, p))
    for (const el of this.pool.slice(placed.length)) hide(el)
  }

  /** How visible a label is (0 to 1) and how much it matters, before placement. */
  private weigh(c: Candidate, altitude: number): { alpha: number; score: number } {
    const d = c.position.distanceTo(this.eye)
    if (c.kind === "region") {
      // Regions show from afar and give way close up; the biggest stay longest.
      const alpha = smooth(1200, 4000, altitude) * (c.rank >= 3 ? 1 : smooth(5000, 9000, altitude))
      return { alpha, score: 1000 + c.rank * 100 - d / 100 }
    }
    // Places fade out with distance, from 60% of their reach to the reach.
    const reach = REACH[c.rank] ?? 200
    return { alpha: 1 - smooth(reach * 0.6, reach, d), score: c.rank * 300 - d / 6 }
  }

  /** A candidate on screen with its box, or undefined when it is filtered, faded out or off screen. */
  private placement(c: Candidate, camera: Camera, width: number, height: number, altitude: number): Placement | undefined {
    const selected = c.id === this.selected
    if (!selected && this.hidden.has(c.layer)) return undefined
    const weight = this.weigh(c, altitude)
    // The selected place always shows, on top of everything.
    const alpha = selected ? 1 : weight.alpha
    if (alpha <= 0.02) return undefined
    this.v.copy(c.position).project(camera)
    if (!onScreen(this.v)) return undefined
    const bonus = selected ? 100000 : this.shown.has(c.id) ? 120 : 0
    const x = (this.v.x * 0.5 + 0.5) * width
    const y = (-this.v.y * 0.5 + 0.5) * height
    return { c, x, y, alpha, score: weight.score + bonus, box: this.box(c, x, y) }
  }

  /** Writes a placed label into a pooled node. */
  private draw(el: HTMLDivElement, p: Placement) {
    if (el.dataset.id !== p.c.id) {
      el.dataset.id = p.c.id
      el.dataset.kind = p.c.kind
      el.querySelector("span")!.textContent = p.c.name
      el.style.setProperty("--c", p.c.color)
      el.title = p.c.sub
    }
    const selected = p.c.id === this.selected
    el.classList.toggle("selected", selected)
    el.style.zIndex = selected ? "2" : p.c.kind === "region" ? "0" : "1"
    el.style.display = ""
    el.style.opacity = p.alpha.toFixed(2)
    el.style.transform = `translate3d(${p.x.toFixed(1)}px,${p.y.toFixed(1)}px,0)`
  }

  /** The place whose label is under a point on the canvas, with a finger's slack. */
  hit(x: number, y: number): string | null {
    for (const { box, id, kind } of this.placed) {
      if (kind !== "poi") continue
      if (x >= box[0] - 8 && x <= box[0] + box[2] + 6 && y >= box[1] - 8 && y <= box[1] + box[3] + 8) return id
    }
    return null
  }

  /** The place with `id`, if loaded: its scene position, name and colour. */
  find(id: string): Candidate | undefined {
    for (const list of this.pois.values()) for (const c of list) if (c.id === id) return c
    return undefined
  }
}

const hudBoxes = (layer: HTMLElement): Array<Box> => {
  const origin = layer.getBoundingClientRect()
  return [...document.querySelectorAll<HTMLElement>(HUD)].flatMap((el) => {
    const r = el.getBoundingClientRect()
    return r.width > 0 && r.height > 0 ? [[r.left - origin.left, r.top - origin.top, r.width, r.height] as const] : []
  })
}

const smooth = (a: number, b: number, x: number) => {
  const t = Math.max(0, Math.min(1, (x - a) / (b - a)))
  return t * t * (3 - 2 * t)
}
