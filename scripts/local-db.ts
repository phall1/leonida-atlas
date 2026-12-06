/** Builds data/atlas.db (SQLite) from data/atlas.sql, for `bun run serve`. */
import { Database } from "bun:sqlite"
import { rmSync } from "node:fs"
import { STATEMENT_SEPARATOR } from "./build/sql.ts"

const root = new URL("../", import.meta.url).pathname
const file = `${root}data/atlas.db`
rmSync(file, { force: true })
const db = new Database(file)
const statements = (await Bun.file(`${root}data/atlas.sql`).text()).split(STATEMENT_SEPARATOR)
db.transaction(() => {
  for (const statement of statements) if (statement.trim()) db.run(statement)
})()
db.close()
console.log(`data/atlas.db ready (${statements.length} statements)`)
