/**
 * The same API and MCP server on Bun, over a local SQLite copy of the data
 * (`bun run db:local` builds it). For development and tests.
 */
import { BunHttpServer, BunRuntime } from "@effect/platform-bun"
import { SqliteClient } from "@effect/sql-sqlite-bun"
import { Layer } from "effect"
import { HttpRouter } from "effect/http"
import { Atlas, RoadGraph } from "./atlas/Atlas.ts"
import { Routes } from "./server/Http.ts"

export const LocalAtlas = (filename = new URL("../data/atlas.db", import.meta.url).pathname) =>
  Atlas.layer.pipe(Layer.provide(SqliteClient.layer({ filename, readonly: true })), Layer.provide(RoadGraph.layerBun()))

if (import.meta.main) {
  const port = Number(process.env.PORT ?? 8791)
  HttpRouter.serve(Routes).pipe(
    Layer.provide(LocalAtlas()),
    Layer.provide(BunHttpServer.layer({ port })),
    Layer.launch,
    BunRuntime.runMain
  )
}
