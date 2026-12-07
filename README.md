# Leonida Atlas

**Open GTA VI data for people and AI agents.** Every known place in Leonida, plus vehicles, robbery targets, missions, chapters, properties and characters. Each fact carries its source and a verification status, and facts no source records are `unknown`, never guessed. You get one dataset through an interactive map, a REST API, an MCP server, plain HTML and Markdown pages, and bulk downloads.

**Live:** https://gta.phall.io · [OpenAPI](https://gta.phall.io/openapi.json) · [API docs](https://gta.phall.io/api/docs) · [llms.txt](https://gta.phall.io/llms.txt) · [Downloads](https://gta.phall.io/downloads/) · MCP at `https://gta.phall.io/mcp`

## 30 seconds

```sh
# Hypercars available by Chapter 3, with sources
curl 'https://gta.phall.io/api/v1/entities?type=vehicle&where=mapGroups=Hyper&chapter=3'

# Highest-paying robbery targets, only the facts you need
curl 'https://gta.phall.io/api/v1/entities?type=robbery&sort=payoutMax&limit=5&fields=payoutMax,securityLevel'

# One record with relations and citations, as JSON or Markdown
curl 'https://gta.phall.io/api/v1/entities/chapter:3'
curl -H 'Accept: text/markdown' https://gta.phall.io/vehicles/thrax
```

There is no key, no cookies and no rate-limit sign-up, and CORS is open (`Access-Control-Allow-Origin: *`).

**MCP** (Streamable HTTP, no auth):

```sh
claude mcp add --transport http leonida-atlas https://gta.phall.io/mcp
```

It is listed in the official MCP Registry as `io.github.phall1/leonida-atlas`. For any other client, point it at `https://gta.phall.io/mcp`. The tools are `list_entity_types`, `find_entities`, `get_entity`, `search_places`, `get_place`, `nearby`, `plan_route`, `suggest` and more. The [server card](https://gta.phall.io/.well-known/mcp/server-card.json) lists them all.

## Data model

| Type | Records | What it knows |
|---|---|---|
| place | 30,093 | Position (game metres), category, area, description, sources, confidence |
| vehicle | 440 | Make, class, spawn groups, 0-10 ratings, seats, trunk storage, prices, theft security and tracker, chapter, spawn points |
| robbery | 763 | Security level, take range, safes, vaults, deposit boxes, valuables, codes |
| mission | 95 | Chapter, story order, giver, and where a source has them prerequisites, cash rewards, crew and equipment |
| chapter | 5 | Missions in order, what unlocks in each |
| property | 30 | Price, vehicle capacity, type |
| character, weapon, reward, collectible, business, species, region | 675 | See [/types](https://gta.phall.io/types) |

- **Entities** have a stable id (`vehicle:thrax`, `chapter:3`), a canonical URL to cite, `facts`, `relations` (resolved, with reverse links), `sources`, `gameVersion` and `updatedAt`.
- **Facts** are `{key, value, status, source}`. The status is one of `confirmed`, `community-reported`, `estimated`, `speculative` or `unknown`.
- **List responses** include `coverage`: how many matching records actually know the sort or filter key. An empty ranking means the data is missing, not that the answer is zero.

**API stability.** `/api/v1/…` is the stable path. Within v1, fields and endpoints are only added, never removed or renamed, and a breaking change gets `/api/v2`. `/api/…` is the same API, without the version in the path.

**Bulk data.** https://gta.phall.io/downloads/ has JSON, NDJSON (entities, places) and GeoJSON. The `manifest.json` carries the data version and SHA-256 checksums.

## Sources and licences

The code is MIT (`LICENSE`). The data keeps each source's terms. [DATA-LICENSE.md](DATA-LICENSE.md) has the details; in short:

- GTAVIMap: reuse allowed.
- [gtadb.org](https://map.gtadb.org): CC BY 4.0.
- [gta6help](https://gta6help.com/map/data/): CC BY 4.0.
- [GTA Atlas](https://atlasgta.com): CC BY-SA 4.0, and facts from it are share-alike.
- DurtyFree's dumps: reference facts only.
- PowerPyx, GTABase and GTA6Help guides: reference facts only, each cited to its page.
- Community contributions: CC BY 4.0.

No Rockstar imagery is included. This is a fan project, not affiliated with Rockstar Games or Take-Two Interactive.

## Contribute

Found a wrong fact, or know one that is `unknown`? Open a [data correction](../../issues/new?template=data-correction.yml) or [new place](../../issues/new?template=new-place.yml) issue. You can also add places to `data/curated/*.json` in a pull request; CI validates them. See [CONTRIBUTING.md](CONTRIBUTING.md).

## How it fits together

```
data sources ──bun run data:fetch──▶ .cache/sources ──bun run data:build──▶ data/atlas.json, data/roads.json
                                                                             │
                                            bun run data:sql ◀───────────────┘
                                                  │
              public/data/atlas.sql.gz + atlas-version.json (shipped as static assets)
                                                  │
Cloudflare Worker ── static files ──▶ assets (map app, basemap, road graph, downloads)
        └──────── /api, /mcp, pages, discovery ──▶ AtlasStore Durable Object (SQLite + FTS5)
```

- `src/domain/`: Effect Schemas for the data and every query and result. This is the single contract.
- `src/atlas/Atlas.ts`: the `Atlas` service, which answers every question with SQL against the store. Routing is A* over the game's road graph (`Roads.ts`), and goal-to-category intents live in `Text.ts`.
- `src/api/Api.ts`: the `HttpApi` definition, which also produces the OpenAPI document and the typed web client.
- `src/server/Tools.ts`: the MCP toolkit, one tool per service operation. `Http.ts` mounts the API, the docs and MCP. `Site.ts` serves the canonical pages (HTML or Markdown), llms.txt, robots.txt, sitemaps and the `/.well-known` discovery documents.
- `scripts/build/knowledge.ts`: builds the entity layer (facts with status and source, relations) from every source.
- `src/worker.ts`: the Worker and the `AtlasStore` Durable Object. On its first start after a deploy that changed the data version, the DO imports the shipped SQL.
- `src/web/`: the map app. It is an Effect UI component tree with MapLibre in a mount, and it calls the API through `UiHttpApi` commands derived from `LeonidaApi`.
- `alchemy.run.ts`: the infrastructure, one Worker with its Durable Object on `gta.phall.io`.

## Develop

```sh
bun install
bun run serve      # API + MCP on http://localhost:8791 over a local SQLite copy
bun run dev        # map app on http://localhost:5173 (proxies /api and /mcp to :8791)
bun run check      # typecheck, lint, tests
```

## Update the data

```sh
bun run data:fetch     # download sources into .cache/sources (cached; --refresh to re-fetch)
bun run data:build     # compile + validate into data/atlas.json and data/roads.json
bun run deploy         # emits the import, deploys; the store re-imports on its next start
```

To add places by hand, put them in `data/curated/<name>.json`. `data/curated/schema.json` validates the file in your editor; regenerate it with `bun run data:schema`. Each place's `category` must be an existing id from `/api/catalog`. `bun run data:build` rejects invalid files and names the problem.

To add a source, register it in `scripts/sources.ts`, fetch it in `scripts/fetch-sources.ts` and map it in `scripts/build-data.ts`. Categories and layers are defined in `scripts/build/taxonomy.ts`.

The basemap in `public/basemap/` is vector shapes traced from community map tiles (`bun run basemap:build`). No Rockstar imagery or icons are rehosted.

## Credits

GTAVIMap (jeanropke), gtadb.org (rolux, CC BY 4.0), GTA Atlas (CC BY-SA 4.0), DurtyFree's GTA VI dumps, gta6help (CC BY 4.0).
