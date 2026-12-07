import { expect, test } from "bun:test"
import type { AtlasData } from "../src/domain/Atlas.ts"
import { entityUrl, typeSpec } from "../src/domain/Catalogue.ts"
import type { Entity, EntityType, FactValue } from "../src/domain/Knowledge.ts"
import {
  cashParts,
  completedMissions,
  equivalentClaim,
  missionEvidence,
  missionLinks,
  parseMissionPage,
  parseVehiclePage,
  STORAGE_NOTE,
  vehicleEvidence,
  vehicleLinks,
  vehicleMatcher
} from "../scripts/build/gtabase-pages.ts"
import { applyReviewedFacts } from "../scripts/build/reviewed-facts.ts"
import { sources } from "../scripts/sources.ts"

const fixture = (name: string) => Bun.file(new URL(`./fixtures/gtabase/${name}`, import.meta.url)).text()
const GB = "https://www.gtabase.com"

/** A minimal entity with every catalogue field, some of them known from a named source. */
const entity = (type: EntityType, key: string, name: string, known: Record<string, readonly [FactValue, string]> = {}): Entity => ({
  id: `${type}:${key}`,
  type,
  name,
  url: entityUrl(type, key),
  summary: "",
  facts: typeSpec(type).attributes.map(({ key: k, label, unit }) => {
    const claim = known[k]
    return { key: k, label, ...(unit ? { unit } : {}), value: claim ? claim[0] : null, status: claim ? "community-reported" as const : "unknown" as const, ...(claim ? { source: claim[1] } : {}) }
  }),
  relations: [],
  verification: "community-reported",
  sources: [...new Set(Object.values(known).map(([, source]) => source))].sort(),
  gameVersion: "unknown",
  updatedAt: "",
  chapter: null
})
const factOf = (e: Entity | undefined, key: string) => e?.facts.find((f) => f.key === key)

test("vehicle pages yield the labelled ratings, prices, storage and theft facts only", async () => {
  const thrax = parseVehiclePage(await fixture("vehicle-thrax.html"), `${GB}/vehicles/gta-6/thrax`)
  expect(thrax).toEqual({
    url: `${GB}/vehicles/gta-6/thrax`,
    name: "Thrax",
    make: "Truffade",
    vehicleClass: "Super",
    year: 2019,
    seats: 2,
    storage: 2,
    security: "Advanced (Key Cloner)",
    tracker: "Advanced",
    registrable: true,
    storyPrice: 100000,
    sellValue: 23375,
    speed: 8.7,
    acceleration: 8.6,
    asphaltHandling: 7.5,
    offRoadHandling: 3.8,
    strength: 3
  })
  const guardian = parseVehiclePage(await fixture("vehicle-guardian.html"), `${GB}/gta-6/vehicles/guardian`)
  expect(guardian).toMatchObject({ name: "Guardian TX2", make: "Vapid", storage: 6 })
  expect(guardian?.storyPrice).toBeUndefined()
  const standout = parseVehiclePage(await fixture("vehicle-andrew-nodes-thrax.html"), `${GB}/gta-6/vehicles/andrew-nodes-thrax`)
  expect(standout).toMatchObject({ name: "Andrew Node's Thrax", make: "Truffade", speed: 9.2 })
})

test("mission pages yield chapter, giver, cash and named unlocks; prose stays out", async () => {
  const cartel = parseMissionPage(await fixture("mission-the-cartel-heist.html"), `${GB}/gta-6/missions/the-cartel-heist`)
  expect(cartel).toMatchObject({ name: "The Cartel Heist", chapter: 3, giver: "Raul Bautista", after: ["Hidden Charges", "every other Chapter 3 main mission"] })
  expect(cartel?.rewards).toEqual([{ label: "Cash", value: "$150,000 (perfect heist) or $100,000" }])
  expect(cashParts(cartel!.rewards[0]!.value)).toEqual([
    { amount: 150000, conditional: true, text: "$150,000 (perfect heist)" },
    { amount: 100000, conditional: false, text: "$100,000" }
  ])
  expect(cashParts("$10,000 bonus if the car is delivered in good condition")).toEqual([{ amount: 10000, conditional: true, text: "$10,000 bonus (conditional)" }])
  const credit = parseMissionPage(await fixture("mission-credit-check.html"), `${GB}/gta-6/missions/credit-check`)
  expect(credit).toMatchObject({ chapter: 3, after: ["Crosstown Traffic"] })
  expect(credit?.rewards.map((r) => r.label)).toEqual(["Cash", "Unlocked", "Unlocked"])
  expect(completedMissions("Completing Company Property and Cooties, then answering Karim's call")).toEqual(["Company Property", "Cooties"])
  expect(completedMissions("Meeting Raul at the planning room")).toEqual([])
})

test("list pages give vehicle and mission page paths", async () => {
  expect(vehicleLinks(await fixture("list-super.html")).every((p) => /^\/(vehicles\/gta-6|gta-6\/vehicles)\/[a-z0-9-]+$/.test(p))).toBe(true)
  expect(missionLinks(await fixture("list-missions.html"))).toEqual([{ path: "/gta-6/missions/the-cartel-heist", name: "The Cartel Heist" }])
})

test("vehicle pages match one record by make, name and model year, never a guess", () => {
  const entities = [
    entity("vehicle", "thrax", "Truffade Thrax", { make: ["Truffade", "durtyfree-vi"], year: [2019, "durtyfree-vi"] }),
    entity("vehicle", "andrew-nodes-thrax", "Andrew Node's Thrax", { make: ["Truffade", "powerpyx-vi"] }),
    entity("vehicle", "buffalo", "'07 Bravado Buffalo", { make: ["Bravado", "durtyfree-vi"], year: [2007, "durtyfree-vi"] }),
    entity("vehicle", "buffalo6", "'19 Bravado Buffalo", { make: ["Bravado", "durtyfree-vi"], year: [2019, "durtyfree-vi"] }),
    entity("vehicle", "dump", "Dump", { make: ["Mtl", "durtyfree-vi"] })
  ]
  const match = vehicleMatcher(entities)
  const page = (name: string, make: string, year?: number) => ({ url: GB, name, make, ...(year ? { year } : {}) })
  expect(match(page("Thrax", "Truffade"))?.id).toBe("vehicle:thrax")
  expect(match(page("Andrew Node's Thrax", "Truffade"))?.id).toBe("vehicle:andrew-nodes-thrax")
  expect(match(page("Buffalo", "Bravado", 2019))?.id).toBe("vehicle:buffalo6")
  expect(match(page("Buffalo", "Bravado"))).toBeUndefined()
  expect(match(page("Dump", "MTL"))?.id).toBe("vehicle:dump")
  expect(match(page("Thrax", "Pegassi"))).toBeUndefined()
})

test("a disagreeing GTABase claim is recorded as an alternative with its page; agreement corroborates", async () => {
  const entities = [
    entity("mission", "hidden-charges", "Hidden Charges"),
    entity("mission", "the-cartel-heist", "The Cartel Heist", {
      chapter: [3, "atlasgta"],
      giver: ["Raul", "powerpyx-vi"],
      cashReward: [120000, "powerpyx-vi"],
      rewards: [["$120,000", "Break the Bank achievement"], "powerpyx-vi"],
      prerequisites: [["Finish Hidden Charges and the other Chapter 3 main missions."], "powerpyx-vi"]
    }),
    entity("character", "raul-bautista", "Raul Bautista"),
    entity("chapter", "3", "Chapter 3")
  ]
  const page = parseMissionPage(await fixture("mission-the-cartel-heist.html"), `${GB}/gta-6/missions/the-cartel-heist`)!
  const { rows, unmatched } = missionEvidence([page], entities)
  expect(unmatched).toEqual([])
  const out = applyReviewedFacts(entities, rows, { ...sources["gtabase-vi"], retrievedAt: "2026-12-07" }, new Map(), equivalentClaim)
  const heist = out.find((e) => e.id === "mission:the-cartel-heist")
  const note = `${GB}/gta-6/missions/the-cartel-heist`
  // Conflict: both values kept, the first-published one still selected for sorting.
  expect(factOf(heist, "cashReward")).toMatchObject({ value: 120000, source: "powerpyx-vi", alternatives: [{ value: 100000, status: "community-reported", source: "gtabase-vi", note }] })
  expect(factOf(heist, "rewards")?.alternatives?.[0]).toMatchObject({ value: ["$150,000 (perfect heist)", "$100,000"], source: "gtabase-vi" })
  // Same claim in other words: corroboration, not a conflict.
  expect(factOf(heist, "giver")).toMatchObject({ value: "Raul", corroboratedBy: [{ source: "gtabase-vi", note }] })
  expect(factOf(heist, "giver")?.alternatives).toBeUndefined()
  expect(factOf(heist, "prerequisites")?.corroboratedBy).toEqual([{ source: "gtabase-vi", note }])
  expect(factOf(heist, "chapter")?.corroboratedBy).toEqual([{ source: "gtabase-vi", note }])
  expect(heist?.relations.map((r) => `${r.rel} ${r.target}`)).toEqual(["part-of chapter:3", "requires-mission mission:hidden-charges", "given-by character:raul-bautista"])
})

test("trunk storage lands in cargoCapacity with the unit caveat, never in seats", async () => {
  const entities = [entity("vehicle", "guardiantx2", "Vapid Guardian TX2", { make: ["Vapid", "durtyfree-vi"], seats: [4, "atlasgta"] })]
  const page = parseVehiclePage(await fixture("vehicle-guardian.html"), `${GB}/gta-6/vehicles/guardian`)!
  const out = applyReviewedFacts(entities, vehicleEvidence([page], entities).rows, sources["gtabase-vi"], new Map(), equivalentClaim)
  expect(factOf(out[0], "cargoCapacity")).toMatchObject({ value: 6, status: "community-reported", source: "gtabase-vi", note: `${STORAGE_NOTE} ${GB}/gta-6/vehicles/guardian` })
  expect(factOf(out[0], "seats")).toMatchObject({ value: 4, source: "atlasgta", corroboratedBy: [{ source: "gtabase-vi" }] })
  expect(factOf(out[0], "topSpeed")?.status).toBe("unknown")
})

test("equivalence only absorbs wording differences", () => {
  expect(equivalentClaim("giver", "Raul", "Raul Bautista")).toBe(true)
  expect(equivalentClaim("giver", "Raul", "Karim")).toBe(false)
  expect(equivalentClaim("rewards", ["$6,000", "Dye Pack Jammer"], ["$6,000", "Unlocks Dye Pack Jammer"])).toBe(true)
  expect(equivalentClaim("rewards", ["$120,000"], ["$150,000 (perfect heist)", "$100,000"])).toBe(false)
  expect(equivalentClaim("cashReward", 120000, 100000)).toBe(false)
})

test("the built snapshot carries the GTABase claims with page citations", async () => {
  const atlas = await Bun.file(new URL("../data/atlas.json", import.meta.url)).json() as AtlasData
  const byId = new Map(atlas.entities.map((e) => [e.id, e]))
  expect(factOf(byId.get("mission:the-cartel-heist"), "cashReward")?.alternatives).toContainEqual(
    expect.objectContaining({ value: 100000, source: "gtabase-vi", note: `${GB}/gta-6/missions/the-cartel-heist` })
  )
  expect(factOf(byId.get("vehicle:andrew-nodes-thrax"), "speedRating")).toMatchObject({ value: 9.2, unit: "/10", source: "gtabase-vi" })
  expect(factOf(byId.get("vehicle:thrax"), "speedRating")).toMatchObject({ value: 8.7, unit: "/10" })
  for (const e of atlas.entities) {
    for (const f of e.facts) {
      for (const claim of [f, ...(f.alternatives ?? [])]) {
        if (claim.source === "gtabase-vi") expect(claim.note).toMatch(/https:\/\/www\.gtabase\.com\//)
      }
    }
  }
})
