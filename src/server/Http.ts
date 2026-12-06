import { Effect, Layer } from "effect"
import { McpProtocol, McpServer } from "effect/ai"
import { HttpRouter, HttpServerResponse } from "effect/http"
import { HttpApiBuilder, HttpApiError, HttpApiScalar } from "effect/http-api"
import { LeonidaApi } from "../api/Api.ts"
import { Atlas } from "../atlas/Atlas.ts"
import { NAME, TAGLINE, VERSION } from "./Discovery.ts"
import { Site } from "./Site.ts"
import { AtlasToolkit, AtlasToolkitLayer } from "./Tools.ts"

const near = (q: { readonly x?: number | undefined; readonly y?: number | undefined }) =>
  q.x !== undefined && q.y !== undefined ? { near: { x: q.x, y: q.y } } : {}

/** Drops keys whose value is undefined, for exact optional properties. */
const defined = <T extends Record<string, unknown>>(value: T) =>
  Object.fromEntries(Object.entries(value).filter(([, v]) => v !== undefined)) as { [K in keyof T]: Exclude<T[K], undefined> }

const AtlasHandlers = HttpApiBuilder.group(
  LeonidaApi,
  "atlas",
  Effect.fn(function*(handlers) {
    const atlas = yield* Atlas
    return handlers.handleAll({
      plan: ({ query }) => atlas.plan(defined({
        goal: query.goal, access: query.access, state: defined({ chapter: query.chapter }), target: query.target, limit: query.limit, offset: query.offset
      })),
      planState: ({ payload }) => atlas.plan(payload),
      tour: ({ query }) => atlas.tour(query.request),
      tourState: ({ payload }) => atlas.tour(payload),
      overview: () => atlas.overview,
      catalog: () => atlas.catalog,
      search: ({ query }) => atlas.search(defined({ q: query.q, layer: query.layer, category: query.category, limit: query.limit, ...near(query) })),
      nearby: ({ query }) => atlas.nearby(defined(query)),
      place: ({ params }) => atlas.place(params.id),
      suggest: ({ query }) => atlas.suggest(defined({ goal: query.goal, limit: query.limit, ...near(query) })),
      vehicles: ({ query }) =>
        atlas.vehicles(defined({
          q: query.q,
          vehicleClass: query.vehicleClass,
          minSwankness: query.minSwankness,
          onlySpawnable: query.onlySpawnable === undefined ? undefined : query.onlySpawnable === "true",
          limit: query.limit,
          ...near(query)
        })),
      weapons: ({ query }) => atlas.weapons(defined({ q: query.q, weaponClass: query.weaponClass, ...near(query) })),
      wildlife: ({ query }) => atlas.wildlife(defined({ q: query.q, limit: query.limit, ...near(query) })),
      area: ({ query }) => atlas.area(defined(query)),
      regions: ({ query }) => atlas.regions(query.q),
      route: ({ query }) => atlas.route({ from: { x: query.fromX, y: query.fromY }, to: { x: query.toX, y: query.toY } }),
      types: () => atlas.types,
      entities: ({ query }) =>
        atlas.entities(defined({
          ...query,
          strictChapter: query.strictChapter === undefined ? undefined : query.strictChapter === "true"
        })),
      entity: ({ params }) => atlas.entity(params.id),
      layerFeatures: ({ params }) =>
        atlas.layerFeatures(params.layer).pipe(Effect.map((features) => ({ type: "FeatureCollection" as const, features })))
    })
  })
)

/**
 * MCP over Streamable HTTP. The 2026-07-28 revision is stateless; the 2025
 * revisions keep sessions in the isolate's memory. A client whose session
 * lands on another isolate gets 404 and, per the spec, initializes again;
 * every tool is read-only, so nothing is lost.
 */
const Mcp = McpServer.layerHttp({
  name: "leonida-atlas",
  version: VERSION,
  description: `${NAME}: ${TAGLINE}`,
  instructions:
    "Read-only GTA VI data. For facts about vehicles, robberies, missions, chapters, properties and characters: call `list_entity_types` to see what is known, then `find_entities` (filter/sort; read `coverage`) and `get_entity` (relations and citations). Every fact has a status and source; `unknown` means no source has it, so report it as unknown and never guess. Cite each record's `url`. For places: `suggest`, `search_places`, `get_place`, `nearby`, `plan_route`. Coordinates are game-world metres (x east, y north).",
  path: "/mcp",
  protocols: [McpProtocol.v2026_07_28, McpProtocol.v2025_11_25, McpProtocol.v2025_06_18, McpProtocol.v2025_03_26],
  allowSubscriptions: false,
  registrations: McpServer.toolkit(AtlasToolkit).pipe(Layer.provide(AtlasToolkitLayer))
})

/**
 * A request the API cannot decode (a bad query value, an out-of-range limit)
 * gets a JSON 400 that says which part was wrong, instead of an empty body.
 */
const BadRequestAsJson = HttpRouter.middleware(
  (app) =>
    app.pipe(
      Effect.catchDefect((defect) =>
        HttpApiError.HttpApiSchemaError.is(defect) && defect.kind !== "Body" && defect.kind !== "ResponseHeaders"
          ? Effect.succeed(HttpServerResponse.jsonUnsafe(
            { _tag: "BadRequest", part: defect.kind, message: defect.cause.message, hint: "See /openapi.json for every parameter and its allowed values." },
            { status: 400, headers: { "access-control-allow-origin": "*" } }
          ))
          : Effect.die(defect)
      )
    ),
  { global: true }
)

/** Every route: the HTTP API, its docs, the MCP server, and the pages and discovery documents. Needs `Atlas`. */
export const Routes = Layer.mergeAll(
  HttpApiBuilder.layer(LeonidaApi, { openapiPath: "/api/openapi.json" }).pipe(Layer.provide(AtlasHandlers)),
  HttpApiScalar.layer(LeonidaApi, { path: "/api/docs" }),
  Mcp,
  Site
).pipe(Layer.provide(BadRequestAsJson))
