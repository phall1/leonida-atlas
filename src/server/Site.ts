/**
 * Everything outside the JSON API and MCP: canonical pages (HTML, or Markdown
 * for `Accept: text/markdown` / a `.md` suffix), llms.txt, robots.txt,
 * sitemaps, `/.well-known` discovery documents, the OpenAPI alias and the
 * A2A endpoint. Unknown paths get a structured 404.
 */
import { Effect } from "effect"
import { HttpRouter, HttpServerRequest, HttpServerResponse } from "effect/http"
import { OpenApi } from "effect/http-api"
import { LeonidaApi } from "../api/Api.ts"
import { Atlas } from "../atlas/Atlas.ts"
import { entityUrl, placeUrl, SITE, TYPES, typeByPath, typeSpec } from "../domain/Catalogue.ts"
import type { Entity, EntityPage, EntityQuery } from "../domain/Knowledge.ts"
import {
  agentCard,
  agentSkills,
  aiCatalog,
  apiCatalog,
  llmsTxt,
  mcpManifest,
  robotsTxt,
  serverCard,
  SKILL_MD,
  sitemapIndex,
  urlset
} from "./Discovery.ts"
import { categoriesDoc, categoryDoc, entityDoc, entityIndexDoc, formatValue, placeDoc, typesDoc } from "./Pages.ts"
import { type Doc, FRONT_MATTER, toHtml, toMarkdown, tokenEstimate } from "./Render.ts"

type AtlasApi = Parameters<typeof Atlas.of>[0]

const CACHE = "public, max-age=300"
const PLACES_PER_SITEMAP = 20000

const text = (body: string, contentType: string, headers: Record<string, string> = {}) =>
  HttpServerResponse.text(body, { contentType, headers: { "cache-control": CACHE, ...headers } })
const json = (body: unknown, contentType = "application/json") =>
  HttpServerResponse.text(JSON.stringify(body, null, 2), { contentType, headers: { "cache-control": CACHE, "access-control-allow-origin": "*" } })

/** Structured, predictable errors for pages and documents (the API has its own typed errors). */
export const notFound = (path: string, hint = "See /llms.txt for what exists.") =>
  HttpServerResponse.text(JSON.stringify({ _tag: "NotFound", path, hint }), {
    status: 404,
    contentType: "application/json",
    headers: { "cache-control": "public, max-age=60" }
  })

const wantsMarkdown = (request: HttpServerRequest.HttpServerRequest, path: string) =>
  path.endsWith(".md") || /\btext\/markdown\b/.test(request.headers.accept ?? "")

const page = (request: HttpServerRequest.HttpServerRequest, path: string, doc: Doc) => {
  if (wantsMarkdown(request, path)) {
    const md = toMarkdown(doc)
    return text(md, "text/markdown; charset=utf-8", { vary: "Accept", "x-markdown-tokens": String(tokenEstimate(md)), link: `<${doc.canonical}>; rel="canonical"` })
  }
  return text(toHtml(doc), "text/html; charset=utf-8", { vary: "Accept", link: `<${doc.canonical}.md>; rel="alternate"; type="text/markdown"` })
}

const factLine = (e: Entity, keys: ReadonlyArray<string>) => {
  const parts = keys.flatMap((k) => {
    const f = e.facts.find((x) => x.key === k)
    if (!f) return []
    return [`${f.label}: ${formatValue(f)}${f.status === "unknown" ? "" : ` (${f.status}, ${f.source})`}`]
  })
  return `- [${e.name}](${e.url}): ${parts.join("; ")}${e.chapter !== null ? `; from Chapter ${e.chapter}` : ""}`
}

const llmsFull = Effect.fn("llmsFull")(function*(atlas: AtlasApi) {
  const [overview, types] = yield* Effect.all([atlas.overview, atlas.types])
  const all = (q: EntityQuery) => atlas.entities({ limit: 100, ...q }).pipe(Effect.map((p: EntityPage) => p))
  const [missions, chapters, hyper, superCars, trucks, rated, properties, robberies, characters, rewards, weapons] = yield* Effect.all([
    all({ type: "mission", sort: "order", order: "asc" }),
    all({ type: "chapter", sort: "number", order: "asc" }),
    all({ type: "vehicle", where: "mapGroups=Hyper" }),
    all({ type: "vehicle", where: "vehicleClass=Super" }),
    all({ type: "vehicle", where: "mapGroups=Truck", sort: "cargoCapacity" }),
    all({ type: "vehicle", sort: "speedRating", has: "speedRating", limit: 25 }),
    all({ type: "property", sort: "vehicleCapacity" }),
    all({ type: "robbery", sort: "payoutMax", has: "payoutMax", limit: 60 }),
    all({ type: "character" }),
    all({ type: "reward" }),
    all({ type: "weapon", has: "price", sort: "price" })
  ])
  const vehicleKeys = ["make", "vehicleClass", "mapGroups", "swankness", "speedRating", "topSpeed", "seats", "cargoCapacity", "price", "spawnCount", "storyDependent"]
  const section = (title: string, intro: string, lines: ReadonlyArray<string>) => [`## ${title}`, "", intro, "", ...lines, ""]
  const missingTypes = types.types.filter((t) => t.count === 0 || t.gap)
  return [
    llmsTxt(overview, types).trim(),
    "",
    "# Full reference",
    "",
    "Each line links the record's canonical page. Facts show `(status, source)`; `unknown` means no source has it.",
    "",
    ...section("Coverage at a glance", "How many records know each fact. A fact with 0 known cannot be answered from any source here.", types.types.filter((t) => t.attributes.length > 0).map((t) =>
      `- ${t.name} (${t.count}): ${t.attributes.map((a) => `${a.key} ${a.known}/${t.count}`).join(", ")}`)),
    ...section("Known gaps", "Types with no or thin data, and why.", missingTypes.map((t) => `- ${t.name}: ${t.gap ?? "no records yet."}`)),
    ...section("Story chapters", "From GTA Atlas (CC BY-SA 4.0); order follows PC Gamer's published list.", chapters.items.map((c) => factLine(c, ["title", "missionCount"]))),
    ...section("Missions in story order", "A published order does not imply a prerequisite. Read each mission's sourced requirements and rewards.", missions.items.map((m) => factLine(m, ["chapter", "order", "prerequisites", "cashReward"]))),
    ...section("Hypercars (GTAVIMap 'Hyper' spawn group)", "Measured top speed is unknown in every source; speedRating is GTABase's 0-10 in-game rating and swankness a desirability rating, neither a speed.", hyper.items.map((v) => factLine(v, vehicleKeys))),
    ...section("Super class (game files)", "", superCars.items.map((v) => factLine(v, vehicleKeys))),
    ...section("Vehicles with a published speed rating", "GTABase 0-10 in-game ratings, directly or via GTA Atlas.", rated.items.map((v) => factLine(v, ["vehicleClass", "speedRating", "accelerationRating", "seats"]))),
    ...section("Trucks (GTAVIMap 'Truck' spawn group)", "Cargo capacity is GTABase's published trunk storage value (unit not stated) where known, otherwise unknown.", trucks.items.map((v) => factLine(v, vehicleKeys))),
    ...section("Properties (garages and safehouses)", "Price and vehicle capacity from GTA Atlas.", properties.items.map((p) => factLine(p, ["propertyType", "price", "vehicleCapacity", "unlockRequirement"]))),
    ...section(`Robbery targets by maximum take (top ${robberies.items.length} of ${robberies.total} with a take value)`, "Gross takes are conditional. Check chapter and mission prerequisites on the linked record before including a target in a plan.", robberies.items.map((r) =>
      factLine(r, ["targetKind", "securityLevel", "payoutMin", "payoutMax", "vaults", "safes", "valuables"]))),
    ...section("Named valuables (rewards)", "", rewards.items.map((r) => factLine(r, ["kind", "foundIn"]))),
    ...section("Weapons with a published price", "", weapons.items.map((w) => factLine(w, ["weaponClass", "price"]))),
    ...section("Characters", "", characters.items.map((c) => factLine(c, ["role", "affiliations"])))
  ].join("\n")
})

const sitemapUrls = Effect.fn("sitemapUrls")(function*(atlas: AtlasApi, name: string) {
  if (name === "pages") {
    const catalog = yield* atlas.catalog
    return [
      `${SITE}/`,
      `${SITE}/types`,
      `${SITE}/categories`,
      `${SITE}/downloads/`,
      `${SITE}/llms.txt`,
      `${SITE}/llms-full.txt`,
      `${SITE}/api/docs`,
      ...TYPES.map((t) => `${SITE}/${t.path}`),
      ...catalog.categories.map((c) => `${SITE}/categories/${c.id}`)
    ]
  }
  if (name === "entities") return (yield* atlas.entityIndex()).map((e) => entityUrl(e.type as Entity["type"], e.id.slice(e.type.length + 1)))
  const n = Number(name.match(/^places-(\d+)$/)?.[1])
  if (!n) return undefined
  const places = yield* atlas.placeIndex()
  return places.slice((n - 1) * PLACES_PER_SITEMAP, n * PLACES_PER_SITEMAP).map((p) => placeUrl(p.id))
})

/** A2A JSON-RPC: `message/send` (0.3) and `SendMessage` (1.0). Deterministic search, no model. */
const a2a = Effect.fn("a2a")(function*(atlas: AtlasApi, request: HttpServerRequest.HttpServerRequest) {
  const body = (yield* request.json.pipe(Effect.orElseSucceed(() => null))) as { id?: unknown; method?: string; params?: { message?: { parts?: ReadonlyArray<{ text?: string }>; messageId?: string } } } | null
  const reply = (payload: object) => HttpServerResponse.jsonUnsafe({ jsonrpc: "2.0", id: body?.id ?? null, ...payload }, { headers: { "access-control-allow-origin": "*" } })
  if (!body || typeof body.method !== "string") return reply({ error: { code: -32600, message: "Invalid JSON-RPC request" } })
  if (body.method !== "message/send" && body.method !== "SendMessage") {
    return reply({ error: { code: -32601, message: `Method not found: ${body.method}. Supported: message/send, SendMessage.` } })
  }
  const q = (body.params?.message?.parts ?? []).map((p) => p.text ?? "").join(" ").trim()
  if (!q) return reply({ error: { code: -32602, message: "Send a text part with the words to search for." } })
  const [entities, places] = yield* Effect.all([atlas.entities({ q, limit: 10 }), atlas.search({ q, limit: 5 })])
  const lines = [
    ...entities.items.map((e) => `${e.name} (${e.type}): ${e.summary} ${e.url}`),
    ...places.hits.map((h) => `${h.place.name} (${h.categoryName}, ${h.place.area.join(", ")}): ${placeUrl(h.place.id)}`)
  ]
  const message = {
    kind: "message",
    role: "agent",
    messageId: crypto.randomUUID(),
    parts: [
      { kind: "text", text: lines.length > 0 ? lines.join("\n") : `Nothing matches "${q}". See ${SITE}/llms.txt.` },
      { kind: "data", data: { entities: entities.items.map((e) => ({ id: e.id, name: e.name, type: e.type, url: e.url, summary: e.summary, verification: e.verification })), places: places.hits.map((h) => ({ id: h.place.id, name: h.place.name, url: placeUrl(h.place.id) })) } }
    ]
  }
  return reply({ result: body.method === "SendMessage" ? { message } : message })
})

/** Site-wide search for agents (`/.well-known/search?q=`), as Markdown. */
const searchForAgents = Effect.fn("searchForAgents")(function*(atlas: AtlasApi, request: HttpServerRequest.HttpServerRequest) {
  const q = (new URL(request.url, SITE).searchParams.get("q") ?? "").trim()
  if (!q) {
    return HttpServerResponse.text(JSON.stringify({ _tag: "BadRequest", hint: "Pass ?q=<words>, e.g. /.well-known/search?q=hypercar" }), { status: 400, contentType: "application/json" })
  }
  const [entities, places] = yield* Effect.all([atlas.entities({ q, limit: 15 }), atlas.search({ q, limit: 10 })])
  const lines = [
    `# Search results for: "${q.replace(/"/g, "'")}"`,
    "",
    `${entities.total} records and ${places.total} places match. Each result links its canonical page; add \`.md\` for Markdown or use /api/entities?q= for JSON with every fact's status and source.`,
    "",
    ...(entities.items.length > 0 ? ["## Records", "", ...entities.items.map((e) => `- [${e.name}](${e.url}) (${e.type}, ${e.verification}): ${e.summary}`), ""] : []),
    ...(places.hits.length > 0 ? ["## Places", "", ...places.hits.map((h) => `- [${h.place.name}](${placeUrl(h.place.id)}) (${h.categoryName}, ${h.place.area.join(", ") || "Leonida"})`), ""] : []),
    ...(entities.items.length === 0 && places.hits.length === 0 ? ["Nothing matches. Try fewer or different words, or see /llms.txt.", ""] : [])
  ]
  const body = lines.join("\n")
  return text(body, "text/markdown; charset=utf-8", { "accept-query": "q", "x-markdown-tokens": String(tokenEstimate(body)), "access-control-allow-origin": "*" })
})

const handlePage = Effect.fn("handlePage")(function*(atlas: AtlasApi, request: HttpServerRequest.HttpServerRequest) {
  const url = new URL(request.url, SITE)
  const rawPath = decodeURIComponent(url.pathname)
  const path = rawPath.endsWith(".md") ? rawPath.slice(0, -3) : rawPath
  const segments = path.split("/").filter(Boolean)

  if (path === "" || path === "/" || path === "/index") {
    const [overview, types] = yield* Effect.all([atlas.overview, atlas.types])
    const body = FRONT_MATTER + llmsTxt(overview, types)
    return text(body, "text/markdown; charset=utf-8", { vary: "Accept", "x-markdown-tokens": String(tokenEstimate(body)) })
  }
  if (path === "/types") return page(request, rawPath, typesDoc(yield* atlas.types))
  if (path === "/categories") return page(request, rawPath, categoriesDoc(yield* atlas.catalog))
  if (segments[0] === "categories" && segments.length === 2) {
    const catalog = yield* atlas.catalog
    const category = catalog.categories.find((c) => c.id === segments[1])
    if (!category) return notFound(rawPath, "Category ids are listed at /categories.")
    const pageNo = Math.max(1, Number(url.searchParams.get("page") ?? 1) || 1)
    return page(request, rawPath, categoryDoc(category, yield* atlas.placeIndex(category.id), pageNo))
  }
  if (segments[0] === "places" && segments.length === 2) {
    const detail = yield* atlas.place(segments[1]!).pipe(Effect.option)
    if (detail._tag === "None") return notFound(rawPath, "Place ids come from /api/search or /categories/{id}.")
    return page(request, rawPath, placeDoc(detail.value))
  }
  const spec = segments[0] ? typeByPath(segments[0]) : undefined
  if (spec && segments.length === 1) {
    const [index, types] = yield* Effect.all([atlas.entityIndex(spec.type), atlas.types])
    return page(request, rawPath, entityIndexDoc(spec, index, types.types.find((t) => t.type === spec.type)))
  }
  if (spec && segments.length === 2) {
    const detail = yield* atlas.entity(`${spec.type}:${segments[1]}`).pipe(Effect.option)
    if (detail._tag === "None") return notFound(rawPath, `No ${spec.name.toLowerCase()} with that id. The list is at /${spec.path}.`)
    return page(request, rawPath, entityDoc(detail.value, typeSpec(detail.value.entity.type)))
  }
  return notFound(rawPath)
})

export const Site = HttpRouter.use((router) =>
  Effect.gen(function*() {
    const atlas = yield* Atlas
    const unavailable = HttpServerResponse.text(JSON.stringify({ _tag: "AtlasUnavailable", reason: "The store is not ready; retry shortly." }), { status: 503, contentType: "application/json" })
    const atlasGet = <A>(path: `/${string}`, make: Effect.Effect<A, unknown>, respond: (a: A) => HttpServerResponse.HttpServerResponse) =>
      router.add("GET", path, make.pipe(Effect.map(respond), Effect.orElseSucceed(() => unavailable)))

    yield* router.add("GET", "/api/health", Effect.succeed(HttpServerResponse.jsonUnsafe({ status: "ok" })))
    yield* atlasGet("/llms.txt", Effect.all([atlas.overview, atlas.types]), ([o, t]) => text(llmsTxt(o, t), "text/plain; charset=utf-8"))
    yield* atlasGet("/llms-full.txt", llmsFull(atlas), (body) => text(body, "text/plain; charset=utf-8"))
    yield* router.add("GET", "/robots.txt", Effect.succeed(text(robotsTxt(), "text/plain; charset=utf-8")))
    yield* router.add("GET", "/openapi.json", Effect.sync(() => json(OpenApi.fromApi(LeonidaApi))))
    yield* atlasGet("/sitemap.xml", Effect.all([atlas.overview, atlas.placeIndex()]), ([o, places]) =>
      text(sitemapIndex([
        `${SITE}/sitemaps/pages.xml`,
        `${SITE}/sitemaps/entities.xml`,
        ...Array.from({ length: Math.ceil(places.length / PLACES_PER_SITEMAP) }, (_, i) => `${SITE}/sitemaps/places-${i + 1}.xml`)
      ], o.builtAt), "application/xml; charset=utf-8"))
    yield* router.add("GET", "/sitemaps/:name", (request) =>
      Effect.gen(function*() {
        const name = new URL(request.url, SITE).pathname.split("/").pop()!.replace(/\.xml$/, "")
        const [overview, urls] = yield* Effect.all([atlas.overview, sitemapUrls(atlas, name)])
        return urls ? text(urlset(urls, overview.builtAt), "application/xml; charset=utf-8") : notFound(request.url)
      }).pipe(Effect.orElseSucceed(() => unavailable)))
    yield* router.add("GET", "/.well-known/api-catalog", Effect.sync(() => json(apiCatalog(), "application/linkset+json")))
    yield* router.add("GET", "/.well-known/mcp/server-card.json", Effect.sync(() => json(serverCard())))
    yield* router.add("GET", "/.well-known/mcp.json", Effect.sync(() => json(mcpManifest())))
    yield* router.add("GET", "/.well-known/mcp", Effect.sync(() => json(mcpManifest())))
    yield* router.add("GET", "/.well-known/agent-card.json", Effect.sync(() => json(agentCard())))
    yield* router.add("GET", "/.well-known/agent.json", Effect.sync(() => json(agentCard())))
    yield* router.add("GET", "/.well-known/ai-catalog.json", Effect.sync(() => json(aiCatalog())))
    yield* router.add("GET", "/.well-known/agent-skills/index.json", Effect.promise(agentSkills).pipe(Effect.map((s) => json(s))))
    yield* router.add("GET", "/.well-known/agent-skills/leonida-atlas/SKILL.md", Effect.succeed(text(SKILL_MD, "text/markdown; charset=utf-8")))
    yield* router.add("GET", "/.well-known/search", (request) => searchForAgents(atlas, request).pipe(Effect.orElseSucceed(() => unavailable)))
    yield* router.add("POST", "/a2a", (request) => a2a(atlas, request).pipe(Effect.orElseSucceed(() => unavailable)))
    yield* router.add("GET", "/a2a", Effect.sync(() => json(agentCard())))
    yield* router.add("GET", "/*", (request) => handlePage(atlas, request).pipe(Effect.orElseSucceed(() => unavailable)))
  })
)
