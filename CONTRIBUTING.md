# Contributing

Bring **data with a source**: a missing place, a wrong position, or a fact that is `unknown` today.

## Report

Open an issue with the **Data correction** or **New place** template. Say how you know: your own playthrough, or a link to a source. Do not link to leaked or pirated material.

## Add places

1. Fork the repo and run `bun install`.
2. Add a file `data/curated/<topic>.json`, or add to an existing one. `data/curated/schema.json` gives your editor completion and checks:

   ```json
   {
     "$schema": "./schema.json",
     "places": [
       {
         "id": "curated:vice-beach-pier-stunt-jump",
         "name": "Pier ramp stunt jump",
         "category": "stunt-jumps",
         "position": { "x": 1412.5, "y": 2788.0, "z": 3.1 },
         "area": ["Vice Beach", "Vice City"],
         "description": "Ramp at the north end of the pier; seen in my own playthrough, Chapter 2.",
         "tags": [],
         "attributes": {},
         "confidence": "community",
         "sources": ["community"]
       }
     ]
   }
   ```

   - `id` must be `curated:<lowercase-slug>`, unique across all curated files.
   - `category` must be an existing category id. They are listed at https://gta.phall.io/categories, or as JSON at `/api/catalog`.
   - `position` is in game-world metres: x east, y north. The map shows the coordinates under the cursor.
   - `sources` lists source ids. Use `community` for your own observation, and say in `description` or `hint` how you know.
3. Run `bun run pipeline:check`. `pipeline/test/curated.test.ts` validates every curated file the same way CI does. It checks the schema, id format and uniqueness, that categories and source ids exist, that positions sit inside Leonida, and that community entries have a description.
4. Open a pull request. CI runs the same check. A maintainer rebuilds the data (`bun run data:build`) and deploys.

By opening a pull request with data, you agree to license that data under CC BY 4.0 (see `DATA-LICENSE.md`).

## Add buildings

The 3D world draws only buildings recorded in `data/buildings/`. Nothing is generated.

1. Trace footprints as polygons in any GIS tool (QGIS works) over the basemap (`data/basemap/*.geojson`), where lng = x / 111319.49 and lat = y / 111319.49. Give a feature `height` in metres and `height_status` when you know it, and `name` or `place` (a place id) when it is one.
2. Convert and check: `bun run buildings:import traced.geojson --source community`. This writes `data/buildings/community.json`. Pass `--status` to give every height the same status. A height with no status is refused.
3. `bun run world:build`, then look at `/3d/`. `bun run pipeline:check` (`pipeline/test/buildings.test.ts`) validates every file as CI does: schema, ids, sources, places, footprints inside Leonida, not self-crossing, and a height that agrees with its status.

A footprint without a height is fine: its height stays `unknown`, and the 3D world draws it one storey tall, the least any building is.

### Where the footprints and heights come from

- `data/buildings/gtadb.json`: every building the game map draws, traced from the gtadb.org day-map tiles at 0.5 m a pixel (`bun run buildings:trace`; the tiles are a colour reference, cached and never shipped). The map draws few houses, so suburbs stay open.
- `data/buildings/open-gta6-map.json`: imported from [Open GTA 6 Map](https://github.com/fbritoferreira/gta6) (CC BY 4.0). Refresh with `bun run data:fetch`, then `bun run buildings:import .cache/sources/open-gta6-map/surface.json --source open-gta6-map --crs open-gta6-map --layer building --skip-invalid`. Where two files trace the same building, the world build keeps one: a recorded height first, then the larger.
- `data/buildings/heights/`: height evidence, points with a height and how it is known (`bun run buildings:heights`, after `bun run data:fetch`):
  - `gtamaplib.json`: rooftop points triangulated from two in-game views by [gtamaplib](https://github.com/rolux/gtamaplib) (public domain), kept when the rays met within 5 m (`community-reported`).
  - `osm.json`: gtadb pairs a game building with the real Florida building it is modelled on; OpenStreetMap gives that building's height (`estimated`, ODbL). Where both sources measure a building, the game's is a median 1.15 × the real one.

The world build gives each footprint of unknown height the best evidence on it (status first, then the tallest). When the evidence knows its part's plan area and the footprint is more than 2.2 times larger, the map has drawn a podium and its tower as one shape: the tower stands on its point and the podium stays one storey. Below that, the highest place recorded inside a footprint raises it (a lower bound). To add a height you measured, add a heights file with your own source (`community`): a point on the building, `height` above the ground or `top` above sea level, a `status` and a `note` saying how you measured it. Trace footprints yourself or take them from a source that allows reuse. Do not use models or collision meshes taken from the game files.

## Rules for facts

- **Never guess.** A missing fact stays missing, and the atlas shows it as `unknown`. A guess presented as a fact is worse than a gap.
- Mark how sure you are. Every fact has a status: `confirmed` (game files or verified in game), `community-reported`, `estimated` (derived, e.g. a name match), or `speculative`.
- **No Rockstar imagery, icons, or copied text.** Write descriptions in your own words.
- Only factual data. No leaks, no datamined content from unreleased builds.

## Add a source

A new structured source has to allow reuse. Check its licence first and record it in `DATA-LICENSE.md`. Then:

1. Register it in `pipeline/sources.ts` with its licence and credit line.
2. Fetch it in `pipeline/fetch-sources.ts`.
3. Map it in `pipeline/build-data.ts` (places) or `pipeline/build/knowledge.ts` (entities and facts).

Every fact keeps the `source` it came from.

## Code

`AGENTS.md` describes the architecture and the one-contract rule: queries and results live in `crates/atlas-core`, and the app, the HTTP API, the MCP tools and the prerendered pages all derive from it. Run `just check` before you push.
