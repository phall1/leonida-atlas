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
  PlannerGoal,
  PlannerParams,
  PlannerResult,
  PlayerState,
  Route,
  SearchResult,
  SpeciesResult,
  SuggestResult,
  TourParams,
  TourResult,
  VehicleResult,
  WeaponResult
} from "../domain/Queries.ts"
import { EntityDetail, EntityNotFound, EntityPage, EntityType, TypesResult, Verification } from "../domain/Knowledge.ts"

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
    HttpApiEndpoint.get("plan", "/plan", {
      query: {
        goal: PlannerGoal,
        access: Schema.optional(PlannerParams.fields.access.schema),
        chapter: Schema.optional(Schema.fromJsonString(PlayerState.fields.chapter.schema)),
        target: Schema.optional(PlannerParams.fields.target.schema),
        offset: Schema.optional(Schema.fromJsonString(PlannerParams.fields.offset.schema)),
        limit: Schema.optional(Schema.fromJsonString(PlannerParams.fields.limit.schema))
      },
      success: PlannerResult,
      error: AtlasUnavailable
    }).annotate(OpenApi.Description, "Evaluate a goal from a chapter alone. Omitted player information stays unknown. Use POST /api/plan for full state."),
    HttpApiEndpoint.post("planState", "/plan", {
      payload: PlannerParams, success: PlannerResult, error: AtlasUnavailable
    }).annotate(OpenApi.Description, "Evaluate a player's goal without changing state. Results distinguish known gates from missing evidence and link the records used."),
    HttpApiEndpoint.get("tour", "/plan/tour", {
      query: { request: Schema.fromJsonString(TourParams).pipe(Schema.annotateEncoded({ description: "URL-encoded JSON with the same fields as the POST body." })) },
      success: TourResult, error: [NoRoute, PlaceNotFound, AtlasUnavailable]
    }).annotate(OpenApi.Description, "Optimize a multi-stop road tour. POST the same request as JSON for larger itineraries."),
    HttpApiEndpoint.post("tourState", "/plan/tour", {
      payload: TourParams, success: TourResult, error: [NoRoute, PlaceNotFound, AtlasUnavailable]
    }).annotate(OpenApi.Description, "Find the shortest road-distance order for the requested stops. Time is modeled, not measured in traffic."),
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
    HttpApiEndpoint.get("types", "/types", {
      success: TypesResult,
      error: AtlasUnavailable
    }).annotate(OpenApi.Description, "Every entity type, the facts each can carry, and how many records actually know each fact (known/unknown). Read this first to see what can and cannot be answered."),
    HttpApiEndpoint.get("entities", "/entities", {
      query: {
        type: Schema.optional(EntityType.annotate({ description: "Entity type. See /api/types for what each type records." })),
        q: Schema.optional(Schema.String.annotate({ description: "Words to match in name, summary and facts, e.g. 'Emerus', 'bank', 'truck'" })),
        chapter: Schema.optional(Schema.NumberFromString.check(Schema.isInt(), Schema.isBetween({ minimum: 1, maximum: 20 })).pipe(Schema.annotateEncoded({
          description: "Available BY this chapter (Chapters 1..N). Records whose chapter no source gives are kept and counted in `coverage` unless strictChapter=true. For exactly one chapter use inChapter."
        }))),
        strictChapter: Schema.optional(Bool.pipe(Schema.annotateEncoded({ description: "With chapter: drop records whose chapter is unknown" }))),
        inChapter: Schema.optional(Schema.NumberFromString.check(Schema.isInt(), Schema.isBetween({ minimum: 1, maximum: 20 })).pipe(Schema.annotateEncoded({
          description: "Exactly this chapter, e.g. inChapter=3&type=mission&sort=order&order=asc for the missions of Chapter 3"
        }))),
        completedMission: Schema.optional(Schema.String.annotate({ description: "A mission id or name just completed, e.g. mission:credit-check; sets chapter to that mission's chapter (reported in coverage)" })),
        status: Schema.optional(Verification.annotate({ description: "Only records with at least one fact of this status" })),
        has: Schema.optional(Schema.String.annotate({ description: "Only records where this fact key is known, e.g. payoutMax" })),
        where: Schema.optional(Schema.String.annotate({ description: "Fact filter: key=value or key!=value (case-insensitive), or a numeric range key>n, key>=n, key<n, key<=n. E.g. mapGroups=Hyper, securityLevel=high, chapter=3, payoutMax>=100000, price<50000. Unknown values never match." })),
        sort: Schema.optional(Schema.String.annotate({ description: "Fact key to sort by, e.g. payoutMax, vehicleCapacity, order. Unknown values sort last, never as zero." })),
        order: Schema.optional(Schema.Literals(["asc", "desc"]).annotate({ description: "Sort direction (default desc)" })),
        limit: Schema.optional(Schema.NumberFromString.check(Schema.isInt(), Schema.isBetween({ minimum: 1, maximum: 100 })).pipe(Schema.annotateEncoded({ description: "Page size, 1-100 (default 20); follow nextOffset for more" }))),
        offset: Schema.optional(Schema.NumberFromString.check(Schema.isInt(), Schema.isGreaterThanOrEqualTo(0)).pipe(Schema.annotateEncoded({ description: "Start of the page" }))),
        fields: Schema.optional(Schema.String.annotate({ description: "Comma-separated fact keys to return (drops other facts and relations), e.g. payoutMax,securityLevel" }))
      },
      success: EntityPage,
      error: AtlasUnavailable
    }).annotate(
      OpenApi.Description,
      "Filter, sort and page entities (vehicles, robberies, missions, properties, characters...). `coverage` says how many matches actually know the sort/filter keys: unknown values sort last and are never treated as zero. Examples: ?type=vehicle&where=mapGroups=Hyper&chapter=3 ; ?type=property&sort=vehicleCapacity ; ?type=robbery&sort=payoutMax&limit=10 ; ?type=mission&inChapter=3&sort=order&order=asc (the missions of Chapter 3; chapter=3 means available by Chapter 3) ; ?type=robbery&sort=payoutMax&fields=payoutMax,securityLevel"
    ),
    HttpApiEndpoint.get("entity", "/entities/:id", {
      params: { id: Schema.String },
      success: EntityDetail,
      error: [EntityNotFound, AtlasUnavailable]
    }).annotate(OpenApi.Description, "One entity with every fact (unknown ones included), every relation resolved, reverse relations, and citations. Ids look like vehicle:thrax, robbery:native_big_bank_4e0ef11d, mission:credit-check, chapter:3."),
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
      version: "1.0.0",
      description:
        "Every known place in GTA VI's Leonida (collectibles, stunts, robberies, shops, vehicle spawns, wildlife, landmarks) plus a knowledge layer of entities (vehicles, robbery targets, missions, chapters, properties, characters, weapons, rewards) whose facts each carry a source and a verification status. Missing facts are `unknown`, never guessed. Public, read-only, no key, CORS open. `/api/v1/...` is the stable alias of `/api/...`. Coordinates are game-world metres (x east, y north). The same operations are MCP tools at /mcp; docs for agents at /llms.txt."
    })
  )
{}
