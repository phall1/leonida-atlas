/**
 * Touch physics, as small pure functions: the same model UIKit uses, so a
 * fling, a rubber band and a settle feel like the rest of the phone.
 *
 * Units are pixels (or any length) and milliseconds throughout.
 */

/** UIScrollView.DecelerationRate.normal: velocity keeps this fraction of itself every millisecond. */
export const DECELERATION = 0.998
/** UIScrollView.DecelerationRate.fast. */
export const DECELERATION_FAST = 0.99

/** Velocity after `t` ms of exponential decay. */
export const decayVelocity = (v0: number, t: number, rate = DECELERATION) => v0 * rate ** t

/** Distance travelled after `t` ms of decay from velocity `v0` (length per ms). */
export const decayOffset = (v0: number, t: number, rate = DECELERATION) => (v0 * (rate ** t - 1)) / Math.log(rate)

/**
 * Where a fling ends if nothing stops it: UIKit's projection,
 * `v * rate / (1 - rate)` with v in length per ms.
 */
export const project = (v0: number, rate = DECELERATION) => (v0 * rate) / (1 - rate)

/** How long (ms) a decay runs until its speed falls below `stop` (length per ms). */
export const decayDuration = (v0: number, stop = 0.01, rate = DECELERATION) =>
  Math.abs(v0) <= stop ? 0 : Math.log(stop / Math.abs(v0)) / Math.log(rate)

/**
 * UIScrollView's rubber band: past an edge, `overshoot` of finger travel moves
 * the content less and less, never more than `dimension`.
 */
export const rubberBand = (overshoot: number, dimension: number, c = 0.55) => {
  if (dimension <= 0) return 0
  const x = Math.abs(overshoot)
  return Math.sign(overshoot) * (1 - 1 / ((x * c) / dimension + 1)) * dimension
}

/** `value` held inside [min, max] by a rubber band instead of a hard stop. */
export const rubberClamp = (value: number, min: number, max: number, dimension: number, c = 0.55) =>
  value < min ? min + rubberBand(value - min, dimension, c) : value > max ? max + rubberBand(value - max, dimension, c) : value

/** The inverse of `rubberBand`: how much finger travel shows as `shown` overshoot. */
export const rubberBandInverse = (shown: number, dimension: number, c = 0.55) => {
  const y = Math.min(Math.abs(shown), dimension * 0.999)
  return Math.sign(shown) * ((dimension / c) * (1 / (1 - y / dimension) - 1))
}

/**
 * A damped spring the way SwiftUI describes one: `response` (ms, the period
 * of the undamped oscillation) and `damping` (the damping ratio; 1 is
 * critical, below 1 overshoots a little). Solved in closed form, so a frame
 * at 60 or 120 Hz lands on the same curve.
 */
export type Spring = { readonly response: number; readonly damping: number }

/** The default settle: quick, with the slightest overshoot. */
export const SPRING: Spring = { response: 420, damping: 0.86 }
/** A snappier one for small things (a card returning, a north snap). */
export const SPRING_SNAPPY: Spring = { response: 300, damping: 0.9 }

/**
 * Displacement from the target and velocity after `t` ms, starting at
 * displacement `x0` with velocity `v0` (per ms).
 */
export const springAt = (spring: Spring, x0: number, v0: number, t: number): [number, number] => {
  const w0 = (2 * Math.PI) / Math.max(1, spring.response)
  const z = Math.max(0, spring.damping)
  if (z < 1) {
    const wd = w0 * Math.sqrt(1 - z * z)
    const e = Math.exp(-z * w0 * t)
    const a = x0
    const b = (v0 + z * w0 * x0) / wd
    const c = Math.cos(wd * t)
    const s = Math.sin(wd * t)
    const x = e * (a * c + b * s)
    const v = e * ((-z * w0) * (a * c + b * s) + (-a * wd * s + b * wd * c))
    return [x, v]
  }
  if (z === 1) {
    const e = Math.exp(-w0 * t)
    const b = v0 + w0 * x0
    return [e * (x0 + b * t), e * (b - w0 * (x0 + b * t))]
  }
  const r = Math.sqrt(z * z - 1)
  const r1 = w0 * (-z + r)
  const r2 = w0 * (-z - r)
  const c2 = (v0 - r1 * x0) / (r2 - r1)
  const c1 = x0 - c2
  return [c1 * Math.exp(r1 * t) + c2 * Math.exp(r2 * t), c1 * r1 * Math.exp(r1 * t) + c2 * r2 * Math.exp(r2 * t)]
}

/** Whether a spring is close enough to rest to stop animating. */
export const springSettled = (x: number, v: number, epsilon = 0.25) => Math.abs(x) < epsilon && Math.abs(v) < epsilon / 16

/**
 * The detent a release lands on: the one nearest to where the release would
 * coast to (UIKit projection), so a flick carries and a slow drop stays.
 */
export const nearestDetent = (position: number, velocity: number, detents: ReadonlyArray<number>, rate = DECELERATION) => {
  const target = position + project(velocity, rate)
  let best = detents[0] ?? position
  for (const d of detents) if (Math.abs(d - target) < Math.abs(best - target)) best = d
  return best
}

/**
 * Release velocity from recent samples: a least-squares slope over the last
 * `window` ms, which ignores the jitter of one late event. Returns per ms.
 */
export class VelocityTracker {
  private t: Array<number> = []
  private v: Array<number> = []
  constructor(readonly window = 100) {}
  reset() {
    this.t.length = 0
    this.v.length = 0
  }
  add(time: number, value: number) {
    this.t.push(time)
    this.v.push(value)
    while (this.t.length > 2 && time - this.t[0]! > this.window) {
      this.t.shift()
      this.v.shift()
    }
  }
  /** Per ms; 0 when the finger stopped (`now` well after the last sample) or there is too little to go on. */
  velocity(now = this.t[this.t.length - 1] ?? 0) {
    const n = this.t.length
    if (n < 2 || now - this.t[n - 1]! > 60) return 0
    let st = 0, sv = 0
    for (let i = 0; i < n; i++) {
      st += this.t[i]!
      sv += this.v[i]!
    }
    const mt = st / n, mv = sv / n
    let num = 0, den = 0
    for (let i = 0; i < n; i++) {
      const dt = this.t[i]! - mt
      num += dt * (this.v[i]! - mv)
      den += dt * dt
    }
    return den > 1e-6 ? num / den : 0
  }
}

/** The signed smallest difference between two angles (radians), in (-π, π]. */
export const angleDelta = (a: number, b: number) => {
  let d = (b - a) % (2 * Math.PI)
  if (d > Math.PI) d -= 2 * Math.PI
  if (d <= -Math.PI) d += 2 * Math.PI
  return d
}
