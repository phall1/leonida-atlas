/**
 * The Cloudflare Worker. Static assets (the map app, basemap, road graph and
 * the data import) are served by the platform; `/api`, `/mcp` and `/llms.txt`
 * go to one `AtlasStore` Durable Object, which keeps the atlas in its SQLite
 * storage and serves the HTTP API and MCP server over it.
 */
import { SqliteClient } from "@effect/sql-sqlite-do"
import { DurableObject } from "cloudflare:workers"
import { Layer, Scheduler } from "effect"
import { HttpRouter, HttpServer } from "effect/http"
import { Atlas, RoadGraph } from "./atlas/Atlas.ts"
import { STATEMENT_SEPARATOR } from "./atlas/Store.ts"
import type { RoadGraphData } from "./atlas/Roads.ts"
import { Routes } from "./server/Http.ts"

interface Env {
  readonly ATLAS: DurableObjectNamespace<AtlasStore>
  readonly ASSETS: Fetcher
}

const asset = async (env: Env, path: string) => {
  const response = await env.ASSETS.fetch(`https://assets.local${path}`)
  if (!response.ok) throw new Error(`${path}: HTTP ${response.status}`)
  return response
}

const SyncScheduler = Layer.succeed(Scheduler.Scheduler, new Scheduler.MixedScheduler("sync"))

export class AtlasStore extends DurableObject<Env> {
  private readonly app: { readonly handler: (request: Request) => Promise<Response> }

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env)
    // Import the deployed data before serving if this store holds another version.
    void ctx.blockConcurrencyWhile(() => this.sync())
    const atlas = Atlas.layer.pipe(
      Layer.provide(SqliteClient.layer({ db: ctx.storage.sql })),
      Layer.provide(RoadGraph.fromLoader(async () => (await (await asset(env, "/data/roads.json")).json()) as RoadGraphData))
    )
    this.app = HttpRouter.toWebHandler(
      Routes.pipe(Layer.provide(atlas), Layer.provide(HttpServer.layerServices), Layer.provideMerge(SyncScheduler))
    )
  }

  private storedVersion(): string | undefined {
    try {
      return this.ctx.storage.sql.exec<{ value: string }>("SELECT value FROM meta WHERE key = 'version'").toArray()[0]?.value
    } catch {
      return undefined
    }
  }

  private async sync() {
    const { version } = (await (await asset(this.env, "/data/atlas-version.json")).json()) as { version: string }
    if (this.storedVersion() === version) return
    const gz = await asset(this.env, "/data/atlas.sql.gz")
    const script = await new Response(gz.body!.pipeThrough(new DecompressionStream("gzip"))).text()
    const statements = script.split(STATEMENT_SEPARATOR)
    this.ctx.storage.transactionSync(() => {
      for (const statement of statements) if (statement.trim()) this.ctx.storage.sql.exec(statement)
    })
    console.log(JSON.stringify({ event: "atlas.imported", version, statements: statements.length }))
  }

  override fetch(request: Request) {
    return this.app.handler(request)
  }
}

const toStore = new Set(["/llms.txt", "/mcp"])

/** Read-only GETs are cached at the edge for a few minutes; a deploy with new data shows up within that window. */
const cacheable = (request: Request, pathname: string) =>
  request.method === "GET" && pathname.startsWith("/api/") && pathname !== "/api/health" && !pathname.startsWith("/api/docs")

const fromStore = async (request: Request, env: Env, ctx: ExecutionContext, pathname: string) => {
  const store = env.ATLAS.getByName("atlas")
  if (!cacheable(request, pathname)) return store.fetch(request)
  // The DOM lib in this tsconfig hides the Workers-only `caches.default`.
  const cache = (caches as unknown as { readonly default: Cache }).default
  const hit = await cache.match(request)
  if (hit) return hit
  const response = await store.fetch(request)
  if (!response.ok) return response
  const cached = new Response(response.body, response)
  cached.headers.set("cache-control", "public, max-age=300")
  cached.headers.set("access-control-allow-origin", "*")
  ctx.waitUntil(cache.put(request, cached.clone()))
  return cached
}

export default {
  fetch(request: Request, env: Env, ctx: ExecutionContext) {
    const { pathname } = new URL(request.url)
    if (pathname.startsWith("/api/") || toStore.has(pathname) || pathname.startsWith("/mcp/")) {
      return fromStore(request, env, ctx, pathname)
    }
    return env.ASSETS.fetch(request)
  }
}
