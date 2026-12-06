import { SqliteClient } from "@effect/sql-sqlite-bun"
import { beforeAll, describe, expect, test } from "bun:test"
import { Effect, Layer } from "effect"
import { HttpRouter, HttpServer } from "effect/http"
import { Database } from "bun:sqlite"
import { atlasToSql, STATEMENT_SEPARATOR } from "../scripts/build/sql.ts"
import { Atlas, RoadGraph } from "../src/atlas/Atlas.ts"
import type { AtlasData } from "../src/domain/Atlas.ts"
import { Routes } from "../src/server/Http.ts"

const root = new URL("../", import.meta.url).pathname
const file = `${root}.cache/test-atlas.db`

beforeAll(async () => {
  const atlas = (await Bun.file(`${root}data/atlas.json`).json()) as AtlasData
  const sql = atlasToSql(atlas, await Bun.file(`${root}src/atlas/schema.sql`).text(), "test")
  await Bun.write(file, "")
  const db = new Database(file)
  db.transaction(() => {
    for (const statement of sql.split(STATEMENT_SEPARATOR)) if (statement.trim()) db.run(statement)
  })()
  db.close()
})

const AtlasLive = () =>
  Atlas.layer.pipe(Layer.provide(SqliteClient.layer({ filename: file, readonly: true })), Layer.provide(RoadGraph.layerBun()))

const run = <A, E>(effect: Effect.Effect<A, E, Atlas>) => Effect.runPromise(effect.pipe(Effect.provide(AtlasLive())))

const viceBeach = { x: 1400, y: 2800 }

describe("Atlas", () => {
  test("search ranks the matching category first", async () => {
    const result = await run(Atlas.use((a) => a.search({ q: "gun store", limit: 5 })))
    expect(result.hits.length).toBeGreaterThan(0)
    expect(result.hits.every((h) => h.place.category === "gun-stores")).toBe(true)
  })

  test("suggest turns a goal into options and vehicles, nearest first", async () => {
    const result = await run(Atlas.use((a) => a.suggest({ goal: "I want a fast car", near: viceBeach, limit: 3 })))
    expect(result.options[0]?.category.layer).toBe("vehicles")
    expect(result.vehicles.length).toBeGreaterThan(0)
    expect(result.vehicles.every((v) => v.vehicle.vehicleClass.toLowerCase().includes("super"))).toBe(true)
    const distances = result.options[0]!.places.map((p) => p.distance ?? 0)
    expect([...distances].sort((a, b) => a - b)).toEqual(distances)
  })

  test("robbery goals point at the robberies layer", async () => {
    const result = await run(Atlas.use((a) => a.suggest({ goal: "I need to do a robbery" })))
    expect(result.options.some((o) => o.category.layer === "robberies")).toBe(true)
  })

  test("an unknown place fails with PlaceNotFound", async () => {
    const error = await run(Atlas.use((a) => a.place("nope")).pipe(Effect.flip))
    expect(error._tag).toBe("PlaceNotFound")
  })

  test("a route follows the road network", async () => {
    const route = await run(Atlas.use((a) => a.route({ from: viceBeach, to: { x: -6500, y: 3967 } })))
    expect(route.distance).toBeGreaterThan(route.straight)
    expect(route.distance).toBeLessThan(route.straight * 1.6)
    expect(route.path.length).toBeGreaterThan(10)
  })

  test("nearby stays inside the radius", async () => {
    const hits = await run(Atlas.use((a) => a.nearby({ ...viceBeach, radius: 300, limit: 50 })))
    expect(hits.length).toBeGreaterThan(0)
    expect(hits.every((h) => (h.distance ?? Infinity) <= 300)).toBe(true)
  })
})

describe("HTTP and MCP", () => {
  const app = () => HttpRouter.toWebHandler(Routes.pipe(Layer.provide(AtlasLive()), Layer.provide(HttpServer.layerServices)))

  test("the API serves typed JSON and typed errors", async () => {
    const { handler, dispose } = app()
    const ok = await handler(new Request("http://atlas.test/api/search?q=pay+n+spray&limit=2"))
    expect(ok.status).toBe(200)
    expect(((await ok.json()) as { hits: Array<unknown> }).hits.length).toBe(2)
    const missing = await handler(new Request("http://atlas.test/api/places/nope"))
    expect(missing.status).toBe(404)
    const bad = await handler(new Request("http://atlas.test/api/nearby?x=abc&y=1"))
    expect(bad.status).toBe(400)
    await dispose()
  })

  test("MCP lists every tool and answers a call (2026-07-28, stateless)", async () => {
    const { handler, dispose } = app()
    const meta = {
      "io.modelcontextprotocol/protocolVersion": "2026-07-28",
      "io.modelcontextprotocol/clientCapabilities": {},
      "io.modelcontextprotocol/clientInfo": { name: "test", version: "0" }
    }
    const call = (id: number, method: string, params: object, name?: string) =>
      handler(new Request("http://atlas.test/mcp", {
        method: "POST",
        headers: {
          "content-type": "application/json",
          accept: "application/json, text/event-stream",
          "mcp-protocol-version": "2026-07-28",
          "mcp-method": method,
          ...(name ? { "mcp-name": name } : {})
        },
        body: JSON.stringify({ jsonrpc: "2.0", id, method, params: { ...params, _meta: meta } })
      })).then((r) => r.json() as Promise<{ result: { tools?: Array<{ name: string }>; content?: Array<{ text: string }>; isError?: boolean } }>)
    const list = await call(1, "tools/list", {})
    expect(list.result.tools?.map((t) => t.name).sort()).toEqual([
      "describe_area", "find_regions", "find_vehicles", "find_weapons", "find_wildlife", "get_place",
      "list_categories", "nearby", "overview", "plan_route", "search_places", "suggest"
    ])
    const result = await call(2, "tools/call", { name: "find_vehicles", arguments: { q: "infernus", limit: 1 } }, "find_vehicles")
    expect(result.result.isError ?? false).toBe(false)
    expect(result.result.content?.[0]?.text).toContain("Infernus")
    await dispose()
  })
})

