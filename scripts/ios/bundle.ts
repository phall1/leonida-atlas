/**
 * Copies what the iOS app ships from the web build (`bun run build`, into
 * dist/) into `ios/LeonidaAtlas/Web`, which Xcode bundles as a folder:
 *
 * - the map page (`embed/index.html`), its scripts and the world packs, so
 *   the map loads offline and at once from `atlas://app/embed/`;
 * - the instant-search index and the four precomputed intent answers, which
 *   the app decodes with the same shapes as the API (`data/`).
 *
 * It also writes the generated test fixtures the Swift tests check against:
 * the OpenAPI document of this checkout's `LeonidaApi`, and the web search's
 * rankings for a set of queries (the Swift port must agree).
 */
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { OpenApi } from "effect/http-api"
import { LeonidaApi } from "../../src/api/Api.ts"
import { find, type IndexData, makeIndex } from "../../src/web/Find.ts"
import { INTENTS } from "../../src/web/shell.ts"
import world from "../../src/web/world.json" with { type: "json" }

const root = new URL("../../", import.meta.url).pathname
const dist = join(root, "dist")
const web = join(root, "ios/LeonidaAtlas/Web")
const generated = join(root, "ios/LeonidaAtlasTests/Fixtures/generated")

/** Queries whose ranking the Swift search must reproduce exactly. */
export const GOLDEN_QUERIES = [
  "thrax", "thra", "thraks", "flamngo", "gun stor", "bird", "crib", "whip", "fast whips", "big score",
  "gun stores near me", "bank", "vice beach", "starfish", "ufo", "legendary", "stunt jumps", "mod shop",
  "watches", "safehouse", "cocaine flamingos", "what can i do", "heli", "jewelry store", "grub", "Ocean Beach"
] as const

const fail = (message: string): never => {
  console.error(`ios:bundle: ${message}`)
  process.exit(1)
}

const builtAsset = (prefix: string, ext: string) => {
  const name = readdirSync(join(dist, "assets")).find((f) => f.startsWith(`${prefix}-`) && f.endsWith(ext))
  return name ? join(dist, "assets", name) : undefined
}

/** Every file the embed page loads: its tags, then each script's imports, transitively. */
const embedFiles = (): Array<string> => {
  const html = readFileSync(join(dist, "embed/index.html"), "utf8")
  const seen = new Set<string>()
  const queue = [...html.matchAll(/(?:src|href)="\/(assets\/[^"]+)"/g)].map((m) => m[1]!)
  while (queue.length) {
    const file = queue.pop()!
    if (seen.has(file)) continue
    seen.add(file)
    if (!file.endsWith(".js")) continue
    const source = readFileSync(join(dist, file), "utf8")
    for (const m of source.matchAll(/["'`]\.\/([\w.-]+\.(?:js|css))["'`]/g)) queue.push(`assets/${m[1]}`)
    for (const m of source.matchAll(/["'`]\/(assets\/[\w.-]+\.(?:js|css|json))["'`]/g)) queue.push(m[1]!)
  }
  return [...seen]
}

if (!existsSync(join(dist, "embed/index.html"))) fail("dist/embed/index.html is missing; run `bun run build` first")

rmSync(web, { recursive: true, force: true })
const copy = (from: string, to: string) => {
  mkdirSync(dirname(join(web, to)), { recursive: true })
  cpSync(from, join(web, to))
}

copy(join(dist, "embed/index.html"), "embed/index.html")
const files = embedFiles()
for (const file of files) copy(join(dist, file), file)
for (const pack of [world.lo.file, world.hi.file, world.ids.file]) copy(join(dist, "world", pack), `world/${pack}`)

const search = builtAsset("search", ".json") ?? fail("the search index (dist/assets/search-*.json) is missing")
copy(search, "data/search.json")
for (const intent of INTENTS) {
  const bundle = builtAsset(`intent-${intent.id}`, ".json")
  // The bundles come from `bun run data:sql`; without them the app asks the API.
  if (bundle) copy(bundle, `data/intent-${intent.id}.json`)
  else console.warn(`ios:bundle: no intent bundle for ${intent.id} (run \`bun run data:sql\`); the app will ask the API`)
}
writeFileSync(join(web, "data/build.json"), JSON.stringify({ builtAt: new Date().toISOString(), world: world.lo.file }))

// ---------------------------------------------------------------- test fixtures

mkdirSync(generated, { recursive: true })
writeFileSync(join(generated, "openapi.json"), JSON.stringify(OpenApi.fromApi(LeonidaApi), null, 1))
const index = makeIndex(JSON.parse(readFileSync(search, "utf8")) as IndexData)
const golden = GOLDEN_QUERIES.map((query) => {
  const found = find(index, query)
  return {
    query,
    intent: found.intent,
    places: found.places.map((p) => p.id),
    things: found.things.map((t) => t.id),
    categories: found.categories.map((c) => c.id)
  }
})
writeFileSync(join(generated, "search-golden.json"), JSON.stringify(golden, null, 1))

console.log(`ios:bundle: ${files.length} scripts, 3 world packs, search index and intents into ios/LeonidaAtlas/Web; fixtures into ios/LeonidaAtlasTests/Fixtures/generated`)
