/**
 * Text and HUD marks over the map, on a 2D canvas: area names, place names,
 * results, the player and the selection. Each label is rasterised once (with
 * its halo) and then only blitted, so a frame costs a few hundred drawImage
 * calls at most. Labels are placed in priority order and skipped when they
 * would overlap one already placed.
 */
export type Label = {
  readonly text: string
  readonly x: number
  readonly y: number
  readonly style: LabelStyle
  /** Offset of the text's top from the anchor, in CSS pixels (below a blip). */
  readonly dy?: number
  readonly alpha?: number
}

export type LabelStyle = "city" | "area" | "minor" | "place" | "result"

const FONT = `system-ui, -apple-system, "Segoe UI", Roboto, sans-serif`

/** Map type in sentence case, the way a good road atlas sets it: weight and size carry the hierarchy, not tracking. */
const STYLES: Record<LabelStyle, { font: string; color: string; halo: string; haloWidth: number; upper: boolean; spacing: number; maxWidth: number }> = {
  city: { font: `650 16px ${FONT}`, color: "#fff7ef", halo: "rgba(9,14,26,0.82)", haloWidth: 3.5, upper: false, spacing: 0.2, maxWidth: 220 },
  area: { font: `550 12.5px ${FONT}`, color: "#d3d9e4", halo: "rgba(9,14,26,0.78)", haloWidth: 3, upper: false, spacing: 0.1, maxWidth: 150 },
  minor: { font: `500 11px ${FONT}`, color: "#9aa6b8", halo: "rgba(9,14,26,0.72)", haloWidth: 2.6, upper: false, spacing: 0.1, maxWidth: 130 },
  place: { font: `600 11.5px ${FONT}`, color: "#eef1f6", halo: "rgba(9,14,26,0.9)", haloWidth: 3, upper: false, spacing: 0, maxWidth: 150 },
  result: { font: `650 12.5px ${FONT}`, color: "#ffffff", halo: "rgba(9,14,26,0.95)", haloWidth: 3.5, upper: false, spacing: 0, maxWidth: 170 }
}

/** Labels keep this far from the screen's edges; a name that would be cut off is not drawn. */
const EDGE = 4

/** Labels are rasterised into one shared canvas: no canvas per label. */
const ATLAS = 2048
type Sprite = { readonly sx: number; readonly sy: number; readonly sw: number; readonly sh: number; readonly w: number; readonly h: number }

export class Overlay {
  readonly canvas: HTMLCanvasElement
  private readonly ctx: CanvasRenderingContext2D
  private readonly sprites = new Map<string, Sprite>()
  private dpr = 1
  private width = 1
  private height = 1
  private placed: Array<number> = []
  /** New labels rasterised per frame; the rest come next frame, so a pan never stalls on text. */
  private budget = 0
  starved = false
  private readonly atlas: HTMLCanvasElement
  private readonly atlasCtx: CanvasRenderingContext2D
  private shelfX = 0
  private shelfY = 0
  private shelfH = 0

  constructor(parent: HTMLElement) {
    this.canvas = document.createElement("canvas")
    this.canvas.className = "atlas-overlay"
    parent.appendChild(this.canvas)
    this.ctx = this.canvas.getContext("2d")!
    this.atlas = document.createElement("canvas")
    this.atlas.width = ATLAS
    this.atlas.height = ATLAS
    this.atlasCtx = this.atlas.getContext("2d")!
  }

  resize(width: number, height: number, dpr: number) {
    this.dpr = dpr
    this.width = width
    this.height = height
    const w = Math.round(width * dpr)
    const h = Math.round(height * dpr)
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w
      this.canvas.height = h
    }
    this.canvas.style.width = `${width}px`
    this.canvas.style.height = `${height}px`
  }

  private sprite(text: string, style: LabelStyle): Sprite {
    const key = `${style}|${text}`
    const hit = this.sprites.get(key)
    if (hit) return hit
    const s = STYLES[style]
    const shown = s.upper ? text.toUpperCase() : text
    const measure = this.ctx
    measure.font = s.font
    ;(measure as { letterSpacing?: string }).letterSpacing = `${s.spacing}px`
    // Wrap long names onto two lines.
    const words = shown.split(" ")
    const lines: Array<string> = []
    let line = ""
    for (const word of words) {
      const next = line ? `${line} ${word}` : word
      if (line && measure.measureText(next).width > s.maxWidth && lines.length < 1) {
        lines.push(line)
        line = word
      } else line = next
    }
    lines.push(line)
    const size = Number.parseFloat(s.font.split(" ")[1]!)
    const lh = Math.round(size * 1.2)
    const w = Math.ceil(Math.max(...lines.map((l) => measure.measureText(l).width)) + s.haloWidth * 2 + 2)
    const h = Math.ceil(lh * lines.length + s.haloWidth * 2)
    // Shelf-pack into the shared atlas; start over when it is full.
    const pw = Math.ceil(w * this.dpr) + 2
    const ph = Math.ceil(h * this.dpr) + 2
    if (this.shelfX + pw > ATLAS) {
      this.shelfX = 0
      this.shelfY += this.shelfH
      this.shelfH = 0
    }
    if (this.shelfY + ph > ATLAS) {
      this.sprites.clear()
      this.atlasCtx.clearRect(0, 0, ATLAS, ATLAS)
      this.shelfX = 0
      this.shelfY = 0
      this.shelfH = 0
    }
    const sx = this.shelfX
    const sy = this.shelfY
    this.shelfX += pw
    this.shelfH = Math.max(this.shelfH, ph)
    const ctx = this.atlasCtx
    ctx.setTransform(this.dpr, 0, 0, this.dpr, sx, sy)
    ctx.font = s.font
    ;(ctx as { letterSpacing?: string }).letterSpacing = `${s.spacing}px`
    ctx.textAlign = "center"
    ctx.textBaseline = "top"
    ctx.lineJoin = "round"
    ctx.lineWidth = s.haloWidth
    ctx.strokeStyle = s.halo
    ctx.fillStyle = s.color
    lines.forEach((l, i) => {
      ctx.strokeText(l, w / 2 + s.spacing / 2, s.haloWidth + i * lh)
      ctx.fillText(l, w / 2 + s.spacing / 2, s.haloWidth + i * lh)
    })
    const sprite = { sx, sy, sw: Math.ceil(w * this.dpr), sh: Math.ceil(h * this.dpr), w, h }

    this.sprites.set(key, sprite)
    return sprite
  }

  begin() {
    const ctx = this.ctx
    ctx.setTransform(1, 0, 0, 1, 0, 0)
    ctx.clearRect(0, 0, this.canvas.width, this.canvas.height)
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0)
    this.placed = []
    this.budget = 24
    this.starved = false
  }

  /** Reserves a box (a blip, a marker) so labels avoid it. */
  reserve(x: number, y: number, r: number) {
    this.placed.push(x - r, y - r, x + r, y + r)
  }

  private free(x0: number, y0: number, x1: number, y1: number) {
    const p = this.placed
    for (let i = 0; i < p.length; i += 4) {
      if (x0 < p[i + 2]! && x1 > p[i]! && y0 < p[i + 3]! && y1 > p[i + 1]!) return false
    }
    return true
  }

  /** Places a label unless it collides; returns whether it was drawn. */
  label(l: Label, force = false): boolean {
    // Collide on the cached sprite's box, or an estimate: rasterising a label
    // that then doesn't fit would cost more than drawing it.
    const cached = this.sprites.get(`${l.style}|${l.text}`)
    const st = STYLES[l.style]
    const size = Number.parseFloat(st.font.split(" ")[1]!)
    const w = cached?.w ?? Math.min(st.maxWidth, l.text.length * size * (st.upper ? 0.72 : 0.56) + st.spacing * l.text.length) + st.haloWidth * 2
    const h = cached?.h ?? size * 1.2 * (l.text.length * size * 0.56 > st.maxWidth ? 2 : 1) + st.haloWidth * 2
    // A forced label (a result's name) slides along to stay whole at the screen's edge.
    const slide = force ? Math.max(0, EDGE - (l.x - w / 2)) + Math.min(0, this.width - EDGE - (l.x + w / 2)) : 0
    const x = l.x + slide
    const x0 = x - w / 2
    const y0 = l.dy === undefined ? l.y - h / 2 : l.y + l.dy
    if (x0 > this.width || y0 > this.height || x0 + w < 0 || y0 + h < 0) return false
    if (!force && (x0 < EDGE || x0 + w > this.width - EDGE || y0 < EDGE || y0 + h > this.height - EDGE)) return false
    const pad = 2
    if (!force && !this.free(x0 + pad, y0 + pad, x0 + w - pad, y0 + h - pad)) return false
    if (!cached && this.budget <= 0) {
      this.starved = true
      return false
    }
    if (!cached) this.budget--
    const s = cached ?? this.sprite(l.text, l.style)
    this.placed.push(x0 + pad, y0 + pad, x0 + w - pad, y0 + h - pad)
    const ctx = this.ctx
    ctx.globalAlpha = l.alpha ?? 1
    ctx.drawImage(this.atlas, s.sx, s.sy, s.sw, s.sh, x - s.w / 2, l.dy === undefined ? l.y - s.h / 2 : y0, s.w, s.h)
    ctx.globalAlpha = 1
    return true
  }

  /** A result pin: a soft glow, a coloured disc and a white rim, with a shadow so it sits on the map. */
  marker(x: number, y: number, color: string, selected: boolean, t: number) {
    const ctx = this.ctx
    const r = selected ? 9 : 7
    const pulse = selected ? 1 + 0.25 * Math.sin(t / 260) : 1
    const glow = ctx.createRadialGradient(x, y, r * 0.5, x, y, r * 2.4 * pulse)
    glow.addColorStop(0, `${color}55`)
    glow.addColorStop(1, `${color}00`)
    ctx.fillStyle = glow
    ctx.beginPath()
    ctx.arc(x, y, r * 2.4 * pulse, 0, Math.PI * 2)
    ctx.fill()
    ctx.beginPath()
    ctx.arc(x, y + 1.5, r + 1.5, 0, Math.PI * 2)
    ctx.fillStyle = "rgba(4,8,16,0.45)"
    ctx.fill()
    ctx.beginPath()
    ctx.arc(x, y, r, 0, Math.PI * 2)
    ctx.fillStyle = color
    ctx.fill()
    ctx.lineWidth = 2.25
    ctx.strokeStyle = "#ffffff"
    ctx.stroke()
    this.reserve(x, y, r + 2)
  }

  /** The player: a blue dot with a breathing halo. */
  me(x: number, y: number, t: number) {
    const ctx = this.ctx
    const k = (t % 2000) / 2000
    ctx.beginPath()
    ctx.arc(x, y, 8 + 22 * k, 0, Math.PI * 2)
    ctx.fillStyle = `rgba(56,189,248,${0.35 * (1 - k)})`
    ctx.fill()
    ctx.beginPath()
    ctx.arc(x, y, 7.5, 0, Math.PI * 2)
    ctx.fillStyle = "#38bdf8"
    ctx.fill()
    ctx.lineWidth = 2.5
    ctx.strokeStyle = "#ffffff"
    ctx.stroke()
    this.reserve(x, y, 10)
  }

  /** A ring around the hovered or opened place. */
  ring(x: number, y: number, r: number, color: string) {
    const ctx = this.ctx
    ctx.beginPath()
    ctx.arc(x, y, r, 0, Math.PI * 2)
    ctx.lineWidth = 2
    ctx.strokeStyle = color
    ctx.stroke()
  }
}
