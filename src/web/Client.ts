import { Context, Layer } from "effect"
import { HttpApiClient } from "effect/http-api"
import { UiHttpApi } from "effect/ui"
import { LeonidaApi } from "../api/Api.ts"

/** The typed client for the same `LeonidaApi` the Worker serves. */
export class AtlasClient extends Context.Service<AtlasClient, HttpApiClient.ForApi<typeof LeonidaApi>>()("leonida/web/AtlasClient") {
  static readonly layer = Layer.effect(AtlasClient, HttpApiClient.make(LeonidaApi, { baseUrl: globalThis.location?.origin ?? "" }))
}

const target = { api: LeonidaApi, client: AtlasClient, group: "atlas" } as const

export class LoadCatalog extends UiHttpApi.QueryService<LoadCatalog>()("atlas/LoadCatalog", {
  ...target,
  endpoint: "catalog",
  staleTime: "1 hour"
}) {}

export class Search extends UiHttpApi.CommandService<Search>()("atlas/Search", { ...target, endpoint: "search", mode: "switch" }) {}
export class Suggest extends UiHttpApi.CommandService<Suggest>()("atlas/Suggest", { ...target, endpoint: "suggest", mode: "switch" }) {}
export class GetPlace extends UiHttpApi.CommandService<GetPlace>()("atlas/GetPlace", { ...target, endpoint: "place", mode: "switch" }) {}
export class PlanRoute extends UiHttpApi.CommandService<PlanRoute>()("atlas/PlanRoute", { ...target, endpoint: "route", mode: "switch" }) {}

export class Nearby extends UiHttpApi.CommandService<Nearby>()("atlas/Nearby", { ...target, endpoint: "nearby", mode: "switch" }) {}
/** The knowledge layer: entities matching the search, and one entity in full (several at once for a place card). */
export class FindEntities extends UiHttpApi.CommandService<FindEntities>()("atlas/FindEntities", { ...target, endpoint: "entities", mode: "switch" }) {}
/** The player-state planner: what a chapter opens up, ranked. */
export class Plan extends UiHttpApi.CommandService<Plan>()("atlas/Plan", { ...target, endpoint: "plan", mode: "switch" }) {}
export class GetEntity extends UiHttpApi.CommandService<GetEntity>()("atlas/GetEntity", { ...target, endpoint: "entity", mode: "concurrent" }) {}

export const ClientLayer = Layer.mergeAll(
  LoadCatalog.layer,
  Search.layer,
  Suggest.layer,
  GetPlace.layer,
  PlanRoute.layer,
  Nearby.layer,
  FindEntities.layer,
  GetEntity.layer,
  Plan.layer
).pipe(
  Layer.provideMerge(AtlasClient.layer)
)
