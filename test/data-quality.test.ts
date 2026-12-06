import { expect, test } from "bun:test"
import type { AtlasData } from "../src/domain/Atlas.ts"
import { typeSpec } from "../src/domain/Catalogue.ts"
import { parseGangCompletion, parseModelLabels } from "../scripts/build/hash-database.ts"
import { coverageMarkdown } from "../scripts/coverage.ts"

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
      for (const support of entry.corroboratedBy ?? []) {
        if (entry.status === "unknown" || support.source === entry.source || !sources.has(support.source) || !entity.sources.includes(support.source)) {
          errors.push(`${entity.id}.${entry.key}: invalid corroboration`)
        }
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
  expect(fact("weapon:assassin-nipper-38", "damageRating")).toMatchObject({ value: 2.8, source: "atlasgta" })
  expect(fact("weapon:adb-pd-90", "magazineSize")).toMatchObject({ value: 30, source: "atlasgta" })
  // 1922 and 1992 are different labels in the two catalogues. Don't fuzzy-join them.
  expect(fact("weapon:duke-1922", "damageRating")).toMatchObject({ value: null, status: "unknown" })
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
  expect(vaults.every((entry) => entry.facts.some((f) => f.key === "availableFromChapter" && f.alternatives?.some((claim) => claim.value === 5)))).toBe(true)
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

test("NotHGM facts use exact hashes, reject duplicate hashes, and distinguish false from missing", () => {
  expect(fact("vehicle:thrax", "displayName")).toMatchObject({ value: "Thrax", source: "nothgm", status: "confirmed" })
  expect(fact("vehicle:thrax", "displayMake")).toMatchObject({ value: "Truffade", source: "nothgm", status: "confirmed" })
  expect(fact("robbery:native_criminal_compound_7fc09fac", "countsForCompletion")).toMatchObject({ value: true, source: "nothgm" })
  const header = "model_hash\tmodel\tdisplay_name\tmake"
  const row = "12345678\ttest\tTest\tExample"
  expect(() => parseModelLabels([header, row, row].join("\n"))).toThrow(/duplicate/)
  const gangHeader = "owner_hash\towner\tgang\tkind\tmap_name\tcounts_for_100\twhy_not\thint"
  expect(parseGangCompletion(`${gangHeader}\n12345678\towner\tcrew\tcompound\tExample\tno\t\t`).get("12345678")?.counts).toBe(false)
})

test("pressure-tested fields separate ratings, money scopes and disputed mission chapters", () => {
  expect(fact("vehicle:thrax", "speedRating")).toMatchObject({ value: 8.7, source: "gtabase-vi" })
  expect(fact("vehicle:thrax", "topSpeed")).toMatchObject({ value: null, status: "unknown" })
  expect(fact("vehicle:thrax", "registerCost")).toMatchObject({ value: null, status: "unknown" })
  expect(fact("vehicle:andrew-nodes-thrax", "registerCost")).toMatchObject({ value: 70000, source: "gta6help-guides" })
  expect(entities.get("vehicle:andrew-nodes-thrax")?.relations).toContainEqual(expect.objectContaining({
    rel: "spawns-at", target: "place:gtavimap:native_vehicle_andrew_node_thrax"
  }))
  expect(fact("vehicle:thrax", "price")).toMatchObject({ value: null, status: "unknown" })
  expect(fact("property:mitchell-auto-center", "basePrice")).toMatchObject({ value: 5000, source: "gtabase-vi" })
  expect(fact("mission:mansion-thrax", "chapter")).toMatchObject({
    value: 4, source: "powerpyx-vi", alternatives: [{ value: 3, source: "gtabase-vi" }]
  })
  expect(entities.get("chapter:3")?.relations.some((link) => link.target === "mission:mansion-thrax")).toBe(false)
})

test("vehicle fence chains preserve mission gates and mapped contacts", () => {
  expect(entities.get("business:randy-vehicle-fence")?.relations).toEqual(expect.arrayContaining([
    expect.objectContaining({ rel: "requires-mission", target: "mission:steal-the-zorruso-for-randy" }),
    expect.objectContaining({ rel: "located-at", target: "place:gtavimap:native_activity_location_253458f6" })
  ]))
  expect(entities.get("mission:mansion-thrax")?.relations).toEqual(expect.arrayContaining([
    expect.objectContaining({ rel: "requires-mission", target: "mission:randys-wish-list" }),
    expect.objectContaining({ rel: "requires-mission", target: "mission:dale-mamba" })
  ]))
})

test("the published coverage dashboard matches the checked-in snapshot", async () => {
  expect(await Bun.file(new URL("../docs/data-coverage.md", import.meta.url)).text()).toBe(coverageMarkdown(atlas))
})
