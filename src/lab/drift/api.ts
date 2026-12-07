import { Effect, Schema } from "effect"
import { Place, Source } from "../../domain/Atlas.ts"
import { PlaceHit } from "../../domain/Queries.ts"
import { decodeLand, type LandCollection } from "./geo.ts"
import {
  cipherRoute,
  eligibleSignals,
  generateRoute,
  STOP_COUNT,
  type Cipher,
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

const PlaceDetailSchema = Schema.Struct({
  hit: Schema.Struct({
    place: Place.mapFields((fields) => ({
      id: fields.id, name: fields.name, area: fields.area,
      description: fields.description, confidence: fields.confidence
    })),
    url: PlaceHit.fields.url,
    categoryName: PlaceHit.fields.categoryName
  }),
  sources: Schema.Array(Source)
})

export type PlaceDetail = typeof PlaceDetailSchema.Type

export interface Expedition {
  readonly seed: string
  readonly signals: ReadonlyArray<SignalPlace>
  readonly route: ReadonlyArray<SignalPlace>
  readonly ciphers: ReadonlyArray<Cipher>
  readonly details: ReadonlyArray<PlaceDetail>
}

export class DriftApiError extends Schema.TaggedError<DriftApiError, { readonly brand: unique symbol }>()("DriftApiError", {
  reason: Schema.String
}) {}

const getJson = (url: string) =>
  Effect.tryPromise({
    try: async (signal) => {
      const response = await fetch(url, {
        headers: { accept: "application/json" },
        signal: AbortSignal.any([signal, AbortSignal.timeout(12_000)])
      })
      if (!response.ok) throw new Error(`Atlas returned HTTP ${response.status} for ${url}`)
      return await response.json() as unknown
    },
    catch: (cause) => new DriftApiError({ reason: `The Atlas transmission could not be received: ${String(cause)}` })
  })

const decode = <A>(url: string, parse: (value: unknown) => A) =>
  getJson(url).pipe(Effect.flatMap((value) => Effect.try({
    try: () => parse(value),
    catch: () => new DriftApiError({ reason: `Unexpected Atlas response from ${url}` })
  })))

export const loadCoastline: Effect.Effect<LandCollection, DriftApiError> = decode("/basemap/land.geojson", decodeLand)

const getAtlas = <A>(url: string, schema: Schema.Decoder<A>) =>
  getJson(url).pipe(
    Effect.flatMap(Schema.decodeUnknownEffect(schema)),
    Effect.mapError(() => new DriftApiError({ reason: `Could not read Atlas data from ${url}` }))
  )

export const loadExpedition = (seed: string): Effect.Effect<Expedition, DriftApiError> =>
  Effect.gen(function*() {
    const collection = yield* getAtlas("/api/v1/layers/collectibles/features", FeatureCollectionSchema)
    const signals = eligibleSignals(collection.features)
    if (signals.length < STOP_COUNT) return yield* new DriftApiError({ reason: "The Atlas feed has too few distinct collectible names" })
    const route = generateRoute(signals, seed)
    const details = yield* Effect.forEach(
      route,
      (place) => getAtlas(`/api/v1/places/${encodeURIComponent(place.id)}`, PlaceDetailSchema),
      { concurrency: 5 }
    )
    if (details.some((detail, index) => detail.hit.place.id !== route[index]?.id || detail.hit.place.name.trim() !== route[index]?.name)) {
      return yield* new DriftApiError({ reason: "Atlas records changed during tuning" })
    }
    return { seed, signals, route, ciphers: cipherRoute(route, seed), details }
  })
