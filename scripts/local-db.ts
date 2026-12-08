/**
 * Builds data/atlas.db (SQLite) for `bun run serve`, straight from
 * data/atlas.json, so it is never stale and needs no `data:sql` first. It is
 * built aside and renamed into place: a failed build keeps the last good one.
 */
import { Database } from "bun:sqlite"
import { renameSync, rmSync } from "node:fs"
import type { AtlasData } from "../src/domain/Atlas.ts"
import { atlasToSql } from "./build/sql.ts"
import { loadSql } from "./build/sqlite.ts"

const root = new URL("../", import.meta.url).pathname
const file = `${root}data/atlas.db`
const staging = `${file}.${process.pid}.tmp`
const atlas = (await Bun.file(`${root}data/atlas.json`).json()) as AtlasData
const sql = atlasToSql(atlas, await Bun.file(`${root}src/atlas/schema.sql`).text(), "local")
try {
  const db = new Database(staging)
  try {
    loadSql(db, sql)
  } finally {
    db.close()
  }
  renameSync(staging, file)
} finally {
  rmSync(staging, { force: true })
}
console.log(`data/atlas.db ready (${atlas.places.length} places, ${atlas.entities.length} entities)`)
