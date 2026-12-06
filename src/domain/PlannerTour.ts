import { Schema } from "effect"
import { Place } from "./Atlas.ts"
import { Position } from "./World.ts"

export const MAX_TOUR_STOPS = 8
const PlaceId = Schema.NonEmptyString.check(Schema.isMaxLength(256))
export const TourParams = Schema.Struct({
  from: Position,
  stopIds: Schema.Array(PlaceId).check(Schema.isMaxLength(MAX_TOUR_STOPS)).annotate({ description: "Up to eight atlas place IDs, optionally prefixed with place:. Repeated IDs are visited once." }),
  foundIds: Schema.optionalKey(Schema.Array(PlaceId).check(Schema.isMaxLength(32000)).annotate({ description: "Already found place IDs to skip." })),
  roundTrip: Schema.optionalKey(Schema.Boolean.annotate({ description: "Return to the starting point (default false)." }))
})
export type TourParams = typeof TourParams.Type

export const TourLeg = Schema.Struct({
  fromId: Schema.NullOr(Schema.String).annotate({ description: "Null denotes the starting point." }),
  toId: Schema.NullOr(Schema.String),
  distance: Schema.Finite,
  path: Schema.Array(Schema.Tuple([Schema.Finite, Schema.Finite]))
})
export type TourLeg = typeof TourLeg.Type

export const TourResult = Schema.Struct({
  from: Position,
  roundTrip: Schema.Boolean,
  stops: Schema.Array(Schema.Struct({ place: Place, url: Schema.String, categoryName: Schema.String, layer: Schema.String })),
  skippedFoundIds: Schema.Array(Schema.String),
  legs: Schema.Array(TourLeg),
  distance: Schema.Finite.annotate({ description: "Total modeled road distance including endpoint connectors, metres." }),
  seconds: Schema.Finite.annotate({ description: "Estimated driving time, seconds." }),
  status: Schema.Literal("estimated"),
  roadSource: Schema.Literal("gtavimap"),
  roadSourceUrl: Schema.String,
  caveat: Schema.String
})
export type TourResult = typeof TourResult.Type
