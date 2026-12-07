import { Effect, Schema } from "effect"
import { Entity } from "./Knowledge.ts"
import { Position } from "./World.ts"

/** Where a fact came from, under which terms. Every record cites at least one. */
export const Source = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  url: Schema.String,
  license: Schema.String,
  attribution: Schema.String,
  description: Schema.String,
  retrievedAt: Schema.String
})
export type Source = typeof Source.Type

/** How sure we are of a position: read from game files, mapped by people, or estimated. */
export const Confidence = Schema.Literals(["game-files", "community", "estimated"])
export type Confidence = typeof Confidence.Type

/**
 * A category's semantic colour: the theme (src/theme) says what each tone
 * looks like, so a theme recolours every layer without rebuilding the data.
 */
export const TONES = ["brass", "clay", "sea", "slate", "sage", "dusk", "bone"] as const
export const Tone = Schema.Literals(TONES)
export type Tone = typeof Tone.Type

/**
 * A record's tone, read leniently: a store still serving data from before
 * tones (the minutes after a deploy) decodes as the neutral `bone`, instead
 * of failing every card. Always written.
 */
const RecordTone = Tone.pipe(Schema.withDecodingDefaultKey(Effect.succeed("bone" as const)))

/**
 * A layer is what a person toggles on the map: "Collectibles", "Vehicles",
 * "Shops". Categories belong to exactly one layer.
 */
export const Layer = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  description: Schema.String,
  /** The tone in the default theme, as hex (kept for API clients that predate `tone`). */
  color: Schema.String,
  tone: RecordTone,
  icon: Schema.String,
  /** Hidden until asked for, because it is dense (vehicle spawns, street furniture). */
  dense: Schema.Boolean,
  order: Schema.Finite
})
export type Layer = typeof Layer.Type

export const Category = Schema.Struct({
  id: Schema.String,
  layer: Schema.String,
  name: Schema.String,
  description: Schema.String,
  icon: Schema.String,
  /** The layer's tone in the default theme, as hex (kept for API clients that predate `tone`). */
  color: Schema.String,
  tone: RecordTone,
  /** A set to complete, such as 36 cards of one suit. */
  collectible: Schema.Boolean,
  total: Schema.optionalKey(Schema.Finite),
  count: Schema.Finite,
  /** Words a person might use for this category: "car", "ride", "wheels". */
  keywords: Schema.Array(Schema.String)
})
export type Category = typeof Category.Type

export const AttributeValue = Schema.Union([Schema.String, Schema.Finite, Schema.Boolean])
export type AttributeValue = typeof AttributeValue.Type

export const RealWorld = Schema.Struct({
  name: Schema.String,
  lat: Schema.Finite,
  lng: Schema.Finite
})
export type RealWorld = typeof RealWorld.Type

export const Place = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  category: Schema.String,
  position: Position,
  /** Neighbourhood, city, county: most specific first. */
  area: Schema.Array(Schema.String),
  description: Schema.optionalKey(Schema.String),
  hint: Schema.optionalKey(Schema.String),
  tags: Schema.Array(Schema.String),
  attributes: Schema.Record(Schema.String, AttributeValue),
  /** Linked catalog records, e.g. the vehicle model found at a spawn. */
  vehicle: Schema.optionalKey(Schema.String),
  realWorld: Schema.optionalKey(RealWorld),
  confidence: Confidence,
  sources: Schema.Array(Schema.String)
})
export type Place = typeof Place.Type

export const RegionKind = Schema.Literals(["state", "county", "city", "district", "neighborhood", "island", "nature"])
export type RegionKind = typeof RegionKind.Type

export const Region = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  kind: RegionKind,
  position: Position,
  parent: Schema.optionalKey(Schema.String),
  importance: Schema.Finite,
  sources: Schema.Array(Schema.String)
})
export type Region = typeof Region.Type

export const Vehicle = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  model: Schema.String,
  hash: Schema.String,
  make: Schema.optionalKey(Schema.String),
  vehicleClass: Schema.String,
  type: Schema.String,
  year: Schema.optionalKey(Schema.Finite),
  /** 1 (beater) to 5 (exotic), from the game's swankness rating. */
  swankness: Schema.optionalKey(Schema.Finite),
  flags: Schema.Array(Schema.String),
  spawnCount: Schema.Finite,
  sources: Schema.Array(Schema.String)
})
export type Vehicle = typeof Vehicle.Type

export const Weapon = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  manufacturer: Schema.optionalKey(Schema.String),
  weaponClass: Schema.String,
  slot: Schema.optionalKey(Schema.String),
  unique: Schema.Boolean,
  confidence: Schema.String,
  sources: Schema.Array(Schema.String)
})
export type Weapon = typeof Weapon.Type

export const Species = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  group: Schema.String,
  sources: Schema.Array(Schema.String)
})
export type Species = typeof Species.Type

/** The whole compiled dataset, as the build writes it and every runtime reads it. */
export const AtlasData = Schema.Struct({
  version: Schema.String,
  builtAt: Schema.String,
  sources: Schema.Array(Source),
  layers: Schema.Array(Layer),
  categories: Schema.Array(Category),
  regions: Schema.Array(Region),
  places: Schema.Array(Place),
  vehicles: Schema.Array(Vehicle),
  weapons: Schema.Array(Weapon),
  species: Schema.Array(Species),
  /** The knowledge layer: vehicles, robberies, missions, characters... as entities with facts and relations. */
  entities: Schema.Array(Entity)
})
export type AtlasData = typeof AtlasData.Type
