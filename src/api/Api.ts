import { Schema } from "effect"
import { HttpApi, HttpApiEndpoint, HttpApiGroup, OpenApi } from "effect/http-api"
import { Region } from "../domain/Atlas.ts"
import {
  AreaReport,
  AtlasUnavailable,
  Catalog,
  NoRoute,
  Overview,
  PlaceDetail,
  PlaceHit,
  PlaceNotFound,
  Route,
  SearchResult,
  SpeciesResult,
  SuggestResult,
  VehicleResult,
  WeaponResult
} from "../domain/Queries.ts"

/** Query strings are text; these decode numbers from them. */
const Num = Schema.NumberFromString.check(Schema.isFinite())
const Limit = Schema.NumberFromString.check(Schema.isInt(), Schema.isBetween({ minimum: 1, maximum: 200 }))
const Bool = Schema.Literals(["true", "false"])

const NearQuery = {
  x: Schema.optional(Num),
  y: Schema.optional(Num)
}

export class AtlasGroup extends HttpApiGroup.make("atlas")
  .add(
    HttpApiEndpoint.get("overview", "/overview", { success: Overview, error: AtlasUnavailable }),
    HttpApiEndpoint.get("catalog", "/catalog", { success: Catalog, error: AtlasUnavailable }),
    HttpApiEndpoint.get("search", "/search", {
      query: {
        q: Schema.String,
        layer: Schema.optional(Schema.String),
        category: Schema.optional(Schema.String),
        limit: Schema.optional(Limit),
        ...NearQuery
      },
      success: SearchResult,
      error: AtlasUnavailable
    }),
    HttpApiEndpoint.get("nearby", "/nearby", {
      query: {
        x: Num,
        y: Num,
        radius: Schema.optional(Num),
        layer: Schema.optional(Schema.String),
        category: Schema.optional(Schema.String),
        limit: Schema.optional(Limit)
      },
      success: Schema.Array(PlaceHit),
      error: AtlasUnavailable
    }),
    HttpApiEndpoint.get("place", "/places/:id", {
      params: { id: Schema.String },
      success: PlaceDetail,
      error: [PlaceNotFound, AtlasUnavailable]
    }),
    HttpApiEndpoint.get("suggest", "/suggest", {
      query: { goal: Schema.String, limit: Schema.optional(Limit), ...NearQuery },
      success: SuggestResult,
      error: AtlasUnavailable
    }),
    HttpApiEndpoint.get("vehicles", "/vehicles", {
      query: {
        q: Schema.optional(Schema.String),
        vehicleClass: Schema.optional(Schema.String),
        minSwankness: Schema.optional(Limit),
        onlySpawnable: Schema.optional(Bool),
        limit: Schema.optional(Limit),
        ...NearQuery
      },
      success: VehicleResult,
      error: AtlasUnavailable
    }),
    HttpApiEndpoint.get("weapons", "/weapons", {
      query: { q: Schema.optional(Schema.String), weaponClass: Schema.optional(Schema.String), ...NearQuery },
      success: WeaponResult,
      error: AtlasUnavailable
    }),
    HttpApiEndpoint.get("wildlife", "/wildlife", {
      query: { q: Schema.optional(Schema.String), limit: Schema.optional(Limit), ...NearQuery },
      success: SpeciesResult,
      error: AtlasUnavailable
    }),
    HttpApiEndpoint.get("area", "/area", {
      query: { x: Num, y: Num, radius: Schema.optional(Num) },
      success: AreaReport,
      error: AtlasUnavailable
    }),
    HttpApiEndpoint.get("regions", "/regions", {
      query: { q: Schema.optional(Schema.String) },
      success: Schema.Array(Region),
      error: AtlasUnavailable
    }),
    HttpApiEndpoint.get("route", "/route", {
      query: { fromX: Num, fromY: Num, toX: Num, toY: Num },
      success: Route,
      error: [NoRoute, AtlasUnavailable]
    }),
    HttpApiEndpoint.get("layerFeatures", "/layers/:layer/features", {
      params: { layer: Schema.String },
      success: Schema.Struct({
        type: Schema.Literal("FeatureCollection"),
        features: Schema.Array(
          Schema.Struct({
            type: Schema.Literal("Feature"),
            id: Schema.String,
            geometry: Schema.Struct({ type: Schema.Literal("Point"), coordinates: Schema.Tuple([Schema.Finite, Schema.Finite]) }),
            properties: Schema.Struct({ id: Schema.String, name: Schema.String, category: Schema.String, layer: Schema.String })
          })
        )
      }),
      error: AtlasUnavailable
    })
  )
  .prefix("/api")
{}

export class LeonidaApi extends HttpApi.make("leonida-atlas")
  .add(AtlasGroup)
  .annotateMerge(
    OpenApi.annotations({
      title: "Leonida Atlas API",
      description:
        "Every known place in GTA VI's Leonida: collectibles, stunts, robberies, shops, vehicle spawns, wildlife and landmarks, with search, nearby, routing and goal suggestions. Coordinates are game-world metres (x east, y north). The same operations are available as MCP tools at /mcp."
    })
  )
{}
