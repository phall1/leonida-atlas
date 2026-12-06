# Game-state oracle

Shipped to `main`: `f87cba5` (planner, tours, HTTP/MCP and discovery), `4f81752` (full collectible coverage), `c967bbe` (filter by evaluated access before paging/ranking), `0a42e86` (chapter-compatible campaign and storage shortlists). Deployment is coordinated separately.

## Chapter 3 acceptance result: partial, with evidence

One `GET /api/plan?goal=chapter-plan&chapter=3&limit=4` answered the task against the local HTTP server and SQLite dataset `405861dbf82a45c7`. Twenty warm repetitions returned identical bytes: **8.1 ms median, 9.6 ms p95**, 48,121 bytes uncompressed. Separate entity API reads verified **19 canonical citations and 98 fact records**, including sources, statuses and unknowns. Reproduce with `bun test/benchmark-planner.ts http://localhost:19147`. These are local timings, not production measurements.

- **Hypercar:** the [Thrax](https://gta.phall.io/vehicles/thrax) has a community-reported Chapter 3 garage acquisition after the No Flusher investigation. Chapter alone does not prove access. Top speed and purchase price are unknown.
- **Truck and storage:** the [Mule](https://gta.phall.io/vehicles/mule) has six confirmed seats; cargo capacity and acquisition cost are unknown. [7th Avenue Garage](https://gta.phall.io/properties/7th-avenue-garage) has one confirmed vehicle bay for $12,000, with a community-reported unlock after Daily Driver. These facts do not establish a free bay or that this player can afford it.
- **Campaign:** the hypothetical four-stage run includes [Lombank Bayside](https://gta.phall.io/robberies/native_shop_region_f885a000_2043295360), [Lombank Ocean Beach](https://gta.phall.io/robberies/native_shop_region_f8867000_2233471917), [Fleeca Washington Beach](https://gta.phall.io/robberies/native_shop_region_f8863000_3842831305) and [ICEGEM](https://gta.phall.io/robberies/native_shop_region_f881c000_940493067). Their community-reported takes sum to **$54,000–$145,000 gross**, assuming one successful visit each. The first three depend on [Credit Check](https://gta.phall.io/missions/credit-check), which requires Crosstown Traffic and awards the Dye Pack Jammer. ICEGEM depends on [Yasmani’s Jewelry Jobs](https://gta.phall.io/missions/yasmanis-jewelry-jobs), which requires Boobie Time. Those mission gates are community-reported. Unspecified save progress leaves access unknown; the larger Chapter 4 vaults are excluded.
- **Story rewards:** [The Cartel Heist](https://gta.phall.io/missions/the-cartel-heist) separately reports $120,000 and mission-supplied equipment, conditional on its prerequisites. It is not included in the free-roam gross. No verified cycle time or complete cost model supports an hourly or net profit estimate.

## Collectibles and roads

The planner counts **2,457 distinct mapped collectible places**, using category membership rather than the 40 sample links per entity page. Found IDs are deduplicated. Without the player's found list, found and remaining counts are unknown.

`POST /api/plan/tour` from `(1400, 2800)` through the five [1010 Murals](https://gta.phall.io/collectibles/1010-murals) and back produced **12,549 m**, **523 estimated seconds**, in order 04 → 03 → 02 → 01 → 05. The optimizer minimizes road distance for up to eight supplied stops. Times assume 24 m/s; traffic, time on foot and time collecting are unknown. Clearing the mapped set does not prove 100% game completion.

`bun run check` passed after rebasing the final implementation: 63 tests. Coverage includes HTTP GET/POST and MCP calls, transitive and cyclic prerequisites, omitted versus empty player state, full-set progress, disconnected roads and a tour where nearest-first is suboptimal.
