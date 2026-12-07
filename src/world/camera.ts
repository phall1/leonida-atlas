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
import { CENTER } from "./scene.ts"

export const MapView = Schema.Struct({
  x: Schema.Finite,
  y: Schema.Finite,
  z: Schema.Finite,
  distance: Schema.Finite,
  /** Radians; 0 faces north, positive turns toward east. */
  heading: Schema.Finite,
  /** Radians from straight down. */
  pitch: Schema.Finite,
  /** effect-three damping: the fraction of the way closed each 1/60 s. */
  damping: Schema.Finite
})
export type MapView = typeof MapView.Type

export const MIN_DISTANCE = 22
export const MAX_DISTANCE = 42000
/** Scene-space bounds the target may roam in (the island plus a margin). */
export const ROAM = { minX: -9000, maxX: 9000, minZ: -11000, maxZ: 11000 } as const

export const Damping = { drag: 0.5, zoom: 0.32, fling: 0.055, fly: 0.075 } as const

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
export const toHash = (view: MapView, hours: number) =>
  `#${[view.x, view.z, view.distance].map((v) => Math.round(v)).join(",")},${view.heading.toFixed(2)},${view.pitch.toFixed(2)},${hours.toFixed(2)}`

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
