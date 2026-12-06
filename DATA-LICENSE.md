# Data licence

The code in this repository is MIT (see `LICENSE`). The data is not all under one licence: every place and every fact names its sources, and each source has its own terms. If you reuse the data, keep the source ids that come with each record and credit the sources below.

| Source id | Source | Terms | Credit line |
|---|---|---|---|
| `gtavimap` | [GTAVIMap](https://jeanropke.github.io/GTAVIMap/) by jeanropke | "You may reuse the data collected by GTAVIMap, subject to the rights of the game's owners." | Location data from GTAVIMap (jeanropke.github.io/GTAVIMap) |
| `gtadb` | [GTA VI Landmarks Data](https://map.gtadb.org) | CC BY 4.0 | GTA VI Landmarks Data (CC BY 4.0), https://map.gtadb.org |
| `gta6help` | [GTA6Help Leonida data](https://gta6help.com/map/data/) | CC BY 4.0 | GTA6Help (https://gta6help.com/map/data/), CC BY 4.0 |
| `atlasgta` | [GTA Atlas data feed](https://atlasgta.com/data/index.json) | CC BY-SA 4.0 | GTA Atlas (https://atlasgta.com), CC BY-SA 4.0 |
| `durtyfree-vi` | [DurtyFree GTA VI data dumps](https://github.com/DurtyFree/gta-vi-data-dumps) | No licence stated. Used only for reference facts: model names, classes, flags. | Vehicle, weapon and wildlife metadata from DurtyFree/gta-vi-data-dumps |
| `powerpyx-vi` | [PowerPyx GTA VI guides](https://www.powerpyx.com/gta-6-grand-theft-auto-vi-wiki-strategy-guide/) | Reference facts only; no redistribution of PowerPyx prose, screenshots or datasets. | Selected GTA VI gameplay facts cited to PowerPyx |
| `community` | Contributions in `data/curated/` | CC BY 4.0, granted by contributors when they open a pull request | Leonida Atlas contributors |

What that means in practice:

- **Facts sourced from `atlasgta` are share-alike (CC BY-SA 4.0).** This includes mission order and chapters, garage prices and capacity, vehicle and weapon ratings, and characters. If you redistribute those facts, or a database built from them, release it under CC BY-SA 4.0 too. Each fact's `source` field and each `alternatives[].source` identify which claims have these terms.
- **CC BY 4.0 sources** (`gtadb`, `gta6help`, `community`): attribution is required. Keep the credit line.
- **Reviewed gameplay facts** in `data/evidence/` contain Atlas-authored descriptions and individual reported facts with deep links to the underlying walkthroughs. `corroboratedBy` cites a second publication of the same value; shared upstream reporting is possible.
- **No Rockstar Games artwork, icons or map imagery is included.** The basemap is vector shapes traced from community map tiles. GTA VI, Leonida and the in-game names are trademarks of Take-Two Interactive. This is a fan project, not affiliated with Rockstar Games or Take-Two Interactive.

The live list, with licences, is at https://gta.phall.io/api/overview. The `sources` block of each bulk download is at https://gta.phall.io/downloads/manifest.json.
