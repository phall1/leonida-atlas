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

## Follow-up 2026-12-07: GTABase pages and post-release sources

GTA VI has released and fan databases exist, so the candidate sources were checked again. Each was checked for robots.txt and terms before any programmatic fetch. The reasons are in `DATA-LICENSE.md` ("Checked and not imported") and in `notImported` in `scripts/sources.ts`.

- **Imported: GTABase pages.** robots.txt allows the pages and no published terms forbid reuse of facts. `bun run data:fetch` caches 229 pages under `.cache/sources/gtabase-vi/`: 6 class rankings, the missions index, 144 vehicle pages and 85 story mission pages. It fetches one page at a time, 1.5 s apart, with a generic user agent. `scripts/build/gtabase-pages.ts` parses only labelled fields; each value's note is its page URL. 93 vehicle pages match a record by make, name and model year. The other 51 are livery or one-off variants with no record, and are skipped rather than created. All 85 mission pages match.
- **Not imported.** Dexerto, op.gg, GTA Bites, GTA Boss, gamertagmythras and zero1 have terms that forbid scraping or reuse. meowdb requires permission. tracker.gg, mtwildwood, KeenGamer, games.gg, gtaviinsider, u7buy, GamesFuze and thegameswiki put every page behind a bot challenge. wiki.eso-ui.com is all rights reserved. gta6gpt's speeds rest on trailers and pre-alpha leaks. vice6map's figures are labelled estimates for 12 vehicles whose names match no released model. Fandom is CC BY-SA but has no GTA VI stats, rewards or Chapter 3 mission pages. The GTA VI game-file dumps used here have no handling table, and none was found published elsewhere.
- **Status.** Every GTABase value is `community-reported`. Nothing was promoted to `confirmed`: many agreements are with GTA Atlas ratings, which GTA Atlas itself takes from GTABase, so they are second publications, not independent checks. An agreeing claim is recorded in `corroboratedBy`; a different value is added to `alternatives` with its page. Reworded claims compare by content, not wording: the same cash amounts, a giver named in full or by first name, prerequisite text naming the same missions.
- **Separate fields.** GTABase's 0-10 ratings fill `speedRating` and the other rating fields. `topSpeed` (km/h) stays unknown: no allowed source publishes a measurement, and no mph figure was imported. GTABase's trunk "Storage" value fills `cargoCapacity`, with a note that the unit is not stated. It is never mixed with seats. New fields `theftSecurity` and `tracker` carry the published lock security and tracker.

| Field | Before (`ea796eb`) | After |
| --- | ---: | ---: |
| Vehicle speed / acceleration / off-road / strength rating | 68 | 139 / 441 |
| Vehicle asphalt handling rating | 3 | 90 |
| Vehicle cargo capacity | 0 | 68 (6 of 12 mapped trucks) |
| Vehicle listed story price / sell value | 3 / 60 | 53 / 100 |
| Vehicle registrable | 4 | 93 |
| Vehicle theft security / tracker | new | 28 / 72 |
| Vehicle measured top speed | 0 | 0 |
| Mission giver | 18 | 91 / 95 |
| Mission prerequisites | 19 | 29 (17 of 28 in Chapter 3, up from 11) |
| Mission rewards / base cash reward | 18 / 8 | 60 / 25 (Chapter 3: 21 / 6, up from 10 / 4) |
| Mission chapter with a second publication | 0 | 85 |
| Fields with conflicting claims | 26 | 45 |
| Fields with corroborating citations | 15 | 235 |

**Notable conflicts.**
- The Cartel Heist cash: PowerPyx reports $120,000 (selected); GTABase reports $150,000 for a perfect heist and $100,000 otherwise (alternative).
- Seats disagree for 14 vehicles, e.g. Mule (GTA Atlas 6, GTABase 2) and Spritz (10 against 2).
- Sell value disagrees for the Bobcat XL and Rancher.
- GTABase places Mansion Thrax and Delivery Day in Chapter 3; the PowerPyx mission walkthroughs place them in Chapter 4. This was already recorded.
- The outlets' "Thrax 8.7 or 9.2" is not a conflict: the standard Thrax rates 8.7 and Andrew Node's one-off Thrax rates 9.2, on separate records.

**Chapter 3 answer, local API (`/api/plan?goal=chapter-plan&chapter=3`).**
- Hypercar: the Truffade Thrax. It rates 8.7/10 speed and 8.6 acceleration, lists at $100,000, has Advanced (Key Cloner) security and an Advanced tracker, and has a documented Chapter 3 garage path. Andrew Node's Thrax rates higher (9.2) but is a one-off, not in the Hyper spawn group.
- Truck: the Vapid Guardian TX2, with trunk storage 6. The Biff, Hauler, Packer, Phantom Custom and Rubble have 4. Cargo is unknown for the Mule, Benson, MB2-10, D7700, Taco Van and Yankee.
- Heist: The Cartel Heist, given by Raul. It requires Hidden Charges, which requires Company Property and Cooties. PowerPyx reports this chain and GTABase corroborates it. Its cash is the disputed $120,000 or $100,000/$150,000. Equipment: the Dye Pack Jammer from Credit Check and the Key Cloner from Clonin' Keys, plus the mission-supplied drill.
- Every value cites its page.

**Verification.** `bun run data:fetch`, `data:build`, `data:sql` and `check` pass (153 tests). The gzipped SQL import grew from 2.80 MB to 2.82 MB, so the Durable Object import cost is effectively unchanged.
