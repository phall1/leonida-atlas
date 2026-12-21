//! Discovery documents for agents and crawlers: llms.txt, llms-full.txt,
//! robots.txt, sitemaps, the API catalog (RFC 9727), the MCP server card,
//! the A2A agent card, the agent skills index and the ARD ai-catalog. All
//! derive from one description of the service so they cannot drift apart.
//! A port of `src/server/Discovery.ts` and the document half of `Site.ts`.

use crate::text::format_value;
use atlas_core::Atlas;
use atlas_core::catalogue::{SITE, TYPES, entity_url, place_url};
use atlas_core::knowledge::TypesResult;
use atlas_core::model::Entity;
use atlas_core::queries::catalog::Overview;
use atlas_core::queries::entities::EntityQuery;
use atlas_core::wire::js_number_string;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const NAME: &str = "Leonida Atlas";
pub const VERSION: &str = "1.1.0";
pub const TAGLINE: &str = "Open, read-only GTA VI data for agents: every known place in Leonida plus vehicles, robbery targets, missions, chapters, properties and characters, each fact with its source and verification status. HTTP API, MCP server and plain pages; no key, no JS.";
pub const REPO: &str = "https://github.com/phall1/leonida-atlas";
pub const MCP_PROTOCOLS: [&str; 4] = ["2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26"];
/// Places per place sitemap (the protocol allows 50,000).
pub const PLACES_PER_SITEMAP: usize = 20000;

const EXAMPLES: [(&str, &str); 13] = [
    (
        "Player-state plan from Chapter 3 (no assumed inventory or completed missions)",
        "/api/plan?goal=chapter-plan&chapter=3",
    ),
    (
        "What can be answered (types, facts, coverage)",
        "/api/types",
    ),
    (
        "Hypercars (GTAVIMap 'Hyper' spawn group) available by Chapter 3",
        "/api/entities?type=vehicle&where=mapGroups=Hyper&chapter=3",
    ),
    (
        "Vehicles by GTABase speed rating (unknown sorted last)",
        "/api/entities?type=vehicle&sort=speedRating&limit=10",
    ),
    (
        "Trucks (Truck spawn group) by published cargo capacity (GTABase trunk storage, unit not stated)",
        "/api/entities?type=vehicle&where=mapGroups=Truck&sort=cargoCapacity",
    ),
    (
        "Garages by vehicle capacity, with price",
        "/api/entities?type=property&sort=vehicleCapacity",
    ),
    (
        "Robbery targets by maximum take",
        "/api/entities?type=robbery&sort=payoutMax&limit=10",
    ),
    (
        "Chapter 3 missions in story order",
        "/api/entities?type=mission&inChapter=3&sort=order&order=asc&limit=30",
    ),
    (
        "What is open after a given mission",
        "/api/entities?completedMission=mission:credit-check&type=robbery&sort=payoutMax",
    ),
    (
        "One record with relations, reverse relations and citations",
        "/api/entities/vehicle:thrax",
    ),
    (
        "Everything known about Chapter 3",
        "/api/entities/chapter:3",
    ),
    ("Places by name or kind", "/api/search?q=gun+store"),
    (
        "Driving route",
        "/api/route?fromX=1400&fromY=2800&toX=-6500&toY=3967",
    ),
];

/// The MCP tools as discovery documents list them: name, description, input schema.
pub fn tools() -> Vec<Value> {
    atlas_core::tools().iter().map(|t| json!({ "name": t.name, "description": t.description, "inputSchema": t.input_schema })).collect()
}

fn first_sentence(text: &str) -> &str {
    text.split(". ").next().unwrap_or(text)
}

fn type_lines(types: &TypesResult) -> String {
    TYPES
        .iter()
        .map(|t| {
            let count = types
                .types
                .iter()
                .find(|x| x.kind == t.kind)
                .map_or(0, |x| x.count);
            let gap = t.gap.map_or_else(String::new, |g| format!(" (gap: {g})"));
            format!("- [{}]({SITE}/{}): {count} records{gap}", t.plural, t.path)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn llms_txt(overview: &Overview, types: &TypesResult) -> String {
    let examples = EXAMPLES
        .iter()
        .map(|(what, path)| format!("- {what}: {SITE}{path}"))
        .collect::<Vec<_>>()
        .join("\n");
    let tools = atlas_core::tools()
        .iter()
        .map(|t| format!("- `{}`: {}.", t.name, first_sentence(&t.description)))
        .collect::<Vec<_>>()
        .join("\n");
    let sources = overview
        .sources
        .iter()
        .map(|s| format!("{} ({})", s.name, s.license))
        .collect::<Vec<_>>()
        .join("; ");
    format!(
        "# {NAME}

> {TAGLINE}

Base URL: {SITE}. The API is public and read-only (CORS open, no cookies, no key). `/api/v1/...` is the stable alias of `/api/...`. Coordinates are game-world metres (x east, y north); Vice City downtown is near (1400, 2800).

Grounding rules: every fact has `status` (confirmed, community-reported, estimated, speculative, unknown) and `source`. A fact no source records is `unknown` with a null value: report it as unknown, do not guess. List responses carry `coverage` saying how many matches know the sort/filter key. Cite the `url` of each record you use (canonical HTML; the same URL returns Markdown with `Accept: text/markdown` or a `.md` suffix).

## Start here
- [Data types and coverage]({SITE}/types): what each entity type records and how much is known
- [Full reference for agents]({SITE}/llms-full.txt): every chapter, mission, property, hyper/super vehicle, truck and top robbery target inline, with citations
- [OpenAPI 3.1]({SITE}/openapi.json) (also at /api/openapi.json) · [interactive docs]({SITE}/api/docs)
- [MCP server]({SITE}/mcp): Streamable HTTP, no auth, protocols {protocols} · [server card]({SITE}/.well-known/mcp/server-card.json)
- [Bulk download]({SITE}/downloads): the whole dataset as JSON, NDJSON and GeoJSON with checksums

## Player-state planner
- `GET /api/plan?goal=availability&target=vehicle:thrax&chapter=3` checks the documented acquisition path. A chapter alone does not prove completion of an activity.
- `POST /api/plan` with `{{\"goal\":\"availability\",\"target\":\"vehicle:thrax\",\"state\":{{\"chapter\":3,\"completedMissions\":[]}}}}` explicitly reports no completed missions. Omit unknown inventory or progress instead of supplying empty lists.
- Goals: `availability`, `fastest-car`, `money-per-hour`, `collectibles`, `chapter-plan`. Sourced speed ratings are not top speeds; gross takes do not establish net income per hour.
- Set `access=available` to rank only options with satisfied documented gates, or `access=blocked` to see unmet gates. Filters run before pagination. An empty available ranking means Atlas could not establish one from the supplied state.
- `POST /api/plan/tour` with `{{\"from\":{{\"x\":1400,\"y\":2800}},\"stopIds\":[\"gtavimap:mural_1010_01\",\"gtavimap:mural_1010_02\"],\"roundTrip\":true}}`. Supply up to eight place IDs and optional `foundIds`. Optimality is for those stops on the mapped road graph. The result includes leg paths, distance in metres and estimated seconds.

## Entity pages (HTML, cite these)
{type_lines}
- [Place categories]({SITE}/categories): {places} places in {categories} categories; each place at {SITE}/places/{{id}}

## Example requests
{examples}

## MCP tools
{tools}

## Answering a planning question (e.g. \"Chapter 3: best hypercar, biggest truck, a heist plan\")
Start with [the Chapter 3 plan]({SITE}/api/plan?goal=chapter-plan&chapter=3). For a specific save, POST JSON to `/api/plan` (MCP: `plan_player_state`). For an optimal order of mapped stops, POST JSON to `/api/plan/tour` (MCP: `plan_tour`), or pass the same body as the URL-encoded `request` query parameter on GET. Route times are estimates; missing unlock conditions or payout rates stay unknown. For the underlying records:
1. `/api/entities/chapter:3` for the chapter's missions in order and what sources say unlocks in it.
2. `/api/entities?type=vehicle&where=mapGroups=Hyper` and `...&where=mapGroups=Truck`; read `coverage`: measured top speed is unknown in every source, and cargo capacity is known only where GTABase publishes a trunk storage value, so say so.
3. `/api/entities?type=robbery&sort=payoutMax` for gross take ranges. Check the individual chapter, mission and equipment evidence: map visibility and free-roam access can unlock at different times.
4. `/api/entities?type=property&sort=vehicleCapacity` for garages with price and slots.
5. Cite each record's `url`, and keep unknowns unknown.

Chapter filters: `chapter=N` means \"available by Chapter N\" (Chapters 1..N, plus records whose chapter no source gives, flagged in `coverage`); `strictChapter=true` drops those unknowns; `inChapter=N` means \"in exactly Chapter N\". Chapter eligibility alone does not establish completion of a prerequisite mission. Add `fields=key1,key2` to return only those facts.

## Data
Sources and licences: {SITE}/api/overview. {sources}. Code: {REPO} (MIT).
",
        protocols = MCP_PROTOCOLS.join(", "),
        type_lines = type_lines(types),
        places = overview.counts.places,
        categories = overview.counts.categories,
    )
}

fn query(value: Value) -> EntityQuery {
    let mut value = value;
    if value.get("limit").is_none() {
        value["limit"] = json!(100);
    }
    atlas_core::queries::parse(value).expect("a fixed, valid entity query")
}

fn fact_line(e: &Entity, keys: &[&str]) -> String {
    let parts: Vec<String> = keys
        .iter()
        .filter_map(|k| e.fact(k))
        .map(|f| {
            let provenance = if f.status == "unknown" {
                String::new()
            } else {
                format!(
                    " ({}, {})",
                    f.status,
                    f.source.as_deref().unwrap_or("undefined")
                )
            };
            format!("{}: {}{provenance}", f.label, format_value(f))
        })
        .collect();
    let chapter = e.chapter.map_or_else(String::new, |c| {
        format!("; from Chapter {}", js_number_string(c.0))
    });
    format!("- [{}]({}): {}{chapter}", e.name, e.url, parts.join("; "))
}

fn section(title: &str, intro: &str, lines: Vec<String>) -> Vec<String> {
    let mut out = vec![
        format!("## {title}"),
        String::new(),
        intro.to_owned(),
        String::new(),
    ];
    out.extend(lines);
    out.push(String::new());
    out
}

fn lines(atlas: &Atlas, q: Value, keys: &[&str]) -> Vec<String> {
    atlas
        .entities(&query(q))
        .items
        .iter()
        .map(|e| fact_line(e, keys))
        .collect()
}

const VEHICLE_KEYS: [&str; 11] = [
    "make",
    "vehicleClass",
    "mapGroups",
    "swankness",
    "speedRating",
    "topSpeed",
    "seats",
    "cargoCapacity",
    "price",
    "spawnCount",
    "storyDependent",
];

fn coverage_lines(types: &TypesResult) -> Vec<String> {
    types
        .types
        .iter()
        .filter(|t| !t.attributes.is_empty())
        .map(|t| {
            format!(
                "- {} ({}): {}",
                t.name,
                t.count,
                t.attributes
                    .iter()
                    .map(|a| format!("{} {}/{}", a.key, a.known, t.count))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
        .collect()
}

fn gap_lines(types: &TypesResult) -> Vec<String> {
    types
        .types
        .iter()
        .filter(|t| t.count == 0 || t.gap.is_some())
        .map(|t| {
            format!(
                "- {}: {}",
                t.name,
                t.gap.as_deref().unwrap_or("no records yet.")
            )
        })
        .collect()
}

fn robbery_section(atlas: &Atlas) -> Vec<String> {
    let page = atlas.entities(&query(
        json!({ "type": "robbery", "sort": "payoutMax", "has": "payoutMax", "limit": 60 }),
    ));
    let keys = [
        "targetKind",
        "securityLevel",
        "payoutMin",
        "payoutMax",
        "vaults",
        "safes",
        "valuables",
    ];
    section(
        &format!(
            "Robbery targets by maximum take (top {} of {} with a take value)",
            page.items.len(),
            page.total
        ),
        "Gross takes are conditional. Check chapter and mission prerequisites on the linked record before including a target in a plan.",
        page.items.iter().map(|r| fact_line(r, &keys)).collect(),
    )
}

pub fn llms_full(atlas: &Atlas) -> String {
    let (overview, types) = (atlas.overview(), atlas.types());
    let mut out = vec![
        llms_txt(&overview, &types).trim().to_owned(),
        String::new(),
        "# Full reference".into(),
        String::new(),
        "Each line links the record's canonical page. Facts show `(status, source)`; `unknown` means no source has it.".into(),
        String::new(),
    ];
    out.extend(section("Coverage at a glance", "How many records know each fact. A fact with 0 known cannot be answered from any source here.", coverage_lines(&types)));
    out.extend(section(
        "Known gaps",
        "Types with no or thin data, and why.",
        gap_lines(&types),
    ));
    out.extend(section(
        "Story chapters",
        "From GTA Atlas (CC BY-SA 4.0); order follows PC Gamer's published list.",
        lines(
            atlas,
            json!({ "type": "chapter", "sort": "number", "order": "asc" }),
            &["title", "missionCount"],
        ),
    ));
    out.extend(section(
        "Missions in story order",
        "A published order does not imply a prerequisite. Read each mission's sourced requirements and rewards.",
        lines(atlas, json!({ "type": "mission", "sort": "order", "order": "asc" }), &["chapter", "order", "prerequisites", "cashReward"]),
    ));
    out.extend(section(
        "Hypercars (GTAVIMap 'Hyper' spawn group)",
        "Measured top speed is unknown in every source; speedRating is GTABase's 0-10 in-game rating and swankness a desirability rating, neither a speed.",
        lines(atlas, json!({ "type": "vehicle", "where": "mapGroups=Hyper" }), &VEHICLE_KEYS),
    ));
    out.extend(section(
        "Super class (game files)",
        "",
        lines(
            atlas,
            json!({ "type": "vehicle", "where": "vehicleClass=Super" }),
            &VEHICLE_KEYS,
        ),
    ));
    out.extend(section(
        "Vehicles with a published speed rating",
        "GTABase 0-10 in-game ratings, directly or via GTA Atlas.",
        lines(
            atlas,
            json!({ "type": "vehicle", "sort": "speedRating", "has": "speedRating", "limit": 25 }),
            &["vehicleClass", "speedRating", "accelerationRating", "seats"],
        ),
    ));
    out.extend(section(
        "Trucks (GTAVIMap 'Truck' spawn group)",
        "Cargo capacity is GTABase's published trunk storage value (unit not stated) where known, otherwise unknown.",
        lines(atlas, json!({ "type": "vehicle", "where": "mapGroups=Truck", "sort": "cargoCapacity" }), &VEHICLE_KEYS),
    ));
    out.extend(section(
        "Properties (garages and safehouses)",
        "Price and vehicle capacity from GTA Atlas.",
        lines(
            atlas,
            json!({ "type": "property", "sort": "vehicleCapacity" }),
            &[
                "propertyType",
                "price",
                "vehicleCapacity",
                "unlockRequirement",
            ],
        ),
    ));
    out.extend(robbery_section(atlas));
    out.extend(section(
        "Named valuables (rewards)",
        "",
        lines(atlas, json!({ "type": "reward" }), &["kind", "foundIn"]),
    ));
    out.extend(section(
        "Weapons with a published price",
        "",
        lines(
            atlas,
            json!({ "type": "weapon", "has": "price", "sort": "price" }),
            &["weaponClass", "price"],
        ),
    ));
    out.extend(section(
        "Characters",
        "",
        lines(
            atlas,
            json!({ "type": "character" }),
            &["role", "affiliations"],
        ),
    ));
    out.join("\n")
}

pub fn robots_txt() -> String {
    format!(
        "# {NAME}: public data for people, search engines and AI agents.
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

Sitemap: {SITE}/sitemap.xml
Agentmap: {SITE}/.well-known/ai-catalog.json
"
    )
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn lastmod(built_at: &str) -> String {
    if built_at.is_empty() {
        return String::new();
    }
    format!(
        "<lastmod>{}</lastmod>",
        built_at.get(..10).unwrap_or(built_at)
    )
}

pub fn urlset(urls: &[String], built_at: &str) -> String {
    let lastmod = lastmod(built_at);
    let body = urls
        .iter()
        .map(|u| format!("<url><loc>{}</loc>{lastmod}</url>", xml_escape(u)))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n{body}\n</urlset>\n"
    )
}

pub fn sitemap_index(sitemaps: &[String], built_at: &str) -> String {
    let lastmod = lastmod(built_at);
    let body = sitemaps
        .iter()
        .map(|u| format!("<sitemap><loc>{}</loc>{lastmod}</sitemap>", xml_escape(u)))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<sitemapindex xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n{body}\n</sitemapindex>\n"
    )
}

/// Every sitemap: `(name, urls)`, for `/sitemaps/<name>.xml`.
pub fn sitemaps(atlas: &Atlas) -> Vec<(String, Vec<String>)> {
    let mut pages: Vec<String> = [
        "/",
        "/types",
        "/categories",
        "/downloads/",
        "/llms.txt",
        "/llms-full.txt",
        "/api/docs",
    ]
    .iter()
    .map(|p| format!("{SITE}{p}"))
    .collect();
    pages.extend(TYPES.iter().map(|t| format!("{SITE}/{}", t.path)));
    pages.extend(
        atlas
            .catalog()
            .categories
            .iter()
            .map(|c| format!("{SITE}/categories/{}", c.id)),
    );
    let entities = atlas
        .entity_index(None)
        .iter()
        .map(|e| entity_url(&e.kind, &e.id[e.kind.len() + 1..]))
        .collect();
    let mut out = vec![
        ("pages".to_owned(), pages),
        ("entities".to_owned(), entities),
    ];
    let places = atlas.place_index(None);
    for (i, chunk) in places.chunks(PLACES_PER_SITEMAP).enumerate() {
        out.push((
            format!("places-{}", i + 1),
            chunk.iter().map(|p| place_url(&p.id)).collect(),
        ));
    }
    out
}

/// RFC 9727 API catalog as an RFC 9264 linkset.
pub fn api_catalog() -> Value {
    json!({
        "linkset": [
            {
                "anchor": format!("{SITE}/api"),
                "service-desc": [{ "href": format!("{SITE}/openapi.json"), "type": "application/openapi+json" }],
                "service-doc": [{ "href": format!("{SITE}/api/docs"), "type": "text/html" }, { "href": format!("{SITE}/llms.txt"), "type": "text/plain" }],
                "status": [{ "href": format!("{SITE}/api/health"), "type": "application/json" }]
            },
            {
                "anchor": format!("{SITE}/api/v1"),
                "service-desc": [{ "href": format!("{SITE}/openapi.json"), "type": "application/openapi+json" }],
                "service-doc": [{ "href": format!("{SITE}/api/docs"), "type": "text/html" }],
                "status": [{ "href": format!("{SITE}/api/health"), "type": "application/json" }]
            },
            {
                "anchor": format!("{SITE}/mcp"),
                "service-desc": [{ "href": format!("{SITE}/.well-known/mcp/server-card.json"), "type": "application/json" }],
                "service-doc": [{ "href": format!("{SITE}/llms.txt"), "type": "text/plain" }]
            }
        ]
    })
}

/// MCP server card (SEP-1649 draft shape).
pub fn server_card() -> Value {
    json!({
        "$schema": "https://static.modelcontextprotocol.io/schemas/mcp-server-card/v1.json",
        "version": "1.0",
        "protocolVersion": MCP_PROTOCOLS[0],
        "serverInfo": { "name": "leonida-atlas", "title": NAME, "version": VERSION },
        "description": TAGLINE,
        "documentationUrl": format!("{SITE}/llms.txt"),
        "repository": REPO,
        "transport": { "type": "streamable-http", "endpoint": format!("{SITE}/mcp") },
        "remotes": [{ "type": "streamable-http", "url": format!("{SITE}/mcp") }],
        "supportedProtocolVersions": MCP_PROTOCOLS,
        "authentication": { "required": false, "schemes": [] },
        "capabilities": { "tools": { "listChanged": false }, "resources": {}, "prompts": {} },
        "instructions": "Read-only GTA VI data. Call list_entity_types to see what is known, find_entities to filter/sort with coverage, get_entity for one record with relations and citations. Unknown facts are null with status unknown: report them as unknown.",
        "tools": tools()
    })
}

/// The short manifest some clients read from /.well-known/mcp.json.
pub fn mcp_manifest() -> Value {
    json!({
        "serverInfo": { "name": "leonida-atlas", "version": VERSION },
        "description": TAGLINE,
        "url": format!("{SITE}/mcp"),
        "transport": { "type": "streamable-http" },
        "authentication": { "required": false },
        "capabilities": { "tools": true },
        "serverCard": format!("{SITE}/.well-known/mcp/server-card.json"),
        "examples": [
            { "method": "tools/call", "params": { "name": "find_entities", "arguments": { "type": "vehicle", "where": "mapGroups=Hyper", "chapter": 3 } } },
            { "method": "tools/call", "params": { "name": "get_entity", "arguments": { "id": "chapter:3" } } }
        ]
    })
}

pub fn skill_md() -> String {
    let examples = EXAMPLES
        .iter()
        .map(|(what, path)| format!("- {what}: `{SITE}{path}`"))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "---
name: leonida-atlas
description: Answer GTA VI questions (vehicles, robberies and heists, missions by chapter, garages, characters, places, routes) with cited, provenance-tagged data from Leonida Atlas. Use when a user asks about GTA VI story mode facts, planning, or map locations.
---

# Leonida Atlas

Public, read-only GTA VI data at {SITE}. No key, no cookies, CORS open.

## How to use
1. `GET {SITE}/api/types`: entity types, their fact keys, and how many records know each fact.
2. `GET {SITE}/api/entities?type=<type>&q=&chapter=&where=key=value&sort=<fact>&order=desc`: filter and rank (`where` also takes `!=` and numeric `>`, `>=`, `<`, `<=`, e.g. `payoutMax>=100000`). Read `coverage`: if `known` is 0, the data does not exist; say it is unknown.
3. `GET {SITE}/api/entities/<id>`: one record with every fact, resolved relations, reverse relations and citations.
4. Places: `/api/search?q=`, `/api/nearby?x=&y=`, `/api/places/<id>`; routes: `/api/route?fromX=&fromY=&toX=&toY=`.
5. MCP (Streamable HTTP, no auth): {SITE}/mcp with tools `list_entity_types`, `find_entities`, `get_entity`, `search_places`, `plan_route` and more.

## Rules
- Every fact has `status` (confirmed, community-reported, estimated, speculative, unknown) and `source`. Say which.
- `unknown` means no source has it. Never fill it in.
- Cite each record's `url` (HTML; add `.md` for Markdown).

## Examples
{examples}
"
    )
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub const SKILL_PATH: &str = "/.well-known/agent-skills/leonida-atlas/SKILL.md";

pub fn agent_skills(skill: &str) -> Value {
    json!({
        "$schema": "https://schemas.agentskills.io/discovery/0.2.0/schema.json",
        "skills": [{
            "name": "leonida-atlas",
            "type": "skill-md",
            "description": "Answer GTA VI questions with cited, provenance-tagged data from Leonida Atlas (HTTP API and MCP).",
            "url": SKILL_PATH,
            "digest": format!("sha256:{}", sha256_hex(skill.as_bytes()))
        }]
    })
}

/// A2A agent card. The agent is deterministic: it searches the atlas and returns matching records with URLs.
pub fn agent_card() -> Value {
    json!({
        "protocolVersion": "0.3.0",
        "name": NAME,
        "description": format!("{TAGLINE} The A2A interface is deterministic search, not a language model: send words, get matching records with their URLs."),
        "version": VERSION,
        "url": format!("{SITE}/a2a"),
        "preferredTransport": "JSONRPC",
        "supportedInterfaces": [{ "url": format!("{SITE}/a2a"), "protocolBinding": "JSONRPC", "protocolVersion": "1.0" }],
        "provider": { "organization": "Leonida Atlas", "url": SITE },
        "documentationUrl": format!("{SITE}/llms.txt"),
        "capabilities": { "streaming": false, "pushNotifications": false, "stateTransitionHistory": false },
        "defaultInputModes": ["text/plain"],
        "defaultOutputModes": ["text/plain", "application/json"],
        "securitySchemes": {},
        "security": [],
        "skills": [{
            "id": "search-atlas",
            "name": "Search GTA VI data",
            "description": "Finds entities (vehicles, robbery targets, missions, properties, characters...) and places matching the words sent, with provenance and canonical URLs.",
            "tags": ["gta6", "gta vi", "search", "vehicles", "missions", "map"],
            "examples": ["Granforma Zorrusso", "big bank", "chapter 3", "garage"],
            "inputModes": ["text/plain"],
            "outputModes": ["text/plain", "application/json"]
        }]
    })
}

/// ARD / ai-catalog manifest.
pub fn ai_catalog() -> Value {
    json!({
        "specVersion": "1.0",
        "host": { "displayName": NAME, "identifier": "did:web:gta.phall.io", "url": SITE },
        "entries": [
            {
                "identifier": "urn:air:gta.phall.io:server:leonida-atlas",
                "displayName": format!("{NAME} MCP server"),
                "description": TAGLINE,
                "type": "application/mcp-server-card+json",
                "url": format!("{SITE}/.well-known/mcp/server-card.json"),
                "representativeQueries": ["fastest hypercar available in GTA VI chapter 3", "GTA VI garages with the most vehicle slots", "which GTA VI banks have the biggest payout", "GTA VI chapter 3 missions in order"]
            },
            {
                "identifier": "urn:air:gta.phall.io:api:leonida-atlas",
                "displayName": format!("{NAME} HTTP API"),
                "description": "OpenAPI 3.1 description of the read-only HTTP API.",
                "type": "application/openapi+json",
                "url": format!("{SITE}/openapi.json"),
                "representativeQueries": ["list GTA VI robbery targets sorted by payout", "GTA VI vehicle data with sources", "search GTA VI map locations"]
            },
            {
                "identifier": "urn:air:gta.phall.io:agent:leonida-atlas",
                "displayName": format!("{NAME} A2A agent"),
                "description": "Deterministic search over the atlas via A2A JSON-RPC.",
                "type": "application/a2a-agent-card+json",
                "url": format!("{SITE}/.well-known/agent-card.json"),
                "representativeQueries": ["find GTA VI vehicle Zorrusso", "GTA VI big bank robbery"]
            },
            {
                "identifier": "urn:air:gta.phall.io:skill:leonida-atlas",
                "displayName": format!("{NAME} agent skill"),
                "description": "How to query the atlas and cite it.",
                "type": "text/markdown",
                "url": format!("{SITE}{SKILL_PATH}"),
                "representativeQueries": ["how to look up GTA VI data with citations", "GTA VI data API for agents"]
            }
        ]
    })
}
