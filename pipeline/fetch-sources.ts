/**
 * Downloads every upstream source into `.cache/sources/<source>/`.
 *
 *   bun run data:fetch            # fetch what is missing
 *   bun run data:fetch --refresh  # re-download everything
 *
 * Only facts are kept downstream (names, positions, categories); see
 * `pipeline/sources.ts` for each source's licence and attribution.
 */
import { BunRuntime, BunServices } from "@effect/platform-bun"
import { Array as Arr, Console, Effect, FileSystem, Layer, Path, Schedule } from "effect"
import { FetchHttpClient, HttpClient, HttpClientResponse } from "effect/http"
import { cacheDir, gtabaseManifestFile, gtamaplibRevision, hashDatabaseGangFile, hashDatabaseRevision, hashDatabaseVehicleFile } from "./sources.ts"
import { PipelineError } from "./build/errors.ts"
import { GTABASE, GTABASE_VEHICLE_CLASSES, missionLinks, nameKeyOf, type PageRef, vehicleLinks } from "./build/gtabase-pages.ts"

const refresh = process.argv.includes("--refresh")

const GTADB_RAW = "https://raw.githubusercontent.com/rolux/gtadb.org/main"
const GTAVIMAP = "https://jeanropke.github.io/GTAVIMap"
const DURTYFREE_VI = "https://raw.githubusercontent.com/DurtyFree/gta-vi-data-dumps/main"
const GTA6HELP = "https://raw.githubusercontent.com/clientswebynite-blip/gta6-leonida-data/main/data"
const ATLASGTA = "https://atlasgta.com/data"
const HASH_DATABASE = `https://raw.githubusercontent.com/NotHGM/gta6-hash-database/${hashDatabaseRevision}/data`

interface Target {
  readonly url: string
  readonly file: string
}

const getText = (url: string) =>
  HttpClient.get(url).pipe(
    Effect.flatMap(HttpClientResponse.filterStatusOk),
    Effect.flatMap((response) => response.text),
    Effect.retry({ schedule: Schedule.exponential("500 millis"), times: 3 })
  )

const download = Effect.fn("download")(function*(target: Target) {
  const fs = yield* FileSystem.FileSystem
  const path = yield* Path.Path
  const file = path.join(cacheDir, target.file)
  if (!refresh && (yield* fs.exists(file))) return "cached" as const
  const body = yield* getText(target.url)
  yield* fs.makeDirectory(path.dirname(file), { recursive: true })
  yield* fs.writeFileString(file, body)
  return "fetched" as const
})

/** GTAVIMap publishes a manifest of datasets plus content-hashed road assets. */
const gtavimapTargets = Effect.gen(function*() {
  const manifest = JSON.parse(yield* getText(`${GTAVIMAP}/data/datasets.json`)) as {
    datasets: ReadonlyArray<{ id: string; path: string }>
  }
  const html = yield* getText(`${GTAVIMAP}/`)
  const entry = html.match(/assets\/index-[\w-]+\.js/)?.[0]
  const bundle = entry ? yield* getText(`${GTAVIMAP}/${entry}`) : ""
  const roadAssets = Arr.dedupe(bundle.match(/road-(?:graph|shapes)-[\w-]+\.json/g) ?? [])
  const en = yield* getText(`${GTAVIMAP}/locales/en.json`)
  const wildlifeKeys = Arr.dedupe(
    Object.keys(JSON.parse(en) as Record<string, string>)
      .filter((key) => key.startsWith("ui.wildlife."))
      .map((key) => key.slice("ui.wildlife.".length))
  )
  return [
    { url: `${GTAVIMAP}/data/datasets.json`, file: "gtavimap/datasets.json" },
    { url: `${GTAVIMAP}/locales/en.json`, file: "gtavimap/en.json" },
    { url: `${GTAVIMAP}/data/gtavi/regions.json`, file: "gtavimap/regions.json" },
    // The app bundle carries GTAVIMap's robbery profiles (security, take value, valuables).
    ...(entry ? [{ url: `${GTAVIMAP}/${entry}`, file: "gtavimap/app.js" }] : []),
    ...manifest.datasets
      .filter((d) => d.id !== "gtavi")
      .map((d) => ({ url: `${GTAVIMAP}/${d.path}`, file: `gtavimap/${d.path.split("/").pop()}` })),
    ...roadAssets.map((asset) => ({
      url: `${GTAVIMAP}/assets/${asset}`,
      file: `gtavimap/${asset.replace(/-[\w]+\.json$/, ".json")}`
    })),
    ...wildlifeKeys.map((key) => ({
      url: `${GTAVIMAP}/data/gtavi/wildlife/${key}.json`,
      file: `gtavimap/wildlife/${key}.json`,
      optional: true
    }))
  ] satisfies ReadonlyArray<Target & { optional?: boolean }>
})

const staticTargets: ReadonlyArray<Target> = [
  { url: `${HASH_DATABASE}/game/vehicles.tsv`, file: hashDatabaseVehicleFile },
  { url: `${HASH_DATABASE}/save/gang_operations.tsv`, file: hashDatabaseGangFile },
  { url: `${GTADB_RAW}/map/data/6/landmarks.json`, file: "gtadb/landmarks.json" },
  { url: "https://raw.githubusercontent.com/fbritoferreira/gta6/main/public/data/surface.json", file: "open-gta6-map/surface.json" },
  { url: `https://raw.githubusercontent.com/rolux/gtamaplib/${gtamaplibRevision}/gtamapdata.py`, file: "gtamaplib/gtamapdata.py" },
  ...["vehicles", "weapons", "animalTunings", "pickups", "vehicleColors"].map((name) => ({
    url: `${DURTYFREE_VI}/${name}.json`,
    file: `durtyfree-vi/${name}.json`
  })),
  { url: `${GTA6HELP}/weapons.json`, file: "gta6help/weapons.json" },
  { url: `${GTA6HELP}/stores.json`, file: "gta6help/stores.json" },
  ...["index", "missions", "properties", "vehicles", "characters", "collectibles", "weapons"].map((name) => ({
    url: `${ATLASGTA}/${name}.json`,
    file: `atlasgta/${name}.json`
  }))
]

const program = Effect.gen(function*() {
  const dynamic = yield* gtavimapTargets
  const targets: ReadonlyArray<Target & { optional?: boolean }> = [...staticTargets, ...dynamic]
  yield* Console.log(`Fetching ${targets.length} files into ${cacheDir}`)
  const results = yield* Effect.forEach(
    targets,
    (target) =>
      download(target).pipe(
        Effect.catch((error) =>
          target.optional
            ? Effect.succeed("missing" as const)
            : Effect.fail(new PipelineError({ message: `${target.url}: ${String(error)}` }))
        )
      ),
    { concurrency: 8 }
  )
  const tally = Arr.groupBy(results, (r) => r)
  yield* Console.log(Object.entries(tally).map(([k, v]) => `${k}: ${v.length}`).join(", "))
})

// GTABase -------------------------------------------------------------------------
// robots.txt (checked 2026-12-06) allows these paths for every user agent, and the
// site publishes no terms that forbid reuse of facts. Pages are fetched one at a
// time, 1.5 s apart, with a generic user agent, and cached; only labelled facts
// are parsed downstream (pipeline/build/gtabase-pages.ts).
const POLITE_UA = "Mozilla/5.0 (compatible; open-data-fetch/1.0)"

const politeText = (url: string) =>
  HttpClient.get(url, { headers: { "user-agent": POLITE_UA } }).pipe(
    Effect.flatMap(HttpClientResponse.filterStatusOk),
    Effect.flatMap((response) => response.text),
    Effect.retry({ schedule: Schedule.exponential("2 seconds"), times: 2 })
  )

const cachedPage = Effect.fn("cachedPage")(function*(url: string, file: string) {
  const fs = yield* FileSystem.FileSystem
  const path = yield* Path.Path
  const target = path.join(cacheDir, file)
  if (!refresh && (yield* fs.exists(target))) return { body: yield* fs.readFileString(target), fetched: false }
  yield* Effect.sleep("1500 millis")
  const body = yield* politeText(url)
  yield* fs.makeDirectory(path.dirname(target), { recursive: true })
  yield* fs.writeFileString(target, body)
  return { body, fetched: true }
})

const pageFile = (pagePath: string) => `gtabase-vi/pages/${pagePath.slice(1).replace(/\//g, "__")}.html`

/** Vehicle pages in the ranked classes and the story missions GTA Atlas lists, then a manifest of them. */
const gtabase = Effect.gen(function*() {
  const fs = yield* FileSystem.FileSystem
  const path = yield* Path.Path
  let fetched = 0
  const vehiclePaths: Array<string> = []
  for (const vehicleClass of GTABASE_VEHICLE_CLASSES) {
    const list = yield* cachedPage(`${GTABASE}/gta-6/vehicles/best-vehicles/?class=${vehicleClass}`, `gtabase-vi/lists/${vehicleClass}.html`)
    fetched += Number(list.fetched)
    vehiclePaths.push(...vehicleLinks(list.body))
  }
  const index = yield* cachedPage(`${GTABASE}/gta-6/missions/`, "gtabase-vi/lists/missions.html")
  fetched += Number(index.fetched)
  const story = JSON.parse(yield* fs.readFileString(path.join(cacheDir, "atlasgta/missions.json"))) as { rows: ReadonlyArray<{ name: string }> }
  const storyNames = new Set(story.rows.map((row) => nameKeyOf(row.name)))
  const missionPaths = missionLinks(index.body).filter((m) => storyNames.has(nameKeyOf(m.name))).map((m) => m.path)
  const pages: Array<PageRef & { kind: "vehicle" | "mission" }> = [
    ...Arr.dedupe(vehiclePaths).map((p) => ({ url: `${GTABASE}${p}`, file: pageFile(p), kind: "vehicle" as const })),
    ...Arr.dedupe(missionPaths).map((p) => ({ url: `${GTABASE}${p}`, file: pageFile(p), kind: "mission" as const }))
  ]
  for (const page of pages) fetched += Number((yield* cachedPage(page.url, page.file)).fetched)
  const manifestPath = path.join(cacheDir, gtabaseManifestFile)
  const previous = (yield* fs.exists(manifestPath)) ? JSON.parse(yield* fs.readFileString(manifestPath)) as { retrievedAt?: string } : {}
  const retrievedAt = fetched > 0 || !previous.retrievedAt ? new Date().toISOString().slice(0, 10) : previous.retrievedAt
  yield* fs.writeFileString(manifestPath, JSON.stringify({ retrievedAt, pages }, null, 1))
  yield* Console.log(`gtabase-vi: ${pages.length} pages (${fetched} fetched, the rest cached)`)
})

program.pipe(
  Effect.andThen(gtabase),
  Effect.provide(Layer.mergeAll(BunServices.layer, FetchHttpClient.layer)),
  BunRuntime.runMain
)
