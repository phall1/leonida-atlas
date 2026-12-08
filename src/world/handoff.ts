/**
 * The hand-off between the 2D map (`/`) and the 3D world (`/3d/`): each opens
 * the other where it is looking, at about the same zoom and bearing. No
 * dependencies, so the 2D map imports it without the 3D renderer.
 *
 * The 2D map: a centre in game metres, a MapLibre zoom, pitch from straight
 * down and bearing clockwise from north (src/web/engine/camera.ts). Its
 * `?at=x,y,zoom,bearing,pitch` opens it there.
 * The 3D world: a scene-space target (x east, z south, centred on the island),
 * a distance, a heading (anticlockwise) and a pitch. Its hash
 * `#x,z,distance,heading,pitch,hours` opens it there (src/world/camera.ts).
 */
import { toGame, toScene } from "./scene.ts"

export type MapCamera2D = { readonly x: number; readonly y: number; readonly zoom: number; readonly pitch: number; readonly bearing: number }
export type WorldPose = { readonly x: number; readonly z: number; readonly distance: number; readonly heading: number; readonly pitch: number }

/** The 3D camera's vertical field of view (`toCamera`). */
const FOV_3D = (50 * Math.PI) / 180
/** The 2D map's pixels per metre at zoom 0: 512 px per 360° of 111,319.49 m. */
const K_2D = 512 / (360 * 111_319.490_793)
/** The 2D map's zoom and pitch range. */
const ZOOM_2D = { min: 9, max: 19.5 } as const
const PITCH_2D = 1.1
/** The least tilt the 3D world opens at from the 2D map. */
export const MIN_TILT = 0.6

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v))

/** An angle in (-π, π]. */
const wrap = (a: number) => {
  const t = (a + Math.PI) % (2 * Math.PI)
  return (t <= 0 ? t + 2 * Math.PI : t) - Math.PI
}

/**
 * The 3D pose over the same ground as the 2D map on a screen `height` CSS
 * pixels tall: the same centre, and the distance at which the 3D camera's
 * field of view spans as many metres as the 2D map shows top to bottom. A
 * flat map opens tilted a little (`MIN_TILT`): the world is there to be seen
 * in relief.
 */
export const worldViewOf = (map: MapCamera2D, height: number): WorldPose => {
  const [x, , z] = toScene(map.x, map.y, 0)
  const metresTall = height / (2 ** map.zoom * K_2D)
  return { x, z, distance: metresTall / 2 / Math.tan(FOV_3D / 2), heading: -map.bearing, pitch: Math.max(map.pitch, MIN_TILT) }
}

/** The 2D map's camera for a 3D pose (the inverse of `worldViewOf`), within the 2D map's zoom and pitch range. */
export const mapViewOf = (pose: WorldPose, height: number): MapCamera2D => {
  const [x, y] = toGame(pose.x, pose.z)
  const metresTall = 2 * pose.distance * Math.tan(FOV_3D / 2)
  return {
    x,
    y,
    zoom: clamp(Math.log2(height / metresTall / K_2D), ZOOM_2D.min, ZOOM_2D.max),
    pitch: clamp(pose.pitch, 0, PITCH_2D),
    bearing: wrap(-pose.heading)
  }
}

/** The 3D world's URL hash for a pose and an hour of the day. */
export const worldHash = (pose: WorldPose, hours: number) =>
  `#${[pose.x, pose.z, pose.distance].map((v) => Math.round(v)).join(",")},${pose.heading.toFixed(2)},${pose.pitch.toFixed(2)},${hours.toFixed(2)}`

/** The 2D map's `?at=` value. */
export const formatAt = (map: MapCamera2D) =>
  `${Math.round(map.x)},${Math.round(map.y)},${map.zoom.toFixed(2)},${map.bearing.toFixed(3)},${map.pitch.toFixed(3)}`

/** Reads `?at=`: undefined unless it is five finite numbers. */
export const parseAt = (value: string | null): MapCamera2D | undefined => {
  if (!value) return undefined
  const parts = value.split(",").map(Number)
  if (parts.length !== 5 || parts.some((p) => !Number.isFinite(p))) return undefined
  const [x, y, zoom, bearing, pitch] = parts as [number, number, number, number, number]
  return { x, y, zoom: clamp(zoom, ZOOM_2D.min, ZOOM_2D.max), bearing: wrap(bearing), pitch: clamp(pitch, 0, PITCH_2D) }
}

/** The 3D world's address for the 2D map's camera, at golden hour unless `hours` says otherwise. */
export const worldHref = (map: MapCamera2D, height: number, hours = 18.7) => `/3d/${worldHash(worldViewOf(map, height), hours)}`

/** The 2D map's address for a 3D pose. */
export const mapHref = (pose: WorldPose, height: number) => `/?at=${formatAt(mapViewOf(pose, height))}`
