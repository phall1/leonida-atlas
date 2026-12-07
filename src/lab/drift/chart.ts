import type { Expedition } from "./api.ts"
import { fitBounds, LEONIDA_BOUNDS, polygonsOf, routeBounds, toMetres, type Bounds, type LandCollection, type Projection } from "./geo.ts"
import {
  randomFor,
  scoreRank,
  totalScore,
  type SignalPlace,
  type StopRecord,
  type StoredRun
} from "./model.ts"

const ACID = "#d7ff45"
const ORANGE = "#ff7849"

const drawCoastline = (context: CanvasRenderingContext2D, land: LandCollection, projection: Projection): void => {
  context.beginPath()
  for (const feature of land.features) {
    for (const polygon of polygonsOf(feature)) {
      for (const ring of polygon) {
        ring.forEach((position, index) => {
          const [x, y] = projection.project(toMetres(position))
          if (index === 0) context.moveTo(x, y)
          else context.lineTo(x, y)
        })
        context.closePath()
      }
    }
  }
  context.fillStyle = "#151c13"
  context.fill("evenodd")
  context.strokeStyle = "#3a4730"
  context.lineWidth = 0.75
  context.stroke()
}

const drawSignalField = (
  context: CanvasRenderingContext2D,
  signals: ReadonlyArray<SignalPlace>,
  projection: Projection,
  activeCategory: string | null
): void => {
  context.fillStyle = "#4c5840"
  context.beginPath()
  for (const signal of signals) {
    const [x, y] = projection.project(signal)
    context.rect(x, y, 1.5, 1.5)
  }
  context.fill()
  if (!activeCategory) return
  context.fillStyle = "#a4bd41"
  context.beginPath()
  for (const signal of signals) {
    if (signal.category !== activeCategory) continue
    const [x, y] = projection.project(signal)
    context.moveTo(x + 1.65, y)
    context.arc(x, y, 1.65, 0, Math.PI * 2)
  }
  context.fill()
}

interface RevealedStop {
  readonly place: SignalPlace
  readonly record: StopRecord
  readonly index: number
}

const revealedStops = (expedition: Expedition, records: ReadonlyArray<StopRecord | null>): Array<RevealedStop> =>
  expedition.route.flatMap((place, index) => {
    const record = records[index]
    return record ? [{ place, record, index }] : []
  })

const drawRoute = (
  context: CanvasRenderingContext2D,
  revealed: ReadonlyArray<RevealedStop>,
  projection: Projection,
  animation: { readonly index: number; readonly progress: number } | null
): void => {
  if (revealed.length === 0) return
  const points = revealed.map((stop, index) => {
    const [x, y] = projection.project(stop.place)
    if (animation?.index === stop.index && animation.progress < 1 && revealed.length > 1) {
      const previous = revealed[index - 1]
      if (previous) {
        const [fromX, fromY] = projection.project(previous.place)
        return [fromX + (x - fromX) * animation.progress, fromY + (y - fromY) * animation.progress] as const
      }
    }
    return [x, y] as const
  })
  context.beginPath()
  points.forEach(([x, y], index) => index === 0 ? context.moveTo(x, y) : context.lineTo(x, y))
  context.strokeStyle = "rgb(215 255 69 / 14%)"
  context.lineWidth = 7
  context.lineJoin = "round"
  context.stroke()
  context.strokeStyle = ACID
  context.lineWidth = 1.4
  context.setLineDash([4, 4])
  context.stroke()
  context.setLineDash([])

  revealed.forEach((stop, index) => {
    const [x, y] = points[index]!
    const isNew = animation?.index === stop.index
    const pulse = isNew ? 1 + Math.sin(animation.progress * Math.PI) * 1.8 : 1
    context.beginPath()
    context.arc(x, y, 11 * pulse, 0, Math.PI * 2)
    context.fillStyle = "#0d120b"
    context.fill()
    context.strokeStyle = stop.record.status === "skipped" ? ORANGE : ACID
    context.lineWidth = 1.3
    context.stroke()
    context.fillStyle = stop.record.status === "skipped" ? ORANGE : ACID
    context.font = "8px SFMono-Regular, Consolas, monospace"
    context.textAlign = "center"
    context.textBaseline = "middle"
    context.fillText(String(stop.index + 1).padStart(2, "0"), x, y + 0.5)
  })
}

export class DriftChart {
  private readonly context: CanvasRenderingContext2D
  private readonly backdrop = document.createElement("canvas")
  private readonly background: CanvasRenderingContext2D
  private readonly observer: ResizeObserver
  private expedition: Expedition | null = null
  private land: LandCollection | null = null
  private records: ReadonlyArray<StopRecord | null> = []
  private current = 0
  private width = 1
  private height = 1
  private ratio = 1
  private projection = fitBounds(LEONIDA_BOUNDS, 1, 1, 0)
  private focus: "island" | "route" = "island"
  private animation: { readonly index: number; readonly startedAt: number } | null = null
  private frame: number | null = null
  private readonly reducedMotion = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false

  constructor(private readonly canvas: HTMLCanvasElement) {
    const context = canvas.getContext("2d")
    const background = this.backdrop.getContext("2d")
    if (!context || !background) throw new Error("Canvas is unavailable")
    this.context = context
    this.background = background
    this.observer = new ResizeObserver(() => this.resize())
    this.observer.observe(canvas)
    this.resize()
  }

  setExpedition(expedition: Expedition): void {
    this.expedition = expedition
  }

  setCoastline(land: LandCollection): void {
    this.land = land
    this.refresh()
  }

  update(records: ReadonlyArray<StopRecord | null>, current: number, animateIndex: number | null = null): void {
    this.records = records
    this.current = current
    if (animateIndex !== null && !this.reducedMotion) this.animation = { index: animateIndex, startedAt: performance.now() }
    this.canvas.setAttribute("aria-label", this.accessibleLabel())
    this.refresh()
  }

  toggleFocus(): "island" | "route" {
    const revealed = this.records.filter((record) => record !== null).length
    this.focus = this.focus === "island" && revealed >= 2 ? "route" : "island"
    this.refresh()
    return this.focus
  }

  private bounds(): Bounds {
    if (!this.expedition || this.focus === "island") return LEONIDA_BOUNDS
    const stops = revealedStops(this.expedition, this.records)
    return stops.length >= 2 ? routeBounds(stops.map((stop) => stop.place), 700) : LEONIDA_BOUNDS
  }

  private resize(): void {
    const rectangle = this.canvas.getBoundingClientRect()
    this.ratio = Math.min(globalThis.devicePixelRatio || 1, 2)
    this.width = Math.max(1, rectangle.width)
    this.height = Math.max(1, rectangle.height)
    this.canvas.width = this.backdrop.width = Math.round(this.width * this.ratio)
    this.canvas.height = this.backdrop.height = Math.round(this.height * this.ratio)
    this.context.setTransform(this.ratio, 0, 0, this.ratio, 0, 0)
    this.background.setTransform(this.ratio, 0, 0, this.ratio, 0, 0)
    this.refresh()
  }

  private refresh(): void {
    if (!this.expedition) return
    this.projection = fitBounds(this.bounds(), this.width, this.height, this.width < 500 ? 25 : 42)
    const active = this.records[this.current] ? null : this.expedition.route[this.current]?.category ?? null
    this.background.clearRect(0, 0, this.width, this.height)
    if (this.land) drawCoastline(this.background, this.land, this.projection)
    drawSignalField(this.background, this.expedition.signals, this.projection, active)
    if (this.frame !== null) cancelAnimationFrame(this.frame)
    this.draw()
  }

  private draw = (now = performance.now()): void => {
    const context = this.context
    context.clearRect(0, 0, this.width, this.height)
    if (!this.expedition) return
    context.drawImage(this.backdrop, 0, 0, this.width, this.height)
    const animation = this.animation ? {
      index: this.animation.index,
      progress: Math.min(1, (now - this.animation.startedAt) / 1_250)
    } : null
    drawRoute(context, revealedStops(this.expedition, this.records), this.projection, animation)
    if (animation && animation.progress < 1) {
      this.frame = requestAnimationFrame(this.draw)
    } else {
      this.animation = null
      this.frame = null
    }
  }

  private accessibleLabel(): string {
    if (!this.expedition) return "Acquiring the Leonida coastline"
    const revealed = revealedStops(this.expedition, this.records)
    if (revealed.length === 0) return "Leonida survey chart. No signals revealed yet."
    return `Leonida survey chart. ${revealed.length} of ${this.expedition.route.length} signals revealed: ${revealed.map((stop) => stop.place.name).join(", ")}.`
  }

  dispose(): void {
    this.observer.disconnect()
    if (this.frame !== null) cancelAnimationFrame(this.frame)
  }
}

export const waveformPath = (seed: string, name: string): string => {
  const random = randomFor(`${seed}:wave:${name}`)
  const points: Array<string> = []
  const phase = random() * Math.PI * 2
  const harmonic = 2 + Math.floor(random() * 5)
  for (let x = 0; x <= 500; x += 4) {
    const envelope = Math.sin((x / 500) * Math.PI)
    const noise = (random() - 0.5) * 7
    const y = 37 + Math.sin(x * 0.055 + phase) * 19 * envelope + Math.sin(x * 0.013 * harmonic) * 7 + noise
    points.push(`${x === 0 ? "M" : "L"}${x} ${y.toFixed(2)}`)
  }
  return points.join(" ")
}

export const createFieldCard = (run: StoredRun): HTMLCanvasElement => {
  const canvas = document.createElement("canvas")
  canvas.width = 1_200
  canvas.height = 630
  const context = canvas.getContext("2d")
  if (!context) throw new Error("Canvas is unavailable")
  context.fillStyle = "#090b09"
  context.fillRect(0, 0, canvas.width, canvas.height)
  context.strokeStyle = "#2b3126"
  context.strokeRect(24.5, 24.5, 1_151, 581)
  context.fillStyle = ACID
  context.font = "800 76px Arial, sans-serif"
  context.fillText("DRIFT°", 55, 112)
  context.fillStyle = "#89917d"
  context.font = "14px monospace"
  context.fillText("LEONIDA ATLAS / LAB 001", 59, 147)
  context.fillStyle = "#edf1e4"
  context.font = "22px monospace"
  context.fillText(run.seed.toUpperCase(), 59, 212, 460)
  context.fillStyle = "#89917d"
  context.font = "12px monospace"
  context.fillText("FIVE REAL PLACES. ZERO SPOILERS.", 59, 241)

  // A printed "spectrum" of the run: only the seed and outcome inform the art.
  run.records.forEach((record, index) => {
    context.save()
    context.translate(585, 66 + index * 77)
    context.strokeStyle = record?.status === "solved" ? ACID : ORANGE
    context.globalAlpha = record?.status === "solved" ? 1 : .4
    context.stroke(new Path2D(waveformPath(run.seed, String(index))))
    context.restore()
  })

  const score = totalScore(run.records)
  context.fillStyle = "#edf1e4"
  context.font = "54px monospace"
  context.fillText(String(score), 55, 354)
  context.fillStyle = "#89917d"
  context.font = "16px monospace"
  context.fillText("/ 5000", 224, 354)
  context.fillStyle = ACID
  context.font = "18px monospace"
  context.fillText(scoreRank(score), 59, 390)
  run.records.forEach((record, index) => {
    context.fillStyle = record?.status === "solved" ? (record.attempts || record.hints ? ORANGE : ACID) : "#4c5840"
    context.fillRect(59 + index * 33, 429, 23, 13)
  })
  context.strokeStyle = "#2b3126"
  context.beginPath()
  context.moveTo(55, 486)
  context.lineTo(1_145, 486)
  context.stroke()
  context.fillStyle = "#89917d"
  context.font = "13px monospace"
  context.fillText("A DAILY DÉRIVE THROUGH FIVE REAL PLACES", 59, 535)
  context.fillStyle = ACID
  context.fillText("GTA.PHALL.IO/LAB/DRIFT/", 59, 568)
  return canvas
}
