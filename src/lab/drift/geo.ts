import { Schema } from "effect"
import { fromLngLat } from "../../domain/World.ts"
import type { SignalPlace } from "./model.ts"

const LngLat = Schema.Tuple([Schema.Finite, Schema.Finite])
const Polygon = Schema.Array(Schema.Array(LngLat))
const Coastline = Schema.Struct({
  type: Schema.Literal("FeatureCollection"),
  features: Schema.Array(Schema.Struct({
    type: Schema.Literal("Feature"),
    geometry: Schema.Union([
      Schema.Struct({ type: Schema.Literal("Polygon"), coordinates: Polygon }),
      Schema.Struct({ type: Schema.Literal("MultiPolygon"), coordinates: Schema.Array(Polygon) })
    ])
  }))
})

type Position = typeof LngLat.Type
type Polygon = typeof Polygon.Type
export type LandCollection = typeof Coastline.Type
type LandFeature = LandCollection["features"][number]

export interface Bounds {
  readonly minX: number
  readonly minY: number
  readonly maxX: number
  readonly maxY: number
}

/** The extent published in /basemap/meta.json, converted to game metres. */
export const LEONIDA_BOUNDS: Bounds = { minX: -9_600, minY: -7_936, maxX: 2_432, maxY: 9_472 }

export const decodeLand = Schema.decodeUnknownSync(Coastline)

export interface Projection {
  readonly project: (point: Pick<SignalPlace, "x" | "y">) => Position
  readonly scale: number
}

export const fitBounds = (bounds: Bounds, width: number, height: number, padding: number): Projection => {
  const usableWidth = Math.max(1, width - padding * 2)
  const usableHeight = Math.max(1, height - padding * 2)
  const scale = Math.min(usableWidth / (bounds.maxX - bounds.minX), usableHeight / (bounds.maxY - bounds.minY))
  const drawnWidth = (bounds.maxX - bounds.minX) * scale
  const drawnHeight = (bounds.maxY - bounds.minY) * scale
  const offsetX = (width - drawnWidth) / 2
  const offsetY = (height - drawnHeight) / 2
  return {
    scale,
    project: (point) => [offsetX + (point.x - bounds.minX) * scale, offsetY + (bounds.maxY - point.y) * scale]
  }
}

export const routeBounds = (route: ReadonlyArray<SignalPlace>, margin = 900): Bounds => {
  const xs = route.map((place) => place.x)
  const ys = route.map((place) => place.y)
  return {
    minX: Math.min(...xs) - margin,
    minY: Math.min(...ys) - margin,
    maxX: Math.max(...xs) + margin,
    maxY: Math.max(...ys) + margin
  }
}

export const polygonsOf = (feature: LandFeature): ReadonlyArray<Polygon> =>
  feature.geometry.type === "Polygon" ? [feature.geometry.coordinates] : feature.geometry.coordinates

export const toMetres = (position: Position): Pick<SignalPlace, "x" | "y"> => fromLngLat(...position)
