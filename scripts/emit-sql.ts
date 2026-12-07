/**
 * Writes the store import from `data/atlas.json`: `data/atlas.sql` (for the
 * local SQLite copy) and, for the deploy, `public/data/atlas.sql.gz` with
 * `public/data/atlas-version.json`. The Durable Object re-imports whenever
 * the version (a hash of the script) changes. Offline.
 */
import { BunRuntime, BunServices } from "@effect/platform-bun"
import { Database } from "bun:sqlite"
import { Console, Effect, FileSystem, Layer, Schema } from "effect"
import { HttpMiddleware, HttpRouter, HttpServer } from "effect/http"
import { mkdtemp, rename, rm } from "node:fs/promises"
import { gzipSync } from "node:zlib"
import { renderSnapshots, SNAPSHOT_ROOT } from "../src/atlas/Snapshots.ts"
import { INTENT_BUNDLE_DIR, renderIntentBundles } from "../src/web/IntentData.ts"
import { AtlasData } from "../src/domain/Atlas.ts"
import { LocalAtlas } from "../src/local.ts"
import { Routes } from "../src/server/Http.ts"
import { atlasToSql, STATEMENT_SEPARATOR } from "./build/sql.ts"

const root = new URL("../", import.meta.url).pathname

const writeSnapshots = async (sql: string, layers: ReadonlyArray<string>) => {
  const target = `${root}public${SNAPSHOT_ROOT}`
  const staging = await mkdtemp(`${root}public/data/.atlas-build-`)
  try {
    const filename = `${staging}/atlas.db`
    using db = new Database(filename)
    db.transaction(() => {
      for (const statement of sql.split(STATEMENT_SEPARATOR)) if (statement.trim()) db.run(statement)
    })()
    const quiet = HttpRouter.middleware(HttpMiddleware.withLoggerDisabled, { global: true })
    const { handler, dispose } = HttpRouter.toWebHandler(
      Routes.pipe(Layer.provide(quiet), Layer.provide(LocalAtlas(filename)), Layer.provide(HttpServer.layerServices))
    )
    let written: number
    try {
      written = await renderSnapshots(layers, handler, (path, body) => Bun.write(`${staging}${path}`, body))
      // The landing's four answers, precomputed for an instant tile tap (src/web/IntentData.ts).
      const bundles = await renderIntentBundles(async (path) => {
        const response = await handler(new Request(`https://gta.phall.io${path}`))
        if (response.status !== 200) throw new Error(`Unexpected intent response for ${path}: ${response.status}`)
        return response.json()
      })
      for (const [intent, bundle] of Object.entries(bundles)) await Bun.write(`${root}public${INTENT_BUNDLE_DIR}/${intent}.json`, JSON.stringify(bundle))
    } finally {
      await dispose()
    }
    await rm(target, { recursive: true, force: true })
    await rename(`${staging}${SNAPSHOT_ROOT}`, target)
    return written
  } finally {
    await rm(staging, { recursive: true, force: true })
  }
}

Effect.gen(function*() {
  const fs = yield* FileSystem.FileSystem
  const atlas = yield* Schema.decodeUnknownEffect(AtlasData)(JSON.parse(yield* fs.readFileString(`${root}data/atlas.json`)))
  const schema = yield* fs.readFileString(`${root}src/atlas/schema.sql`)
  const draft = atlasToSql(atlas, schema, "")
  const version = new Bun.CryptoHasher("sha256").update(draft).digest("hex").slice(0, 16)
  const sql = atlasToSql(atlas, schema, version)
  const gz = gzipSync(sql, { level: 9 })
  yield* fs.makeDirectory(`${root}public/data`, { recursive: true })
  const snapshots = yield* Effect.promise(() => writeSnapshots(sql, atlas.layers.map((layer) => layer.id)))
  yield* fs.writeFileString(`${root}data/atlas.sql`, sql)
  yield* fs.writeFile(`${root}public/data/atlas.sql.gz`, gz)
  yield* fs.writeFileString(`${root}public/data/atlas-version.json`, JSON.stringify({ version, builtAt: atlas.builtAt, places: atlas.places.length }))
  yield* Console.log(`atlas ${version}: ${(sql.length / 1e6).toFixed(1)} MB SQL, ${(gz.length / 1e6).toFixed(1)} MB gzipped, ${atlas.places.length} places, ${snapshots} edge snapshots`)
}).pipe(Effect.provide(BunServices.layer), BunRuntime.runMain)
