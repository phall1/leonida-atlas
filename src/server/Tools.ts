import { Effect, Schema } from "effect"
import { Tool, Toolkit } from "effect/ai"
import { Region } from "../domain/Atlas.ts"
import {
  AtlasUnavailable,
  AreaParams,
  AreaReport,
  Catalog,
  NearbyParams,
  NoRoute,
  Overview,
  PlaceDetail,
  PlaceHit,
  PlaceNotFound,
  PlannerParams,
  PlannerResult,
  Route,
  RouteParams,
  SearchParams,
  SearchResult,
  SpeciesParams,
  SpeciesResult,
  SuggestParams,
  SuggestResult,
  TourParams,
  TourResult,
  VehicleParams,
  VehicleResult,
  WeaponParams,
  WeaponResult
} from "../domain/Queries.ts"
import { Atlas } from "../atlas/Atlas.ts"
import { EntityDetail, EntityNotFound, EntityPage, EntityQuery, TypesResult } from "../domain/Knowledge.ts"

/** Every tool only reads the atlas. */
const annotate = <T extends Tool.Any>(tool: T, title: string): T =>
  tool
    .annotate(Tool.Title, title)
    .annotate(Tool.Readonly, true)
    .annotate(Tool.Destructive, false)
    .annotate(Tool.Idempotent, true)
    .annotate(Tool.OpenWorld, false) as T

export const Suggest = annotate(
  Tool.make("suggest", {
    description:
      "Turn a player's goal into concrete options on the map. Use this first for open requests such as 'I want a car', 'I need to do a robbery', 'lose the cops', 'make money', 'something fun nearby'. Returns ranked categories with the nearest places and matching vehicles.",
    parameters: SuggestParams,
    success: SuggestResult,
    failure: AtlasUnavailable,
    failureMode: "return"
  }),
  "Suggest options for a goal"
)

export const Search = annotate(
  Tool.make("search_places", {
    description:
      "Full-text search over every place in Leonida: names, categories, areas, vehicle models, codes and real-world counterparts. Optionally restrict by layer or category and rank by distance from a point.",
    parameters: SearchParams,
    success: SearchResult,
    failure: AtlasUnavailable,
    failureMode: "return"
  }),
  "Search places"
)

export const Nearby = annotate(
  Tool.make("nearby", {
    description: "List places within a radius of a point (game metres), nearest first, optionally filtered by layer or category.",
    parameters: NearbyParams,
    success: Schema.Array(PlaceHit),
    failure: AtlasUnavailable,
    failureMode: "return"
  }),
  "Places near a point"
)

export const GetPlace = annotate(
  Tool.make("get_place", {
    description: "Full detail for one place by id: description, hint, codes, challenges, linked vehicle, sources, and what else is nearby.",
    parameters: Schema.Struct({ id: Schema.String }),
    success: PlaceDetail,
    failure: Schema.Union([PlaceNotFound, AtlasUnavailable]),
    failureMode: "return"
  }),
  "Place detail"
)

export const FindVehicles = annotate(
  Tool.make("find_vehicles", {
    description:
      "Look up vehicles by name, make, model or class and see where each one spawns (game-file spawn points), nearest first when a point is given.",
    parameters: VehicleParams,
    success: VehicleResult,
    failure: AtlasUnavailable,
    failureMode: "return"
  }),
  "Find vehicles"
)

export const FindWeapons = annotate(
  Tool.make("find_weapons", {
    description: "List GTA VI weapons by name, manufacturer or class, with the nearest gun stores and ranges.",
    parameters: WeaponParams,
    success: WeaponResult,
    failure: AtlasUnavailable,
    failureMode: "return"
  }),
  "Find weapons"
)

export const FindWildlife = annotate(
  Tool.make("find_wildlife", {
    description: "Find animal species (hunting, fishing, photography, legendary animals) and the habitats where they spawn.",
    parameters: SpeciesParams,
    success: SpeciesResult,
    failure: AtlasUnavailable,
    failureMode: "return"
  }),
  "Find wildlife"
)

export const DescribeArea = annotate(
  Tool.make("describe_area", {
    description: "What is around a point: the area's name, nearby regions, counts of every kind of place and the notable ones.",
    parameters: AreaParams,
    success: AreaReport,
    failure: AtlasUnavailable,
    failureMode: "return"
  }),
  "Describe an area"
)

export const FindRegions = annotate(
  Tool.make("find_regions", {
    description: "Find counties, cities, districts, neighbourhoods and islands of Leonida by name, with their coordinates.",
    parameters: Schema.Struct({ q: Schema.optionalKey(Schema.String) }),
    success: Schema.Array(Region),
    failure: AtlasUnavailable,
    failureMode: "return"
  }),
  "Find regions"
)

export const PlanRoute = annotate(
  Tool.make("plan_route", {
    description: "Driving route between two points over the game's road network: distance, drive time, path and the areas it passes through.",
    parameters: RouteParams,
    success: Route,
    failure: Schema.Union([NoRoute, AtlasUnavailable]),
    failureMode: "return"
  }),
  "Plan a route"
)

export const GetOverview = annotate(
  Tool.make("overview", {
    description: "What this atlas contains: counts per layer, data sources and licences.",
    parameters: Tool.EmptyParams,
    success: Overview,
    failure: AtlasUnavailable,
    failureMode: "return"
  }),
  "Atlas overview"
)

export const ListCatalog = annotate(
  Tool.make("list_categories", {
    description: "Every layer and category id (with counts), for filtering other tools.",
    parameters: Tool.EmptyParams,
    success: Catalog,
    failure: AtlasUnavailable,
    failureMode: "return"
  }),
  "List layers and categories"
)

export const ListTypes = annotate(
  Tool.make("list_entity_types", {
    description:
      "The knowledge layer's entity types (vehicle, robbery, mission, chapter, property, character, weapon, reward, collectible, business, species, region, equipment, mechanic), the facts each can carry, and how many records actually know each fact. Call this first to see what can be answered and what is unknown.",
    parameters: Tool.EmptyParams,
    success: TypesResult,
    failure: AtlasUnavailable,
    failureMode: "return"
  }),
  "List entity types and data coverage"
)

export const FindEntities = annotate(
  Tool.make("find_entities", {
    description:
      "Filter, sort and page entities with provenance. Every fact has a status (confirmed, community-reported, estimated, speculative, unknown) and a source; unknown facts are null, never guessed. `coverage` tells you how many matches know the sort/filter key. Examples: {type:'vehicle', where:'mapGroups=Hyper', chapter:3}; {type:'property', sort:'vehicleCapacity'}; {type:'robbery', sort:'payoutMax'}; {type:'property', where:'price<=500000', sort:'price', order:'asc'} (where also takes !=, >, >=, <, <=); {type:'mission', inChapter:3, sort:'order', order:'asc'} (the missions of Chapter 3; chapter:3 means available by Chapter 3); {completedMission:'mission:credit-check', type:'vehicle'}; add fields:'payoutMax,securityLevel' to keep results small.",
    parameters: EntityQuery,
    success: EntityPage,
    failure: AtlasUnavailable,
    failureMode: "return"
  }),
  "Find entities"
)

export const GetEntity = annotate(
  Tool.make("get_entity", {
    description:
      "One entity by id (e.g. 'vehicle:thrax', 'chapter:3', 'mission:the-cartel-heist', 'robbery:native_big_bank_4e0ef11d') or canonical URL, with all facts (unknown ones listed), relations resolved to names and URLs, reverse relations and citations. Cite the entity's `url`.",
    parameters: Schema.Struct({ id: Schema.String }),
    success: EntityDetail,
    failure: Schema.Union([EntityNotFound, AtlasUnavailable]),
    failureMode: "return"
  }),
  "Entity detail"
)

export const AtlasToolkit = Toolkit.make(
  annotate(Tool.make("plan_player_state", {
    description: "Evaluate a goal against player progress, inventory and sourced requirements. Use chapter-plan for the chapter-limited hypercar, truck, storage and payout comparison. Unknown access or metrics cannot establish an obtainable winner.",
    parameters: PlannerParams,
    success: PlannerResult,
    failure: AtlasUnavailable,
    failureMode: "return"
  }), "Plan from player state"),
  annotate(Tool.make("plan_tour", {
    description: "Order a bounded set of mapped stops from a starting position by shortest total road distance. Driving times are estimates. Supply found collectibles to skip them.",
    parameters: TourParams,
    success: TourResult,
    failure: Schema.Union([NoRoute, PlaceNotFound, AtlasUnavailable]),
    failureMode: "return"
  }), "Optimize a road tour"),
  ListTypes,
  FindEntities,
  GetEntity,
  Suggest,
  Search,
  Nearby,
  GetPlace,
  FindVehicles,
  FindWeapons,
  FindWildlife,
  DescribeArea,
  FindRegions,
  PlanRoute,
  GetOverview,
  ListCatalog
)

export const AtlasToolkitLayer = AtlasToolkit.toLayer(
  Effect.gen(function*() {
    const atlas = yield* Atlas
    return AtlasToolkit.of({
      plan_player_state: atlas.plan,
      plan_tour: atlas.tour,
      suggest: atlas.suggest,
      search_places: atlas.search,
      nearby: atlas.nearby,
      get_place: ({ id }) => atlas.place(id),
      find_vehicles: atlas.vehicles,
      find_weapons: atlas.weapons,
      find_wildlife: atlas.wildlife,
      describe_area: atlas.area,
      find_regions: ({ q }) => atlas.regions(q),
      plan_route: atlas.route,
      overview: () => atlas.overview,
      list_categories: () => atlas.catalog,
      list_entity_types: () => atlas.types,
      find_entities: atlas.entities,
      get_entity: ({ id }) => atlas.entity(id)
    })
  })
)
