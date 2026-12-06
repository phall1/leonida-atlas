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
import { edgeCached, wantsMarkdown } from "./atlas/EdgeCache.ts"
import { fetchSnapshot, snapshotType } from "./atlas/Snapshots.ts"
import { importBatches } from "./atlas/Store.ts"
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
    let count = 0
    let batches = 0
    let maxBatchMs = 0
    for await (const statements of importBatches(reader)) {
      const startedBatch = Date.now()
      count += statements.length
      batches++
      await this.ctx.blockConcurrencyWhile(async () => {
        this.ctx.storage.transactionSync(() => {
          for (const statement of statements) this.ctx.storage.sql.exec(statement)
        })
      })
      maxBatchMs = Math.max(maxBatchMs, Date.now() - startedBatch)
    }
    console.log(JSON.stringify({ event: "atlas.imported", version, statements: count, batches, maxBatchMs, ms: Date.now() - started }))
  }

  override async fetch(request: Request) {
    await this.ready
    const response = await this.app.handler(request)
    if (!request.headers.has(CACHE_BUILD)) return response
    const build = await currentBuild(this.env)
    return build ? withHeaders(response, { [CACHE_BUILD]: build }) : response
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
const CACHE_BUILD = "x-atlas-store-build"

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

/** Read-only GETs are cached at the edge for a few minutes, keyed on the deploy so a new deploy shows at once. */
const cacheable = (request: Request, pathname: string) =>
  request.method === "GET" && request.url.length <= 3000 && !request.headers.has("range") && !request.headers.has("authorization") &&
  pathname !== "/api/health" && pathname !== "/mcp" && !pathname.startsWith("/mcp/") && !pathname.startsWith("/api/docs")

const withHeaders = (response: Response, headers: Record<string, string>) => {
  const out = new Response(response.body, response)
  for (const [k, v] of Object.entries(headers)) out.headers.set(k, v)
  return out
}

/** This deploy's id (written by `bun run assets`), so a deploy never serves pages cached by the previous one. */
let buildId: string | undefined
const currentBuild = async (env: Env) => {
  if (buildId) return buildId
  // Cache the value, not in-flight binding I/O tied to another request.
  const build = await env.ASSETS.fetch(new Request("https://assets.local/data/build.json"))
    .then((r) => r.ok ? r.json() as Promise<{ id?: string }> : undefined)
    .catch(() => undefined)
  if (typeof build?.id === "string" && build.id) buildId = build.id
  return buildId
}

const fromDurableObject = async (request: Request, env: Env, build?: string) => {
  if (build || request.headers.has(CACHE_BUILD)) {
    const headers = new Headers(request.headers)
    if (build) headers.set(CACHE_BUILD, build)
    else headers.delete(CACHE_BUILD)
    request = new Request(request, { headers })
  }
  const response = withHeaders(await env.ATLAS.getByName("atlas").fetch(request), CORS)
  // During rollout, a previous Durable Object may still be serving requests.
  // It must never populate the new deployment's cache.
  if (build && response.headers.get(CACHE_BUILD) !== build) response.headers.set("cache-control", "no-store")
  response.headers.delete(CACHE_BUILD)
  return response
}

const fromStore = async (request: Request, env: Env, ctx: ExecutionContext, pathname: string) => {
  const type = snapshotType(pathname)
  if (type) {
    const snapshot = await fetchSnapshot(request, type, (req) => env.ASSETS.fetch(req))
    if (snapshot) return withHeaders(snapshot, CORS)
  }
  if (!cacheable(request, pathname)) return fromDurableObject(request, env)
  const build = await currentBuild(env)
  if (!build) return fromDurableObject(request, env)
  // The DOM lib in this tsconfig hides the Workers-only `caches.default`.
  const cache = (caches as unknown as { readonly default: Cache }).default
  return edgeCached(request, build, cache, (req) => fromDurableObject(req, env, build), (promise) => ctx.waitUntil(promise))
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
