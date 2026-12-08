import { Schema } from "effect"
import { Category, Layer, Place, Region, Source, Species, Vehicle, Weapon } from "./Atlas.ts"

export { PlannerGoal, PlannerParams, PlannerResult, PlayerState } from "./Planner.ts"
export { TourParams, TourResult } from "./PlannerTour.ts"

/** Route time estimates use a fixed speed in game metres per second. */
export const AVERAGE_SPEED = 24

const Coordinate = Schema.Finite.annotate({ description: "Game world metres" })

export const Near = Schema.Struct({
  x: Coordinate.annotate({ description: "World x in metres (east positive)" }),
  y: Coordinate.annotate({ description: "World y in metres (north positive)" })
})
export type Near = typeof Near.Type

/** A place in a result list, with the context a reader or a model needs. */
export const PlaceHit = Schema.Struct({
  place: Place,
  /** Canonical page for this place, to cite. */
  url: Schema.String,
  categoryName: Schema.String,
  layer: Schema.String,
  /** Straight-line distance in metres from the query point, when one was given. */
  distance: Schema.optionalKey(Schema.Finite),
  /** Compass direction from the query point, e.g. "NE". */
  direction: Schema.optionalKey(Schema.String),
  score: Schema.optionalKey(Schema.Finite)
})
export type PlaceHit = typeof PlaceHit.Type

export const SearchParams = Schema.Struct({
  q: Schema.String.annotate({ description: "What to look for, in plain words: 'gun store', 'Bravado Buffalo', 'safe code', 'Starfish Island'" }),
  layer: Schema.optionalKey(Schema.String.annotate({ description: "Restrict to a layer id, e.g. 'collectibles'" })),
  category: Schema.optionalKey(Schema.String.annotate({ description: "Restrict to a category id, e.g. 'gun-stores'" })),
  near: Schema.optionalKey(Near),
  limit: Schema.optionalKey(Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 200 })))
})
export type SearchParams = typeof SearchParams.Type

export const SearchResult = Schema.Struct({
  query: Schema.String,
  /** Every matching place; `hits` is the first `limit` of them. */
  total: Schema.Finite.annotate({ description: "How many places match in all; hits holds the first `limit` of them" }),
  hits: Schema.Array(PlaceHit),
  categories: Schema.Array(Category),
  regions: Schema.Array(Region)
})
export type SearchResult = typeof SearchResult.Type

export const NearbyParams = Schema.Struct({
  x: Coordinate,
  y: Coordinate,
  radius: Schema.optionalKey(Schema.Finite.annotate({ description: "Search radius in metres (default 1500)" })),
  layer: Schema.optionalKey(Schema.String),
  category: Schema.optionalKey(Schema.String),
  limit: Schema.optionalKey(Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 200 })))
})
export type NearbyParams = typeof NearbyParams.Type

export const PlaceDetail = Schema.Struct({
  hit: PlaceHit,
  category: Category,
  vehicle: Schema.optionalKey(Vehicle),
  nearby: Schema.Array(PlaceHit),
  sources: Schema.Array(Source)
})
export type PlaceDetail = typeof PlaceDetail.Type

export const Overview = Schema.Struct({
  name: Schema.String,
  builtAt: Schema.String,
  counts: Schema.Struct({
    places: Schema.Finite,
    categories: Schema.Finite,
    regions: Schema.Finite,
    vehicles: Schema.Finite,
    weapons: Schema.Finite,
    species: Schema.Finite
  }),
  layers: Schema.Array(Schema.Struct({ layer: Layer, count: Schema.Finite })),
  sources: Schema.Array(Source)
})
export type Overview = typeof Overview.Type

export const Catalog = Schema.Struct({
  layers: Schema.Array(Layer),
  categories: Schema.Array(Category),
  regions: Schema.Array(Region),
  sources: Schema.Array(Source)
})
export type Catalog = typeof Catalog.Type

export const VehicleParams = Schema.Struct({
  q: Schema.optionalKey(Schema.String.annotate({ description: "Name, make or model, e.g. 'Buffalo', 'Pegassi', 'helicopter'" })),
  vehicleClass: Schema.optionalKey(Schema.String.annotate({ description: "Class such as Super, Sports, SUV, Motorcycle, Boat, Helicopter, Plane" })),
  minSwankness: Schema.optionalKey(Schema.Int.check(Schema.isBetween({ minimum: 0, maximum: 5 })).annotate({ description: "1 (beater) to 5 (exotic)" })),
  onlySpawnable: Schema.optionalKey(Schema.Boolean.annotate({ description: "Only vehicles with known spawn points" })),
  near: Schema.optionalKey(Near),
  limit: Schema.optionalKey(Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 100 })))
})
export type VehicleParams = typeof VehicleParams.Type

export const VehicleHit = Schema.Struct({
  vehicle: Vehicle,
  /** Where it spawns, nearest first when a point was given. */
  spawns: Schema.Array(PlaceHit),
  areas: Schema.Array(Schema.Struct({ area: Schema.String, count: Schema.Finite }))
})
export type VehicleHit = typeof VehicleHit.Type

export const VehicleResult = Schema.Struct({ total: Schema.Finite, vehicles: Schema.Array(VehicleHit) })
export type VehicleResult = typeof VehicleResult.Type

export const WeaponParams = Schema.Struct({
  q: Schema.optionalKey(Schema.String),
  weaponClass: Schema.optionalKey(Schema.String.annotate({ description: "e.g. Pistols, Shotguns, Rifles, SMGs, Melee" })),
  near: Schema.optionalKey(Near)
})
export type WeaponParams = typeof WeaponParams.Type

export const WeaponResult = Schema.Struct({
  weapons: Schema.Array(Weapon),
  /** Gun stores and ranges, nearest first when a point was given. */
  whereToBuy: Schema.Array(PlaceHit)
})
export type WeaponResult = typeof WeaponResult.Type

export const SuggestParams = Schema.Struct({
  goal: Schema.String.annotate({ description: "What the player wants to do, in their words: 'I want a fast car', 'I need to do a robbery', 'lose the cops', 'make money'" }),
  near: Schema.optionalKey(Near),
  limit: Schema.optionalKey(Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 20 })))
})
export type SuggestParams = typeof SuggestParams.Type

export const Option = Schema.Struct({
  title: Schema.String,
  why: Schema.String,
  category: Category,
  places: Schema.Array(PlaceHit)
})
export type Option = typeof Option.Type

export const SuggestResult = Schema.Struct({
  goal: Schema.String,
  options: Schema.Array(Option),
  vehicles: Schema.Array(VehicleHit)
})
export type SuggestResult = typeof SuggestResult.Type

export const AreaParams = Schema.Struct({
  x: Coordinate,
  y: Coordinate,
  radius: Schema.optionalKey(Schema.Finite)
})
export type AreaParams = typeof AreaParams.Type

export const AreaReport = Schema.Struct({
  area: Schema.Array(Schema.String),
  nearestRegions: Schema.Array(Schema.Struct({ region: Region, distance: Schema.Finite })),
  counts: Schema.Array(Schema.Struct({ category: Schema.String, name: Schema.String, layer: Schema.String, count: Schema.Finite })),
  highlights: Schema.Array(PlaceHit)
})
export type AreaReport = typeof AreaReport.Type

export const RegionResult = Schema.Struct({ regions: Schema.Array(Region) })

export const SpeciesParams = Schema.Struct({
  q: Schema.optionalKey(Schema.String.annotate({ description: "Animal name, e.g. 'deer', 'alligator', 'legendary panther'" })),
  near: Schema.optionalKey(Near),
  limit: Schema.optionalKey(Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 50 })))
})
export type SpeciesParams = typeof SpeciesParams.Type

export const SpeciesHit = Schema.Struct({ species: Species, habitats: Schema.Array(PlaceHit) })
export const SpeciesResult = Schema.Struct({ species: Schema.Array(SpeciesHit) })
export type SpeciesResult = typeof SpeciesResult.Type

export const RouteParams = Schema.Struct({
  from: Near,
  to: Near
})
export type RouteParams = typeof RouteParams.Type

export const Route = Schema.Struct({
  /** Driving distance along the game's road network, in metres. */
  distance: Schema.Finite,
  /** Straight-line distance, for comparison. */
  straight: Schema.Finite,
  /** Rough drive time at typical in-game speeds, in seconds. */
  seconds: Schema.Finite,
  path: Schema.Array(Schema.Tuple([Schema.Finite, Schema.Finite])),
  steps: Schema.Array(Schema.String)
})
export type Route = typeof Route.Type

export class PlaceNotFound extends Schema.TaggedError<PlaceNotFound, { readonly brand: unique symbol }>()("PlaceNotFound", { id: Schema.String }, { httpApiStatus: 404 }) {}
export class AtlasUnavailable extends Schema.TaggedError<AtlasUnavailable, { readonly brand: unique symbol }>()("AtlasUnavailable", { reason: Schema.String }, { httpApiStatus: 503 }) {}
export class NoRoute extends Schema.TaggedError<NoRoute, { readonly brand: unique symbol }>()("NoRoute", { reason: Schema.String }, { httpApiStatus: 422 }) {}
