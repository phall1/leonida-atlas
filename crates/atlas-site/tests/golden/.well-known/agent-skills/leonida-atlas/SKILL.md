---
name: leonida-atlas
description: Answer GTA VI questions (vehicles, robberies and heists, missions by chapter, garages, characters, places, routes) with cited, provenance-tagged data from Leonida Atlas. Use when a user asks about GTA VI story mode facts, planning, or map locations.
---

# Leonida Atlas

Public, read-only GTA VI data at https://gta.phall.io. No key, no cookies, CORS open.

## How to use
1. `GET https://gta.phall.io/api/types`: entity types, their fact keys, and how many records know each fact.
2. `GET https://gta.phall.io/api/entities?type=<type>&q=&chapter=&where=key=value&sort=<fact>&order=desc`: filter and rank (`where` also takes `!=` and numeric `>`, `>=`, `<`, `<=`, e.g. `payoutMax>=100000`). Read `coverage`: if `known` is 0, the data does not exist; say it is unknown.
3. `GET https://gta.phall.io/api/entities/<id>`: one record with every fact, resolved relations, reverse relations and citations.
4. Places: `/api/search?q=`, `/api/nearby?x=&y=`, `/api/places/<id>`; routes: `/api/route?fromX=&fromY=&toX=&toY=`.
5. MCP (Streamable HTTP, no auth): https://gta.phall.io/mcp with tools `list_entity_types`, `find_entities`, `get_entity`, `search_places`, `plan_route` and more.

## Rules
- Every fact has `status` (confirmed, community-reported, estimated, speculative, unknown) and `source`. Say which.
- `unknown` means no source has it. Never fill it in.
- Cite each record's `url` (HTML; add `.md` for Markdown).

## Examples
- Player-state plan from Chapter 3 (no assumed inventory or completed missions): `https://gta.phall.io/api/plan?goal=chapter-plan&chapter=3`
- What can be answered (types, facts, coverage): `https://gta.phall.io/api/types`
- Hypercars (GTAVIMap 'Hyper' spawn group) available by Chapter 3: `https://gta.phall.io/api/entities?type=vehicle&where=mapGroups=Hyper&chapter=3`
- Vehicles by GTABase speed rating (unknown sorted last): `https://gta.phall.io/api/entities?type=vehicle&sort=speedRating&limit=10`
- Trucks (Truck spawn group) by published cargo capacity (GTABase trunk storage, unit not stated): `https://gta.phall.io/api/entities?type=vehicle&where=mapGroups=Truck&sort=cargoCapacity`
- Garages by vehicle capacity, with price: `https://gta.phall.io/api/entities?type=property&sort=vehicleCapacity`
- Robbery targets by maximum take: `https://gta.phall.io/api/entities?type=robbery&sort=payoutMax&limit=10`
- Chapter 3 missions in story order: `https://gta.phall.io/api/entities?type=mission&inChapter=3&sort=order&order=asc&limit=30`
- What is open after a given mission: `https://gta.phall.io/api/entities?completedMission=mission:credit-check&type=robbery&sort=payoutMax`
- One record with relations, reverse relations and citations: `https://gta.phall.io/api/entities/vehicle:thrax`
- Everything known about Chapter 3: `https://gta.phall.io/api/entities/chapter:3`
- Places by name or kind: `https://gta.phall.io/api/search?q=gun+store`
- Driving route: `https://gta.phall.io/api/route?fromX=1400&fromY=2800&toX=-6500&toY=3967`
