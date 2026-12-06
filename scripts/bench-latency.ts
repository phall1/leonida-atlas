/**
 * Load & latency benchmark harness for Leonida Atlas.
 *
 * Usage:
 *   bun scripts/bench-latency.ts                           # benchmark local HTTP and live https://gta.phall.io
 *   bun scripts/bench-latency.ts --target=http://localhost:8792
 *   bun scripts/bench-latency.ts --target=https://gta.phall.io --iterations=10 --concurrency=8
 *   bun scripts/bench-latency.ts --target=http://localhost:18832 --compare=http://localhost:18831
 *   bun scripts/bench-latency.ts --target=http://localhost:18833 --suite=extended --iterations=100 --concurrency=16
 */
import { isDeepStrictEqual } from "node:util"

interface EndpointSpec {
  readonly name: string
  readonly path: string
  readonly headers?: Record<string, string>
}

const ENDPOINTS: ReadonlyArray<EndpointSpec> = [
  { name: "health", path: "/api/health" },
  { name: "overview", path: "/api/overview" },
  { name: "catalog", path: "/api/catalog" },
  { name: "types", path: "/api/types" },
  { name: "search (category)", path: "/api/search?q=gun+store&limit=10" },
  { name: "search (near)", path: "/api/search?q=pay+n+spray&x=1400&y=2800&limit=10" },
  { name: "search (OR fallback)", path: "/api/search?q=nonexistentword+gun+store&limit=10" },
  { name: "nearby", path: "/api/nearby?x=1400&y=2800&radius=1500&limit=25" },
  { name: "place detail", path: "/api/places/gtavimap:native_script_rpf_100000_3" },
  { name: "suggest", path: "/api/suggest?goal=I+want+a+fast+car&x=1400&y=2800&limit=5" },
  { name: "vehicles (q)", path: "/api/vehicles?q=infernus&limit=10" },
  { name: "vehicles (near)", path: "/api/vehicles?onlySpawnable=true&limit=10&x=1400&y=2800" },
  { name: "weapons", path: "/api/weapons?q=pistol&x=1400&y=2800" },
  { name: "wildlife (no near)", path: "/api/wildlife?q=alligator&limit=10" },
  { name: "wildlife (near)", path: "/api/wildlife?q=alligator&x=1400&y=2800&limit=10" },
  { name: "area (800m)", path: "/api/area?x=1400&y=2800&radius=800" },
  { name: "area (5000m)", path: "/api/area?x=1400&y=2800&radius=5000" },
  { name: "regions", path: "/api/regions?q=vice" },
  { name: "route", path: "/api/route?fromX=1400&fromY=2800&toX=-6500&toY=3967" },
  { name: "entities (hyper ch3)", path: "/api/entities?type=vehicle&where=mapGroups=Hyper&chapter=3" },
  { name: "entities (robbery sort)", path: "/api/entities?type=robbery&sort=payoutMax&limit=10" },
  { name: "entities (unfiltered)", path: "/api/entities?limit=20" },
  { name: "entity detail (thrax)", path: "/api/entities/vehicle:thrax" },
  { name: "entity detail (ch3)", path: "/api/entities/chapter:3" },
  { name: "layer features (robberies)", path: "/api/layers/robberies/features" },
  { name: "layer features (vehicles)", path: "/api/layers/vehicles/features" },
  { name: "llms.txt", path: "/llms.txt" },
  { name: "llms-full.txt", path: "/llms-full.txt" },
  { name: "openapi.json", path: "/openapi.json" },
  { name: "sitemap.xml", path: "/sitemap.xml" },
  { name: "sitemaps/entities.xml", path: "/sitemaps/entities.xml" },
  { name: "sitemaps/places-1.xml", path: "/sitemaps/places-1.xml" },
  { name: "page HTML (thrax)", path: "/vehicles/thrax" },
  { name: "page MD (thrax)", path: "/vehicles/thrax.md" },
  { name: "category page", path: "/categories/gun-stores" }
]

const EXTENDED: ReadonlyArray<EndpointSpec> = [
  ...ENDPOINTS,
  { name: "chapter plan", path: "/api/plan?goal=chapter-plan&chapter=3&limit=10" },
  { name: "road tour", path: `/api/plan/tour?${new URLSearchParams({
    request: JSON.stringify({ from: { x: 1400, y: 2800 }, stopIds: ["gtavimap:mural_1010_01", "gtavimap:mural_1010_02"], roundTrip: true })
  })}` },
  { name: "API docs", path: "/api/docs" },
  { name: "API OpenAPI", path: "/api/openapi.json" },
  { name: "sitemaps/pages.xml", path: "/sitemaps/pages.xml" },
  { name: "sitemaps/places-2.xml", path: "/sitemaps/places-2.xml" },
  { name: "robots.txt", path: "/robots.txt" },
  { name: "API catalog", path: "/.well-known/api-catalog" },
  { name: "MCP card", path: "/.well-known/mcp/server-card.json" },
  { name: "A2A card", path: "/.well-known/agent-card.json" },
  { name: "agent skill", path: "/.well-known/agent-skills/leonida-atlas/SKILL.md" },
  { name: "agent search", path: "/.well-known/search?q=hypercar" }
]

const percentile = (sorted: ReadonlyArray<number>, p: number): number => {
  return sorted[Math.ceil(sorted.length * p) - 1] ?? NaN
}

interface StatRow {
  readonly name: string
  readonly path: string
  readonly status: number
  readonly errors: number
  readonly bytes: number
  readonly firstMs: number
  readonly p50Ms: number
  readonly p95Ms: number
  readonly p99Ms: number
  readonly cacheHeader: string
}

const sample = async (base: string, ep: EndpointSpec) => {
  const start = performance.now()
  try {
    const response = await fetch(`${base}${ep.path}`, {
      ...(ep.headers ? { headers: ep.headers } : {}),
      redirect: "manual",
      signal: AbortSignal.timeout(30_000)
    })
    const bytes = (await response.arrayBuffer()).byteLength
    return {
      ms: performance.now() - start,
      status: response.status,
      bytes,
      cache: response.headers.get("x-atlas-cache") ?? response.headers.get("cf-cache-status") ?? "-"
    }
  } catch (error) {
    console.error(`${ep.path}: ${String(error)}`)
    return { ms: performance.now() - start, status: 0, bytes: 0, cache: "-" }
  }
}

const runSuite = async (
  label: string,
  baseUrl: string,
  iterations: number,
  concurrency: number,
  endpoints: ReadonlyArray<EndpointSpec>
) => {
  console.log(`\n### ${label} (iterations=${iterations}, concurrency=${concurrency})\n`)
  const rows: Array<StatRow> = []
  let totalErrors = 0

  for (const ep of endpoints) {
    // First observed response; it may already be cached, especially on production.
    const first = await sample(baseUrl, ep)
    let errors = Number(first.status !== 200)
    let cacheHeader = first.cache
    const times: Array<number> = []
    for (let i = 0; i < iterations; i++) {
      const result = await sample(baseUrl, ep)
      times.push(result.ms)
      if (result.status !== 200) errors++
      cacheHeader = result.cache
    }
    totalErrors += errors
    times.sort((a, b) => a - b)

    rows.push({
      name: ep.name,
      path: ep.path,
      status: first.status,
      errors,
      bytes: first.bytes,
      firstMs: first.ms,
      p50Ms: percentile(times, 0.5),
      p95Ms: percentile(times, 0.95),
      p99Ms: percentile(times, 0.99),
      cacheHeader
    })
  }

  console.log("| Endpoint | Status | Decoded size (KiB) | First (ms) | p50 (ms) | p95 (ms) | p99 (ms) | Cache | Errors |")
  console.log("|---|---:|---:|---:|---:|---:|---:|---|---:|")
  for (const r of rows) {
    console.log(
      `| ${r.name} | ${r.status} | ${(r.bytes / 1024).toFixed(1)} | ${r.firstMs.toFixed(2)} | ${r.p50Ms.toFixed(2)} | ${r.p95Ms.toFixed(2)} | ${r.p99Ms.toFixed(2)} | ${r.cacheHeader} | ${r.errors} |`
    )
  }

  // Concurrency burst test across all endpoints
  const burstTotal = concurrency * endpoints.length
  const burstTimes: Array<number> = []
  let burstErrors = 0
  const tBurstStart = performance.now()
  const workers = Array.from({ length: concurrency }, async (_, w) => {
    for (let i = 0; i < endpoints.length; i++) {
      const ep = endpoints[(i + w) % endpoints.length]!
      const result = await sample(baseUrl, ep)
      burstTimes.push(result.ms)
      if (result.status !== 200) burstErrors++
    }
  })
  await Promise.all(workers)
  const burstWallMs = performance.now() - tBurstStart
  burstTimes.sort((a, b) => a - b)
  const rps = (burstTotal / (burstWallMs / 1000)).toFixed(1)

  const allP50 = rows.map((r) => r.p50Ms).sort((a, b) => a - b)
  const allP99 = rows.map((r) => r.p99Ms).sort((a, b) => a - b)
  console.log(
    `\n**Summary (${label}):** median endpoint p50 = ${percentile(allP50, 0.5).toFixed(2)} ms, max endpoint p50 = ${allP50[allP50.length - 1]!.toFixed(2)} ms, max endpoint p99 = ${allP99[allP99.length - 1]!.toFixed(2)} ms, sequential errors = ${totalErrors}`
  )
  if (totalErrors + burstErrors > 0) process.exitCode = 1
  console.log(
    `**Concurrent burst (${burstTotal} requests @ concurrency ${concurrency}):** ${rps} req/s, p50 = ${percentile(burstTimes, 0.5).toFixed(2)} ms, p95 = ${percentile(burstTimes, 0.95).toFixed(2)} ms, p99 = ${percentile(burstTimes, 0.99).toFixed(2)} ms, errors = ${burstErrors}`
  )
}

const arg = (key: string, fallback: string) => {
  const prefix = `--${key}=`
  const found = process.argv.find((a) => a.startsWith(prefix))
  return found ? found.slice(prefix.length) : fallback
}

const compareResponses = async (candidate: string, baseline: string, endpoints: ReadonlyArray<EndpointSpec>) => {
  const probes = [
    ...endpoints,
    { path: "/vehicles/thrax", headers: { accept: "text/markdown" } },
    { path: "/api/vehicles?vehicleClass=%25&minSwankness=0&limit=30" },
    { path: "/api/vehicles?vehicleClass=s_per&limit=30" },
    { path: "/api/area?x=100000&y=120000" },
    { path: "/api/area?x=-7500&y=9000&radius=10000" },
    { path: "/api/entities?q=infernus+nonexistentword&fields=class&offset=1" },
    { path: "/api/entities?completedMission=Credit+Check&strictChapter=true&inChapter=3" },
    { path: "/api/entities?type=robbery&status=unknown&sort=payoutMax&offset=4&order=asc&limit=100" },
    { path: "/api/entities/vehicle:invalid" },
    { path: "/api/entities?limit=500" }
  ]
  let differences = 0
  for (const ep of probes) {
    const read = async (base: string) => {
      const response = await fetch(new Request(`${base}${ep.path}`, { headers: ep.headers ?? {}, signal: AbortSignal.timeout(30_000) }))
      const mediaType = response.headers.get("content-type") ?? ""
      const body: unknown = mediaType.startsWith("application/json") ? await response.json() : await response.text()
      return { status: response.status, mediaType, body }
    }
    const [actual, expected] = await Promise.all([read(candidate), read(baseline)])
    if (isDeepStrictEqual(actual, expected)) continue
    differences++
    console.error(`Response differed: ${ep.path} (${actual.status} vs ${expected.status})`)
  }
  console.log(`${probes.length - differences}/${probes.length} responses match the baseline`)
  if (differences > 0) process.exitCode = 1
}

if (import.meta.main) {
  const target = arg("target", "all")
  const compare = arg("compare", "")
  const iterations = Number(arg("iterations", "10"))
  const concurrency = Number(arg("concurrency", "4"))
  const suite = arg("suite", "baseline")
  if (suite !== "baseline" && suite !== "extended") throw new Error("Suite must be baseline or extended")
  const endpoints = suite === "extended" ? EXTENDED : ENDPOINTS
  for (const value of [iterations, concurrency]) {
    if (!Number.isSafeInteger(value) || value < 1) throw new Error("Iterations and concurrency must be positive integers")
  }
  const targets = target === "all" ? ["http://localhost:8791", "https://gta.phall.io"] : [
    target === "local" ? "http://localhost:8791" : target === "live" ? "https://gta.phall.io" : target
  ]
  for (const url of targets) {
    const base = new URL(url).origin
    if (compare) await compareResponses(base, new URL(compare).origin, endpoints)
    else await runSuite(base, base, iterations, concurrency, endpoints)
  }
}
