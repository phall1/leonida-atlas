# Leonida Atlas

The GTA VI map and dataset. Every known place in Leonida, plus vehicles, robberies, missions, chapters, properties and characters. Every fact is sourced; what no source records stays `unknown`.

**https://gta.phall.io**

## API

```sh
curl 'https://gta.phall.io/api/v1/entities?type=vehicle&sort=speedRating&limit=5'
curl 'https://gta.phall.io/api/v1/entities?type=robbery&sort=payoutMax&fields=payoutMax,securityLevel'
curl -H 'Accept: text/markdown' https://gta.phall.io/vehicles/thrax
```

No key. Open CORS. [OpenAPI](https://gta.phall.io/openapi.json) · [Docs](https://gta.phall.io/api/docs) · [llms.txt](https://gta.phall.io/llms.txt) · [Downloads](https://gta.phall.io/downloads/)

`/api/v1` only grows. Breaking changes get `/api/v2`.

## MCP

```sh
claude mcp add --transport http leonida-atlas https://gta.phall.io/mcp
```

Registry: `io.github.phall1/leonida-atlas`. Tools are listed in the [server card](https://gta.phall.io/.well-known/mcp/server-card.json).

## Data

| Type | Records |
|---|---:|
| place | 30,093 |
| robbery | 763 |
| vehicle | 440 |
| mission | 95 |
| property | 30 |
| chapter | 5 |
| character, weapon, reward, collectible, business, species, region | 675 |

Each fact is `{key, value, status, source}`, with status `confirmed`, `community-reported`, `estimated`, `speculative` or `unknown`. List responses report `coverage`: how many records actually know the field you sorted or filtered on.

## Develop

The runtime is being rewritten in Rust (`docs/REWRITE.md`). The data pipeline stays on Bun under `pipeline/` and writes `data/`:

```sh
bun install
bun run data:fetch       # upstream sources into .cache/sources
bun run data:build       # data/atlas.json, data/roads.json
bun run basemap:build    # data/basemap/*.geojson
bun run world:build      # data/world/map (2D packs), data/world/3d (3D tiles)
bun run pipeline:check   # types, lint, data tests
```

Sources are registered in `pipeline/sources.ts`. Hand-curated places go in `data/curated/*.json` and building footprints in `data/buildings/*.json` (`bun run buildings:import`), both validated by CI. See [CONTRIBUTING.md](CONTRIBUTING.md).

Stack: Effect 4, Bun, a custom WebGL2 map engine, Cloudflare Workers with a SQLite Durable Object, deployed by Alchemy. `src/domain` is the single contract for the API, MCP and web client.

## Theming

Every colour, face, radius and map style comes from one theme file in `src/theme/themes/` (night, day, high contrast), validated at build time and held to WCAG AA. Categories carry a tone, not a colour, so a theme recolours every layer; the web reads CSS variables, the WebGL map switches live, and iOS gets generated Swift (`bun run theme:gen`).
Add a theme by adding a file; pick one with `?theme=` or the Theme row. See [DESIGN.md](DESIGN.md#themes).

## Licence

Code: MIT. Data: per source, see [DATA-LICENSE.md](DATA-LICENSE.md). No Rockstar imagery. Not affiliated with Rockstar Games or Take-Two.

Data from GTAVIMap, gtadb.org, gta6help, GTA Atlas, GTABase, PowerPyx, DurtyFree, Open GTA 6 Map (building footprints, CC BY 4.0), gtamaplib (measured landmark heights, public domain) and OpenStreetMap (heights of real-world counterparts, © OpenStreetMap contributors, ODbL).
