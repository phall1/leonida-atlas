import { afterAll, beforeAll, describe, expect, test } from "bun:test"
import { Arbitrary, Effect, JsonSchema, Schema, SchemaRepresentation } from "effect"
import type { OpenApi } from "effect/http-api"
import { startApp } from "./harness.ts"

// Keep generated coordinates on the same known stretch of the road graph.
const small = Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 5 }))
const Input = Schema.Struct({
  chapter: small,
  limit: small,
  shift: Schema.Int.check(Schema.isBetween({ minimum: -50, maximum: 50 })),
  roundTrip: Schema.Boolean,
  q: Schema.Union([Schema.Literals(["Vice", "bank", "beach", "mural"]), Schema.String.check(Schema.isMaxLength(40))]),
  place: Schema.Literals(["gtavimap:mural_1010_01", "gtavimap:mural_1010_02"])
})
type Input = typeof Input.Type
type Query = Record<string, string | number | boolean>
interface Call {
  query?: Query
  params?: Record<string, string>
  body?: unknown
}
const tour = (v: Input) => ({ from: { x: 1400 + v.shift, y: 2800 }, stopIds: [v.place], roundTrip: v.roundTrip })
const near = (v: Input) => ({ x: 1400 + v.shift, y: 2800 - v.shift })
const operations: Record<string, (v: Input) => Call> = {
  "GET /api/plan": v => ({ query: { goal: "chapter-plan", chapter: v.chapter, limit: v.limit } }),
  "POST /api/plan": v => ({ body: { goal: "chapter-plan", state: { chapter: v.chapter }, limit: v.limit } }),
  "GET /api/plan/tour": v => ({ query: { request: JSON.stringify(tour(v)) } }),
  "POST /api/plan/tour": v => ({ body: tour(v) }),
  "GET /api/overview": () => ({}),
  "GET /api/catalog": () => ({}),
  "GET /api/search": v => ({ query: { q: v.q, limit: v.limit, ...near(v) } }),
  "GET /api/nearby": v => ({ query: { ...near(v), radius: v.limit * 100, limit: v.limit } }),
  "GET /api/places/{id}": v => ({ params: { id: v.place } }),
  "GET /api/suggest": v => ({ query: { goal: v.q, limit: v.limit } }),
  "GET /api/vehicles": v => ({ query: { onlySpawnable: v.roundTrip, minSwankness: v.chapter, limit: v.limit } }),
  "GET /api/weapons": v => ({ query: { ...near(v), q: "pistol" } }),
  "GET /api/wildlife": v => ({ query: { ...near(v), limit: v.limit } }),
  "GET /api/area": v => ({ query: { ...near(v), radius: v.limit * 100 } }),
  "GET /api/regions": v => ({ query: { q: v.q } }),
  "GET /api/route": v => ({ query: { fromX: near(v).x, fromY: near(v).y, toX: -6500, toY: 3967 } }),
  "GET /api/types": () => ({}),
  "GET /api/entities": v => ({ query: { type: "mission", chapter: v.chapter, strictChapter: v.roundTrip, limit: v.limit } }),
  "GET /api/entities/{id}": v => ({ params: { id: `chapter:${v.chapter}` } }),
  "GET /api/layers/{layer}/features": v => ({ params: { layer: v.roundTrip ? "collectibles" : "stunts" } })
}

let app: Awaited<ReturnType<typeof startApp>>
let spec: OpenApi.OpenAPISpec
let samples: readonly Input[]

function request(operation: string, call: Call) {
  const [method, template] = operation.split(" ") as [string, string]
  const path = template.replace(/\{(\w+)\}/g, (_, key: string) => encodeURIComponent(call.params![key]!))
  const url = new URL(path, "http://atlas.test")
  for (const [key, value] of Object.entries(call.query ?? {})) url.searchParams.set(key, String(value))
  return app.handler(new Request(url, call.body === undefined ? { method } : {
    method, headers: { "content-type": "application/json" }, body: JSON.stringify(call.body)
  }))
}

function responseSchema(operation: string, status: number) {
  const [method, path] = operation.split(" ") as [string, string]
  const endpoint = spec.paths[path]?.[method.toLowerCase() as OpenApi.OpenAPISpecMethodName]
  const schema = endpoint?.responses[status]?.content?.["application/json"]?.schema
  if (!schema) throw new Error(`${operation}: missing JSON response schema for ${status}`)
  return Schema.toType(SchemaRepresentation.fromJsonSchemaDocument(JsonSchema.fromSchemaOpenApi3_1({
    ...schema, $defs: spec.components.schemas
  })))
}

describe("served OpenAPI contract", () => {
  beforeAll(async () => {
    app = await startApp()
    const response = await app.handler(new Request("http://atlas.test/api/openapi.json"))
    expect(response.status).toBe(200)
    spec = await response.json() as OpenApi.OpenAPISpec
    samples = await Effect.runPromise(Arbitrary.sampleEffect(Arbitrary.schema(Input), { seed: "atlas-http-contract", count: 12 }))
  }, 180_000)
  afterAll(async () => { await app?.dispose() })

  test("every published method and path has an input generator", () => {
    const verbs = new Set(["get", "put", "post", "delete", "options", "head", "patch", "trace"])
    const published = Object.entries(spec.paths).flatMap(([path, methods]) =>
      Object.keys(methods).filter((method) => verbs.has(method)).map((method) => `${method.toUpperCase()} ${path}`))
    expect(Object.keys(operations).sort()).toEqual(published.sort())
  })

  for (const [operation, generate] of Object.entries(operations)) {
    test(`${operation} returns JSON matching its published schema`, async () => {
      const decode = Schema.decodeUnknownSync(responseSchema(operation, 200))
      for (const sample of samples) {
        const call = generate(sample)
        const response = await request(operation, call)
        expect(response.status, JSON.stringify(call)).toBe(200)
        expect(response.headers.get("content-type")).toContain("application/json")
        decode(await response.json())
        if (Object.keys(call).length === 0) break // No inputs to vary.
      }
    }, 30_000)
  }

  test("invalid typed fields report the part and field in a JSON 400", async () => {
    for (const sample of samples) {
      const badTour = { ...tour(sample), roundTrip: "sometimes" }
      const invalid: Array<[string, Call, string]> = [
        ["GET /api/plan", { query: { goal: "chapter-plan", chapter: 5 + sample.chapter } }, "chapter"],
        ["POST /api/plan", { body: { goal: "chapter-plan", state: { chapter: "first" } } }, "chapter"],
        ["GET /api/plan/tour", { query: { request: JSON.stringify(badTour) } }, "roundTrip"],
        ["POST /api/plan/tour", { body: badTour }, "roundTrip"],
        ["GET /api/search", { query: { limit: sample.limit } }, "q"],
        ["GET /api/nearby", { query: { x: "east", y: sample.shift } }, "x"],
        ["GET /api/suggest", { query: { goal: sample.q, limit: -sample.limit } }, "limit"],
        ["GET /api/vehicles", { query: { onlySpawnable: "sometimes" } }, "onlySpawnable"],
        ["GET /api/weapons", { query: { x: "west" } }, "x"],
        ["GET /api/wildlife", { query: { limit: 200 + sample.limit } }, "limit"],
        ["GET /api/area", { query: { x: sample.shift } }, "y"],
        ["GET /api/route", { query: { fromX: sample.shift, fromY: 0, toX: 0 } }, "toY"],
        ["GET /api/entities", { query: { offset: -sample.limit } }, "offset"]
      ]
      for (const [operation, call, field] of invalid) {
        const response = await request(operation, call)
        expect(response.status, `${operation}: ${field}`).toBe(400)
        expect(response.headers.get("content-type")).toContain("application/json")
        expect(await response.json()).toMatchObject({
          _tag: "BadRequest", part: operation.startsWith("POST") ? "Payload" : "Query",
          message: expect.stringContaining(field)
        })
      }
    }
  })

  test("unknown IDs return the documented 404 and identify the missing record", async () => {
    const id = "missing-contract-record"
    const body = { from: { x: 1400, y: 2800 }, stopIds: [id] }
    const missing: Array<[string, Call, string]> = [
      ["GET /api/places/{id}", { params: { id } }, "PlaceNotFound"],
      ["GET /api/entities/{id}", { params: { id } }, "EntityNotFound"],
      ["GET /api/plan/tour", { query: { request: JSON.stringify(body) } }, "PlaceNotFound"],
      ["POST /api/plan/tour", { body }, "PlaceNotFound"]
    ]
    for (const [operation, call, tag] of missing) {
      const response = await request(operation, call)
      expect(response.status, operation).toBe(404)
      expect(response.headers.get("content-type")).toContain("application/json")
      const failure: unknown = await response.json()
      Schema.decodeUnknownSync(responseSchema(operation, 404))(failure)
      expect(failure).toMatchObject({ _tag: tag, id })
    }
  })

  test("a start beyond the road network returns the documented NoRoute error", async () => {
    const offshore = { x: 25000, y: 25000 }
    const body = { from: offshore, stopIds: ["gtavimap:mural_1010_01"] }
    const unreachable: Array<[string, Call]> = [
      ["GET /api/route", { query: { fromX: offshore.x, fromY: offshore.y, toX: 1400, toY: 2800 } }],
      ["GET /api/plan/tour", { query: { request: JSON.stringify(body) } }],
      ["POST /api/plan/tour", { body }]
    ]
    for (const [operation, call] of unreachable) {
      const response = await request(operation, call)
      expect(response.status, operation).toBe(422)
      expect(response.headers.get("content-type")).toContain("application/json")
      const failure: unknown = await response.json()
      Schema.decodeUnknownSync(responseSchema(operation, 422))(failure)
      expect(failure).toMatchObject({ _tag: "NoRoute", reason: expect.stringMatching(/\S/) })
    }
  })
})
