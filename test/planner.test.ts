import { SqliteClient } from "@effect/sql-sqlite-bun"
import { Database } from "bun:sqlite"
import { afterAll, beforeAll, expect, test } from "bun:test"
import { Effect, Schema } from "effect"
import { mkdtempSync, unlinkSync, rmdirSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { atlasToSql, STATEMENT_SEPARATOR } from "../scripts/build/sql.ts"
import { makePlanner } from "../src/atlas/Planner.ts"
import type { AtlasData } from "../src/domain/Atlas.ts"
import type { Entity } from "../src/domain/Knowledge.ts"
import { PlannerParams, PlannerResult } from "../src/domain/Planner.ts"

const dir = mkdtempSync(join(tmpdir(), "atlas-planner-"))
const filename = join(dir, "data.db")
const live = SqliteClient.layer({ filename, readonly: true })
let tags: readonly string[]
const run = (params: PlannerParams) => Effect.runPromise(makePlanner().pipe(Effect.flatMap((plan) => plan(params)), Effect.provide(live)))

beforeAll(async () => {
  const data = await Bun.file(new URL("../data/atlas.json", import.meta.url)).json() as AtlasData
  const original = data.entities.find((e) => e.type === "mission")!
  tags = data.entities.find((e) => e.id === "collectible:waink-no-flusher-tags")!.relations.filter((r) => r.rel === "located-at").map((r) => r.target)
  const chain = (name: string, next: string, rel = "requires"): Entity => ({
    ...original, id: `mission:test-${name}`, name,
    relations: [{ rel, target: `mission:test-${next}`, targetName: next, targetUrl: original.url, status: "confirmed", source: "fixture" }]
  })
  const schema = await Bun.file(new URL("../src/atlas/schema.sql", import.meta.url)).text()
  const sql = atlasToSql({ ...data, entities: [...data.entities, chain("a", "b"), chain("b", "c"), chain("c", "b"), chain("d", "a", "follows")] }, schema, "test")
  const db = new Database(filename)
  db.transaction(() => {
    for (const statement of sql.split(STATEMENT_SEPARATOR)) if (statement.trim()) db.run(statement)
  })()
  db.close()
})
afterAll(() => { unlinkSync(filename); rmdirSync(dir) })

test("Thrax evaluates both gates on the documented garage path", async () => {
  const thrax = async (chapter: number, completedMissions?: readonly string[]) =>
    (await run({ goal: "availability", target: "vehicle:thrax", state: { chapter, ...(completedMissions ? { completedMissions } : {}) } })).sections[0]!.candidates[0]!
  expect((await thrax(2, ["No Flusher investigation"])).availability).toBe("blocked")
  expect((await thrax(3)).availability).toBe("unknown")
  expect((await thrax(3, ["collectible:waink-no-flusher-tags"])).availability).toBe("blocked")
  const done = await thrax(3, ["No Flusher investigation"])
  expect(done.availability).toBe("available")
  expect(done.scope).toContain("garage")
  expect(done.gates.every((g) => g.status === "met" && g.source === "gtavimap")).toBe(true)
})

test("chapter-plan distinguishes vehicle slots, passengers, published cargo, gross payouts and mission rewards", async () => {
  const result = await run({ goal: "chapter-plan", state: { chapter: 3 } })
  expect(Schema.is(PlannerResult)(result)).toBe(true)
  const first = (kind: string) => result.sections.find((s) => s.kind === kind)!.candidates[0]!
  expect(first("hypercar").id).toBe("vehicle:thrax")
  const truck = first("truck")
  expect(truck.id).toBe("vehicle:guardiantx2")
  expect(truck.facts.find((f) => f.key === "cargoCapacity")).toMatchObject({ value: 6, status: "community-reported", source: "gtabase-vi" })
  expect(truck.facts.find((f) => f.key === "cargoCapacity")?.note).toContain("https://www.gtabase.com/gta-6/vehicles/guardian")
  expect(first("hypercar").facts.find((f) => f.key === "speedRating")).toMatchObject({ value: 8.7, unit: "/10" })
  expect(first("storage").facts.find((f) => f.key === "vehicleCapacity")?.value).toBe(1)
  expect(first("missions").facts.find((f) => f.key === "cashReward")).toMatchObject({ value: 120000, source: "powerpyx-vi" })
  const gross = first("gross-takes")
  expect(gross.availability).toBe("unknown")
  expect(gross.facts.find((f) => f.key === "availableFromChapter")).toMatchObject({ value: 3, source: "powerpyx-vi" })
  expect(gross.gates.some((g) => g.requiredId === "mission:credit-check")).toBe(true)
  expect(gross.places[0]?.url).toContain("/places/")
  expect(gross.facts.map((f) => f.key)).not.toContain("code")
})

test("fastest and hourly ranking explain the missing measurements", async () => {
  const cars = (await run({ goal: "fastest-car" })).sections[0]!
  expect(cars.note).toContain("proxy")
  expect(cars.candidates.every((c) => c.facts.find((f) => f.key === "topSpeed")?.value === null)).toBe(true)
  const money = (await run({ goal: "money-per-hour" })).sections[0]!
  expect(money.note.toLowerCase()).toContain("gross")
  expect(money.candidates.every((c) => c.availability === "unknown")).toBe(true)
})

test("a chapter-three bank unlock follows Credit Check without inferring a Chapter 4 vault unlock", async () => {
  const state = { chapter: 3, completedMissions: ["mission:credit-check"] }
  const plan = await run({ goal: "chapter-plan", state })
  const stages = plan.sections.find((s) => s.kind === "gross-takes")!.candidates
  expect(stages[0]?.availability).toBe("available")
  expect(stages[0]?.facts.find((f) => f.key === "lootEquipment")?.source).toBe("powerpyx-vi")
  const vault = await run({ goal: "availability", target: "robbery:native_big_bank_4e0ef11d", state })
  expect(vault.sections[0]?.candidates[0]?.availability).toBe("blocked")
})

test("collectibles use straight-line distance and skip both collected ID forms", async () => {
  const state = { position: { x: 0, y: 0 } }
  const sets = (await run({ goal: "collectibles", state })).sections[0]!.candidates
  const distances = sets.map((s) => s.places[0]!.straightLineMetres!)
  expect([...distances].sort((a, b) => a - b)).toEqual(distances)
  const first = sets[0]!
  const collected = first.places.slice(0, 2).map((p, i) => i ? p.id : p.id.slice(6))
  const next = (await run({ goal: "collectibles", target: first.id, state: { ...state, collected } })).sections[0]!.candidates
  expect(next.flatMap((s) => s.places).some((p) => collected.includes(p.id) || collected.includes(p.id.slice(6)))).toBe(false)
})

test("mapped completion counts distinct overlapping input IDs, including fully collected and empty sets", async () => {
  const params = { goal: "collectibles", target: "collectible:waink-no-flusher-tags" } as const
  const baseline = (await run(params)).collectibleProgress!
  expect(baseline.mapped).toBe(new Set(tags).size)
  expect(baseline.found).toBeNull()
  expect(baseline.remaining).toBeNull()
  const done = await run({ ...params, state: { collected: [...tags, tags[0]!.slice(6), "unknown"] } })
  expect(done.sections[0]!.candidates).toEqual([])
  expect(done.collectibleProgress?.remaining).toBe(0)
  expect(done.collectibleProgress?.found).toBe(baseline.mapped)
  const none = await run({ ...params, target: "nonesuch", state: { collected: [] } })
  expect(none.collectibleProgress?.mapped).toBe(0)
  expect(none.collectibleProgress?.remaining).toBe(0)
})

test("collectible progress and next stop cover locations beyond the 40 entity links", async () => {
  const data = await Bun.file(new URL("../data/atlas.json", import.meta.url)).json() as AtlasData
  const target = "collectible:scoop-containers"
  const sampled = data.entities.find((e) => e.id === target)!.relations.map((r) => r.target)
  const places = data.places.filter((p) => p.category === "scoop-containers")
  const next = places.find((p) => !sampled.includes(`place:${p.id}`))!
  const result = await run({ goal: "collectibles", target, state: { collected: sampled, position: next.position } })
  expect(result.collectibleProgress).toMatchObject({ mapped: places.length, remaining: places.length - sampled.length })
  expect(result.sections[0]!.candidates[0]!.places[0]).toMatchObject({ id: `place:${next.id}`, straightLineMetres: 0 })
})

test("conditionally associated missions and equipment are not guarantees of vehicle ownership", async () => {
  const available = (params: Partial<PlannerParams>) => run({ goal: "availability", target: "vehicle:zorrusso", ...params })
  const unknown = (await available({ state: { chapter: 3, equipment: ["Key Cloner"], completedMissions: ["mission:steal-the-zorruso-for-randy"] } })).sections[0]!.candidates[0]!
  expect(unknown.availability).toBe("unknown")
  expect(unknown.context.find((r) => r.relation === "named-in-mission")?.verification).toBe("estimated")
  expect(unknown.gates.find((g) => g.requirement.includes("Key Cloner"))?.status).toBe("met")
  const owned = (await available({ state: { ownedVehicles: ["vehicle:zorrusso"] } })).sections[0]!.candidates[0]!
  expect(owned.availability).toBe("available")
  expect(Schema.is(PlannerParams)({ goal: "availability", target: "x".repeat(257) })).toBe(false)
  expect(Schema.is(PlannerParams)({ goal: "availability", state: { completedMissions: Array(32001).fill("mission:x") } })).toBe(false)
})

test("availability resolves explicit chains, stops at cycles and ignores narrative order", async () => {
  const mission = async (name: string, completedMissions?: readonly string[]) =>
    (await run({ goal: "availability", target: `mission:test-${name}`, state: completedMissions ? { completedMissions } : {} })).sections[0]!.candidates[0]!
  const cyclic = await mission("a")
  expect(cyclic.gates.find((g) => g.requiredId === "mission:test-c")?.id).toBe("mission:test-b")
  expect(cyclic.gates.some((g) => g.requirement.includes("cyclic") && g.status === "unknown")).toBe(true)
  expect(cyclic.availability).toBe("unknown")
  expect((await mission("a", ["mission:test-a"])).availability).toBe("completed")
  expect((await mission("d")).gates.some((g) => g.requirement.includes("requires"))).toBe(false)
  const page = (offset: number) => run({ goal: "availability", offset, limit: 1 })
  const first = (await page(0)).sections[0]!
  const second = (await page(1)).sections[0]!
  expect(first.total).toBeGreaterThan(1000)
  expect(first.total).toEqual(second.total)
  expect(first.candidates[0]?.id).not.toBe(second.candidates[0]?.id)
})

test("an access filter evaluates inventory before paging and ranking", async () => {
  const state = { chapter: 2, ownedVehicles: ["vehicle:thrax", "vehicle:mule"] }
  const available = await run({ goal: "availability", state, access: "available", offset: 1, limit: 1 })
  expect(available.sections[0]!.total).toBe(2)
  expect(available.sections[0]!.candidates).toHaveLength(1)
  const fromChapter = await run({ goal: "chapter-plan", state, access: "available" })
  expect(fromChapter.sections.find((s) => s.kind === "hypercar")!.candidates.map((e) => e.id)).toEqual(["vehicle:thrax"])
  expect(fromChapter.sections.find((s) => s.kind === "gross-takes")!.candidates).toEqual([])
  const blocked = await run({ goal: "availability", target: "vehicle:thrax", state: { chapter: 2 }, access: "blocked" })
  expect(blocked.sections[0]!.candidates[0]!.gates.some((g) => g.status === "unmet")).toBe(true)
})
