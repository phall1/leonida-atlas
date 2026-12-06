/**
 * The Cloudflare Worker. It runs before static assets: the homepage and the map
 * app's files come from assets (the homepage with RFC 8288 Link headers); the
 * API (`/api` and its stable alias `/api/v1`), MCP, A2A, discovery documents
 * and every canonical page go to one `AtlasStore` Durable Object, which keeps
 * the atlas in its SQLite storage. Responses carry open CORS headers, and
 * read-only GETs are cached at the edge.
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

/** Statements per import transaction: each batch stays well inside the 30 s `blockConcurrencyWhile` limit. */
const IMPORT_BATCH = 300

const SyncScheduler = Layer.succeed(Scheduler.Scheduler, new Scheduler.MixedScheduler("sync"))

export class AtlasStore extends DurableObject<Env> {
  private readonly app: { readonly handler: (request: Request) => Promise<Response> }
  private readonly ready: Promise<void>

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env)
    // Import the deployed data before serving if this store holds another version.
    this.ready = this.sync().catch((error: unknown) => {
      console.error(JSON.stringify({ event: "atlas.import_failed", error: String(error) }))
      // Reset the object so the next request starts a fresh import.
      ctx.abort(String(error))
    })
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

  /**
   * Imports the shipped SQL in batches, each in its own transaction and its own
   * `blockConcurrencyWhile` (whose 30 s limit applies per call). Requests wait
   * on `ready`, so none sees a half-imported store. The version row is written
   * last, so an interrupted import is redone on the next start.
   */
  private async sync() {
    const { version } = (await (await asset(this.env, "/data/atlas-version.json")).json()) as { version: string }
    if (this.storedVersion() === version) return
    const gz = await asset(this.env, "/data/atlas.sql.gz")
    // Stream the script so the whole text never sits in memory at once (the DO has 128 MB).
    const reader = gz.body!.pipeThrough(new DecompressionStream("gzip")).pipeThrough(new TextDecoderStream()).getReader()
    const started = Date.now()
    let buffer = ""
    let batch: Array<string> = []
    let count = 0
    const flush = async () => {
      const statements = batch
      batch = []
      count += statements.length
      await this.ctx.blockConcurrencyWhile(async () => {
        this.ctx.storage.transactionSync(() => {
          for (const statement of statements) this.ctx.storage.sql.exec(statement)
        })
      })
    }
    for (;;) {
      const { done, value } = await reader.read()
      if (value) buffer += value
      const parts = buffer.split(STATEMENT_SEPARATOR)
      buffer = done ? "" : parts.pop()!
      for (const statement of parts) if (statement.trim()) batch.push(statement)
      if (batch.length >= IMPORT_BATCH || (done && batch.length > 0)) await flush()
      if (done) break
    }
    console.log(JSON.stringify({ event: "atlas.imported", version, statements: count, ms: Date.now() - started }))
  }

  override async fetch(request: Request) {
    await this.ready
    return this.app.handler(request)
  }
}

/** Paths the store answers: the API, MCP, A2A, discovery documents and the canonical pages. */
const storeFirst = (pathname: string) =>
  pathname.startsWith("/api/") ||
  pathname === "/mcp" ||
  pathname.startsWith("/mcp/") ||
  pathname === "/a2a" ||
  pathname.startsWith("/.well-known/") ||
  pathname.startsWith("/sitemap") ||
  pathname.startsWith("/llms") ||
  pathname === "/robots.txt" ||
  pathname === "/openapi.json" ||
  pathname === "/index.md"

const CORS = {
  "access-control-allow-origin": "*",
  "access-control-allow-methods": "GET, HEAD, POST, OPTIONS",
  "access-control-allow-headers": "*",
  "access-control-expose-headers": "*",
  "access-control-max-age": "86400"
}

/** RFC 8288 links on the homepage so agents find the machine-readable side without parsing HTML. */
const HOME_LINKS = [
  '</.well-known/api-catalog>; rel="api-catalog"',
  '</openapi.json>; rel="service-desc"; type="application/openapi+json"',
  '</api/docs>; rel="service-doc"; type="text/html"',
  '</llms.txt>; rel="describedby"; type="text/plain"',
  '</.well-known/mcp/server-card.json>; rel="mcp-server-card"; type="application/json"',
  '</.well-known/ai-catalog.json>; rel="ai-catalog"; type="application/json"',
  '</sitemap.xml>; rel="sitemap"; type="application/xml"'
].join(", ")

const wantsMarkdown = (request: Request) => /\btext\/markdown\b/.test(request.headers.get("accept") ?? "")

/** Read-only GETs are cached at the edge for a few minutes, keyed on the deploy so a new deploy shows at once. */
const cacheable = (request: Request, pathname: string) =>
  request.method === "GET" && pathname !== "/api/health" && pathname !== "/mcp" && !pathname.startsWith("/mcp/") && !pathname.startsWith("/api/docs")

const withHeaders = (response: Response, headers: Record<string, string>) => {
  const out = new Response(response.body, response)
  for (const [k, v] of Object.entries(headers)) out.headers.set(k, v)
  return out
}

/** This deploy's id (written by `bun run assets`), so a deploy never serves pages cached by the previous one. */
let buildId: Promise<string> | undefined
const currentBuild = (env: Env) =>
  buildId ??= env.ASSETS.fetch(new Request("https://assets.local/data/build.json"))
    .then((r) => (r.ok ? r.json() as Promise<{ id: string }> : { id: "dev" }))
    .then((b) => b.id, () => "dev")

const fromStore = async (request: Request, env: Env, ctx: ExecutionContext, pathname: string) => {
  const store = env.ATLAS.getByName("atlas")
  if (!cacheable(request, pathname)) return withHeaders(await store.fetch(request), CORS)
  // The cache key carries the representation, since pages negotiate HTML or Markdown on Accept.
  const keyUrl = new URL(request.url)
  if (wantsMarkdown(request)) keyUrl.searchParams.set("__format", "md")
  keyUrl.searchParams.set("__build", await currentBuild(env))
  const key = new Request(keyUrl.toString(), { method: "GET" })
  // The DOM lib in this tsconfig hides the Workers-only `caches.default`.
  const cache = (caches as unknown as { readonly default: Cache }).default
  const hit = await cache.match(key)
  if (hit) return hit
  const response = await store.fetch(request)
  if (!response.ok) return withHeaders(response, CORS)
  const cached = withHeaders(response, { ...CORS, "cache-control": response.headers.get("cache-control") ?? "public, max-age=300" })
  ctx.waitUntil(cache.put(key, cached.clone()))
  return cached
}

export default {
  async fetch(request: Request, env: Env, ctx: ExecutionContext) {
    const url = new URL(request.url)
    if (request.method === "OPTIONS") return new Response(null, { status: 204, headers: CORS })
    // `/api/v1/...` is the stable, versioned name of the current API.
    if (url.pathname.startsWith("/api/v1/")) {
      url.pathname = url.pathname.replace(/^\/api\/v1\//, "/api/")
      return fromStore(new Request(url.toString(), request), env, ctx, url.pathname)
    }
    if (storeFirst(url.pathname)) return fromStore(request, env, ctx, url.pathname)
    if (url.pathname === "/" || url.pathname === "/index.html") {
      if (wantsMarkdown(request)) return fromStore(request, env, ctx, "/index.md")
      const home = await env.ASSETS.fetch(request)
      return withHeaders(home, { link: HOME_LINKS, vary: "Accept" })
    }
    // Static assets (the map app, basemap, downloads) first; anything else is a canonical page or a 404 from the store.
    const response = await env.ASSETS.fetch(request)
    if (response.status !== 404) return response
    return fromStore(request, env, ctx, url.pathname)
  }
}
