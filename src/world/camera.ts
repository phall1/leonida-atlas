/**
 * The map camera as data: a point on the ground it looks at, how far away it
 * is, which way it faces and how far it tilts. Gestures and fly-tos are pure
 * functions from one view to the next; effect-three's camera damping eases the
 * rendered camera there, which gives inertia and the fly-to curve for free.
 *
 * Scene space: x east, y up, z south, in metres, centred on the island.
 */
import { perspectiveCamera } from "@opsydyn/effect-three"
import { Schema } from "effect"
import { worldHash } from "./handoff.ts"
import { CENTER } from "./scene.ts"

export const MapView = Schema.Struct({
  x: Schema.Finite,
  y: Schema.Finite,
  z: Schema.Finite,
  distance: Schema.Finite,
  /**
   * Radians; 0 faces north, positive turns the view anticlockwise (toward
   * west). The 2D map's bearing turns clockwise: `bearing = -heading`.
   */
  heading: Schema.Finite,
  /** Radians from straight down; past π/2 (drone mode only) the camera looks up. */
  pitch: Schema.Finite,
  /** effect-three damping: the fraction of the way closed each 1/60 s. */
  damping: Schema.Finite
})
export type MapView = typeof MapView.Type

export const MIN_DISTANCE = 22
export const MAX_DISTANCE = 42000
/** Scene-space bounds the target may roam in (the island plus a margin). */
export const ROAM = { minX: -9000, maxX: 9000, minZ: -11000, maxZ: 11000 } as const

export const Damping = { drag: 0.5, zoom: 0.32, fling: 0.055, fly: 0.075, look: 0.45 } as const

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v))
const smoothstep = (a: number, b: number, x: number) => {
  const t = clamp((x - a) / (b - a), 0, 1)
  return t * t * (3 - 2 * t)
}

/** Steepest tilt at a distance: near the street you may look at the horizon, from orbit less so. */
export const maxPitch = (distance: number) => 1.47 - 0.42 * smoothstep(400, 25000, distance)

export const limit = (view: MapView): MapView => {
  const distance = clamp(view.distance, MIN_DISTANCE, MAX_DISTANCE)
  return {
    ...view,
    x: clamp(view.x, ROAM.minX, ROAM.maxX),
    z: clamp(view.z, ROAM.minZ, ROAM.maxZ),
    distance,
    pitch: clamp(view.pitch, 0.02, maxPitch(distance))
  }
}

/** The camera's position for a view. */
export const eye = (view: MapView): [number, number, number] => {
  const s = Math.sin(view.pitch)
  return [
    view.x + view.distance * s * Math.sin(view.heading),
    view.y + view.distance * Math.cos(view.pitch),
    view.z + view.distance * s * Math.cos(view.heading)
  ]
}

/** The effect-three camera for a view. Near and far are refined every frame by the renderer. */
export const toCamera = (view: MapView, fov = 50) =>
  perspectiveCamera({
    fov,
    near: 1,
    far: 200000,
    position: eye(view),
    lookAt: [view.x, view.y, view.z],
    damping: view.damping
  })

/** Drags the ground: the point that was under the finger at `from` is now under it at `to`. */
export const pan = (view: MapView, from: readonly [number, number], to: readonly [number, number]): MapView =>
  limit({ ...view, x: view.x + from[0] - to[0], z: view.z + from[1] - to[1], damping: Damping.drag })

/** Carries on after a fling: `velocity` in metres per second along the ground. */
export const fling = (view: MapView, velocity: readonly [number, number]): MapView => {
  // A damped spring closing 5.5% a frame travels about v · 0.3 s before it stops.
  const glide = 0.3
  return limit({ ...view, x: view.x + velocity[0] * glide, z: view.z + velocity[1] * glide, damping: Damping.fling })
}

/** Zooms by `factor` (below 1 is closer) keeping `anchor` (scene x, y, z) under the cursor. */
export const zoomAt = (view: MapView, factor: number, anchor?: readonly [number, number, number]): MapView => {
  const distance = clamp(view.distance * factor, MIN_DISTANCE, MAX_DISTANCE)
  const applied = distance / view.distance
  if (!anchor) return limit({ ...view, distance, damping: Damping.zoom })
  return limit({
    ...view,
    x: anchor[0] + (view.x - anchor[0]) * applied,
    y: view.y + (anchor[1] - view.y) * (1 - applied),
    z: anchor[2] + (view.z - anchor[2]) * applied,
    distance,
    damping: Damping.zoom
  })
}

export const rotate = (view: MapView, radians: number): MapView => ({ ...view, heading: view.heading + radians, damping: Damping.drag })

export const tilt = (view: MapView, radians: number): MapView => limit({ ...view, pitch: view.pitch + radians, damping: Damping.drag })

/** Flies to a point on the ground, framing it from `distance` metres. */
export const flyTo = (
  view: MapView,
  target: readonly [number, number, number],
  options: { readonly distance?: number; readonly pitch?: number; readonly heading?: number } = {}
): MapView => {
  const distance = options.distance ?? clamp(view.distance * 0.25, 160, 1800)
  return limit({
    x: target[0],
    y: target[1],
    z: target[2],
    distance,
    heading: options.heading ?? view.heading,
    pitch: options.pitch ?? Math.min(maxPitch(distance), 1.05),
    damping: Damping.fly
  })
}

/** The whole island from high above, facing north. */
export const overview: MapView = { x: CENTER.sceneX, y: 0, z: CENTER.sceneZ, distance: 26000, heading: 0, pitch: 0.35, damping: Damping.fly }

/** Downtown Vice City at golden hour, looking north-east over the bay with the low sun behind. */
export const downtown: MapView = { x: 2900, y: 0, z: 1500, distance: 2400, heading: 0.7, pitch: 1.13, damping: Damping.fly }

/** A view as a URL fragment and back, so a view can be shared. */
export const toHash = (view: MapView, hours: number) => worldHash(view, hours)

export const fromHash = (hash: string): { view: MapView; hours: number } | undefined => {
  const parts = hash.replace(/^#/, "").split(",").map(Number)
  if (parts.length !== 6 || parts.some((p) => !Number.isFinite(p))) return undefined
  const [x, z, distance, heading, pitch, hours] = parts as [number, number, number, number, number, number]
  return { view: limit({ x, y: 0, z, distance, heading, pitch, damping: Damping.fly }), hours: ((hours % 24) + 24) % 24 }
}

/** The ground point where the ray from the camera through normalised device coords (nx, ny) meets the plane y = `ground`. */
export const groundRay = (
  position: readonly [number, number, number],
  forward: readonly [number, number, number],
  right: readonly [number, number, number],
  up: readonly [number, number, number],
  fov: number,
  aspect: number,
  nx: number,
  ny: number,
  ground = 0
): [number, number, number] | undefined => {
  const t = Math.tan(((fov / 2) * Math.PI) / 180)
  const dx = forward[0] + right[0] * nx * t * aspect + up[0] * ny * t
  const dy = forward[1] + right[1] * nx * t * aspect + up[1] * ny * t
  const dz = forward[2] + right[2] * nx * t * aspect + up[2] * ny * t
  if (dy > -1e-4) return undefined
  const s = (ground - position[1]) / dy
  if (s <= 0) return undefined
  return [position[0] + dx * s, ground, position[2] + dz * s]
}

/** Orbit by keyboard: `forward`/`right` move along the ground, `up` zooms in, `turn` turns the view clockwise; each in units per second, for `dt` seconds. */
export const fly = (
  view: MapView,
  input: { readonly forward: number; readonly right: number; readonly up: number; readonly turn: number },
  dt: number
): MapView => {
  // About 1.8 view-distances a second at full speed: a screen's width in half a second, at any height.
  const step = Math.max(240, view.distance * 1.8) * dt
  const s = Math.sin(view.heading)
  const c = Math.cos(view.heading)
  // Forward is away from the camera, along the ground.
  const moved = limit({
    ...view,
    x: view.x - s * input.forward * step + c * input.right * step,
    z: view.z - c * input.forward * step - s * input.right * step,
    distance: view.distance * Math.exp(-input.up * 2.4 * dt),
    heading: view.heading - input.turn * 1.8 * dt,
    damping: Damping.drag
  })
  return moved
}

/** Faces north, keeping the target. */
export const north = (view: MapView): MapView => ({ ...view, heading: Math.round(view.heading / (2 * Math.PI)) * 2 * Math.PI, damping: Damping.fly })

/* ---------------------------------------------------------------- drone */

/**
 * Drone mode is a view like any other: the target sits `DRONE_REACH` metres in
 * front of the eye, so effect-three's damping, which turns the camera round its
 * target, turns it (almost) round the eye. Pitch may pass π/2 to look up.
 */
export const DRONE_REACH = 6
export const DRONE_PITCH = { min: 0.06, max: Math.PI - 0.2 } as const
/** The drone stays this far above the ground, and below this altitude. */
export const DRONE_CLEARANCE = 2
export const DRONE_CEILING = 20000

type Vec3 = readonly [number, number, number]

/** The unit vector the camera looks along. */
export const lookDirection = (view: MapView): [number, number, number] => {
  const s = Math.sin(view.pitch)
  return [-s * Math.sin(view.heading), -Math.cos(view.pitch), -s * Math.cos(view.heading)]
}

/** The drone view from an eye position looking along heading and pitch. */
export const droneAt = (at: Vec3, heading: number, pitch: number, damping: number = Damping.look): MapView => {
  const p = clamp(pitch, DRONE_PITCH.min, DRONE_PITCH.max)
  const s = Math.sin(p)
  return {
    x: at[0] - DRONE_REACH * s * Math.sin(heading),
    y: at[1] - DRONE_REACH * Math.cos(p),
    z: at[2] - DRONE_REACH * s * Math.cos(heading),
    distance: DRONE_REACH,
    heading,
    pitch: p,
    damping
  }
}

/** Into drone mode: the eye stays where it is, looking where it looked. */
export const toDrone = (view: MapView): MapView => droneAt(eye(view), view.heading, view.pitch, Damping.fly)

/** Mouse look: turns the drone round its eye. Positive `dHeading` turns left, positive `dPitch` looks up. */
export const look = (view: MapView, dHeading: number, dPitch: number): MapView =>
  droneAt(eye(view), view.heading + dHeading, view.pitch + dPitch)

/** The drone's speed in metres per second at a height above the ground: walking pace low down, a jet's high up. */
export const droneSpeed = (height: number) => clamp(height * 0.9, 14, 2400)

/**
 * Flies the drone for `dt` seconds: `forward` along the view (climbing or
 * diving as it looks), `right` sideways along the ground, `up` straight up;
 * each from -1 to 1. Speed follows the height above `groundAt`; `boost` is
 * four times faster. The eye stays `DRONE_CLEARANCE` above the ground and
 * inside the island's bounds.
 */
export const droneMove = (
  view: MapView,
  input: { readonly forward: number; readonly right: number; readonly up: number; readonly boost: boolean },
  dt: number,
  groundAt: (x: number, z: number) => number
): MapView => {
  const [ex, ey, ez] = eye(view)
  const speed = droneSpeed(ey - groundAt(ex, ez)) * (input.boost ? 4 : 1) * dt
  const d = lookDirection(view)
  const rx = Math.cos(view.heading)
  const rz = -Math.sin(view.heading)
  const x = clamp(ex + (d[0] * input.forward + rx * input.right) * speed, ROAM.minX * 1.5, ROAM.maxX * 1.5)
  const z = clamp(ez + (d[2] * input.forward + rz * input.right) * speed, ROAM.minZ * 1.5, ROAM.maxZ * 1.5)
  const y = clamp(ey + (d[1] * input.forward + input.up) * speed, groundAt(x, z) + DRONE_CLEARANCE, DRONE_CEILING)
  return droneAt([x, y, z], view.heading, view.pitch, Damping.drag)
}

/** Where a ray from `from` along unit `dir` first meets the ground, within `reach` metres. */
export const rayGround = (from: Vec3, dir: Vec3, groundAt: (x: number, z: number) => number, reach = 60000): [number, number, number] | undefined => {
  const above = (t: number) => from[1] + dir[1] * t - groundAt(from[0] + dir[0] * t, from[2] + dir[2] * t)
  if (above(0) <= 0) return [from[0], groundAt(from[0], from[2]), from[2]]
  let t0 = 0
  let t = 0
  while (t < reach) {
    t = Math.min(reach, t + Math.max(3, t * 0.03))
    if (above(t) <= 0) {
      // Bisect between the last point above and the first below.
      let lo = t0
      let hi = t
      for (let i = 0; i < 24; i++) {
        const mid = (lo + hi) / 2
        if (above(mid) > 0) lo = mid
        else hi = mid
      }
      const x = from[0] + dir[0] * hi
      const z = from[2] + dir[2] * hi
      return [x, groundAt(x, z), z]
    }
    t0 = t
  }
  return undefined
}

/**
 * Out of drone mode: orbit the point the drone looks at, from where it is.
 * Looking at the sky (no ground within reach), the point on the ground
 * ahead at about twice the height instead.
 */
export const toOrbit = (view: MapView, groundAt: (x: number, z: number) => number): MapView => {
  const e = eye(view)
  const hit = rayGround(e, lookDirection(view), groundAt, 30000)
  const target = hit ?? (() => {
    const ahead = clamp((e[1] - groundAt(e[0], e[2])) * 2, 300, 8000)
    const x = e[0] - Math.sin(view.heading) * ahead
    const z = e[2] - Math.cos(view.heading) * ahead
    return [x, groundAt(x, z), z] as const
  })()
  const ox = e[0] - target[0]
  const oy = e[1] - target[1]
  const oz = e[2] - target[2]
  const distance = Math.max(MIN_DISTANCE, Math.hypot(ox, oy, oz))
  return limit({
    x: target[0],
    y: target[1],
    z: target[2],
    distance,
    heading: view.heading,
    pitch: Math.acos(clamp(oy / distance, -1, 1)),
    damping: Damping.fly
  })
}

