/**
 * Discovery documents for agents and crawlers: llms.txt, robots.txt, sitemaps,
 * the API catalog (RFC 9727), the MCP server card, the A2A agent card, the
 * agent skills index and the ARD ai-catalog. All derive from one description
 * of the service so they cannot drift apart.
 */
import { Tool } from "effect/ai"
import type { Overview } from "../domain/Queries.ts"
import { SITE, TYPES } from "../domain/Catalogue.ts"
import type { TypesResult } from "../domain/Knowledge.ts"
import { AtlasToolkit } from "./Tools.ts"

export const NAME = "Leonida Atlas"
export const VERSION = "1.1.0"
export const TAGLINE =
  "Open, read-only GTA VI data for agents: every known place in Leonida plus vehicles, robbery targets, missions, chapters, properties and characters, each fact with its source and verification status. HTTP API, MCP server and plain pages; no key, no JS."
export const REPO = "https://github.com/phall1/leonida-atlas"
export const MCP_PROTOCOLS = ["2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26"] as const

export const tools = () =>
  Object.values(AtlasToolkit.tools).map((tool) => ({
    name: tool.name,
    description: Tool.getDescription(tool as Tool.Any) ?? "",
    inputSchema: Tool.getJsonSchema(tool as Tool.Any)
  }))

const EXAMPLES = [
  ["Player-state plan from Chapter 3 (no assumed inventory or completed missions)", "/api/plan?goal=chapter-plan&chapter=3"],
  ["What can be answered (types, facts, coverage)", "/api/types"],
  ["Hypercars (GTAVIMap 'Hyper' spawn group) available by Chapter 3", "/api/entities?type=vehicle&where=mapGroups=Hyper&chapter=3"],
  ["Vehicles by GTABase speed rating (unknown sorted last)", "/api/entities?type=vehicle&sort=speedRating&limit=10"],
  ["Trucks (Truck spawn group) by published cargo capacity (GTABase trunk storage, unit not stated)", "/api/entities?type=vehicle&where=mapGroups=Truck&sort=cargoCapacity"],
  ["Garages by vehicle capacity, with price", "/api/entities?type=property&sort=vehicleCapacity"],
  ["Robbery targets by maximum take", "/api/entities?type=robbery&sort=payoutMax&limit=10"],
  ["Chapter 3 missions in story order", "/api/entities?type=mission&inChapter=3&sort=order&order=asc&limit=30"],
  ["What is open after a given mission", "/api/entities?completedMission=mission:credit-check&type=robbery&sort=payoutMax"],
  ["One record with relations, reverse relations and citations", "/api/entities/vehicle:thrax"],
  ["Everything known about Chapter 3", "/api/entities/chapter:3"],
  ["Places by name or kind", "/api/search?q=gun+store"],
  ["Driving route", "/api/route?fromX=1400&fromY=2800&toX=-6500&toY=3967"]
] as const

export const llmsTxt = (overview: Overview, types: TypesResult) => `# ${NAME}

> ${TAGLINE}

Base URL: ${SITE}. The API is public and read-only (CORS open, no cookies, no key). \`/api/v1/...\` is the stable alias of \`/api/...\`. Coordinates are game-world metres (x east, y north); Vice City downtown is near (1400, 2800).

Grounding rules: every fact has \`status\` (confirmed, community-reported, estimated, speculative, unknown) and \`source\`. A fact no source records is \`unknown\` with a null value: report it as unknown, do not guess. List responses carry \`coverage\` saying how many matches know the sort/filter key. Cite the \`url\` of each record you use (canonical HTML; the same URL returns Markdown with \`Accept: text/markdown\` or a \`.md\` suffix).

## Start here
- [Data types and coverage](${SITE}/types): what each entity type records and how much is known
- [Full reference for agents](${SITE}/llms-full.txt): every chapter, mission, property, hyper/super vehicle, truck and top robbery target inline, with citations
- [OpenAPI 3.1](${SITE}/openapi.json) (also at /api/openapi.json) · [interactive docs](${SITE}/api/docs)
- [MCP server](${SITE}/mcp): Streamable HTTP, no auth, protocols ${MCP_PROTOCOLS.join(", ")} · [server card](${SITE}/.well-known/mcp/server-card.json)
- [Bulk download](${SITE}/downloads): the whole dataset as JSON, NDJSON and GeoJSON with checksums

## Player-state planner
- \`GET /api/plan?goal=availability&target=vehicle:thrax&chapter=3\` checks the documented acquisition path. A chapter alone does not prove completion of an activity.
- \`POST /api/plan\` with \`{"goal":"availability","target":"vehicle:thrax","state":{"chapter":3,"completedMissions":[]}}\` explicitly reports no completed missions. Omit unknown inventory or progress instead of supplying empty lists.
- Goals: \`availability\`, \`fastest-car\`, \`money-per-hour\`, \`collectibles\`, \`chapter-plan\`. Sourced speed ratings are not top speeds; gross takes do not establish net income per hour.
- Set \`access=available\` to rank only options with satisfied documented gates, or \`access=blocked\` to see unmet gates. Filters run before pagination. An empty available ranking means Atlas could not establish one from the supplied state.
- \`POST /api/plan/tour\` with \`{"from":{"x":1400,"y":2800},"stopIds":["gtavimap:mural_1010_01","gtavimap:mural_1010_02"],"roundTrip":true}\`. Supply up to eight place IDs and optional \`foundIds\`. Optimality is for those stops on the mapped road graph. The result includes leg paths, distance in metres and estimated seconds.

## Entity pages (HTML, cite these)
${TYPES.map((t) => `- [${t.plural}](${SITE}/${t.path}): ${types.types.find((x) => x.type === t.type)?.count ?? 0} records${t.gap ? ` (gap: ${t.gap})` : ""}`).join("\n")}
- [Place categories](${SITE}/categories): ${overview.counts.places} places in ${overview.counts.categories} categories; each place at ${SITE}/places/{id}

## Example requests
${EXAMPLES.map(([what, path]) => `- ${what}: ${SITE}${path}`).join("\n")}

## MCP tools
${tools().map((t) => `- \`${t.name}\`: ${t.description.split(". ")[0]}.`).join("\n")}

## Answering a planning question (e.g. "Chapter 3: best hypercar, biggest truck, a heist plan")
Start with [the Chapter 3 plan](${SITE}/api/plan?goal=chapter-plan&chapter=3). For a specific save, POST JSON to \`/api/plan\` (MCP: \`plan_player_state\`). For an optimal order of mapped stops, POST JSON to \`/api/plan/tour\` (MCP: \`plan_tour\`), or pass the same body as the URL-encoded \`request\` query parameter on GET. Route times are estimates; missing unlock conditions or payout rates stay unknown. For the underlying records:
1. \`/api/entities/chapter:3\` for the chapter's missions in order and what sources say unlocks in it.
2. \`/api/entities?type=vehicle&where=mapGroups=Hyper\` and \`...&where=mapGroups=Truck\`; read \`coverage\`: measured top speed is unknown in every source, and cargo capacity is known only where GTABase publishes a trunk storage value, so say so.
3. \`/api/entities?type=robbery&sort=payoutMax\` for gross take ranges. Check the individual chapter, mission and equipment evidence: map visibility and free-roam access can unlock at different times.
4. \`/api/entities?type=property&sort=vehicleCapacity\` for garages with price and slots.
5. Cite each record's \`url\`, and keep unknowns unknown.

Chapter filters: \`chapter=N\` means "available by Chapter N" (Chapters 1..N, plus records whose chapter no source gives, flagged in \`coverage\`); \`strictChapter=true\` drops those unknowns; \`inChapter=N\` means "in exactly Chapter N". Chapter eligibility alone does not establish completion of a prerequisite mission. Add \`fields=key1,key2\` to return only those facts.

## Data
Sources and licences: ${SITE}/api/overview. ${overview.sources.map((s) => `${s.name} (${s.license})`).join("; ")}. Code: ${REPO} (MIT).
`

export const robotsTxt = () => `# ${NAME}: public data for people, search engines and AI agents.
# Content-Signal: search, AI input (answers with citation) and AI training are all allowed.

User-agent: *
Content-Signal: search=yes, ai-input=yes, ai-train=yes
Allow: /
Disallow: /mcp

# AI search and assistant fetchers (fetch pages to answer users)
User-agent: OAI-SearchBot
User-agent: ChatGPT-User
User-agent: Claude-SearchBot
User-agent: Claude-User
User-agent: PerplexityBot
User-agent: Perplexity-User
User-agent: Google-CloudVertexBot
User-agent: DuckAssistBot
User-agent: MistralAI-User
Allow: /

# AI training crawlers
User-agent: GPTBot
User-agent: ClaudeBot
User-agent: Google-Extended
User-agent: Applebot-Extended
User-agent: CCBot
User-agent: Meta-ExternalAgent
Allow: /

Sitemap: ${SITE}/sitemap.xml
Agentmap: ${SITE}/.well-known/ai-catalog.json
`

const xmlEscape = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")

export const urlset = (urls: ReadonlyArray<string>, lastmod: string) => `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${urls.map((u) => `<url><loc>${xmlEscape(u)}</loc>${lastmod ? `<lastmod>${lastmod.slice(0, 10)}</lastmod>` : ""}</url>`).join("\n")}
</urlset>
`

export const sitemapIndex = (sitemaps: ReadonlyArray<string>, lastmod: string) => `<?xml version="1.0" encoding="UTF-8"?>
<sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${sitemaps.map((u) => `<sitemap><loc>${xmlEscape(u)}</loc>${lastmod ? `<lastmod>${lastmod.slice(0, 10)}</lastmod>` : ""}</sitemap>`).join("\n")}
</sitemapindex>
`

/** RFC 9727 API catalog as an RFC 9264 linkset. */
export const apiCatalog = () => ({
  linkset: [
    {
      anchor: `${SITE}/api`,
      "service-desc": [{ href: `${SITE}/openapi.json`, type: "application/openapi+json" }],
      "service-doc": [{ href: `${SITE}/api/docs`, type: "text/html" }, { href: `${SITE}/llms.txt`, type: "text/plain" }],
      status: [{ href: `${SITE}/api/health`, type: "application/json" }]
    },
    {
      anchor: `${SITE}/api/v1`,
      "service-desc": [{ href: `${SITE}/openapi.json`, type: "application/openapi+json" }],
      "service-doc": [{ href: `${SITE}/api/docs`, type: "text/html" }],
      status: [{ href: `${SITE}/api/health`, type: "application/json" }]
    },
    {
      anchor: `${SITE}/mcp`,
      "service-desc": [{ href: `${SITE}/.well-known/mcp/server-card.json`, type: "application/json" }],
      "service-doc": [{ href: `${SITE}/llms.txt`, type: "text/plain" }]
    }
  ]
})

/** MCP server card (SEP-1649 draft shape). */
export const serverCard = () => ({
  $schema: "https://static.modelcontextprotocol.io/schemas/mcp-server-card/v1.json",
  version: "1.0",
  protocolVersion: MCP_PROTOCOLS[0],
  serverInfo: { name: "leonida-atlas", title: NAME, version: VERSION },
  description: TAGLINE,
  documentationUrl: `${SITE}/llms.txt`,
  repository: REPO,
  transport: { type: "streamable-http", endpoint: `${SITE}/mcp` },
  remotes: [{ type: "streamable-http", url: `${SITE}/mcp` }],
  supportedProtocolVersions: MCP_PROTOCOLS,
  authentication: { required: false, schemes: [] },
  capabilities: { tools: { listChanged: false }, resources: {}, prompts: {} },
  instructions:
    "Read-only GTA VI data. Call list_entity_types to see what is known, find_entities to filter/sort with coverage, get_entity for one record with relations and citations. Unknown facts are null with status unknown: report them as unknown.",
  tools: tools()
})

/** The short manifest some clients read from /.well-known/mcp.json. */
export const mcpManifest = () => ({
  serverInfo: { name: "leonida-atlas", version: VERSION },
  description: TAGLINE,
  url: `${SITE}/mcp`,
  transport: { type: "streamable-http" },
  authentication: { required: false },
  capabilities: { tools: true },
  serverCard: `${SITE}/.well-known/mcp/server-card.json`,
  examples: [
    { method: "tools/call", params: { name: "find_entities", arguments: { type: "vehicle", where: "mapGroups=Hyper", chapter: 3 } } },
    { method: "tools/call", params: { name: "get_entity", arguments: { id: "chapter:3" } } }
  ]
})

export const SKILL_MD = `---
name: leonida-atlas
description: Answer GTA VI questions (vehicles, robberies and heists, missions by chapter, garages, characters, places, routes) with cited, provenance-tagged data from Leonida Atlas. Use when a user asks about GTA VI story mode facts, planning, or map locations.
---

# Leonida Atlas

Public, read-only GTA VI data at ${SITE}. No key, no cookies, CORS open.

## How to use
1. \`GET ${SITE}/api/types\`: entity types, their fact keys, and how many records know each fact.
2. \`GET ${SITE}/api/entities?type=<type>&q=&chapter=&where=key=value&sort=<fact>&order=desc\`: filter and rank (\`where\` also takes \`!=\` and numeric \`>\`, \`>=\`, \`<\`, \`<=\`, e.g. \`payoutMax>=100000\`). Read \`coverage\`: if \`known\` is 0, the data does not exist; say it is unknown.
3. \`GET ${SITE}/api/entities/<id>\`: one record with every fact, resolved relations, reverse relations and citations.
4. Places: \`/api/search?q=\`, \`/api/nearby?x=&y=\`, \`/api/places/<id>\`; routes: \`/api/route?fromX=&fromY=&toX=&toY=\`.
5. MCP (Streamable HTTP, no auth): ${SITE}/mcp with tools \`list_entity_types\`, \`find_entities\`, \`get_entity\`, \`search_places\`, \`plan_route\` and more.

## Rules
- Every fact has \`status\` (confirmed, community-reported, estimated, speculative, unknown) and \`source\`. Say which.
- \`unknown\` means no source has it. Never fill it in.
- Cite each record's \`url\` (HTML; add \`.md\` for Markdown).

## Examples
${EXAMPLES.map(([what, path]) => `- ${what}: \`${SITE}${path}\``).join("\n")}
`

const sha256 = async (text: string) => {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text))
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("")
}

export const agentSkills = async () => ({
  $schema: "https://schemas.agentskills.io/discovery/0.2.0/schema.json",
  skills: [
    {
      name: "leonida-atlas",
      type: "skill-md",
      description: "Answer GTA VI questions with cited, provenance-tagged data from Leonida Atlas (HTTP API and MCP).",
      url: "/.well-known/agent-skills/leonida-atlas/SKILL.md",
      digest: `sha256:${await sha256(SKILL_MD)}`
    }
  ]
})

/** A2A agent card. The agent is deterministic: it searches the atlas and returns matching records with URLs. */
export const agentCard = () => ({
  protocolVersion: "0.3.0",
  name: NAME,
  description: `${TAGLINE} The A2A interface is deterministic search, not a language model: send words, get matching records with their URLs.`,
  version: VERSION,
  url: `${SITE}/a2a`,
  preferredTransport: "JSONRPC",
  supportedInterfaces: [{ url: `${SITE}/a2a`, protocolBinding: "JSONRPC", protocolVersion: "1.0" }],
  provider: { organization: "Leonida Atlas", url: SITE },
  documentationUrl: `${SITE}/llms.txt`,
  capabilities: { streaming: false, pushNotifications: false, stateTransitionHistory: false },
  defaultInputModes: ["text/plain"],
  defaultOutputModes: ["text/plain", "application/json"],
  securitySchemes: {},
  security: [],
  skills: [
    {
      id: "search-atlas",
      name: "Search GTA VI data",
      description: "Finds entities (vehicles, robbery targets, missions, properties, characters...) and places matching the words sent, with provenance and canonical URLs.",
      tags: ["gta6", "gta vi", "search", "vehicles", "missions", "map"],
      examples: ["Granforma Zorrusso", "big bank", "chapter 3", "garage"],
      inputModes: ["text/plain"],
      outputModes: ["text/plain", "application/json"]
    }
  ]
})

/** ARD / ai-catalog manifest. */
export const aiCatalog = () => ({
  specVersion: "1.0",
  host: { displayName: NAME, identifier: "did:web:gta.phall.io", url: SITE },
  entries: [
    {
      identifier: "urn:air:gta.phall.io:server:leonida-atlas",
      displayName: `${NAME} MCP server`,
      description: TAGLINE,
      type: "application/mcp-server-card+json",
      url: `${SITE}/.well-known/mcp/server-card.json`,
      representativeQueries: ["fastest hypercar available in GTA VI chapter 3", "GTA VI garages with the most vehicle slots", "which GTA VI banks have the biggest payout", "GTA VI chapter 3 missions in order"]
    },
    {
      identifier: "urn:air:gta.phall.io:api:leonida-atlas",
      displayName: `${NAME} HTTP API`,
      description: "OpenAPI 3.1 description of the read-only HTTP API.",
      type: "application/openapi+json",
      url: `${SITE}/openapi.json`,
      representativeQueries: ["list GTA VI robbery targets sorted by payout", "GTA VI vehicle data with sources", "search GTA VI map locations"]
    },
    {
      identifier: "urn:air:gta.phall.io:agent:leonida-atlas",
      displayName: `${NAME} A2A agent`,
      description: "Deterministic search over the atlas via A2A JSON-RPC.",
      type: "application/a2a-agent-card+json",
      url: `${SITE}/.well-known/agent-card.json`,
      representativeQueries: ["find GTA VI vehicle Zorrusso", "GTA VI big bank robbery"]
    },
    {
      identifier: "urn:air:gta.phall.io:skill:leonida-atlas",
      displayName: `${NAME} agent skill`,
      description: "How to query the atlas and cite it.",
      type: "text/markdown",
      url: `${SITE}/.well-known/agent-skills/leonida-atlas/SKILL.md`,
      representativeQueries: ["how to look up GTA VI data with citations", "GTA VI data API for agents"]
    }
  ]
})
