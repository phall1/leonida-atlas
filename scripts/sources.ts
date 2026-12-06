import type { Source } from "../src/domain/Atlas.ts"

export const cacheDir = new URL("../.cache/sources/", import.meta.url).pathname
export const hashDatabaseRevision = "c6c5820a7d9e777734b8c57936fe49b9bf1fde1d"
export const hashDatabaseVehicleFile = `nothgm/${hashDatabaseRevision}/vehicles.tsv`
export const hashDatabaseGangFile = `nothgm/${hashDatabaseRevision}/gang_operations.tsv`

/**
 * Every upstream this atlas draws on. To add one: register it here, fetch it in
 * `fetch-sources.ts`, and turn it into places in `build-data.ts` (or drop a
 * hand-written file into `data/curated/`).
 */
export const sources = {
  gtavimap: {
    id: "gtavimap",
    name: "GTAVIMap by jeanropke",
    url: "https://jeanropke.github.io/GTAVIMap/",
    license: "GTAVIMap data terms: \"You may reuse the data collected by GTAVIMap, subject to the rights of the game's owners.\"",
    attribution: "Location data from GTAVIMap (jeanropke.github.io/GTAVIMap)",
    description:
      "Positions recovered from the GTA VI game files: collectibles, stunts, shops, activities, vehicle spawns, safes, the road graph and path network.",
    retrievedAt: ""
  },
  gtadb: {
    id: "gtadb",
    name: "GTA VI Landmarks Data, map.gtadb.org",
    url: "https://map.gtadb.org",
    license: "CC BY 4.0",
    attribution: "GTA VI Landmarks Data (CC BY 4.0) — https://map.gtadb.org",
    description:
      "Thousands of named landmarks mapped by the GTA VI Mapping Project community, each with its real-world Florida counterpart.",
    retrievedAt: ""
  },
  "durtyfree-vi": {
    id: "durtyfree-vi",
    name: "DurtyFree GTA VI data dumps",
    url: "https://github.com/DurtyFree/gta-vi-data-dumps",
    license: "No licence stated; used as reference facts (model names, classes, flags).",
    attribution: "Vehicle, weapon and wildlife metadata from DurtyFree/gta-vi-data-dumps",
    description: "Game-file metadata for vehicles, weapons, pickups and animals (GTA VI build 1.0.2.1).",
    retrievedAt: ""
  },
  gta6help: {
    id: "gta6help",
    name: "GTA6Help Leonida data",
    url: "https://gta6help.com/map/data/",
    license: "CC BY 4.0",
    attribution: "GTA6Help (https://gta6help.com/map/data/), CC BY 4.0",
    description: "Weapon names, manufacturers and classes; clothing and shoe store locations.",
    retrievedAt: ""
  },
  atlasgta: {
    id: "atlasgta",
    name: "GTA Atlas data feed",
    url: "https://atlasgta.com/data/index.json",
    license: "CC BY-SA 4.0",
    attribution: "GTA Atlas (https://atlasgta.com), CC BY-SA 4.0",
    description:
      "Community reference rows, each with its own sources and confidence: story missions with chapter and order, garages with price and capacity, vehicle ratings, seats and acquisition, characters, collectible sets and weapon acquisition. Facts derived from it are shared under CC BY-SA 4.0.",
    retrievedAt: ""
  },
  "powerpyx-vi": {
    id: "powerpyx-vi",
    name: "PowerPyx GTA VI guides",
    url: "https://www.powerpyx.com/gta-6-grand-theft-auto-vi-wiki-strategy-guide/",
    license: "Reference facts only; PowerPyx prose, screenshots and datasets are not redistributed.",
    attribution: "Selected GTA VI gameplay facts cited to PowerPyx",
    description: "Post-release gameplay observations, manually checked and recorded with per-fact guide URLs.",
    retrievedAt: "2026-12-06"
  },
  nothgm: {
    id: "nothgm",
    name: "NotHGM GTA 6 hash database",
    url: `https://github.com/NotHGM/gta6-hash-database/tree/${hashDatabaseRevision}`,
    license: "MIT for NotHGM's own work; only factual game identifiers, names and completion flags imported.",
    attribution: "GTA 6 hash database, Copyright (c) 2026 NotHGM",
    description: "Released-game model names and make labels, and completion flags from checked story saves.",
    retrievedAt: "2026-12-06"
  },
  "gtabase-vi": {
    id: "gtabase-vi",
    name: "GTABase GTA VI guides",
    url: "https://www.gtabase.com/grand-theft-auto-vi/",
    license: "Reference facts only; no GTABase prose, imagery or datasets are redistributed.",
    attribution: "Selected in-game vehicle ratings and property values cited to GTABase",
    description: "Reviewed individual rating, price and progression claims, with links to the relevant pages.",
    retrievedAt: "2026-12-06"
  },
  "gta6help-guides": {
    id: "gta6help-guides",
    name: "GTA6Help gameplay guides",
    url: "https://gta6help.com/guides/",
    license: "Reference facts only; the CC BY 4.0 map-data grant does not cover the guides.",
    attribution: "Selected gameplay facts cited to GTA6Help guides",
    description: "Reviewed individual acquisition claims reported by GTA6Help.",
    retrievedAt: "2026-12-06"
  },
  community: {
    id: "community",
    name: "Leonida Atlas contributors",
    url: "https://gta.phall.io/contribute",
    license: "CC BY 4.0",
    attribution: "Leonida Atlas contributors",
    description: "Hand-curated additions and corrections in data/curated/.",
    retrievedAt: ""
  }
} satisfies Record<string, Source>

export type SourceId = keyof typeof sources
