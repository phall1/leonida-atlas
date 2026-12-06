import { METRES_PER_DEGREE, type SignalPlace } from "./model.ts"

export type Position = readonly [number, number]
export type Polygon = ReadonlyArray<ReadonlyArray<Position>>

export interface LandFeature {
  readonly type: "Feature"
  readonly geometry:
    | { readonly type: "Polygon"; readonly coordinates: Polygon }
    | { readonly type: "MultiPolygon"; readonly coordinates: ReadonlyArray<Polygon> }
}

export interface LandCollection {
  readonly type: "FeatureCollection"
  readonly features: ReadonlyArray<LandFeature>
}

export interface Bounds {
  readonly minX: number
  readonly minY: number
  readonly maxX: number
  readonly maxY: number
}

/** The extent published in /basemap/meta.json, converted to game metres. */
export const LEONIDA_BOUNDS: Bounds = { minX: -9_600, minY: -7_936, maxX: 2_432, maxY: 9_472 }

export const decodeLand = (value: unknown): LandCollection => {
  if (typeof value !== "object" || value === null || !("type" in value) || value.type !== "FeatureCollection" || !("features" in value) || !Array.isArray(value.features)) {
    throw new Error("The coastline feed is not a GeoJSON FeatureCollection")
  }
  return value as LandCollection
}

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

export const toMetres = ([longitude, latitude]: Position): Pick<SignalPlace, "x" | "y"> => ({
  x: longitude * METRES_PER_DEGREE,
  y: latitude * METRES_PER_DEGREE
})
