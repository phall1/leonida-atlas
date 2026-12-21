---
agent:
  instructions: "Use this search API to find relevant GTA VI records and places across this site with keywords, instead of crawling individual pages. Results are returned in Markdown."
  endpoint: "https://gta.phall.io/.well-known/search?q={query}"
  method: "GET"
  documentation: "https://gta.phall.io/llms.txt"
---
# Leonida Atlas

> Open, read-only GTA VI data for agents: every known place in Leonida plus vehicles, robbery targets, missions, chapters, properties and characters, each fact with its source and verification status. HTTP API, MCP server and plain pages; no key, no JS.

Base URL: https://gta.phall.io. The API is public and read-only (CORS open, no cookies, no key). `/api/v1/...` is the stable alias of `/api/...`. Coordinates are game-world metres (x east, y north); Vice City downtown is near (1400, 2800).

Grounding rules: every fact has `status` (confirmed, community-reported, estimated, speculative, unknown) and `source`. A fact no source records is `unknown` with a null value: report it as unknown, do not guess. List responses carry `coverage` saying how many matches know the sort/filter key. Cite the `url` of each record you use (canonical HTML; the same URL returns Markdown with `Accept: text/markdown` or a `.md` suffix).

## Start here
- [Data types and coverage](https://gta.phall.io/types): what each entity type records and how much is known
- [Full reference for agents](https://gta.phall.io/llms-full.txt): every chapter, mission, property, hyper/super vehicle, truck and top robbery target inline, with citations
- [OpenAPI 3.1](https://gta.phall.io/openapi.json) (also at /api/openapi.json) · [interactive docs](https://gta.phall.io/api/docs)
- [MCP server](https://gta.phall.io/mcp): Streamable HTTP, no auth, protocols 2026-07-28, 2025-11-25, 2025-06-18, 2025-03-26 · [server card](https://gta.phall.io/.well-known/mcp/server-card.json)
- [Bulk download](https://gta.phall.io/downloads): the whole dataset as JSON, NDJSON and GeoJSON with checksums

## Player-state planner
- `GET /api/plan?goal=availability&target=vehicle:thrax&chapter=3` checks the documented acquisition path. A chapter alone does not prove completion of an activity.
- `POST /api/plan` with `{"goal":"availability","target":"vehicle:thrax","state":{"chapter":3,"completedMissions":[]}}` explicitly reports no completed missions. Omit unknown inventory or progress instead of supplying empty lists.
- Goals: `availability`, `fastest-car`, `money-per-hour`, `collectibles`, `chapter-plan`. Sourced speed ratings are not top speeds; gross takes do not establish net income per hour.
- Set `access=available` to rank only options with satisfied documented gates, or `access=blocked` to see unmet gates. Filters run before pagination. An empty available ranking means Atlas could not establish one from the supplied state.
- `POST /api/plan/tour` with `{"from":{"x":1400,"y":2800},"stopIds":["gtavimap:mural_1010_01","gtavimap:mural_1010_02"],"roundTrip":true}`. Supply up to eight place IDs and optional `foundIds`. Optimality is for those stops on the mapped road graph. The result includes leg paths, distance in metres and estimated seconds.

## Entity pages (HTML, cite these)
- [Vehicles](https://gta.phall.io/vehicles): 441 records
- [Weapons](https://gta.phall.io/weapons): 174 records
- [Wildlife](https://gta.phall.io/wildlife): 243 records
- [Characters](https://gta.phall.io/characters): 48 records
- [Robbery targets](https://gta.phall.io/robberies): 763 records
- [Properties](https://gta.phall.io/properties): 30 records
- [Criminal operations](https://gta.phall.io/businesses): 15 records
- [Collectible sets](https://gta.phall.io/collectibles): 62 records
- [Story chapters](https://gta.phall.io/chapters): 5 records
- [Missions](https://gta.phall.io/missions): 95 records
- [Equipment](https://gta.phall.io/equipment): 4 records
- [Mechanics](https://gta.phall.io/mechanics): 0 records (gap: No machine-readable source with reuse permission documents GTA VI's mechanics yet.)
- [Rewards](https://gta.phall.io/rewards): 40 records
- [Regions](https://gta.phall.io/regions): 96 records
- [Place categories](https://gta.phall.io/categories): 30093 places in 249 categories; each place at https://gta.phall.io/places/{id}

## Example requests
- Player-state plan from Chapter 3 (no assumed inventory or completed missions): https://gta.phall.io/api/plan?goal=chapter-plan&chapter=3
- What can be answered (types, facts, coverage): https://gta.phall.io/api/types
- Hypercars (GTAVIMap 'Hyper' spawn group) available by Chapter 3: https://gta.phall.io/api/entities?type=vehicle&where=mapGroups=Hyper&chapter=3
- Vehicles by GTABase speed rating (unknown sorted last): https://gta.phall.io/api/entities?type=vehicle&sort=speedRating&limit=10
- Trucks (Truck spawn group) by published cargo capacity (GTABase trunk storage, unit not stated): https://gta.phall.io/api/entities?type=vehicle&where=mapGroups=Truck&sort=cargoCapacity
- Garages by vehicle capacity, with price: https://gta.phall.io/api/entities?type=property&sort=vehicleCapacity
- Robbery targets by maximum take: https://gta.phall.io/api/entities?type=robbery&sort=payoutMax&limit=10
- Chapter 3 missions in story order: https://gta.phall.io/api/entities?type=mission&inChapter=3&sort=order&order=asc&limit=30
- What is open after a given mission: https://gta.phall.io/api/entities?completedMission=mission:credit-check&type=robbery&sort=payoutMax
- One record with relations, reverse relations and citations: https://gta.phall.io/api/entities/vehicle:thrax
- Everything known about Chapter 3: https://gta.phall.io/api/entities/chapter:3
- Places by name or kind: https://gta.phall.io/api/search?q=gun+store
- Driving route: https://gta.phall.io/api/route?fromX=1400&fromY=2800&toX=-6500&toY=3967

## MCP tools
- `plan_player_state`: Evaluate a goal against player progress, inventory and sourced requirements.
- `plan_tour`: Order a bounded set of mapped stops from a starting position by shortest total road distance.
- `list_entity_types`: The knowledge layer's entity types (vehicle, robbery, mission, chapter, property, character, weapon, reward, collectible, business, species, region, equipment, mechanic), the facts each can carry, and how many records actually know each fact.
- `find_entities`: Filter, sort and page entities with provenance.
- `get_entity`: One entity by id (e.g.
- `suggest`: Turn a player's goal into concrete options on the map.
- `search_places`: Full-text search over every place in Leonida: names, categories, areas, vehicle models, codes and real-world counterparts.
- `nearby`: List places within a radius of a point (game metres), nearest first, optionally filtered by layer or category..
- `get_place`: Full detail for one place by id: description, hint, codes, challenges, linked vehicle, sources, and what else is nearby..
- `find_vehicles`: Look up vehicles by name, make, model or class and see where each one spawns (game-file spawn points), nearest first when a point is given..
- `find_weapons`: List GTA VI weapons by name, manufacturer or class, with the nearest gun stores and ranges..
- `find_wildlife`: Find animal species (hunting, fishing, photography, legendary animals) and the habitats where they spawn..
- `describe_area`: What is around a point: the area's name, nearby regions, counts of every kind of place and the notable ones..
- `find_regions`: Find counties, cities, districts, neighbourhoods and islands of Leonida by name, with their coordinates..
- `plan_route`: Driving route between two points over the game's road network: distance, drive time, path and the areas it passes through..
- `overview`: What this atlas contains: counts per layer, data sources and licences..
- `list_categories`: Every layer and category id (with counts), for filtering other tools..

## Answering a planning question (e.g. "Chapter 3: best hypercar, biggest truck, a heist plan")
Start with [the Chapter 3 plan](https://gta.phall.io/api/plan?goal=chapter-plan&chapter=3). For a specific save, POST JSON to `/api/plan` (MCP: `plan_player_state`). For an optimal order of mapped stops, POST JSON to `/api/plan/tour` (MCP: `plan_tour`), or pass the same body as the URL-encoded `request` query parameter on GET. Route times are estimates; missing unlock conditions or payout rates stay unknown. For the underlying records:
1. `/api/entities/chapter:3` for the chapter's missions in order and what sources say unlocks in it.
2. `/api/entities?type=vehicle&where=mapGroups=Hyper` and `...&where=mapGroups=Truck`; read `coverage`: measured top speed is unknown in every source, and cargo capacity is known only where GTABase publishes a trunk storage value, so say so.
3. `/api/entities?type=robbery&sort=payoutMax` for gross take ranges. Check the individual chapter, mission and equipment evidence: map visibility and free-roam access can unlock at different times.
4. `/api/entities?type=property&sort=vehicleCapacity` for garages with price and slots.
5. Cite each record's `url`, and keep unknowns unknown.

Chapter filters: `chapter=N` means "available by Chapter N" (Chapters 1..N, plus records whose chapter no source gives, flagged in `coverage`); `strictChapter=true` drops those unknowns; `inChapter=N` means "in exactly Chapter N". Chapter eligibility alone does not establish completion of a prerequisite mission. Add `fields=key1,key2` to return only those facts.

## Data
Sources and licences: https://gta.phall.io/api/overview. GTAVIMap by jeanropke (GTAVIMap data terms: "You may reuse the data collected by GTAVIMap, subject to the rights of the game's owners."); GTA VI Landmarks Data, map.gtadb.org (CC BY 4.0); DurtyFree GTA VI data dumps (No licence stated; used as reference facts (model names, classes, flags).); GTA6Help Leonida data (CC BY 4.0); GTA Atlas data feed (CC BY-SA 4.0); PowerPyx GTA VI guides (Reference facts only; PowerPyx prose, screenshots and datasets are not redistributed.); NotHGM GTA 6 hash database (MIT for NotHGM's own work; only factual game identifiers, names and completion flags imported.); GTABase GTA VI guides (Reference facts only. All rights reserved by GTABase; no terms forbid reuse of facts and robots.txt allows these pages (checked 2026-12-06). No GTABase prose, imagery or database export is redistributed.); GTA6Help gameplay guides (Reference facts only; the CC BY 4.0 map-data grant does not cover the guides.); gtamaplib by Robert Luxemburg (Unlicense (public domain)); OpenStreetMap (ODbL 1.0); Open GTA 6 Map (fbritoferreira) (CC BY 4.0); Leonida Atlas contributors (CC BY 4.0). Code: https://github.com/phall1/leonida-atlas (MIT).
