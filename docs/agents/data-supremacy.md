# Data supremacy — 2026-12-06

Shipped to `main`: `a8cf4f2` (weapon and vehicle ratings, sourced alternatives), `816f568` (garage and robbery gates, mission rewards and gear), `6293e3d` (pinned released-game metadata adapter and coverage dashboard), and `af9eed7` (weapon variant matching, fences and vehicle unlock chains). The coordinator owns deployment.

## Measured coverage

Against `c6c5d49`, the checked-in snapshot grew from 2,001 to 2,016 entities. The 30,093 place records are unchanged.

| Field | Before | After |
| --- | ---: | ---: |
| Vehicle acquisition | 193 (included generic labels) | 397 / 441 with specific detail or mapped spawn evidence |
| Vehicle acceleration rating | 66 | 68 / 441 |
| Vehicle off-road handling rating | 0 | 68 / 441 |
| Released-game vehicle display name | 0 | 294 / 441 |
| Weapon damage rating (/10) | 0 | 129 / 174 |
| Weapon magazine size | 0 | 128 / 174 |
| Weapon acquisition / price | 65 / 45 | 128 / 59 of 174 |
| Mission prerequisites / rewards | 0 / 0 | 19 / 18 of 95 |
| Robbery chapter / handling gear for loot | 0 / 0 | 62 / 27 of 763 |
| Property chapter / unlock requirement | 0 / 0 | 19 / 23 of 30 |
| Equipment / named fence businesses | 0 / 0 | 4 / 3 |

The snapshot records 26 fields with conflicting claims and 15 with corroborating citations. The [coverage dashboard](../data-coverage.md) lists every field by verification status. The eight large free-roam vaults use the specific Chapter 4 guide as the primary claim and retain its publisher's conflicting Chapter 5 overview. The Chapter 3 story heist is a separate mission with its own preparation, named participants, and reported payout. A weapon rating is distinct from raw damage; garage slots and passenger seats are distinct from cargo capacity. Andrew Node's standout Thrax has its own record and documented fee, separate from the standard Thrax price listing and the Dalton Island mission delivery.

## Source findings and remaining gaps

- [GTA Atlas](https://atlasgta.com/data/index.json) is CC BY-SA 4.0. Its current feeds have published ratings and magazine sizes but no measured vehicle speeds. Exact names and unambiguous manufacturer names/abbreviations join the weapon rows; unresolved aliases such as `1922` versus `1992` are left unmatched.
- [NotHGM](https://github.com/NotHGM/gta6-hash-database/tree/c6c5820a7d9e777734b8c57936fe49b9bf1fde1d) has released-game labels and save-backed completion flags with a pinned revision. Atlas uses exact model hashes and compound owner IDs. The [DurtyFree VI inventory](https://github.com/DurtyFree/gta-vi-data-dumps) exposes handling references but does not include a handling table that supports measured speed, acceleration times, or cargo limits.
- [PowerPyx](https://www.powerpyx.com/gta-6-grand-theft-auto-vi-wiki-strategy-guide/), [GTABase](https://www.gtabase.com/gta-6/properties/) and [GTA6Help](https://gta6help.com/vehicles/thrax/) support individual gameplay facts with per-claim references. No article text, imagery or third-party database was copied. Seven garages have explicitly scoped base-price figures; the Store n’ Bolt figure is inconsistent with the source's aggregate, so its base price remains unknown.
- [GTA Town's current licence](https://gtatown.com/licence/data) bars redistribution in other datasets and APIs. GTA6Help's vehicle pages still point to an earlier CC BY grant for GTA Town data; no dated reusable export was verified, so Atlas did not import that feed. [GTA Wiki at Weird Gloop](https://gta.wiki/w/GTA_Wiki:Copyright) is noncommercial; Fandom and [MapHeist's open map](https://mapheist.com/en/data/) did not provide reusable, structured gameplay measurements for these gaps.
- [GTABase's speed guide](https://www.gtabase.com/articles/gta-6/gta-6-fastest-cars-ranked-list-by-top-speed) says timed testing is incomplete, and [Pro Game Guides](https://progameguides.com/gta/fastest-cars-in-gta-6-vehicle-top-speed/) labels its GTA 6 Bible figures as estimates. Measured top speed, timed acceleration, truck cargo capacity, most vehicle purchase prices, raw weapon damage, and most free-roam crew counts and mission rewards remain unknown. The remaining high-value evidence is release-build playthrough verification and repeatable measurements.

## Verification

`bun run data:fetch`, `bun run data:build`, `bun run data:sql`, and `bun run check` passed (67 tests). Local REST returned 54 sourced robbery candidates in strict Chapter 3, with no large vaults. Local MCP `get_entity` returned the Mansion Thrax chapter disagreement and prerequisite links. The committed dashboard is compared byte-for-byte with fresh coverage output in the test suite.
