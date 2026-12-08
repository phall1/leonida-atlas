import { SqliteClient } from "@effect/sql-sqlite-bun"
import { beforeAll, describe, expect, test } from "bun:test"
import { Effect, Layer } from "effect"
import { HttpRouter, HttpServer } from "effect/http"
import { Database } from "bun:sqlite"
import { atlasToSql, STATEMENT_SEPARATOR } from "../scripts/build/sql.ts"
import { Atlas, RoadGraph } from "../src/atlas/Atlas.ts"
import { matchesWhere, parseWhere } from "../src/atlas/Entities.ts"
import type { AtlasData } from "../src/domain/Atlas.ts"
import type { PlannerResult } from "../src/domain/Planner.ts"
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

  test("search total counts every match, not just the page", async () => {
    for (const q of ["bank", "gun store", "vice city", "flamingo"]) {
      const page = await run(Atlas.use((a) => a.search({ q, limit: 5 })))
      const all = await run(Atlas.use((a) => a.search({ q, limit: 200 })))
      expect(page.hits.length, q).toBe(5)
      expect(page.total, q).toBeGreaterThan(5)
      expect(page.total, q).toBe(all.total)
      if (all.total <= 200) expect(all.hits.length, q).toBe(all.total)
    }
    const none = await run(Atlas.use((a) => a.search({ q: "zzzzqx", limit: 5 })))
    expect(none.total).toBe(0)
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

  test("chapter planning agrees over GET and POST; invalid player states are client errors", async () => {
    const { handler, dispose } = app()
    const url = "http://atlas.test/api/plan"
    const post = (chapter: number) => handler(new Request(url, {
      method: "POST", headers: { "content-type": "application/json" },
      body: JSON.stringify({ goal: "chapter-plan", state: { chapter } })
    }))
    try {
      const basic = await handler(new Request(`${url}?chapter=4&goal=chapter-plan`))
      const full = await post(4)
      expect(basic.status).toBe(200)
      expect(full.status).toBe(200)
      const plan = await basic.json() as PlannerResult
      expect(plan).toEqual(await full.json())
      const campaign = plan.campaign!
      expect(campaign.stages.length).toBeGreaterThan(1)
      const activities = plan.sections.find((section) => section.kind === "gross-takes")!.candidates
      const endpoints = (key: string) => campaign.stages.map((stage) => {
        const record = activities.find((candidate) => candidate.id === stage.id)!
        expect(stage.url).toBe(record.url)
        const payout = record.facts.find((fact) => fact.key === key)!
        expect(payout.source).toBeTruthy()
        return Number(payout.value)
      })
      expect(campaign.gross?.minimum).toBe(endpoints("payoutMin").reduce((a, b) => a + b, 0))
      expect(campaign.gross?.maximum).toBe(endpoints("payoutMax").reduce((a, b) => a + b, 0))
      expect(campaign.net).toBeNull()
      expect(campaign.moneyPerHour).toBeNull()
      const chapterThree = await (await post(3)).json() as PlannerResult
      expect(chapterThree.campaign?.stages.some((stage) => campaign.stages.some((vault) => vault.id === stage.id))).toBe(false)
      expect((await post(-1)).status).toBe(400)
      expect((await handler(new Request(`${url}?chapter=3&goal=bogus`))).status).toBe(400)
    } finally {
      await dispose()
    }
  })

  test("tour requests resolve place links over GET and POST and preserve typed failures", async () => {
    const { handler, dispose } = app()
    const url = "http://atlas.test/api/plan/tour"
    const stopIds = ["place:gtavimap:mural_1010_01", "place:gtavimap:mural_1010_02"]
    const params = { from: viceBeach, stopIds, foundIds: stopIds.slice(0, 1) }
    const post = (input: unknown) => handler(new Request(url, {
      method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(input)
    }))
    try {
      const result = await post(params)
      expect(result.status).toBe(200)
      const body = await result.json()
      expect(body).toMatchObject({ status: "estimated", stops: [{ url: "https://gta.phall.io/places/gtavimap:mural_1010_02" }] })
      const get = await handler(new Request(`${url}?${new URLSearchParams({ request: JSON.stringify(params) })}`))
      expect(await get.json()).toEqual(body)
      expect((await post({ ...params, stopIds: ["missing"] })).status).toBe(404)
      expect((await post({ ...params, stopIds: Array<string>(9).fill("missing") })).status).toBe(400)
    } finally {
      await dispose()
    }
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
      "describe_area", "find_entities", "find_regions", "find_vehicles", "find_weapons", "find_wildlife", "get_entity", "get_place",
      "list_categories", "list_entity_types", "nearby", "overview", "plan_player_state", "plan_route", "plan_tour", "search_places", "suggest"
    ])
    const found = await call(3, "tools/call", { name: "find_entities", arguments: { type: "vehicle", where: "mapGroups=Hyper", limit: 5 } }, "find_entities")
    expect(found.result.isError ?? false).toBe(false)
    expect(found.result.content?.[0]?.text).toContain("Thrax")
    const planned = await call(4, "tools/call", { name: "plan_player_state", arguments: { state: { chapter: 3 }, goal: "chapter-plan" } }, "plan_player_state")
    expect(planned.result.isError ?? false).toBe(false)
    expect(planned.result.content?.[0]?.text).toContain("vehicle:thrax")
    const tour = await call(5, "tools/call", { name: "plan_tour", arguments: { from: viceBeach, stopIds: ["gtavimap:mural_1010_01"] } }, "plan_tour")
    expect(tour.result.isError ?? false).toBe(false)
    expect(tour.result.content?.[0]?.text).toContain("https://gta.phall.io/places/gtavimap:mural_1010_01")
    const result = await call(2, "tools/call", { name: "find_vehicles", arguments: { q: "infernus", limit: 1 } }, "find_vehicles")
    expect(result.result.isError ?? false).toBe(false)
    expect(result.result.content?.[0]?.text).toContain("Infernus")
    await dispose()
  })
})


describe("Knowledge layer", () => {
  test("unknown facts are null with status unknown, never guessed", async () => {
    const page = await run(Atlas.use((a) => a.entities({ type: "vehicle", where: "mapGroups=Hyper", sort: "topSpeed" })))
    expect(page.items.length).toBeGreaterThan(0)
    for (const e of page.items) {
      const top = e.facts.find((f) => f.key === "topSpeed")!
      expect(top.status === "unknown" ? top.value : "known").toBe(top.status === "unknown" ? null : "known")
    }
    expect(page.coverage.find((c) => c.key === "topSpeed")).toBeDefined()
  })

  test("a chapter filter keeps unknown chapters flagged and drops later ones", async () => {
    const page = await run(Atlas.use((a) => a.entities({ type: "mission", chapter: 2, strictChapter: true, limit: 100 })))
    expect(page.total).toBeGreaterThan(10)
    expect(page.items.every((e) => e.chapter !== null && e.chapter <= 2)).toBe(true)
    const after = await run(Atlas.use((a) => a.entities({ completedMission: "mission:credit-check", type: "vehicle", where: "mapGroups=Hyper" })))
    expect(after.items.every((e) => e.chapter === null || e.chapter <= 3)).toBe(true)
  })

  test("where reads equality, inequality and numeric ranges", () => {
    expect(parseWhere("mapGroups=Hyper")).toEqual({ key: "mapGroups", op: "=", value: "hyper" })
    expect(parseWhere(" payoutMax >= 1,000,000 ")).toEqual({ key: "payoutMax", op: ">=", value: "1,000,000" })
    expect(parseWhere("securityLevel!=high")?.op).toBe("!=")
    expect(parseWhere("price<$50000")?.op).toBe("<")
    for (const bad of ["foo", "price>abc", "=3", ">5", "price>"]) expect(parseWhere(bad)).toBeUndefined()
    const where = (raw: string) => parseWhere(raw)!
    expect(matchesWhere(["Hyper", "Randy Vehicle"], where("mapGroups=hyper"))).toBe(true)
    expect(matchesWhere(["Hyper", "Randy Vehicle"], where("mapGroups!=hyper"))).toBe(false)
    expect(matchesWhere(50000, where("price=50,000"))).toBe(true)
    expect(matchesWhere(50000, where("price<=50000"))).toBe(true)
    expect(matchesWhere(50000, where("price<50000"))).toBe(false)
    expect(matchesWhere("high", where("securityLevel>1"))).toBe(false)
    expect(matchesWhere(true, where("storyDependent=true"))).toBe(true)
  })

  test("a numeric where filters entities and an unreadable one matches nothing, with a note", async () => {
    const cheap = await run(Atlas.use((a) => a.entities({ type: "property", where: "price<=500000", sort: "price", order: "asc", limit: 100 })))
    expect(cheap.total).toBeGreaterThan(0)
    const prices = cheap.items.map((e) => e.facts.find((f) => f.key === "price")!.value as number)
    expect(prices.every((p) => typeof p === "number" && p <= 500000)).toBe(true)
    expect([...prices].sort((a, b) => a - b)).toEqual(prices)
    const all = await run(Atlas.use((a) => a.entities({ type: "property", has: "price", limit: 100 })))
    const rest = await run(Atlas.use((a) => a.entities({ type: "property", where: "price>500000", limit: 100 })))
    expect(cheap.total + rest.total).toBe(all.total)
    for (const bad of ["price>abc", "foo"]) {
      const page = await run(Atlas.use((a) => a.entities({ type: "property", where: bad })))
      expect(page.total).toBe(0)
      expect(page.coverage.find((c) => c.key === "where")?.note).toContain(`Could not read where="${bad}"`)
    }
    const blank = await run(Atlas.use((a) => a.entities({ type: "property", where: " " })))
    const unfiltered = await run(Atlas.use((a) => a.entities({ type: "property" })))
    expect(blank.total).toBe(unfiltered.total)
  })

  test("sorting puts known values first, largest first", async () => {
    const page = await run(Atlas.use((a) => a.entities({ type: "property", sort: "vehicleCapacity", limit: 3 })))
    const values = page.items.map((e) => e.facts.find((f) => f.key === "vehicleCapacity")!.value as number)
    expect(values.every((v) => typeof v === "number")).toBe(true)
    expect([...values].sort((a, b) => b - a)).toEqual(values)
  })

  test("an entity resolves its relations and cites its sources", async () => {
    const detail = await run(Atlas.use((a) => a.entity("https://gta.phall.io/chapters/3")))
    expect(detail.entity.id).toBe("chapter:3")
    expect(detail.related.some((r) => r.type === "mission")).toBe(true)
    expect(detail.citations.some((c) => c.id === "atlasgta")).toBe(true)
    const missing = await run(Atlas.use((a) => a.entity("vehicle:nope")).pipe(Effect.flip))
    expect(missing._tag).toBe("EntityNotFound")
  })
})

describe("Pages and discovery", () => {
  const app = () => HttpRouter.toWebHandler(Routes.pipe(Layer.provide(AtlasLive()), Layer.provide(HttpServer.layerServices)))
  const get = async (path: string, accept = "*/*") => {
    const { handler, dispose } = app()
    const response = await handler(new Request(`http://atlas.test${path}`, { headers: { accept } }))
    const body = await response.text()
    await dispose()
    return { status: response.status, type: response.headers.get("content-type") ?? "", body }
  }

  test("entity pages are HTML by default and Markdown on request", async () => {
    const html = await get("/vehicles/thrax")
    expect(html.status).toBe(200)
    expect(html.type).toContain("text/html")
    expect(html.body).toContain("<link rel=\"canonical\" href=\"https://gta.phall.io/vehicles/thrax\">")
    const md = await get("/vehicles/thrax", "text/markdown")
    expect(md.type).toContain("text/markdown")
    expect(md.body).toContain("## Unknown")
    expect((await get("/chapters/3.md")).body).toContain("# Chapter 3")
  })

  test("discovery documents are served with the right types", async () => {
    expect((await get("/robots.txt")).body).toContain("Content-Signal:")
    expect((await get("/llms.txt")).body).toContain("/api/plan?goal=chapter-plan")
    const full = (await get("/llms-full.txt")).body
    expect(full).toContain("## Missions in story order")
    expect(full).toContain("/api/plan/tour")
    const spec = JSON.parse((await get("/openapi.json")).body)
    expect(spec.openapi).toBe("3.1.0")
    for (const path of ["/api/plan", "/api/plan/tour"]) {
      expect(spec.paths[path].get).toBeDefined()
      expect(spec.paths[path].post.requestBody).toBeDefined()
    }
    expect((await get("/.well-known/api-catalog")).type).toContain("application/linkset+json")
    expect(JSON.parse((await get("/.well-known/mcp/server-card.json")).body).tools.length).toBeGreaterThan(10)
    expect((await get("/sitemaps/entities.xml")).body).toContain("https://gta.phall.io/robberies/")
  })

  test("the MCP Registry entry matches the served version", async () => {
    const server = (await Bun.file(`${root}server.json`).json()) as { version: string; remotes: Array<{ url: string }> }
    const card = JSON.parse((await get("/.well-known/mcp/server-card.json")).body) as { serverInfo: { version: string } }
    expect(server.version).toBe(card.serverInfo.version)
    expect(server.remotes[0]!.url).toBe("https://gta.phall.io/mcp")
  })

  test("the skill digest matches the served file", async () => {
    const index = JSON.parse((await get("/.well-known/agent-skills/index.json")).body) as { skills: Array<{ url: string; digest: string }> }
    const skill = await get(index.skills[0]!.url)
    const digest = new Bun.CryptoHasher("sha256").update(skill.body).digest("hex")
    expect(index.skills[0]!.digest).toBe(`sha256:${digest}`)
  })

  test("a bad query is a JSON 400 naming the problem", async () => {
    const bad = await get("/api/entities?limit=500")
    expect(bad.status).toBe(400)
    expect(JSON.parse(bad.body)).toMatchObject({ _tag: "BadRequest", part: "Query" })
  })

  test("unknown paths are a structured 404", async () => {
    const missing = await get("/no/such/page")
    expect(missing.status).toBe(404)
    expect(JSON.parse(missing.body)._tag).toBe("NotFound")
  })

  test("A2A message/send answers with matching records", async () => {
    const { handler, dispose } = app()
    const response = await handler(new Request("http://atlas.test/a2a", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "message/send", params: { message: { role: "user", messageId: "m1", parts: [{ kind: "text", text: "Zorrusso" }] } } })
    }))
    const body = (await response.json()) as { result: { parts: Array<{ text?: string }> } }
    expect(body.result.parts[0]?.text).toContain("https://gta.phall.io/vehicles/zorrusso")
    await dispose()
  })
})
