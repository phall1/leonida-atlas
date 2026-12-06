/** Public, deploy-scoped GET cache. The Workers Cache API has no native SWR. */
const FRESH_SECONDS = 300
const RETAIN_SECONDS = 86_400
const FRESH_UNTIL = "x-atlas-fresh-until"
const CLIENT_CACHE_CONTROL = "x-atlas-client-cache-control"

export const wantsMarkdown = (request: Request) => /\btext\/markdown\b/.test(request.headers.get("accept") ?? "")

const cacheKey = (request: Request, build: string) => {
  const original = new URL(request.url)
  // Stable sort preserves the order of repeated parameters. Keep their values,
  // including unknown keys, separate from the cache's own representation/build fields.
  original.searchParams.sort()
  const key = new URL("/_atlas_edge_cache", original.origin)
  key.searchParams.set("url", original.pathname + original.search)
  key.searchParams.set("build", build)
  key.searchParams.set("format", wantsMarkdown(request) ? "md" : "default")
  return new Request(key)
}

const canStore = (response: Response) => {
  const control = response.headers.get("cache-control") ?? ""
  const vary = response.headers.get("vary")?.toLowerCase().split(",").map((v) => v.trim()) ?? []
  return response.status === 200 && !response.headers.has("set-cookie") &&
    !/\b(?:private|no-store|no-cache)\b/i.test(control) && vary.every((v) => v === "accept" || v === "accept-encoding")
}

const clientResponse = (request: Request, response: Response, state: "HIT" | "STALE" | "MISS") => {
  const headers = new Headers(response.headers)
  const control = headers.get(CLIENT_CACHE_CONTROL)
  if (control !== null) headers.set("cache-control", control)
  headers.delete(CLIENT_CACHE_CONTROL)
  headers.delete(FRESH_UNTIL)
  headers.set("x-atlas-cache", state)
  const etag = headers.get("etag")
  const match = request.headers.get("if-none-match")?.split(",").some((tag) => {
    const value = tag.trim()
    return value === "*" || value.replace(/^W\//, "") === etag?.replace(/^W\//, "")
  })
  if (etag && match) {
    // Release the unused client branch without waiting on the Cache API's clone.
    void response.body?.cancel().catch(() => {})
    headers.delete("content-length")
    headers.delete("content-encoding")
    return new Response(null, { status: 304, headers })
  }
  return new Response(response.body, { status: response.status, statusText: response.statusText, headers })
}

type WaitUntil = (promise: Promise<unknown>) => void
const refreshing = new Map<string, Promise<void>>()

export const edgeCached = async (
  request: Request,
  build: string,
  cache: Pick<Cache, "match" | "put">,
  origin: (request: Request) => Promise<Response>,
  waitUntil: WaitUntil
) => {
  const key = cacheKey(request, build)
  const fill = async () => {
    const headers = new Headers(request.headers)
    headers.delete("if-none-match")
    headers.delete("if-modified-since")
    const response = await origin(new Request(request, { headers }))
    if (!canStore(response)) return response
    const stored = new Response(response.body, response)
    // A build uniquely identifies these deterministic app responses. Use a weak
    // validator because Cloudflare can apply different wire encodings.
    if (!stored.headers.has("etag")) {
      const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(key.url))
      stored.headers.set("etag", `W/"${Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("")}"`)
    }
    stored.headers.set(FRESH_UNTIL, String(Date.now() + FRESH_SECONDS * 1_000))
    stored.headers.set(CLIENT_CACHE_CONTROL, stored.headers.get("cache-control") ?? `public, max-age=${FRESH_SECONDS}`)
    stored.headers.set("cache-control", `public, max-age=${RETAIN_SECONDS}`)
    return stored
  }
  const put = (response: Response) => cache.put(key, response).catch(() => {})
  const hit = await cache.match(key).catch(() => undefined)
  if (hit) {
    if (Date.now() < Number(hit.headers.get(FRESH_UNTIL))) return clientResponse(request, hit, "HIT")
    if (!refreshing.has(key.url) && refreshing.size < 16) {
      const refresh = fill()
        .then((response) => response.headers.has(FRESH_UNTIL) ? put(response) : response.body?.cancel())
        .catch(() => {})
        .finally(() => refreshing.delete(key.url))
      refreshing.set(key.url, refresh)
      waitUntil(refresh)
    }
    return clientResponse(request, hit, "STALE")
  }
  const response = await fill()
  if (!response.headers.has(FRESH_UNTIL)) return response
  waitUntil(put(response.clone()))
  return clientResponse(request, response, "MISS")
}
