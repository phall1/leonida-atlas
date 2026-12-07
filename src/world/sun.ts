/**
 * The sun and the sky's palette for a time of day, over Leonida (about 26° N,
 * early summer). Pure, so tests can check golden hour and night.
 *
 * Colours are linear RGB; intensities above 1 are fine (the renderer tone maps).
 */

export type Rgb = readonly [number, number, number]

export type SunState = {
  readonly hours: number
  /** Unit vector toward the light in scene space (x east, y up, z south). The moon at night. */
  readonly direction: readonly [number, number, number]
  /** Sun elevation in degrees (negative below the horizon). */
  readonly elevation: number
  readonly light: Rgb
  readonly zenith: Rgb
  readonly horizon: Rgb
  /** Ambient light from the sky. */
  readonly ambient: Rgb
  /** 0 by day, 1 at night: city lights come on. */
  readonly night: number
  /** Golden-hour glow, 0 … 1. */
  readonly golden: number
  readonly exposure: number
  /** The sun's own direction (even below the horizon), for the sky's glow. */
  readonly sunDirection: readonly [number, number, number]
}

const LATITUDE = (26 * Math.PI) / 180
const DECLINATION = (18 * Math.PI) / 180
const deg = (r: number) => (r * 180) / Math.PI

/** Sun elevation and azimuth (from north, clockwise) in radians at local solar time. */
export const sunAngles = (hours: number) => {
  const h = ((hours - 12) / 24) * 2 * Math.PI
  const sinEl = Math.sin(LATITUDE) * Math.sin(DECLINATION) + Math.cos(LATITUDE) * Math.cos(DECLINATION) * Math.cos(h)
  const el = Math.asin(sinEl)
  const cosAz = (Math.sin(DECLINATION) - Math.sin(el) * Math.sin(LATITUDE)) / (Math.cos(el) * Math.cos(LATITUDE))
  let az = Math.acos(Math.max(-1, Math.min(1, cosAz)))
  if (h > 0) az = 2 * Math.PI - az
  return { elevation: el, azimuth: az }
}

/** Scene-space unit vector for an elevation and azimuth. */
export const toDirection = (el: number, az: number): [number, number, number] => [
  Math.cos(el) * Math.sin(az),
  Math.sin(el),
  -Math.cos(el) * Math.cos(az)
]

type Key = { el: number; light: Rgb; zenith: Rgb; horizon: Rgb; ambient: Rgb; exposure: number }

/** Palette keyframes by sun elevation (degrees), from night to noon. */
const KEYS: ReadonlyArray<Key> = [
  { el: -18, light: [0.09, 0.13, 0.26], zenith: [0.003, 0.006, 0.02], horizon: [0.016, 0.026, 0.06], ambient: [0.03, 0.045, 0.09], exposure: 1.55 },
  { el: -8, light: [0.12, 0.15, 0.3], zenith: [0.01, 0.016, 0.05], horizon: [0.08, 0.05, 0.11], ambient: [0.045, 0.055, 0.11], exposure: 1.4 },
  { el: -2, light: [0.7, 0.24, 0.1], zenith: [0.035, 0.05, 0.16], horizon: [0.75, 0.28, 0.17], ambient: [0.09, 0.08, 0.14], exposure: 1.3 },
  { el: 3, light: [2.6, 1.05, 0.38], zenith: [0.08, 0.14, 0.36], horizon: [1.15, 0.52, 0.27], ambient: [0.12, 0.13, 0.22], exposure: 1.05 },
  { el: 10, light: [3.1, 1.85, 0.95], zenith: [0.1, 0.22, 0.55], horizon: [0.95, 0.72, 0.55], ambient: [0.17, 0.2, 0.32], exposure: 0.95 },
  { el: 25, light: [3.4, 3.0, 2.5], zenith: [0.08, 0.22, 0.65], horizon: [0.55, 0.68, 0.85], ambient: [0.22, 0.28, 0.42], exposure: 0.85 },
  { el: 90, light: [3.6, 3.45, 3.2], zenith: [0.06, 0.2, 0.7], horizon: [0.48, 0.64, 0.86], ambient: [0.24, 0.31, 0.46], exposure: 0.82 }
]

const lerp = (a: number, b: number, t: number) => a + (b - a) * t
const lerpRgb = (a: Rgb, b: Rgb, t: number): Rgb => [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
const smoothstep = (a: number, b: number, x: number) => {
  const t = Math.max(0, Math.min(1, (x - a) / (b - a)))
  return t * t * (3 - 2 * t)
}

export const sunState = (hours: number): SunState => {
  const wrapped = ((hours % 24) + 24) % 24
  const { elevation, azimuth } = sunAngles(wrapped)
  const el = deg(elevation)
  let i = 0
  while (i < KEYS.length - 2 && el > KEYS[i + 1]!.el) i++
  const a = KEYS[i]!
  const b = KEYS[i + 1]!
  const t = smoothstep(a.el, b.el, Math.max(a.el, Math.min(b.el, el)))
  const night = smoothstep(2, -7, el)
  const golden = smoothstep(-3, 2, el) * (1 - smoothstep(6, 16, el))
  const sunDirection = toDirection(elevation, azimuth)
  // At night the light comes from a moon high in the opposite sky.
  const moon = toDirection((48 * Math.PI) / 180, azimuth + Math.PI * 0.85)
  const lightDir = elevation > (-3 * Math.PI) / 180 ? toDirection(Math.max(elevation, (1.5 * Math.PI) / 180), azimuth) : moon
  return {
    hours: wrapped,
    direction: lightDir,
    elevation: el,
    light: lerpRgb(a.light, b.light, t),
    zenith: lerpRgb(a.zenith, b.zenith, t),
    horizon: lerpRgb(a.horizon, b.horizon, t),
    ambient: lerpRgb(a.ambient, b.ambient, t),
    night,
    golden,
    exposure: lerp(a.exposure, b.exposure, t),
    sunDirection
  }
}

/** The hour of the evening golden hour: the sun about 5° above the horizon. */
export const goldenHour = (): number => {
  let best = 18
  let bestError = Infinity
  for (let h = 15; h < 21; h += 1 / 60) {
    const error = Math.abs(deg(sunAngles(h).elevation) - 5)
    if (error < bestError) { bestError = error; best = h }
  }
  return Math.round(best * 60) / 60
}
