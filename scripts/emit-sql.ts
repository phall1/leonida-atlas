/**
 * Writes the store import from `data/atlas.json`: `data/atlas.sql` (for the
 * local SQLite copy) and, for the deploy, `public/data/atlas.sql.gz` with
 * `public/data/atlas-version.json`. The Durable Object re-imports whenever
 * the version (a hash of the script) changes. Offline.
 */
import { BunRuntime, BunServices } from "@effect/platform-bun"
import { Console, Effect, FileSystem, Schema } from "effect"
import { gzipSync } from "node:zlib"
import { AtlasData } from "../src/domain/Atlas.ts"
import { atlasToSql } from "./build/sql.ts"

const root = new URL("../", import.meta.url).pathname

Effect.gen(function*() {
  const fs = yield* FileSystem.FileSystem
  const atlas = yield* Schema.decodeUnknownEffect(AtlasData)(JSON.parse(yield* fs.readFileString(`${root}data/atlas.json`)))
  const schema = yield* fs.readFileString(`${root}src/atlas/schema.sql`)
  const draft = atlasToSql(atlas, schema, "")
  const version = new Bun.CryptoHasher("sha256").update(draft).digest("hex").slice(0, 16)
  const sql = atlasToSql(atlas, schema, version)
  const gz = gzipSync(sql, { level: 9 })
  yield* fs.makeDirectory(`${root}public/data`, { recursive: true })
  yield* fs.writeFileString(`${root}data/atlas.sql`, sql)
  yield* fs.writeFile(`${root}public/data/atlas.sql.gz`, gz)
  yield* fs.writeFileString(`${root}public/data/atlas-version.json`, JSON.stringify({ version, builtAt: atlas.builtAt, places: atlas.places.length }))
  yield* Console.log(`atlas ${version}: ${(sql.length / 1e6).toFixed(1)} MB SQL, ${(gz.length / 1e6).toFixed(1)} MB gzipped, ${atlas.places.length} places`)
}).pipe(Effect.provide(BunServices.layer), BunRuntime.runMain)
