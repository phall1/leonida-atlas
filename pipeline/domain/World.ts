import { Schema } from "effect"

/**
 * Leonida world coordinates: game metres, x east, y north, z up, origin at the
 * centre of the 32,768 m game grid. Every source we ingest uses this frame.
 */
export const Position = Schema.Struct({
  x: Schema.Finite,
  y: Schema.Finite,
  z: Schema.optionalKey(Schema.Finite)
})
export type Position = typeof Position.Type

export const Bounds = Schema.Struct({
  minX: Schema.Finite,
  minY: Schema.Finite,
  maxX: Schema.Finite,
  maxY: Schema.Finite
})
export type Bounds = typeof Bounds.Type

/** Leonida's playable extent with a margin of sea. */
export const leonidaBounds: Bounds = { minX: -11000, minY: -9500, maxX: 4500, maxY: 10500 }

/**
 * The web map draws game metres as WGS84 degrees near (0, 0), where one degree
 * spans 111,319.49 m on the equator, so map scale bars read true game metres.
 */
export const METRES_PER_DEGREE = 111_319.490_793

export const toLngLat = (p: { readonly x: number; readonly y: number }): [number, number] => [
  p.x / METRES_PER_DEGREE,
  p.y / METRES_PER_DEGREE
]

export const fromLngLat = (lng: number, lat: number): { x: number; y: number } => ({
  x: lng * METRES_PER_DEGREE,
  y: lat * METRES_PER_DEGREE
})

export const distance2d = (a: { readonly x: number; readonly y: number }, b: { readonly x: number; readonly y: number }) =>
  Math.hypot(a.x - b.x, a.y - b.y)

/** Compass bearing from a to b in degrees, 0 = north. */
export const bearing = (a: { readonly x: number; readonly y: number }, b: { readonly x: number; readonly y: number }) =>
  (Math.atan2(b.x - a.x, b.y - a.y) * 180 / Math.PI + 360) % 360

const compass = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"] as const
export const compassPoint = (degrees: number) => compass[Math.round(degrees / 45) % 8]!
