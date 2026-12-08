# Data licence

The code in this repository is MIT (see `LICENSE`). The data is not all under one licence: every place and every fact names its sources, and each source has its own terms. If you reuse the data, keep the source ids that come with each record and credit the sources below.

| Source id | Source | Terms | Credit line |
|---|---|---|---|
| `gtavimap` | [GTAVIMap](https://jeanropke.github.io/GTAVIMap/) by jeanropke | "You may reuse the data collected by GTAVIMap, subject to the rights of the game's owners." | Location data from GTAVIMap (jeanropke.github.io/GTAVIMap) |
| `gtadb` | [GTA VI Landmarks Data](https://map.gtadb.org) | CC BY 4.0 | GTA VI Landmarks Data (CC BY 4.0), https://map.gtadb.org |
| `open-gta6-map` | [Open GTA 6 Map](https://github.com/fbritoferreira/gta6) (building footprints) | CC BY 4.0 | Map data from Open GTA 6 Map (fbritoferreira), CC BY 4.0, https://github.com/fbritoferreira/gta6 |
| `gtamaplib` | [gtamaplib](https://github.com/rolux/gtamaplib) by Robert Luxemburg (triangulated landmark points) | Unlicense (public domain) | Landmark heights triangulated by gtamaplib (Robert Luxemburg), https://github.com/rolux/gtamaplib |
| `osm` | [OpenStreetMap](https://www.openstreetmap.org/copyright) (heights of real-world counterparts) | ODbL 1.0 | Building heights of real-world counterparts © OpenStreetMap contributors, ODbL |
| `gta6help` | [GTA6Help Leonida data](https://gta6help.com/map/data/) | CC BY 4.0 | GTA6Help (https://gta6help.com/map/data/), CC BY 4.0 |
| `atlasgta` | [GTA Atlas data feed](https://atlasgta.com/data/index.json) | CC BY-SA 4.0 | GTA Atlas (https://atlasgta.com), CC BY-SA 4.0 |
| `durtyfree-vi` | [DurtyFree GTA VI data dumps](https://github.com/DurtyFree/gta-vi-data-dumps) | No licence stated. Used only for reference facts: model names, classes, flags. | Vehicle, weapon and wildlife metadata from DurtyFree/gta-vi-data-dumps |
| `powerpyx-vi` | [PowerPyx GTA VI guides](https://www.powerpyx.com/gta-6-grand-theft-auto-vi-wiki-strategy-guide/) | Reference facts only; no redistribution of PowerPyx prose, screenshots or datasets. | Selected GTA VI gameplay facts cited to PowerPyx |
| `gtabase-vi` | [GTABase](https://www.gtabase.com/grand-theft-auto-vi/) | Reference facts only. All rights reserved; no published terms forbid reuse of facts, and robots.txt allows the pages used (checked 2026-12-06). No GTABase prose, imagery or database export is redistributed. | Selected in-game vehicle ratings, prices, storage and mission facts cited to GTABase |
| `gta6help-guides` | [GTA6Help gameplay guides](https://gta6help.com/guides/) | Reference facts only; this is separate from the site's licensed map export. | Selected gameplay facts cited to GTA6Help guides |
| `nothgm` | [NotHGM GTA 6 hash database](https://github.com/NotHGM/gta6-hash-database/tree/c6c5820a7d9e777734b8c57936fe49b9bf1fde1d) | [MIT](https://github.com/NotHGM/gta6-hash-database/blob/c6c5820a7d9e777734b8c57936fe49b9bf1fde1d/LICENSE) for NotHGM's own work. Only game identifiers, labels and completion flags are used. | GTA 6 hash database, Copyright (c) 2026 NotHGM |
| `community` | Contributions in `data/curated/` | CC BY 4.0, granted by contributors when they open a pull request | Leonida Atlas contributors |

What that means in practice:

- **Facts sourced from `atlasgta` are share-alike (CC BY-SA 4.0).** This includes mission order and chapters, garage prices and capacity, vehicle and weapon ratings, and characters. If you redistribute those facts, or a database built from them, release it under CC BY-SA 4.0 too. Each fact's `source` field and each `alternatives[].source` identify which claims have these terms.
- **CC BY 4.0 sources** (`gtadb`, `gta6help`, `open-gta6-map`, `community`): attribution is required. Keep the credit line.
- **`data/buildings/heights/osm.json` is ODbL 1.0.** Each entry is the height of the real Florida building that gtadb pairs with a game building, from OpenStreetMap. If you redistribute that file, or a database built from it, keep it under ODbL and credit "© OpenStreetMap contributors". The 3D world is a produced work from it and carries the credit.
- **Building footprints in `data/buildings/gtadb.json`** are traced from the gtadb.org day-map tiles (CC BY 4.0 data of the GTA VI Mapping Project), like the basemap. The tiles themselves are not included.
- **Reviewed gameplay facts** in `data/evidence/` contain Atlas-authored descriptions and individual reported facts with deep links to the underlying walkthroughs. `corroboratedBy` cites a second publication of the same value; shared upstream reporting is possible.
- **GTABase page facts** come from plain parsing of the labelled fields on selected, cached pages: vehicle pages in the Super, Sports, Commercial, Industrial, Vans and Pickups classes, and the story mission pages GTA Atlas also lists. Each value's `note` is its page URL. Only numbers, names, yes/no flags and short reward labels are kept; descriptions and walkthroughs are not read. GTABase's 0-10 ratings are in-game ratings and stay separate from `topSpeed`; its trunk "Storage" value is recorded as `cargoCapacity` with a note that the unit is not stated.
- **No Rockstar Games artwork, icons or map imagery is included.** The basemap is vector shapes traced from community map tiles. GTA VI, Leonida and the in-game names are trademarks of Take-Two Interactive. This is a fan project, not affiliated with Rockstar Games or Take-Two Interactive.

## Checked and not imported

These were checked on 2026-12-06/07 for vehicle speeds, prices, cargo, mission rewards and heist equipment, and are not fetched or imported. The same list, with reasons, is `notImported` in `scripts/sources.ts`.

| Source | Why not |
|---|---|
| dexerto.com | Terms forbid reproducing content without written permission; robots.txt blocks scraper user agents. |
| op.gg (GTA 6) | Terms forbid scraping, data mining and automated collection. |
| gtabites.com | Terms forbid scraping and automated access. |
| gtaboss.gg | Terms: personal, non-commercial use; no bulk copying of the site's data. |
| gamertagmythras.com, zero1.gg | Terms forbid scraping and republishing. |
| meowdb.com | robots.txt requires written permission before crawling. |
| tracker.gg, gta.mtwildwood.net, keengamer.com, games.gg, gtaviinsider.com, u7buy.com, gamesfuze.com, thegameswiki.com | Bot challenge on every page, robots.txt included: automated access is refused. |
| wiki.eso-ui.com | All rights reserved, no licence. |
| gta6gpt.com | Crawling allowed, but its figures rest on trailers and pre-alpha leaks, not the released game. Leaked material is excluded. |
| vice6map.com | Terms silent, but figures are labelled estimates, cover 12 vehicles, and the names match no released model. |
| gta.fandom.com | CC BY-SA, but its GTA VI pages have no vehicle stats, rewards or Chapter 3 mission pages to import. |
| GTA Town (via GTA6Help vehicle pages) | Licence bars redistribution in other datasets and APIs. |

No published GTA VI handling table (top speed, acceleration time, cargo volume) exists in the game-file dumps used here (DurtyFree, NotHGM at the pinned revision).

The live list, with licences, is at https://gta.phall.io/api/overview. The `sources` block of each bulk download is at https://gta.phall.io/downloads/manifest.json.

### NotHGM MIT notice

Copyright (c) 2026 NotHGM

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
