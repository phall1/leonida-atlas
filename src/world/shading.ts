/**
 * Shared TSL shading: the time-of-day uniforms, the sky, aerial haze and the
 * lighting every world material uses. Materials shade themselves (no three.js
 * lights), which keeps each pixel's cost known on a phone.
 */
import { Color, Vector3 } from "three"
import {
  cameraPosition,
  clamp,
  dot,
  exp,
  float,
  Fn,
  fract,
  length,
  max,
  mix,
  normalize,
  positionWorld,
  pow,
  sin,
  smoothstep,
  uniform,
  vec2
} from "three/tsl"
import type { SunState } from "./sun.ts"

// TSL node graphs are typed loosely: three's TSL types do not compose through `Fn` parameters.
// eslint-disable-next-line typescript/no-explicit-any
type N = any

/** The world's time-of-day uniforms, written once per frame from a `SunState`. */
const uniforms = {
  /** Unit vector toward the light (the moon at night). */
  lightDir: uniform(new Vector3(0, 1, 0)),
  /** Unit vector toward the sun, even below the horizon. */
  sunDir: uniform(new Vector3(0, 1, 0)),
  light: uniform(new Color(1, 1, 1)),
  zenith: uniform(new Color(0.1, 0.3, 0.9)),
  horizon: uniform(new Color(0.6, 0.8, 1)),
  ambient: uniform(new Color(0.4, 0.5, 0.7)),
  night: uniform(0),
  golden: uniform(0),
  /** Haze per metre at sea level. */
  haze: uniform(1 / 14000),
  /** Seconds, wrapped, for waves, traffic and wind. */
  time: uniform(0)
}

/** The uniforms, typed loosely for use inside TSL graphs. */
export const Sky: { readonly [K in keyof typeof uniforms]: N } = uniforms

export const applySun = (s: SunState, seconds: number) => {
  Sky.lightDir.value.set(...s.direction)
  Sky.sunDir.value.set(...s.sunDirection)
  Sky.light.value.setRGB(...s.light)
  Sky.zenith.value.setRGB(...s.zenith)
  Sky.horizon.value.setRGB(...s.horizon)
  Sky.ambient.value.setRGB(...s.ambient)
  Sky.night.value = s.night
  Sky.golden.value = s.golden
  // Florida air: a little thicker at golden hour, clear at night.
  Sky.haze.value = (1 / 30000) * (1 + s.golden * 0.6) * (1 - s.night * 0.4)
  Sky.time.value = seconds % 3600
}

/** Hash of a 2D cell to [0, 1). */
export const hash2 = Fn(([p]: [N]) => fract(sin(dot(p, vec2(127.1, 311.7))).mul(43758.5453)))

/** The sky's colour looking along unit vector `dir` (no sun disc). */
export const skyColor = Fn(([dir]: [N]) => {
  const up = max(dir.y, 0)
  const base = mix(Sky.horizon, Sky.zenith, pow(up, 0.42))
  // Below the horizon (reflections), the sea mirrors a darker horizon.
  const below = Sky.horizon.mul(0.55)
  const sky = mix(below, base, smoothstep(-0.08, 0.02, dir.y))
  const toward = max(dot(dir, Sky.sunDir), 0)
  const sunUp = smoothstep(-0.12, 0.05, Sky.sunDir.y)
  // Mie glow around the sun, wide and warm at golden hour.
  const glow = pow(toward, 6).mul(0.22).add(pow(toward, 48).mul(0.55)).mul(sunUp)
  const warm = mix(Sky.light, Sky.horizon.mul(2), 0.3)
  return sky.add(warm.mul(glow).mul(float(0.25).add(Sky.golden.mul(0.6))))
})

/**
 * Aerial perspective: the colour fades toward the sky along the view ray, with
 * haze thinning with height, and glows warm toward the sun.
 */
export const haze = Fn(([color, world]: [N, N]) => {
  const ray = world.sub(cameraPosition)
  const distance = length(ray)
  const dir = ray.div(max(distance, 1e-3))
  const height = max(cameraPosition.y.add(world.y).mul(0.5), 0)
  const thickness = Sky.haze.mul(exp(height.div(-900)))
  const amount = float(1).sub(exp(distance.mul(thickness).negate()))
  // The haze is lit air: the horizon's colour, dimmer away from the sun, brighter toward it.
  const toward = max(dot(dir, Sky.sunDir), 0)
  const air = Sky.horizon.mul(0.42).add(Sky.ambient.mul(0.35))
  const tint = air.add(Sky.light.mul(pow(toward, 8).mul(0.16)))
  return mix(color, tint, clamp(amount, 0, 0.92))
})

/**
 * Sun and sky light on a surface: wrapped diffuse from the light, sky ambient
 * from above, a bounce from the ground. `shadow` scales the direct term.
 */
export const lit = Fn(([albedo, normal, shadow]: [N, N, N]) => {
  const ndl = max(dot(normal, Sky.lightDir), 0)
  const sky = Sky.ambient.mul(normal.y.mul(0.35).add(0.65))
  const bounce = Sky.light.mul(0.04).mul(max(normal.y.negate(), 0).add(0.2))
  return albedo.mul(Sky.light.mul(ndl).mul(shadow).add(sky).add(bounce))
})

/** Schlick's Fresnel for a dielectric with reflectance `f0`. */
export const fresnel = Fn(([normal, view, f0]: [N, N, N]) => {
  const c = clamp(dot(normal, view), 0, 1)
  return f0.add(float(1).sub(f0).mul(pow(float(1).sub(c), 5)))
})

/** The view vector (surface toward camera) for the current fragment. */
export const viewDir = () => normalize(cameraPosition.sub(positionWorld))
