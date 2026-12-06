import { Effect, Layer } from "effect"
import { McpProtocol, McpServer } from "effect/ai"
import { HttpRouter, HttpServerResponse } from "effect/http"
import { HttpApiBuilder, HttpApiScalar } from "effect/http-api"
import { LeonidaApi } from "../api/Api.ts"
import { Atlas } from "../atlas/Atlas.ts"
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
      layerFeatures: ({ params }) =>
        atlas.layerFeatures(params.layer).pipe(Effect.map((features) => ({ type: "FeatureCollection" as const, features })))
    })
  })
)

const llms = (origin: string) => `# Leonida Atlas

> Every known place in GTA VI's state of Leonida — collectibles, stunts, robberies, shops, vehicle spawns, wildlife habitats, landmarks — as a read-only HTTP API and MCP server.

Coordinates are game-world metres: x grows east, y grows north. Vice City downtown is near (1400, 2800).

## MCP
- Endpoint: ${origin}/mcp (Streamable HTTP; protocols 2026-07-28, 2025-11-25, 2025-06-18, 2025-03-26)
- Tools: suggest, search_places, nearby, get_place, find_vehicles, find_weapons, find_wildlife, describe_area, find_regions, plan_route, overview, list_categories

## HTTP API
- OpenAPI: ${origin}/api/openapi.json
- Reference: ${origin}/api/docs
- Goal → options: ${origin}/api/suggest?goal=fast+car&x=1400&y=2800
- Search: ${origin}/api/search?q=gun+store
- Place: ${origin}/api/places/{id}
- Route: ${origin}/api/route?fromX=1400&fromY=2800&toX=-6500&toY=3967

## Data
Sources and licences: ${origin}/api/overview
`

const Extras = HttpRouter.use((router) =>
  Effect.gen(function*() {
    const text = (body: string, contentType: string) =>
      HttpServerResponse.text(body, { contentType, headers: { "cache-control": "public, max-age=300" } })
    yield* router.add("GET", "/llms.txt", (request) => Effect.succeed(text(llms(new URL(request.url, "http://localhost").origin), "text/plain; charset=utf-8")))
    yield* router.add("GET", "/api/health", Effect.succeed(HttpServerResponse.jsonUnsafe({ status: "ok" })))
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
  version: "1.0.0",
  description: "Every known place in GTA VI's Leonida, searchable by goal, name, area or position.",
  instructions:
    "Coordinates are game-world metres (x east, y north). Start open requests with `suggest`; use `search_places` for names, `get_place` for detail and `plan_route` to get there.",
  path: "/mcp",
  protocols: [McpProtocol.v2026_07_28, McpProtocol.v2025_11_25, McpProtocol.v2025_06_18, McpProtocol.v2025_03_26],
  allowSubscriptions: false,
  registrations: McpServer.toolkit(AtlasToolkit).pipe(Layer.provide(AtlasToolkitLayer))
})

/** Every route: the HTTP API, its docs, the MCP server and llms.txt. Needs `Atlas`. */
export const Routes = Layer.mergeAll(
  HttpApiBuilder.layer(LeonidaApi, { openapiPath: "/api/openapi.json" }).pipe(Layer.provide(AtlasHandlers)),
  HttpApiScalar.layer(LeonidaApi, { path: "/api/docs" }),
  Mcp,
  Extras
)
