/**
 * Text and HUD marks over the map, on a 2D canvas: area names, place names,
 * results, the player and the selection. Each label is rasterised once (with
 * its halo) and then only blitted, so a frame costs a few hundred drawImage
 * calls at most. Labels are placed in priority order and skipped when they
 * would overlap one already placed; a label fades in when it finds room and
 * fades out when it loses it, so nothing pops. Colours and faces come from
 * the theme's map style; `setStyle` switches them and redraws every label.
 */
import { withAlpha } from "../../theme/color.ts"
import type { Style } from "./gl.ts"

export type Label = {
  readonly text: string
  readonly x: number
  readonly y: number
  readonly style: LabelStyle
  /** Offset of the text's top from the anchor, in CSS pixels (below a blip). */
  readonly dy?: number
  readonly alpha?: number
  /** What the label names (a place, a region): its fade follows it, not its text, which others may share. */
  readonly id?: string
}

export type LabelStyle = "city" | "area" | "minor" | "place" | "result"

type TextStyle = { font: string; color: string; halo: string; haloWidth: number; upper: boolean; spacing: number; maxWidth: number }

/**
 * Map type in sentence case, the way a good road atlas sets it: weight and
 * size carry the hierarchy, not tracking. The faces are the theme's (the
 * app's, when the page has them; the system's otherwise, as in an embed
 * without the fonts), and so are the colours and halos.
 */
const textStyles = (style: Style): Record<LabelStyle, TextStyle> => {
  const { text, display } = style.fonts
  const l = style.labels
  return {
    city: { font: `800 19px ${display}`, ...l.city, haloWidth: 3.5, upper: false, spacing: 0.3, maxWidth: 220 },
    area: { font: `600 12.5px ${text}`, ...l.area, haloWidth: 3, upper: false, spacing: 0.1, maxWidth: 150 },
    minor: { font: `500 11px ${text}`, ...l.minor, haloWidth: 2.6, upper: false, spacing: 0.1, maxWidth: 130 },
    place: { font: `600 11.5px ${text}`, ...l.place, haloWidth: 3, upper: false, spacing: 0, maxWidth: 150 },
    result: { font: `700 12.5px ${text}`, ...l.result, haloWidth: 3.5, upper: false, spacing: 0, maxWidth: 170 }
  }
}

/** Labels keep this far from the screen's edges; a name that would be cut off is not drawn. */
const EDGE = 4

/** Fade times, ms. */
const FADE_IN = 160
const FADE_OUT = 120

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
  /** Screen boxes the page draws over the map (buttons); labels never sit under them. */
  private blocked: Array<number> = []
  /** Each label's opacity (by style and text) and the frame it was last asked for. */
  private readonly fades = new Map<string, { a: number; frame: number }>()
  private frameNo = 0
  private dt = 16
  private last = 0
  /** Whether a fade or pulse is under way: the engine keeps drawing until it ends. */
  animating = false
  /** New labels rasterised per frame; the rest come next frame, so a pan never stalls on text. */
  private budget = 0
  starved = false
  private readonly atlas: HTMLCanvasElement
  private readonly atlasCtx: CanvasRenderingContext2D
  private shelfX = 0
  private shelfY = 0
  private shelfH = 0
  private styles: Record<LabelStyle, TextStyle>

  constructor(parent: HTMLElement, private style: Style, private readonly redraw: () => void = () => {}) {
    this.styles = textStyles(style)
    this.canvas = document.createElement("canvas")
    this.canvas.className = "atlas-overlay"
    parent.appendChild(this.canvas)
    this.ctx = this.canvas.getContext("2d")!
    this.atlas = document.createElement("canvas")
    this.atlas.width = ATLAS
    this.atlas.height = ATLAS
    this.atlasCtx = this.atlas.getContext("2d")!
    // A face that arrives after the first labels: draw them again in it.
    document.fonts?.addEventListener("loadingdone", this.fontsLoaded)
  }

  /** Forgets every rasterised label (they are drawn again as they are next shown). */
  private flush() {
    this.sprites.clear()
    this.atlasCtx.clearRect(0, 0, ATLAS, ATLAS)
    this.shelfX = 0
    this.shelfY = 0
    this.shelfH = 0
  }

  private readonly fontsLoaded = () => {
    this.flush()
    this.redraw()
  }

  /** A new theme: every label is rasterised again in its colours. */
  setStyle(style: Style) {
    this.style = style
    this.styles = textStyles(style)
    this.flush()
    this.redraw()
  }

  destroy() {
    document.fonts?.removeEventListener("loadingdone", this.fontsLoaded)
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
    const s = this.styles[style]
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
    if (this.shelfY + ph > ATLAS) this.flush()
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

  begin(t: number) {
    const ctx = this.ctx
    ctx.setTransform(1, 0, 0, 1, 0, 0)
    ctx.clearRect(0, 0, this.canvas.width, this.canvas.height)
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0)
    this.placed = this.blocked.slice()
    this.budget = 24
    this.starved = false
    this.animating = false
    this.dt = this.last ? Math.max(0, Math.min(50, t - this.last)) : 16
    this.last = t
    this.frameNo++
  }

  /** Forgets labels nobody asked for this frame (off screen, or past their zoom). */
  end() {
    for (const [key, f] of this.fades) if (f.frame !== this.frameNo) this.fades.delete(key)
  }

  private fade(key: string, shown: boolean) {
    let f = this.fades.get(key)
    if (!f) {
      if (!shown) return 0
      f = { a: 0, frame: 0 }
      this.fades.set(key, f)
    }
    if (f.frame === this.frameNo) return f.a
    f.frame = this.frameNo
    f.a = shown ? Math.min(1, f.a + this.dt / FADE_IN) : Math.max(0, f.a - this.dt / FADE_OUT)
    if (f.a > 0 && f.a < 1) this.animating = true
    return f.a
  }

  /** Keeps labels out of these boxes (CSS pixels, relative to the map), e.g. the floating buttons. */
  block(boxes: ReadonlyArray<{ readonly left: number; readonly top: number; readonly right: number; readonly bottom: number }>) {
    const next = boxes.flatMap((b) => [b.left - 4, b.top - 4, b.right + 4, b.bottom + 4])
    if (next.length === this.blocked.length && next.every((v, i) => v === this.blocked[i])) return
    this.blocked = next
    this.redraw()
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

  /** Places a label unless it collides; returns whether it was placed. A label that lost its room fades out where it is. */
  label(l: Label, force = false): boolean {
    // Collide on the cached sprite's box, or an estimate: rasterising a label
    // that then doesn't fit would cost more than drawing it.
    const cached = this.sprites.get(`${l.style}|${l.text}`)
    const key = l.id ?? `${l.style}|${l.text}`
    const st = this.styles[l.style]
    const size = Number.parseFloat(st.font.split(" ")[1]!)
    const w = cached?.w ?? Math.min(st.maxWidth, l.text.length * size * (st.upper ? 0.72 : 0.56) + st.spacing * l.text.length) + st.haloWidth * 2
    const h = cached?.h ?? size * 1.2 * (l.text.length * size * 0.56 > st.maxWidth ? 2 : 1) + st.haloWidth * 2
    // A forced label (a result's name) slides along to stay whole at the screen's edge.
    const slide = force ? Math.max(0, EDGE - (l.x - w / 2)) + Math.min(0, this.width - EDGE - (l.x + w / 2)) : 0
    const x = l.x + slide
    const x0 = x - w / 2
    const y0 = l.dy === undefined ? l.y - h / 2 : l.y + l.dy
    if (x0 > this.width || y0 > this.height || x0 + w < 0 || y0 + h < 0) return false
    const pad = 2
    const room = force || (x0 >= EDGE && x0 + w <= this.width - EDGE && y0 >= EDGE && y0 + h <= this.height - EDGE && this.free(x0 + pad, y0 + pad, x0 + w - pad, y0 + h - pad))
    if (!room) {
      const a = cached ? this.fade(key, false) : 0
      if (a > 0) this.blit(cached!, x, l.dy === undefined ? l.y - cached!.h / 2 : y0, (l.alpha ?? 1) * a)
      return false
    }
    if (!cached && this.budget <= 0) {
      this.starved = true
      return false
    }
    if (!cached) this.budget--
    const s = cached ?? this.sprite(l.text, l.style)
    this.placed.push(x0 + pad, y0 + pad, x0 + w - pad, y0 + h - pad)
    this.blit(s, x, l.dy === undefined ? l.y - s.h / 2 : y0, (l.alpha ?? 1) * this.fade(key, true))
    return true
  }

  private blit(s: Sprite, x: number, y: number, alpha: number) {
    if (alpha <= 0.004) return
    const ctx = this.ctx
    ctx.globalAlpha = alpha
    ctx.drawImage(this.atlas, s.sx, s.sy, s.sw, s.sh, x - s.w / 2, y, s.w, s.h)
    ctx.globalAlpha = 1
  }

  /** A result pin: a solid disc with a dark rim and a small shadow so it sits on the map. No glow. */
  marker(x: number, y: number, color: string, selected: boolean, _t: number, alpha = 1, scale = 1) {
    if (alpha <= 0.01) return
    const ctx = this.ctx
    ctx.globalAlpha = alpha
    const r = (selected ? 8 : 6.5) * scale
    ctx.beginPath()
    ctx.arc(x, y + 1.5, r + 1.5, 0, Math.PI * 2)
    ctx.fillStyle = withAlpha(this.style.places.shadow, 0.45)
    ctx.fill()
    ctx.beginPath()
    ctx.arc(x, y, r, 0, Math.PI * 2)
    ctx.fillStyle = color
    ctx.fill()
    ctx.lineWidth = 2
    ctx.strokeStyle = this.style.places.rim
    ctx.stroke()
    ctx.globalAlpha = 1
    if (alpha > 0.5) this.reserve(x, y, r + 2)
  }

  /** Results too close to tell apart at this zoom, as one disc with their count. */
  cluster(x: number, y: number, count: number, color: string, alpha: number) {
    if (alpha <= 0.01) return
    const ctx = this.ctx
    const r = Math.min(17, 10.5 + Math.log2(count) * 1.6) * (0.7 + 0.3 * alpha)
    ctx.globalAlpha = alpha
    ctx.beginPath()
    ctx.arc(x, y + 1.5, r + 1.5, 0, Math.PI * 2)
    ctx.fillStyle = withAlpha(this.style.places.shadow, 0.5)
    ctx.fill()
    ctx.beginPath()
    ctx.arc(x, y, r, 0, Math.PI * 2)
    ctx.fillStyle = color
    ctx.fill()
    ctx.lineWidth = 2
    ctx.strokeStyle = this.style.places.rim
    ctx.stroke()
    ctx.font = `700 ${count > 99 ? 10.5 : 12}px ${this.style.fonts.text}`
    ctx.textAlign = "center"
    ctx.textBaseline = "middle"
    ctx.fillStyle = this.style.onSignal
    ctx.fillText(String(count), x, y + 0.5)
    ctx.globalAlpha = 1
    this.reserve(x, y, r + 2)
  }

  /** The opened place's ring, sending out a few soft pulses after it opens (`age` ms ago). */
  selection(x: number, y: number, age: number) {
    const ctx = this.ctx
    const PERIOD = 1100
    if (age < PERIOD * 3) {
      const k = (age % PERIOD) / PERIOD
      const e = 1 - (1 - k) ** 3
      ctx.beginPath()
      ctx.arc(x, y, 16 + 22 * e, 0, Math.PI * 2)
      ctx.lineWidth = 2.5 * (1 - k) + 0.5
      ctx.strokeStyle = withAlpha(this.style.places.selection, 0.55 * (1 - k))
      ctx.stroke()
      this.animating = true
    }
    // The ring settles in with a small overshoot.
    const s = age < 260 ? 0.6 + 0.4 * Math.sin((age / 260) * Math.PI * 0.62) / Math.sin(Math.PI * 0.62) : 1
    if (age < 260) this.animating = true
    this.ring(x, y, 16 * s, this.style.places.selection)
  }

  /** The player ("you"): a dot in the signal colour with a rim and a breathing halo. */
  me(x: number, y: number, t: number) {
    const ctx = this.ctx
    const k = (t % 2000) / 2000
    ctx.beginPath()
    ctx.arc(x, y, 8 + 22 * k, 0, Math.PI * 2)
    ctx.fillStyle = withAlpha(this.style.signal, 0.3 * (1 - k))
    ctx.fill()
    ctx.beginPath()
    ctx.arc(x, y, 7.5, 0, Math.PI * 2)
    ctx.fillStyle = this.style.signal
    ctx.fill()
    ctx.lineWidth = 2.5
    ctx.strokeStyle = this.style.places.selection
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
