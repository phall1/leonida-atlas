/** Tiny software rasteriser for a visual QA preview of the generated vectors. */

type Pos = ReadonlyArray<number>
type Rgb = readonly [number, number, number]

export interface Canvas {
  readonly w: number
  readonly h: number
  readonly rgb: Uint8Array
  /** lng/lat → canvas pixel. */
  readonly project: (p: Pos) => [number, number]
}

export const makeCanvas = (w: number, h: number, project: Canvas["project"], bg: Rgb): Canvas => {
  const rgb = new Uint8Array(w * h * 3)
  for (let i = 0; i < w * h; i++) rgb.set(bg, i * 3)
  return { w, h, rgb, project }
}

const put = (c: Canvas, x: number, y: number, col: Rgb, alpha = 1) => {
  if (x < 0 || y < 0 || x >= c.w || y >= c.h) return
  const i = (y * c.w + x) * 3
  for (let k = 0; k < 3; k++) c.rgb[i + k] = Math.round(c.rgb[i + k]! * (1 - alpha) + col[k]! * alpha)
}

/** Even-odd scanline fill of one polygon (array of rings). */
export const fillPolygon = (c: Canvas, rings: ReadonlyArray<ReadonlyArray<Pos>>, col: Rgb, alpha = 1) => {
  const pts = rings.map((r) => r.map(c.project))
  let minY = Infinity, maxY = -Infinity
  for (const r of pts) for (const [, y] of r) { minY = Math.min(minY, y); maxY = Math.max(maxY, y) }
  const xs: Array<number> = []
  for (let y = Math.max(0, Math.floor(minY)); y <= Math.min(c.h - 1, Math.ceil(maxY)); y++) {
    const sy = y + 0.5
    xs.length = 0
    for (const r of pts) {
      for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
        const [xi, yi] = r[i]!
        const [xj, yj] = r[j]!
        if ((yi > sy) !== (yj > sy)) xs.push(xi + ((sy - yi) * (xj - xi)) / (yj - yi))
      }
    }
    xs.sort((a, b) => a - b)
    for (let k = 0; k + 1 < xs.length; k += 2) {
      for (let x = Math.max(0, Math.round(xs[k]!)); x < Math.min(c.w, Math.round(xs[k + 1]!)); x++) put(c, x, y, col, alpha)
    }
  }
}

export const strokeLine = (c: Canvas, line: ReadonlyArray<Pos>, col: Rgb, alpha = 1) => {
  for (let i = 1; i < line.length; i++) {
    const [x0, y0] = c.project(line[i - 1]!)
    const [x1, y1] = c.project(line[i]!)
    const steps = Math.max(1, Math.ceil(Math.hypot(x1 - x0, y1 - y0)))
    for (let s = 0; s <= steps; s++) {
      put(c, Math.round(x0 + ((x1 - x0) * s) / steps), Math.round(y0 + ((y1 - y0) * s) / steps), col, alpha)
    }
  }
}

export const dot = (c: Canvas, p: Pos, col: Rgb, r = 3) => {
  const [cx, cy] = c.project(p)
  for (let dy = -r; dy <= r; dy++) for (let dx = -r; dx <= r; dx++) put(c, Math.round(cx) + dx, Math.round(cy) + dy, col)
}
