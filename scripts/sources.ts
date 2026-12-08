import type { Source } from "../src/domain/Atlas.ts"

export const cacheDir = new URL("../.cache/sources/", import.meta.url).pathname
/** gtamaplib's measured landmark points, pinned so a refresh is deliberate. */
export const gtamaplibRevision = "73b847330b6741b0214515178829d0335249df07"
export const hashDatabaseRevision = "c6c5820a7d9e777734b8c57936fe49b9bf1fde1d"
export const hashDatabaseVehicleFile = `nothgm/${hashDatabaseRevision}/vehicles.tsv`
export const hashDatabaseGangFile = `nothgm/${hashDatabaseRevision}/gang_operations.tsv`
/** Which cached GTABase pages exist, their URLs, and the date they were fetched. */
export const gtabaseManifestFile = "gtabase-vi/pages.json"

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
    license:
      "Reference facts only. All rights reserved by GTABase; no terms forbid reuse of facts and robots.txt allows these pages (checked 2026-12-06). No GTABase prose, imagery or database export is redistributed.",
    attribution: "Selected in-game vehicle ratings, prices, storage and mission facts cited to GTABase",
    description:
      "Labelled facts parsed from selected pages, each cited to its page: vehicle pages in the Super, Sports, Commercial, Industrial, Vans and Pickups classes (0-10 ratings, story price, sell value, seats, trunk storage, theft security, tracker) and story mission pages (chapter, giver, cash rewards, named unlocks, prior missions). Plus individually reviewed claims in data/evidence/gtabase-vi.json.",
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
  gtamaplib: {
    id: "gtamaplib",
    name: "gtamaplib by Robert Luxemburg",
    url: `https://github.com/rolux/gtamaplib/tree/${gtamaplibRevision}`,
    license: "Unlicense (public domain)",
    attribution: "Landmark heights triangulated by gtamaplib (Robert Luxemburg, public domain) — https://github.com/rolux/gtamaplib",
    description: "In-game 3D points of landmarks, rooftops and masts, triangulated from pairs of camera views; used as measured roof heights.",
    retrievedAt: "2026-12-08"
  },
  osm: {
    id: "osm",
    name: "OpenStreetMap",
    url: "https://www.openstreetmap.org/copyright",
    license: "ODbL 1.0",
    attribution: "Building heights of real-world counterparts © OpenStreetMap contributors, ODbL — https://www.openstreetmap.org/copyright",
    description:
      "Heights and floor counts of the real Florida buildings that gtadb pairs with game buildings; used as estimated heights for their game counterparts.",
    retrievedAt: "2026-12-08"
  },
  "open-gta6-map": {
    id: "open-gta6-map",
    name: "Open GTA 6 Map (fbritoferreira)",
    url: "https://github.com/fbritoferreira/gta6",
    license: "CC BY 4.0",
    attribution: "Map data from Open GTA 6 Map (fbritoferreira), CC BY 4.0 — https://github.com/fbritoferreira/gta6",
    description: "Building footprints traced from the in-game map tiles (data/surface.json, layer building). No heights.",
    retrievedAt: "2026-12-07"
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

/**
 * Sources checked for vehicle, mission and heist facts and deliberately not
 * imported, with the reason (robots.txt, terms, bot challenge or provenance;
 * checked 2026-12-06/07). They may be cited by hand as corroboration of a fact
 * taken from an allowed source, never fetched or imported.
 */
export const notImported: ReadonlyArray<{ readonly url: string; readonly reason: string }> = [
  { url: "https://www.dexerto.com/wikis/gta-6/fastest-vehicles/", reason: "Terms §18 forbid reproducing or copying content without written permission; robots.txt blocks scraper user agents." },
  { url: "https://op.gg/gta6/vehicles/fastest", reason: "Terms forbid scraping, data mining and automated collection." },
  { url: "https://tracker.gg/gta6/articles/gta-6-fastest-cars", reason: "Every page, including robots.txt, answers automated requests with a bot challenge." },
  { url: "https://www.gtabites.com/vehicles", reason: "Terms forbid scraping, data mining and automated access." },
  { url: "https://gtaboss.gg/gta-6/vehicles", reason: "Terms allow personal, non-commercial use only and forbid copying the site's data in bulk." },
  { url: "https://gta6gpt.com/vehicles/fastest", reason: "Terms allow reasonable crawling, but its stated evidence is trailers and pre-alpha leaks, not the released game; leaked material is excluded (CONTRIBUTING.md)." },
  { url: "https://vice6map.com/vehicles", reason: "Terms are silent, but the figures are labelled estimates, cover 12 vehicles and use names that match no released model." },
  { url: "https://gta.mtwildwood.net/vehicles/", reason: "Bot challenge on every page; robots.txt content signal ai-train=no." },
  { url: "https://www.keengamer.com/", reason: "Bot verification challenge on every page." },
  { url: "https://games.gg/grand-theft-auto-vi/", reason: "Bot challenge on every page." },
  { url: "https://gamertagmythras.com/", reason: "Terms forbid scraping at scale and republishing substantial portions." },
  { url: "https://zero1.gg/", reason: "Terms forbid scraping and reuse of content without permission." },
  { url: "https://wiki.eso-ui.com/", reason: "All rights reserved, no licence; its API search finds no Cartel Heist page." },
  { url: "https://thegameswiki.com/gta6/wiki/chapter-3-guide", reason: "Vercel security checkpoint on every page." },
  { url: "https://gtaviinsider.com/", reason: "Bot challenge on every page." },
  { url: "https://www.u7buy.com/blog/gta-6-chapter-3-walkthrough/", reason: "Bot challenge on every page." },
  { url: "https://meowdb.com/gta6/heists", reason: "robots.txt requires written permission before any crawling or API use." },
  { url: "https://gamesfuze.com/gta-6-wiki/missions/the-cartel-heist/", reason: "Bot challenge on every page." },
  { url: "https://gta.fandom.com/wiki/Vehicles_in_GTA_VI", reason: "CC BY-SA, but its GTA VI pages carry no vehicle stats, rewards or Chapter 3 mission pages; robots.txt sits behind a bot challenge." }
]
