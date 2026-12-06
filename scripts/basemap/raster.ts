/**
 * Plain-TS pixel work: mosaic decoding, colour classification, morphology,
 * connected components and a tiny PNG encoder for previews.
 *
 * (sharp deadlocks the event loop under Bun 1.4.x, so JPEG decoding uses the
 * pure-JS `jpeg-js` and PNG encoding uses Bun's zlib + crc32.)
 */
import jpeg from "jpeg-js"
import type { TileRef } from "./tiles.ts"

export const TILE = 256
export const WORLD_HALF = 16384

/** A square raster covering the full 32,768 m grid, row 0 at the north edge. */
export interface Grid {
  readonly size: number
  readonly metresPerPixel: number
}

export const gridFor = (z: number): Grid => ({ size: TILE * 4 * 2 ** z, metresPerPixel: 32 / 2 ** z })

/** World metres of a (fractional) pixel coordinate; pixel edges are integers. */
export const pixelToWorld = (grid: Grid, px: number, py: number): [number, number] => [
  -WORLD_HALF + px * grid.metresPerPixel,
  WORLD_HALF - py * grid.metresPerPixel
]

export const worldToPixel = (grid: Grid, x: number, y: number): [number, number] => [
  (x + WORLD_HALF) / grid.metresPerPixel,
  (WORLD_HALF - y) / grid.metresPerPixel
]

export const Cls = { water: 0, urban: 1, vegetation: 2, sand: 3, other: 4, wetland: 5 } as const

/**
 * Classifies one RGB pixel of the gtadb day map.
 * Water is strongly saturated blue/cyan; urban is a pale, slightly blue grey;
 * vegetation is green; sand is pale yellow-tan; everything else (roads, labels,
 * rock, unknown) is "other" land.
 */
export const classify = (r: number, g: number, b: number): number => {
  const max = Math.max(r, g, b)
  const min = Math.min(r, g, b)
  if (b - r >= 56 && b >= g - 8) return Cls.water
  if (g - r >= 20 && g > b + 4) return Cls.vegetation
  if (r - b >= 24 && g - b >= 16 && max > 150) return Cls.sand
  if (max - min < 32 && max >= 140) return Cls.urban
  if (g - r >= 20) return Cls.vegetation
  return Cls.other
}

/** Decodes every tile into a class raster (missing tiles are open sea → water). */
export const decodeClasses = async (grid: Grid, tiles: ReadonlyArray<TileRef>): Promise<Uint8Array> => {
  const n = grid.size
  const classes = new Uint8Array(n * n) // 0 = water
  const lut = new Uint8Array(1 << 15) // 5-bit-per-channel colour → class
  for (let i = 0; i < lut.length; i++) {
    lut[i] = classify(((i >> 10) & 31) * 8 + 4, ((i >> 5) & 31) * 8 + 4, (i & 31) * 8 + 4)
  }
  for (const tile of tiles) {
    const bytes = await Bun.file(tile.file).bytes()
    const img = jpeg.decode(bytes, { useTArray: true, formatAsRGBA: false, maxResolutionInMP: 1, maxMemoryUsageInMB: 64 })
    if (img.width !== TILE || img.height !== TILE) throw new Error(`unexpected tile size ${tile.file}`)
    const data = img.data
    for (let y = 0; y < TILE; y++) {
      let o = ((tile.row * TILE + y) * n) + tile.col * TILE
      let i = y * TILE * 3
      for (let x = 0; x < TILE; x++, o++, i += 3) {
        classes[o] = lut[((data[i]! >> 3) << 10) | ((data[i + 1]! >> 3) << 5) | (data[i + 2]! >> 3)]!
      }
    }
  }
  return classes
}

/** Decodes tiles into an RGB mosaic downsampled by `factor` (nearest), for previews. */
export const decodeRgbPreview = async (grid: Grid, tiles: ReadonlyArray<TileRef>, factor: number) => {
  const s = grid.size / factor
  const rgb = new Uint8Array(s * s * 3)
  for (let i = 0; i < s * s; i++) rgb.set([47, 144, 176], i * 3)
  for (const tile of tiles) {
    const img = jpeg.decode(await Bun.file(tile.file).bytes(), { useTArray: true, formatAsRGBA: false })
    for (let y = 0; y < TILE; y += factor) {
      for (let x = 0; x < TILE; x += factor) {
        const o = (((tile.row * TILE + y) / factor) * s + (tile.col * TILE + x) / factor) * 3
        const i = (y * TILE + x) * 3
        rgb[o] = img.data[i]!
        rgb[o + 1] = img.data[i + 1]!
        rgb[o + 2] = img.data[i + 2]!
      }
    }
  }
  return { size: s, rgb }
}

/** A rectangular sub-raster of the full grid: pixel (x, y) is grid pixel (x0 + x, y0 + y). */
export interface Crop {
  readonly x0: number
  readonly y0: number
  readonly w: number
  readonly h: number
}

/** Bounding box (plus margin) of pixels where `pred` holds. */
export const cropTo = (classes: Uint8Array, n: number, pred: (c: number) => boolean, margin: number): Crop => {
  let minX = n, minY = n, maxX = -1, maxY = -1
  for (let y = 0; y < n; y++) {
    const row = y * n
    for (let x = 0; x < n; x++) {
      if (!pred(classes[row + x]!)) continue
      if (x < minX) minX = x
      if (x > maxX) maxX = x
      if (y < minY) minY = y
      if (y > maxY) maxY = y
    }
  }
  if (maxX < 0) throw new Error("no land pixels found")
  const x0 = Math.max(0, minX - margin)
  const y0 = Math.max(0, minY - margin)
  return { x0, y0, w: Math.min(n, maxX + margin + 1) - x0, h: Math.min(n, maxY + margin + 1) - y0 }
}

export const extract = (classes: Uint8Array, n: number, c: Crop): Uint8Array => {
  const out = new Uint8Array(c.w * c.h)
  for (let y = 0; y < c.h; y++) out.set(classes.subarray((c.y0 + y) * n + c.x0, (c.y0 + y) * n + c.x0 + c.w), y * c.w)
  return out
}

/**
 * Separable binary dilation/erosion with a (2r+1)² square. Outside the raster
 * counts as 0 for dilation and 1 for erosion (so edges do not erode inward).
 */
export const morph = (mask: Uint8Array, w: number, h: number, r: number, op: "dilate" | "erode"): Uint8Array => {
  if (r <= 0) return mask.slice()
  const want = op === "dilate" ? 1 : 2 * r + 1
  const oob = op === "dilate" ? 0 : 1
  const tmp = new Uint8Array(w * h)
  const out = new Uint8Array(w * h)
  const pass = (src: Uint8Array, dst: Uint8Array, lines: number, len: number, lineStride: number, step: number) => {
    for (let line = 0; line < lines; line++) {
      const base = line * lineStride
      let count = 0
      for (let k = -r; k < r; k++) count += k < 0 || k >= len ? oob : src[base + k * step]!
      for (let i = 0; i < len; i++) {
        const add = i + r
        count += add >= len ? oob : src[base + add * step]!
        dst[base + i * step] = count >= want ? 1 : 0
        const rem = i - r
        count -= rem < 0 ? oob : src[base + rem * step]!
      }
    }
  }
  pass(mask, tmp, h, w, w, 1)
  pass(tmp, out, w, h, 1, w)
  return out
}

export const closeMask = (m: Uint8Array, w: number, h: number, r: number) =>
  morph(morph(m, w, h, r, "dilate"), w, h, r, "erode")
export const openMask = (m: Uint8Array, w: number, h: number, r: number) =>
  morph(morph(m, w, h, r, "erode"), w, h, r, "dilate")

/**
 * Flips 4-connected components of `value` smaller than `minPixels` to the
 * opposite value (water components touching the raster edge are kept).
 * Mutates and returns `mask`.
 */
export const dropSmall = (mask: Uint8Array, w: number, h: number, value: 0 | 1, minPixels: number): Uint8Array => {
  const size = w * h
  const seen = new Uint8Array(size)
  const stack = new Int32Array(size)
  const comp = new Int32Array(minPixels)
  for (let start = 0; start < size; start++) {
    if (seen[start] || mask[start] !== value) continue
    let top = 0
    let count = 0
    let touchesEdge = false
    stack[top++] = start
    seen[start] = 1
    while (top > 0) {
      const p = stack[--top]!
      if (count < minPixels) comp[count] = p
      count++
      const x = p % w
      const y = (p - x) / w
      if (x === 0 || y === 0 || x === w - 1 || y === h - 1) touchesEdge = true
      if (x > 0 && !seen[p - 1] && mask[p - 1] === value) { seen[p - 1] = 1; stack[top++] = p - 1 }
      if (x < w - 1 && !seen[p + 1] && mask[p + 1] === value) { seen[p + 1] = 1; stack[top++] = p + 1 }
      if (y > 0 && !seen[p - w] && mask[p - w] === value) { seen[p - w] = 1; stack[top++] = p - w }
      if (y < h - 1 && !seen[p + w] && mask[p + w] === value) { seen[p + w] = 1; stack[top++] = p + w }
    }
    if (count < minPixels && !(value === 0 && touchesEdge)) {
      for (let k = 0; k < count; k++) mask[comp[k]!] = value === 1 ? 0 : 1
    }
  }
  return mask
}

/** Keeps only 4-connected components of `mask` that overlap `ref` anywhere. Mutates and returns `mask`. */
export const keepTouching = (mask: Uint8Array, w: number, h: number, ref: Uint8Array): Uint8Array => {
  const size = w * h
  const seen = new Uint8Array(size)
  const stack = new Int32Array(size)
  const comp: Array<number> = []
  for (let start = 0; start < size; start++) {
    if (seen[start] || !mask[start]) continue
    let top = 0
    let touches = false
    comp.length = 0
    stack[top++] = start
    seen[start] = 1
    while (top > 0) {
      const p = stack[--top]!
      comp.push(p)
      if (ref[p]) touches = true
      const x = p % w
      if (x > 0 && !seen[p - 1] && mask[p - 1]) { seen[p - 1] = 1; stack[top++] = p - 1 }
      if (x < w - 1 && !seen[p + 1] && mask[p + 1]) { seen[p + 1] = 1; stack[top++] = p + 1 }
      if (p >= w && !seen[p - w] && mask[p - w]) { seen[p - w] = 1; stack[top++] = p - w }
      if (p + w < size && !seen[p + w] && mask[p + w]) { seen[p + w] = 1; stack[top++] = p + w }
    }
    if (!touches) for (const p of comp) mask[p] = 0
  }
  return mask
}

/** Separable box blur of a binary mask into a float field in [0, 1]. */
export const blur = (mask: Uint8Array, w: number, h: number, r: number): Float32Array => {
  const tmp = new Float32Array(w * h)
  const out = new Float32Array(w * h)
  const win = 2 * r + 1
  const pass = (src: ArrayLike<number>, dst: Float32Array, lines: number, len: number, lineStride: number, step: number) => {
    for (let line = 0; line < lines; line++) {
      const base = line * lineStride
      let sum = 0
      for (let k = -r; k < r; k++) sum += k < 0 || k >= len ? 0 : src[base + k * step]!
      for (let i = 0; i < len; i++) {
        const add = i + r
        sum += add >= len ? 0 : src[base + add * step]!
        dst[base + i * step] = sum / win
        const rem = i - r
        sum -= rem < 0 ? 0 : src[base + rem * step]!
      }
    }
  }
  pass(mask, tmp, h, w, w, 1)
  pass(tmp, out, w, h, 1, w)
  return out
}

/** Encodes 8-bit RGB as PNG (filter 0, zlib) — preview use only. */
export const encodePng = (rgb: Uint8Array, width: number, height: number): Uint8Array => {
  const raw = new Uint8Array((width * 3 + 1) * height)
  for (let y = 0; y < height; y++) raw.set(rgb.subarray(y * width * 3, (y + 1) * width * 3), y * (width * 3 + 1) + 1)
  const chunk = (type: string, data: Uint8Array) => {
    const out = new Uint8Array(12 + data.length)
    const view = new DataView(out.buffer)
    view.setUint32(0, data.length)
    out.set(new TextEncoder().encode(type), 4)
    out.set(data, 8)
    view.setUint32(8 + data.length, Bun.hash.crc32(out.subarray(4, 8 + data.length)))
    return out
  }
  const ihdr = new Uint8Array(13)
  const iv = new DataView(ihdr.buffer)
  iv.setUint32(0, width)
  iv.setUint32(4, height)
  ihdr.set([8, 2, 0, 0, 0], 8)
  const zdata = new Uint8Array(Bun.deflateSync(raw, { level: 6 }))
  // Bun.deflateSync emits raw deflate; wrap it as a zlib stream.
  const zlib = new Uint8Array(zdata.length + 6)
  zlib.set([0x78, 0x9c], 0)
  zlib.set(zdata, 2)
  new DataView(zlib.buffer).setUint32(zdata.length + 2, adler32(raw))
  const parts = [new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", ihdr), chunk("IDAT", zlib), chunk("IEND", new Uint8Array())]
  const total = parts.reduce((s, p) => s + p.length, 0)
  const png = new Uint8Array(total)
  let off = 0
  for (const p of parts) { png.set(p, off); off += p.length }
  return png
}

const adler32 = (data: Uint8Array) => {
  let a = 1
  let b = 0
  for (let i = 0; i < data.length; i++) {
    a = (a + data[i]!) % 65521
    b = (b + a) % 65521
  }
  return ((b << 16) | a) >>> 0
}
