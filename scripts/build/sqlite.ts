import type { Database } from "bun:sqlite"
import { STATEMENT_SEPARATOR } from "./sql.ts"

/** Runs an `atlasToSql` script into a database in one transaction. */
export const loadSql = (db: Database, sql: string) =>
  db.transaction(() => {
    for (const statement of sql.split(STATEMENT_SEPARATOR)) if (statement.trim()) db.run(statement)
  })()
