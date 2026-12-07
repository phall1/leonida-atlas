/**
 * Labels over the 3D world: region names from afar, then places from the
 * open data as you come closer, each a pin and a name that fades with
 * distance. A small pool of DOM nodes is re-used every frame; labels that
 * would overlap give way to more important ones.
 */
import { type Camera, Vector3 } from "three"
import { type Manifest, type Poi, type PoiFile, ROOT_SIZE } from "./format.ts"
import { toScene } from "./scene.ts"
import { fetchPois } from "./stream.ts"

type Candidate = {
  readonly id: string
  readonly name: string
  readonly kind: "region" | "poi"
  readonly color: string
  readonly rank: number
  readonly position: Vector3
  readonly sub: string
}

const L1 = ROOT_SIZE / 2

export class Labels {
  readonly element: HTMLDivElement
  private readonly pool: Array<HTMLDivElement> = []
  private readonly regions: Array<Candidate>
  private readonly pois = new Map<string, Array<Candidate>>()
  private readonly loading = new Set<string>()
  private readonly v = new Vector3()
  private readonly eye = new Vector3()
  private layers: PoiFile["layers"] = []
  private frame = 0
  private placed: Array<{ box: readonly [number, number, number, number]; id: string; kind: string }> = []
  /** The place the card is open for, drawn highlighted. */
  selected: string | null = null

  constructor(private readonly manifest: Manifest, private readonly base: string, size = matchMedia("(pointer: coarse)").matches ? 16 : 30) {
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
    this.regions = manifest.regions
      .filter((r) => r.kind !== "state")
      .map((r) => ({
        id: `region:${r.name}`,
        name: r.name,
        kind: "region" as const,
        color: "#fff",
        rank: r.importance,
        position: new Vector3(...toScene(r.x, r.y, 30)),
        sub: r.kind
      }))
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
    return { id, name, kind: "poi", color: l?.color ?? "#ec4899", rank, position: new Vector3(...toScene(x, y, z)), sub: l?.name ?? "" }
  }

  update(camera: Camera, width: number, height: number, altitude: number) {
    this.frame++
    camera.updateMatrixWorld()
    this.eye.setFromMatrixPosition(camera.matrixWorld)
    // Game coordinates of the eye, for which POI files to load.
    const gx = this.eye.x - 3584
    const gy = -this.eye.z + 768
    const close = altitude < 5000
    if (close && this.frame % 10 === 0) this.want(gx, gy, altitude < 1500 ? L1 : L1 * 1.5)
    const picked: Array<{ c: Candidate; x: number; y: number; alpha: number; score: number }> = []
    const consider = (c: Candidate) => {
      const d = c.position.distanceTo(this.eye)
      let alpha: number
      let score: number
      if (c.kind === "region") {
        // Regions show from afar and give way close up.
        alpha = smooth(1200, 4000, altitude) * (c.rank >= 3 ? 1 : smooth(5000, 9000, altitude))
        score = 1000 + c.rank * 100 - d / 100
      } else {
        const reach = [140, 380, 900, 2600][c.rank] ?? 200
        alpha = 1 - smooth(reach * 0.6, reach, d)
        score = c.rank * 300 - d / 6 + (c.id === this.selected ? 10000 : 0)
      }
      if (alpha <= 0.02) return
      this.v.copy(c.position).project(camera)
      if (this.v.z > 1 || this.v.x < -1.1 || this.v.x > 1.1 || this.v.y < -1.1 || this.v.y > 1.1) return
      picked.push({ c, x: (this.v.x * 0.5 + 0.5) * width, y: (-this.v.y * 0.5 + 0.5) * height, alpha, score })
    }
    for (const r of this.regions) consider(r)
    if (close) for (const list of this.pois.values()) for (const c of list) consider(c)
    picked.sort((a, b) => b.score - a.score)
    // Greedy placement on a coarse grid of screen cells.
    const taken: Array<[number, number, number, number]> = []
    this.placed = []
    let used = 0
    for (const p of picked) {
      if (used >= this.pool.length) break
      const w = p.c.kind === "region" ? p.c.name.length * 11 + 20 : Math.min(200, p.c.name.length * 7 + 26)
      const h = p.c.kind === "region" ? 26 : 22
      const box: [number, number, number, number] = [p.x - (p.c.kind === "region" ? w / 2 : 8), p.y - h, w, h]
      if (taken.some((t) => box[0] < t[0] + t[2] && box[0] + box[2] > t[0] && box[1] < t[1] + t[3] && box[1] + box[3] > t[1])) continue
      taken.push(box)
      this.placed.push({ box, id: p.c.id, kind: p.c.kind })
      const el = this.pool[used++]!
      if (el.dataset.id !== p.c.id) {
        el.dataset.id = p.c.id
        el.dataset.kind = p.c.kind
        el.querySelector("span")!.textContent = p.c.name
        el.style.setProperty("--c", p.c.color)
        el.title = p.c.sub
      }
      el.classList.toggle("selected", p.c.id === this.selected)
      el.style.display = ""
      el.style.opacity = p.alpha.toFixed(2)
      el.style.transform = `translate3d(${p.x.toFixed(1)}px,${p.y.toFixed(1)}px,0)`
    }
    for (let i = used; i < this.pool.length; i++) {
      const el = this.pool[i]!
      if (el.style.display !== "none") {
        el.style.display = "none"
        delete el.dataset.id
      }
    }
  }

  /** The place whose label is under a point on the canvas, with a finger's slack. */
  hit(x: number, y: number): string | null {
    for (const { box, id, kind } of this.placed) {
      if (kind !== "poi") continue
      if (x >= box[0] - 10 && x <= box[0] + box[2] + 6 && y >= box[1] - 10 && y <= box[1] + box[3] + 10) return id
    }
    return null
  }

  /** The place with `id`, if loaded: its scene position, name and colour. */
  find(id: string): Candidate | undefined {
    for (const list of this.pois.values()) for (const c of list) if (c.id === id) return c
    return undefined
  }
}

const smooth = (a: number, b: number, x: number) => {
  const t = Math.max(0, Math.min(1, (x - a) / (b - a)))
  return t * t * (3 - 2 * t)
}
