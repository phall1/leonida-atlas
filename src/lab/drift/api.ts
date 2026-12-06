import { Effect, Schema } from "effect"
import { decodeLand, type LandCollection } from "./geo.ts"
import {
  cipherRoute,
  eligibleSignals,
  generateRoute,
  type Cipher,
  type FeatureCollection,
  type PlaceDetail,
  type SignalFeature,
  type SignalPlace
} from "./model.ts"

const FeatureCollectionSchema = Schema.Struct({
  type: Schema.Literal("FeatureCollection"),
  features: Schema.Array(Schema.Struct({
    type: Schema.Literal("Feature"),
    id: Schema.String,
    geometry: Schema.Struct({ type: Schema.Literal("Point"), coordinates: Schema.Tuple([Schema.Finite, Schema.Finite]) }),
    properties: Schema.Struct({ id: Schema.String, name: Schema.String, category: Schema.String, layer: Schema.String })
  }))
})

const SourceSchema = Schema.Struct({ id: Schema.String, name: Schema.String, url: Schema.String, license: Schema.String, attribution: Schema.String })
const PlaceDetailSchema = Schema.Struct({
  hit: Schema.Struct({
    place: Schema.Struct({
      id: Schema.String,
      name: Schema.String,
      category: Schema.String,
      position: Schema.Struct({ x: Schema.Finite, y: Schema.Finite, z: Schema.optionalKey(Schema.Finite) }),
      area: Schema.Array(Schema.String),
      description: Schema.optionalKey(Schema.String),
      confidence: Schema.Literals(["game-files", "community", "estimated"]),
      sources: Schema.Array(Schema.String)
    }),
    url: Schema.String,
    categoryName: Schema.String
  }),
  sources: Schema.Array(SourceSchema)
})

export interface Expedition {
  readonly seed: string
  readonly route: ReadonlyArray<SignalPlace>
  readonly ciphers: ReadonlyArray<Cipher>
  readonly details: ReadonlyArray<PlaceDetail>
  readonly collection: FeatureCollection
  readonly land: LandCollection
}

export class DriftApiError extends Schema.TaggedError<DriftApiError, { readonly brand: unique symbol }>()("DriftApiError", {
  reason: Schema.String
}) {}

const getJson = (url: string) =>
  Effect.tryPromise({
    try: async () => {
      const response = await fetch(url, { headers: { accept: "application/json" }, signal: AbortSignal.timeout(20_000) })
      if (!response.ok) throw new Error(`Atlas returned HTTP ${response.status} for ${url}`)
      return await response.json() as unknown
    },
    catch: (cause) => new DriftApiError({ reason: `The Atlas transmission could not be received: ${String(cause)}` })
  })

const decode = <A, E>(json: Effect.Effect<unknown, E>, parser: (value: unknown) => A) =>
  json.pipe(Effect.map(parser))

const decodeSchema = <A>(schema: Schema.Decoder<A>) => (value: unknown): A => Schema.decodeUnknownSync(schema)(value)

export const loadExpedition = (seed: string): Effect.Effect<Expedition, DriftApiError> =>
  Effect.gen(function*() {
    const [collection, land] = yield* Effect.all([
      decode(getJson("/api/v1/layers/collectibles/features"), decodeSchema(FeatureCollectionSchema)),
      decode(getJson("/basemap/land.geojson"), decodeLand)
    ], { concurrency: 2 })
    const signals = eligibleSignals(collection.features)
    const route = generateRoute(signals, seed)
    const details = yield* Effect.forEach(
      route,
      (place) => decode(getJson(`/api/v1/places/${encodeURIComponent(place.id)}`), decodeSchema(PlaceDetailSchema)),
      { concurrency: 5 }
    )
    return { seed, route, ciphers: cipherRoute(route, seed), details, collection, land }
  })

export type { FeatureCollection, PlaceDetail, SignalFeature }
