import { expect, test } from "bun:test"
import { edgeCached } from "../src/atlas/EdgeCache.ts"
import { fetchSnapshot, renderSnapshots, snapshotAsset, snapshotType } from "../src/atlas/Snapshots.ts"
import { importBatches, STATEMENT_SEPARATOR } from "../src/atlas/Store.ts"
import { startApp } from "./harness.ts"

const fixture = () => {
  const entries = new Map<string, Response>()
  const tasks: Array<Promise<unknown>> = []
  const unavailable = new Set<string>()
  const cache = {
    async match(key: RequestInfo | URL) {
      return entries.get((key as Request).url)?.clone()
    },
    async put(key: RequestInfo | URL, response: Response) {
      entries.set((key as Request).url, response)
    }
  }
  const get = (path: string, headers?: HeadersInit, build = "build-1") =>
    edgeCached(new Request(`https://atlas.test${path}`, { headers: new Headers(headers) }), build, cache, async (request) => {
      const query = new URL(request.url).searchParams
      return new Response(JSON.stringify([query.getAll("q"), query.get("__format"), request.headers.get("accept")]), {
        headers: {
          vary: "Accept",
          "access-control-allow-origin": "*",
          ...(path === "/previous-deploy" ? { "cache-control": "no-store" } : {})
        },
        status: unavailable.has(path) ? 503 : 200
      })
    }, (task) => tasks.push(task))
  return { entries, get, unavailable, flush: () => Promise.all(tasks.splice(0)) }
}

test("cache normalizes key order, preserves duplicate order and isolates deploys and representations", async () => {
  const { entries, get, flush } = fixture()
  const first = await get("/page?q=one&q=two&a=2")
  const body: unknown = await first.json()
  await flush()
  expect(first.headers.get("x-atlas-cache")).toBe("MISS")
  expect(first.headers.get("x-atlas-fresh-until")).toBeNull()
  const hit = await get("/page?a=2&q=one&q=two")
  expect(hit.headers.get("x-atlas-cache")).toBe("HIT")
  expect(await hit.json()).toEqual(body)
  expect((await get("/page?q=two&q=one&a=2")).headers.get("x-atlas-cache")).toBe("MISS")
  expect((await get("/page?q=one&q=two&a=2&__format=md")).headers.get("x-atlas-cache")).toBe("MISS")
  expect((await get("/page?q=one&q=two&a=2", { accept: "text/markdown" })).headers.get("x-atlas-cache")).toBe("MISS")
  expect((await get("/page?q=one&q=two&a=2", {}, "build-2")).headers.get("x-atlas-cache")).toBe("MISS")
  await flush()
  expect(entries.size).toBe(5)
})

test("cache validates conditional requests and serves stale success during refresh", async () => {
  const { entries, get, flush, unavailable } = fixture()
  const first = await get("/page")
  await flush()
  const tag = first.headers.get("etag")!
  const response = await get("/page", { "if-none-match": `"unrelated", ${tag.replace(/^W\//, "")}` })
  expect(response.status).toBe(304)
  expect(await response.text()).toBe("")
  expect(response.headers.get("access-control-allow-origin")).toBe("*")
  entries.values().next().value!.headers.set("x-atlas-fresh-until", "0")
  expect((await get("/page")).headers.get("x-atlas-cache")).toBe("STALE")
  await flush()
  expect((await get("/page")).headers.get("x-atlas-cache")).toBe("HIT")
  unavailable.add("/error")
  expect((await get("/error", { "if-none-match": "*" })).status).toBe(503)
  expect((await get("/previous-deploy")).headers.get("etag")).toBeNull()
  entries.values().next().value!.headers.set("x-atlas-fresh-until", "0")
  unavailable.add("/page")
  const stale = await get("/page")
  expect(stale.status).toBe(200)
  expect(stale.headers.get("x-atlas-cache")).toBe("STALE")
  await flush()
  expect(entries.size).toBe(1)
  expect(entries.values().next().value!.headers.get("x-atlas-fresh-until")).toBe("0")
})

test("streamed imports bound transactions and retain the final version write", async () => {
  const row = `INSERT INTO example VALUES ('${"é".repeat(20_000)}');`
  const version = `INSERT INTO meta VALUES ('version', 'test');`
  const statements = [...Array<string>(58).fill(row), ...Array<string>(103).fill("SELECT 1;"), version]
  const sql = statements.join(STATEMENT_SEPARATOR)
  const stream = new ReadableStream<string>({
    start(controller) {
      for (let offset = 0; offset < sql.length; offset += 997) controller.enqueue(sql.slice(offset, offset + 997))
      controller.close()
    }
  })
  const batches = await Array.fromAsync(importBatches(stream.getReader()))
  expect(batches.flat()).toEqual(statements)
  expect(batches.every((batch) => batch.length <= 100 && batch.reduce((n, s) => n + Buffer.byteLength(s), 0) <= 1_000_000)).toBe(true)
  expect(batches.at(-1)?.at(-1)).toBe(version)
  expect(stream.locked).toBe(false)
})

test("snapshot assets preserve the live handler bytes, media types and conditional GETs", async () => {
  const { handler, dispose } = await startApp()
  const assets = new Map<string, ArrayBuffer>()
  const etag = `"snapshot"`
  const fetchAsset = (request: Request) => {
    const bytes = assets.get(new URL(request.url).pathname)
    if (!bytes) return Promise.resolve(new Response(null, { status: 404 }))
    return Promise.resolve(request.headers.get("if-none-match") === etag
      ? new Response(null, { status: 304, headers: { etag } })
      : new Response(bytes, { headers: { etag } }))
  }
  try {
    expect(await renderSnapshots(["robberies"], handler, (path, body) => {
      assets.set(path, body)
      return Promise.resolve()
    })).toBeGreaterThan(13)
    for (const path of ["/api/overview", "/api/entities", "/api/docs", "/api/layers/robberies/features", "/llms-full.txt", "/sitemaps/places-2.xml"]) {
      const req = new Request(`https://gta.phall.io${path}`)
      const contentType = snapshotType(path)!
      const normal = await handler(req)
      const snapshot = await fetchSnapshot(req, contentType, fetchAsset)
      expect(assets.has(snapshotAsset(path))).toBe(true)
      expect(snapshot?.status).toBe(normal.status)
      expect(snapshot?.headers.get("content-type")).toBe(normal.headers.get("content-type"))
      expect(await snapshot?.text()).toBe(await normal.text())
      const conditional = await fetchSnapshot(new Request(req, { headers: { "if-none-match": etag } }), contentType, fetchAsset)
      expect(conditional?.status).toBe(304)
      expect(await conditional?.text()).toBe("")
    }
    for (const path of ["/api/overview?limit=bad", "/api/layers/not-a-layer/features"]) {
      expect(await fetchSnapshot(new Request(`https://gta.phall.io${path}`), "application/json", fetchAsset)).toBeUndefined()
    }
  } finally {
    await dispose()
  }
})
