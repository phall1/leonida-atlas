/**
 * The camera: a point on the ground (metres from the world origin, x east,
 * y north), a zoom (MapLibre-compatible, so zoom 12 here is zoom 12 there),
 * a pitch from straight down (0) to a low angle over the horizon, and a
 * bearing (radians clockwise from north: the compass direction at the top).
 */
export type Padding = { readonly top: number; readonly right: number; readonly bottom: number; readonly left: number }
export type View = { x: number; y: number; zoom: number; pitch: number; bearing: number }

/** Pixels per metre at zoom 0: 512 px per 360 degrees of 111,319.49 m. */
const K = 512 / (360 * 111_319.490_793)
export const FOV = 0.6435011087932844 // MapLibre's 36.87 degrees
export const MIN_ZOOM = 9
export const MAX_ZOOM = 19.5
export const MAX_PITCH = 1.1 // ~63 degrees

/** An angle in (-π, π]. */
export const wrapAngle = (a: number) => {
  const t = (a + Math.PI) % (2 * Math.PI)
  return (t <= 0 ? t + 2 * Math.PI : t) - Math.PI
}

export const scaleAt = (zoom: number) => 2 ** zoom * K
export const zoomFor = (scale: number) => Math.log2(scale / K)

const mul = (a: Float32Array, b: Float32Array) => {
  const o = new Float32Array(16)
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) {
    o[c * 4 + r] = a[r]! * b[c * 4]! + a[4 + r]! * b[c * 4 + 1]! + a[8 + r]! * b[c * 4 + 2]! + a[12 + r]! * b[c * 4 + 3]!
  }
  return o
}

const invert = (m: Float32Array) => {
  const o = new Float32Array(16)
  const [a00, a01, a02, a03, a10, a11, a12, a13, a20, a21, a22, a23, a30, a31, a32, a33] = m as unknown as Array<number>
  const b00 = a00! * a11! - a01! * a10!, b01 = a00! * a12! - a02! * a10!, b02 = a00! * a13! - a03! * a10!
  const b03 = a01! * a12! - a02! * a11!, b04 = a01! * a13! - a03! * a11!, b05 = a02! * a13! - a03! * a12!
  const b06 = a20! * a31! - a21! * a30!, b07 = a20! * a32! - a22! * a30!, b08 = a20! * a33! - a23! * a30!
  const b09 = a21! * a32! - a22! * a31!, b10 = a21! * a33! - a23! * a31!, b11 = a22! * a33! - a23! * a32!
  const det = 1 / (b00 * b11 - b01 * b10 + b02 * b09 + b03 * b08 - b04 * b07 + b05 * b06)
  o[0] = (a11! * b11 - a12! * b10 + a13! * b09) * det
  o[1] = (a02! * b10 - a01! * b11 - a03! * b09) * det
  o[2] = (a31! * b05 - a32! * b04 + a33! * b03) * det
  o[3] = (a22! * b04 - a21! * b05 - a23! * b03) * det
  o[4] = (a12! * b08 - a10! * b11 - a13! * b07) * det
  o[5] = (a00! * b11 - a02! * b08 + a03! * b07) * det
  o[6] = (a32! * b02 - a30! * b05 - a33! * b01) * det
  o[7] = (a20! * b05 - a22! * b02 + a23! * b01) * det
  o[8] = (a10! * b10 - a11! * b08 + a13! * b06) * det
  o[9] = (a01! * b08 - a00! * b10 - a03! * b06) * det
  o[10] = (a30! * b04 - a31! * b02 + a33! * b00) * det
  o[11] = (a21! * b02 - a20! * b04 - a23! * b00) * det
  o[12] = (a11! * b07 - a10! * b09 - a12! * b06) * det
  o[13] = (a00! * b09 - a01! * b07 + a02! * b06) * det
  o[14] = (a31! * b01 - a30! * b03 - a32! * b00) * det
  o[15] = (a20! * b03 - a21! * b01 + a22! * b00) * det
  return o
}

export class Camera {
  x = 0
  y = 0
  zoom = 11
  pitch = 0
  bearing = 0
  /** Viewport in CSS pixels. */
  width = 1
  height = 1
  /** Clip-from-world (metres, heights already scaled), and its inverse. */
  matrix = new Float32Array(16)
  inverse = new Float32Array(16)
  /** Ground metres per CSS pixel at the centre; distance to the centre in pixels. */
  scale = 1
  distance = 1

  update() {
    const { width: w, height: h, pitch } = this
    this.scale = scaleAt(this.zoom)
    this.distance = (0.5 * h) / Math.tan(FOV / 2)
    const d = this.distance
    const near = d * 0.04
    const far = d * Math.min(60, Math.cos(pitch) / Math.cos(Math.min(pitch + FOV / 2 + 0.02, 1.5)) + 1.2)
    const f = 1 / Math.tan(FOV / 2)
    const proj = new Float32Array([f / (w / h), 0, 0, 0, 0, f, 0, 0, 0, 0, (far + near) / (near - far), -1, 0, 0, (2 * far * near) / (near - far), 0])
    const c = Math.cos(-pitch), s = Math.sin(-pitch), k = this.scale
    const cb = Math.cos(this.bearing), sb = Math.sin(this.bearing)
    const { x, y } = this
    // view = T(0, 0, -d) * Rx(-pitch) * Rz(bearing) * S(k) * T(-x, -y, 0)
    const view = new Float32Array([
      k * cb, c * k * sb, s * k * sb, 0,
      -k * sb, c * k * cb, s * k * cb, 0,
      0, -k * s, k * c, 0,
      -k * (cb * x - sb * y), -c * k * (sb * x + cb * y), -s * k * (sb * x + cb * y) - d, 1
    ])
    this.matrix = mul(proj, view)
    this.inverse = invert(this.matrix)
  }

  /** A world point (metres, height in metres as drawn) to CSS pixels; null when behind the camera. */
  project(x: number, y: number, z = 0): [number, number] | null {
    const m = this.matrix
    const cw = m[3]! * x + m[7]! * y + m[11]! * z + m[15]!
    if (cw < 1e-3) return null
    const cx = (m[0]! * x + m[4]! * y + m[8]! * z + m[12]!) / cw
    const cy = (m[1]! * x + m[5]! * y + m[9]! * z + m[13]!) / cw
    return [(cx + 1) * 0.5 * this.width, (1 - cy) * 0.5 * this.height]
  }

  /** The ground point (z = 0) under CSS pixel (sx, sy). */
  unproject(sx: number, sy: number): [number, number] {
    const nx = (sx / this.width) * 2 - 1
    const ny = 1 - (sy / this.height) * 2
    const m = this.inverse
    const at = (nz: number) => {
      const w = m[3]! * nx + m[7]! * ny + m[11]! * nz + m[15]!
      return [(m[0]! * nx + m[4]! * ny + m[8]! * nz + m[12]!) / w, (m[1]! * nx + m[5]! * ny + m[9]! * nz + m[13]!) / w, (m[2]! * nx + m[6]! * ny + m[10]! * nz + m[14]!) / w] as const
    }
    const a = at(-1)
    const b = at(1)
    const t = Math.abs(b[2] - a[2]) < 1e-9 ? 0 : a[2] / (a[2] - b[2])
    const tt = Math.max(0, Math.min(t, 1))
    return [a[0] + (b[0] - a[0]) * tt, a[1] + (b[1] - a[1]) * tt]
  }

  /** The ground rectangle the view can see (a bounding box of the frustum's footprint). */
  footprint(margin = 0): { minX: number; minY: number; maxX: number; maxY: number } {
    const pts = [this.unproject(-margin, -margin), this.unproject(this.width + margin, -margin), this.unproject(-margin, this.height + margin), this.unproject(this.width + margin, this.height + margin)]
    return {
      minX: Math.min(...pts.map((p) => p[0])),
      minY: Math.min(...pts.map((p) => p[1])),
      maxX: Math.max(...pts.map((p) => p[0])),
      maxY: Math.max(...pts.map((p) => p[1]))
    }
  }

  /** The view that fits a box inside the padded viewport, straight down, at the current bearing. */
  fit(box: { minX: number; minY: number; maxX: number; maxY: number }, padding: Padding, maxZoom = MAX_ZOOM): View {
    const w = Math.max(40, this.width - padding.left - padding.right)
    const h = Math.max(40, this.height - padding.top - padding.bottom)
    const bw = Math.max(1, box.maxX - box.minX), bh = Math.max(1, box.maxY - box.minY)
    const cb = Math.abs(Math.cos(this.bearing)), sb = Math.abs(Math.sin(this.bearing))
    const scale = Math.min(w / (cb * bw + sb * bh), h / (sb * bw + cb * bh))
    const zoom = Math.max(MIN_ZOOM, Math.min(maxZoom, zoomFor(scale)))
    return this.centred((box.minX + box.maxX) / 2, (box.minY + box.maxY) / 2, zoom, padding, 0)
  }

  /** The view that puts a ground point at the centre of the padded viewport. */
  centred(x: number, y: number, zoom: number, padding: Padding, pitch = this.pitch, bearing = this.bearing): View {
    const k = scaleAt(zoom)
    // Screen right and screen up, in metres, turned into the world by the bearing.
    const right = -(padding.left - padding.right) / 2 / k
    const up = (padding.top - padding.bottom) / 2 / k / Math.max(0.35, Math.cos(pitch))
    const cb = Math.cos(bearing), sb = Math.sin(bearing)
    return { x: x + right * cb + up * sb, y: y - right * sb + up * cb, zoom, pitch, bearing }
  }

  get view(): View {
    return { x: this.x, y: this.y, zoom: this.zoom, pitch: this.pitch, bearing: this.bearing }
  }

  set(view: Partial<View>) {
    if (view.x !== undefined) this.x = view.x
    if (view.y !== undefined) this.y = view.y
    if (view.zoom !== undefined) this.zoom = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, view.zoom))
    if (view.pitch !== undefined) this.pitch = Math.max(0, Math.min(MAX_PITCH, view.pitch))
    if (view.bearing !== undefined) this.bearing = wrapAngle(view.bearing)
  }
}
