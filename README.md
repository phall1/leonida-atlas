# Leonida Atlas

Every known place in GTA VI's Leonida on one interactive map, with a read-only HTTP API and an MCP server over the same data.

**Live:** https://gta.phall.io · [API reference](https://gta.phall.io/api/docs) · [llms.txt](https://gta.phall.io/llms.txt) · MCP at `https://gta.phall.io/mcp`

```sh
claude mcp add --transport http leonida-atlas https://gta.phall.io/mcp
```

It holds 30,093 places in 249 categories, plus 440 vehicles, 174 weapons and 243 wildlife species. Every place records its sources and a confidence level.

## How it fits together

```
data sources ──bun run data:fetch──▶ .cache/sources ──bun run data:build──▶ data/atlas.json, data/roads.json
                                                                             │
                                            bun run data:sql ◀───────────────┘
                                                  │
              public/data/atlas.sql.gz + atlas-version.json (shipped as static assets)
                                                  │
Cloudflare Worker ── /api/*, /mcp, /llms.txt ──▶ AtlasStore Durable Object (SQLite + FTS5)
        └──────── everything else ───────────▶ static assets (map app, basemap, road graph)
```

- `src/domain/`: Effect Schemas for the data and every query and result. This is the single contract.
- `src/atlas/Atlas.ts`: the `Atlas` service, which answers every question with SQL against the store. Routing is A* over the game's road graph (`Roads.ts`), and goal-to-category intents live in `Text.ts`.
- `src/api/Api.ts`: the `HttpApi` definition, which also produces the OpenAPI document and the typed web client.
- `src/server/Tools.ts`: the MCP toolkit, one tool per service operation. `Http.ts` mounts the API, the docs, MCP and llms.txt.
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

GTAVIMap (jeanropke), gtadb.org (rolux, CC BY 4.0), DurtyFree's GTA VI dumps, gta6help (CC BY 4.0). This is a fan project, not affiliated with Rockstar Games or Take-Two Interactive.
