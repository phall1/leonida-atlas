import { expect, test } from "bun:test"
import type { AtlasData } from "../src/domain/Atlas.ts"
import { typeSpec } from "../src/domain/Catalogue.ts"

const atlas = await Bun.file(new URL("../data/atlas.json", import.meta.url)).json() as AtlasData
const entities = new Map(atlas.entities.map((entity) => [entity.id, entity]))
const fact = (id: string, key: string) => entities.get(id)?.facts.find((entry) => entry.key === key)

test("every record exposes each catalogue field once, with values and licensed source ids for known facts", () => {
  expect(entities.size).toBe(atlas.entities.length)
  const sources = new Set(atlas.sources.filter((source) => source.license.trim()).map((source) => source.id))
  const errors: Array<string> = []
  for (const entity of atlas.entities) {
    const expected = typeSpec(entity.type).attributes.map(({ key }) => key)
    if (entity.facts.map(({ key }) => key).join() !== expected.join()) errors.push(`${entity.id}: catalogue fields`)
    for (const entry of entity.facts) {
      const claims = [entry, ...(entry.alternatives ?? [])]
      for (const claim of claims) {
        const valid = claim.status === "unknown"
          ? claim.value === null && claim.source === undefined && claims.length === 1
          : claim.value !== null && claim.source && sources.has(claim.source) && entity.sources.includes(claim.source)
        if (!valid) errors.push(`${entity.id}.${entry.key}: invalid value or source`)
      }
    }
  }
  expect(errors).toEqual([])
})

test("published weapon ratings and magazine size do not fill the raw damage field", () => {
  expect(fact("weapon:girardi-es9", "damageRating")).toMatchObject({ value: 4.2, unit: "/10", source: "atlasgta" })
  expect(fact("weapon:girardi-es9", "magazineSize")).toMatchObject({ value: 15, unit: "rounds", source: "atlasgta" })
  expect(fact("weapon:girardi-es9", "damage")).toMatchObject({ value: null, status: "unknown" })
  expect(fact("vehicle:astron", "offRoadHandlingRating")).toMatchObject({ value: 4.5, unit: "/10", source: "atlasgta" })
  expect(fact("vehicle:astron", "topSpeed")).toMatchObject({ value: null, status: "unknown" })
})

test("mapped spawns have provenance and manufacturer disagreements retain both claims", () => {
  expect(fact("vehicle:thrax", "howToObtain")).toMatchObject({ source: "gtavimap", value: ["Mapped spawn locations: see spawns-at relations."] })
  expect(fact("vehicle:rentalbus", "make")).toMatchObject({
    value: "Declasse",
    source: "durtyfree-vi",
    alternatives: [{ value: "Brute", source: "atlasgta", status: "community-reported" }]
  })
})

test("free-roam vaults start in Chapter 4 while Chapter 3 has a separate story heist", () => {
  const vaults = atlas.entities.filter((entity) => entity.type === "robbery" && entity.facts.some((f) => f.key === "vaults" && f.value === 1))
  const mission = "mission:thats-where-the-money-is"
  expect(vaults).toHaveLength(8)
  expect(vaults.every((entry) => entry.chapter === 4 && entry.relations.some((r) => r.rel === "requires-mission" && r.target === mission))).toBe(true)
  expect(entities.get("mission:the-cartel-heist")?.chapter).toBe(3)
  expect(fact("mission:the-cartel-heist", "cashReward")).toMatchObject({ value: 120000, source: "powerpyx-vi" })
  expect(fact("robbery:native_shop_region_f881c000_2419885052", "payoutMax")).toMatchObject({
    value: 205000,
    source: "gtavimap",
    corroboratedBy: [{ source: "powerpyx-vi" }]
  })
})

test("garage and equipment gates point to named prerequisite missions", () => {
  expect(entities.get("property:mitchell-auto-center")?.chapter).toBe(2)
  expect(entities.get("property:mitchell-auto-center")?.relations).toContainEqual(expect.objectContaining({
    rel: "requires-mission", target: "mission:daily-driver"
  }))
  expect(entities.get("equipment:dye-pack-jammer")?.relations).toContainEqual(expect.objectContaining({
    rel: "requires-mission", target: "mission:credit-check"
  }))
  expect(entities.get("chapter:2")?.relations).toContainEqual(expect.objectContaining({
    rel: "unlocks", target: "property:mitchell-auto-center"
  }))
})
