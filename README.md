# Leonida Atlas

The GTA VI map and dataset. Every known place in Leonida, plus vehicles, robberies, missions, chapters, properties and characters. Every fact is sourced; what no source records stays `unknown`.

**https://gta.phall.io**

## API

```sh
curl 'https://gta.phall.io/api/v1/entities?type=vehicle&sort=speedRating&limit=5'
curl 'https://gta.phall.io/api/v1/entities?type=robbery&sort=payoutMax&fields=payoutMax,securityLevel'
curl https://gta.phall.io/vehicles/thrax.md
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

```sh
mise install            # Rust 1.100.1, Bun, just, wasm-bindgen
bun install
just check              # format, clippy, tests, wasm builds, data pipeline
just dist               # build the whole site into dist/
just serve              # dist/ plus the Worker on :8792
just deploy             # wrangler deploy to gta.phall.io
```

The site is static: a Rust/[Rune](https://github.com/anomalyco/rune) app on WebGPU runs every query in the browser against one data bundle. Pages, llms.txt, sitemaps, OpenAPI and downloads are prerendered. One stateless Worker answers the API and MCP from the same engine. There is no database or server state; static requests cost nothing. See [AGENTS.md](AGENTS.md) for the crates.

The data pipeline is Bun under `pipeline/` and writes `data/`:

```sh
bun run data:fetch       # upstream sources into .cache/sources
bun run data:build       # data/atlas.json, data/roads.json
bun run basemap:build    # data/basemap/*.geojson
bun run world:build      # data/world/map (2D packs), data/world/3d (3D tiles)
bun run pipeline:check   # types, lint, data tests
```

Sources are registered in `pipeline/sources.ts`. Hand-curated places go in `data/curated/*.json` and building footprints in `data/buildings/*.json` (`bun run buildings:import`), both validated by CI. See [CONTRIBUTING.md](CONTRIBUTING.md).

Stack: Rust, Rune (WebGPU UI), [HoloRune](https://github.com/phall1/holorune) core (the 3D sky's time-of-day program), workers-rs, and Effect 4 on Bun for the pipeline.

## Theming

Every colour, face, radius and map style comes from one theme file in `crates/atlas-theme/themes/` (night, day, high contrast), validated at load and held to WCAG AA. Categories carry a tone, not a colour, so a theme recolours every layer, the 2D map and the 3D world included.
Add a theme by adding a file and one registry line; pick one with `?theme=` or the theme picker. See [DESIGN.md](DESIGN.md#themes).

## Licence

Code: MIT. Data: per source, see [DATA-LICENSE.md](DATA-LICENSE.md). No Rockstar imagery. Not affiliated with Rockstar Games or Take-Two.

Data from GTAVIMap, gtadb.org, gta6help, GTA Atlas, GTABase, PowerPyx, DurtyFree, Open GTA 6 Map (building footprints, CC BY 4.0), gtamaplib (measured landmark heights, public domain) and OpenStreetMap (heights of real-world counterparts, © OpenStreetMap contributors, ODbL).
