import { SqliteClient } from "@effect/sql-sqlite-bun"
import { Database } from "bun:sqlite"
import { Effect, Layer } from "effect"
import { unlinkSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { HttpRouter, HttpServer } from "effect/http"
import { atlasToSql, STATEMENT_SEPARATOR } from "../scripts/build/sql.ts"
import { Atlas, RoadGraph } from "../src/atlas/Atlas.ts"
import type { AtlasData } from "../src/domain/Atlas.ts"
import { Routes } from "../src/server/Http.ts"

export const root = new URL("../", import.meta.url).pathname
const dbFile = join(tmpdir(), `atlas-test-${crypto.randomUUID()}.sqlite`)

const build = async () => {
  const atlasPath = `${root}data/atlas.json`
  const schemaPath = `${root}src/atlas/schema.sql`
  const atlas = (await Bun.file(atlasPath).json()) as AtlasData
  const sql = atlasToSql(atlas, await Bun.file(schemaPath).text(), "test")
  const db = new Database(dbFile)
  process.once("exit", () => unlinkSync(dbFile))
  try {
    db.transaction(() => {
      for (const statement of sql.split(STATEMENT_SEPARATOR)) if (statement.trim()) db.run(statement)
    })()
  } finally {
    db.close()
  }
}

let ready: Promise<void> | undefined
export const ensureDb = () => (ready ??= build())

export const atlasLayer =
  Atlas.layer.pipe(Layer.provide(SqliteClient.layer({ filename: dbFile, readonly: true })), Layer.provide(RoadGraph.layerBun()))

// Bun runs every test file in one process, in directory order (sorted on macOS, hash order on
// Linux), so no caller may assume another file already built the database.
export const runAtlas = async <A, E>(effect: Effect.Effect<A, E, Atlas>) => {
  await ensureDb()
  return Effect.runPromise(effect.pipe(Effect.provide(atlasLayer)))
}

export const startApp = async () => {
  await ensureDb()
  return HttpRouter.toWebHandler(Routes.pipe(Layer.provide(atlasLayer), Layer.provide(HttpServer.layerServices)))
}
