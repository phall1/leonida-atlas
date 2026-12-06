export const SNAPSHOT_ROOT = "/data/atlas-edge"

const FIXED: ReadonlyMap<string, string> = new Map([
  ["/api/overview", "application/json"],
  ["/api/catalog", "application/json"],
  ["/api/types", "application/json"],
  ["/api/regions", "application/json"],
  ["/api/entities", "application/json"],
  ["/api/vehicles", "application/json"],
  ["/api/weapons", "application/json"],
  ["/api/wildlife", "application/json"],
  ["/api/docs", "text/html"],
  ["/api/openapi.json", "application/json"],
  ["/openapi.json", "application/json"],
  ["/llms.txt", "text/plain; charset=utf-8"],
  ["/llms-full.txt", "text/plain; charset=utf-8"],
  ["/sitemap.xml", "application/xml; charset=utf-8"],
  ["/sitemaps/entities.xml", "application/xml; charset=utf-8"],
  ["/sitemaps/pages.xml", "application/xml; charset=utf-8"]
])

const layerPath = (layer: string) => `/api/layers/${layer}/features`
export const snapshotPaths = (layers: ReadonlyArray<string>) => [
  ...FIXED.keys(),
  ...layers.map(layerPath)
]

export const snapshotAsset = (pathname: string) => {
  // Use a non-HTML suffix so the asset service never redirects to a pretty URL.
  if (pathname === "/api/docs") return `${SNAPSHOT_ROOT}${pathname}.txt`
  if (pathname.startsWith("/api/") && !pathname.endsWith(".json")) return `${SNAPSHOT_ROOT}${pathname}.json`
  return `${SNAPSHOT_ROOT}${pathname}`
}

export const placeSitemapPaths = (index: string) =>
  Array.from(index.matchAll(/<loc>https:\/\/[^/]+(\/sitemaps\/places-[1-9][0-9]*\.xml)<\/loc>/g), (match) => match[1]!)

export const snapshotType = (pathname: string) => {
  const fixed = FIXED.get(pathname)
  if (fixed) return fixed
  if (/^\/api\/layers\/[a-z0-9-]+\/features$/.test(pathname)) return "application/json"
  if (/^\/sitemaps\/places-[1-9][0-9]*\.xml$/.test(pathname)) return "application/xml; charset=utf-8"
  return undefined
}

/** Render the exact bytes returned by Effect HTTP, including each place sitemap
 * advertised by the canonical index. The 25 MiB limit is for Workers assets. */
export const renderSnapshots = async (
  layers: ReadonlyArray<string>,
  handle: (request: Request) => Promise<Response>,
  write: (assetPath: string, body: ArrayBuffer) => Promise<unknown>
) => {
  const paths = snapshotPaths(layers)
  let written = 0
  for (const path of paths) {
    const response = await handle(new Request(`https://gta.phall.io${path}`))
    const type = response.headers.get("content-type")
    if (response.status !== 200 || type !== snapshotType(path)) {
      throw new Error(`Unexpected snapshot response for ${path}: ${response.status} ${type}`)
    }
    const body = await response.arrayBuffer()
    if (path === "/sitemap.xml") paths.push(...placeSitemapPaths(new TextDecoder().decode(body)))
    if (body.byteLength > 25 * 1024 * 1024) continue
    await write(snapshotAsset(path), body)
    written++
  }
  return written
}

/** Only successful, query-independent public routes may bypass the store. */
export const fetchSnapshot = async (
  request: Request,
  type: string,
  fetchAsset: (request: Request) => Promise<Response>
) => {
  const url = new URL(request.url)
  if (url.search || request.method !== "GET" || request.headers.has("range") || request.headers.has("authorization")) return undefined
  const headers = new Headers()
  const validator = request.headers.get("if-none-match")
  if (validator) headers.set("if-none-match", validator)
  const asset = await fetchAsset(new Request(`https://assets.local${snapshotAsset(url.pathname)}`, { headers })).catch(() => undefined)
  if (!asset) return undefined
  if (asset.status !== 200 && asset.status !== 304) {
    await asset.body?.cancel().catch(() => {})
    return undefined
  }
  const result = new Response(asset.body, asset)
  result.headers.set("content-type", type)
  result.headers.set("cache-control", "public, max-age=300")
  result.headers.set("x-atlas-cache", "ASSET")
  return result
}
