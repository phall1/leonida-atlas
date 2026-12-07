/**
 * The service worker, written as typed functions and serialized into
 * `/sw.js` by the build (vite.config.ts), with that build's version and file
 * lists. It makes the app installable and offline-capable without touching
 * what agents and crawlers read:
 *
 * - It answers only the home page's own navigations (`/`, any query). Every
 *   other page (entity pages, /api/docs, /3d/, /lab/…) goes to the network
 *   untouched, and so do `/mcp`, `/.well-known/`, `/llms*.txt`,
 *   `/openapi.json`, sitemaps and every non-GET.
 * - The app's own API reads go to the network first; the last answer is kept
 *   only as an offline fallback, so an online page never sees stale data.
 * - Hashed files (`/assets/`, `/world/`) are immutable: cache first.
 * - The shell (the page and the files it needs) is precached per deploy. A
 *   new deploy changes this file, the browser installs the new worker, and
 *   the next visit gets the new page. The previous shell is kept one deploy
 *   longer so a page opened before the update can still load its chunks.
 */

export type SwConfig = {
  readonly version: string
  /** Precached on install: the page, its scripts, the intent bundles, the search index, icons. */
  readonly shell: ReadonlyArray<string>
  /** Current map packs (hashed); older ones are dropped. */
  readonly world: ReadonlyArray<string>
  /** Map packs fetched in the background when the page asks (after load). */
  readonly warm: ReadonlyArray<string>
}

export type SwRoute = "page" | "immutable" | "static" | "api" | null

/**
 * How the worker treats a same-origin GET. Serialized into the worker, so it
 * must not reference anything outside itself.
 */
export const swRoute = (pathname: string, navigate: boolean): SwRoute => {
  if (navigate) return pathname === "/" ? "page" : null
  if (pathname.startsWith("/assets/") || pathname.startsWith("/world/")) return "immutable"
  if (pathname.startsWith("/icons/") || pathname === "/manifest.webmanifest") return "static"
  // The map app's own reads. Discovery, MCP, docs and pages are never handled.
  if (/^\/api\/(catalog|search|suggest|nearby|route|plan|entities|places\/[^/]+)$/.test(pathname) || /^\/api\/entities\/[^/]+$/.test(pathname)) return "api"
  return null
}

type Ev = { readonly waitUntil: (p: Promise<unknown>) => void }
type FetchEv = Ev & { readonly request: Request; readonly respondWith: (r: Promise<Response>) => void }
type SwScope = {
  readonly location: { readonly origin: string }
  readonly clients: { readonly claim: () => Promise<void> }
  readonly navigator: { readonly connection?: { readonly saveData?: boolean } }
  readonly skipWaiting: () => Promise<void>
  readonly addEventListener: (type: string, listener: (event: never) => void) => void
}

/** The worker's body. Serialized: everything it uses arrives as arguments or is a global. */
export const swMain = (config: SwConfig, route: typeof swRoute) => {
  const sw = self as unknown as SwScope
  const SHELL = `atlas-shell-${config.version}`
  const API = `atlas-api-${config.version}`
  const WORLD = "atlas-world"
  const META = "atlas-meta"
  const API_ENTRIES = 300

  sw.addEventListener("install", (event: Ev) => {
    void sw.skipWaiting()
    // Hashed files may come from the HTTP cache (the page just loaded them); the page itself is fetched fresh.
    event.waitUntil(Promise.all([
      caches.open(SHELL).then((cache) => cache.addAll(config.shell.map((url) => new Request(url, { cache: url.startsWith("/assets/") ? "default" : "no-cache" })))),
      // The catalog (layers, categories) lets the map draw offline; optional, so a failure doesn't block the install.
      caches.open(API).then((cache) => cache.add("/api/catalog")).catch(() => {})
    ]))
  })

  const warm = async () => {
    if (sw.navigator.connection?.saveData) return
    const world = await caches.open(WORLD)
    for (const url of config.warm) {
      if (await world.match(url)) continue
      try {
        const response = await fetch(url)
        if (response.ok) await world.put(url, response)
      } catch {
        // Offline or interrupted: the map fetches it when it needs it.
      }
    }
  }

  sw.addEventListener("activate", (event: Ev) => {
    event.waitUntil((async () => {
      const meta = await caches.open(META)
      const seen = await meta.match("/versions")
      const before = seen ? ((await seen.json()) as Array<string>) : []
      const versions = [config.version, ...before.filter((v) => v !== config.version)].slice(0, 2)
      await meta.put("/versions", new Response(JSON.stringify(versions)))
      const keep = new Set([META, WORLD, API, ...versions.map((v) => `atlas-shell-${v}`)])
      for (const name of await caches.keys()) if (name.startsWith("atlas-") && !keep.has(name)) await caches.delete(name)
      const world = await caches.open(WORLD)
      for (const request of await world.keys()) if (!config.world.includes(new URL(request.url).pathname)) await world.delete(request)
      await sw.clients.claim()
    })())
  })

  // The page asks for the map packs once it has loaded (pwa.ts). Not part of activation:
  // the page's requests wait for activation to finish.
  sw.addEventListener("message", (event: Ev & { readonly data: unknown }) => {
    if (event.data === "warm") event.waitUntil(warm())
  })

  const page = async (request: Request) => {
    const shell = await caches.open(SHELL)
    // The page is stored once per deploy; the navigation's Accept header must not make it miss.
    const cached = await shell.match("/", { ignoreVary: true })
    return cached ?? fetch(request)
  }

  const immutable = async (request: Request, pathname: string) => {
    const cached = await caches.match(request, { ignoreSearch: true })
    if (cached) return cached
    const response = await fetch(request)
    if (response.ok && response.type === "basic") {
      const cache = await caches.open(pathname.startsWith("/world/") ? WORLD : SHELL)
      await cache.put(request, response.clone())
    }
    return response
  }

  const networkFirst = async (request: Request, cacheName: string, trim: boolean) => {
    try {
      const response = await fetch(request)
      if (response.ok && response.type === "basic") {
        const cache = await caches.open(cacheName)
        await cache.put(request, response.clone())
        if (trim) {
          const keys = await cache.keys()
          for (const old of keys.slice(0, Math.max(0, keys.length - API_ENTRIES))) await cache.delete(old)
        }
      }
      return response
    } catch (error) {
      const cached = await caches.match(request)
      if (cached) return cached
      throw error
    }
  }

  sw.addEventListener("fetch", (event: FetchEv) => {
    const request = event.request
    if (request.method !== "GET" || request.headers.has("range")) return
    const url = new URL(request.url)
    if (url.origin !== sw.location.origin) return
    const kind = route(url.pathname, request.mode === "navigate")
    if (kind === "page") event.respondWith(page(request))
    else if (kind === "immutable") event.respondWith(immutable(request, url.pathname))
    else if (kind === "static") event.respondWith(networkFirst(request, SHELL, false))
    else if (kind === "api") event.respondWith(networkFirst(request, API, true))
  })
}

/** The worker script for one build. */
export const serviceWorkerSource = (config: SwConfig) =>
  `/* Leonida Atlas service worker, build ${config.version}. Generated by vite.config.ts from src/web/serviceWorker.ts. */\n` +
  `(${swMain.toString()})(${JSON.stringify(config)}, ${swRoute.toString()});\n`
