// Regenerates parity.json and search-queries.json from the TypeScript engine.
// Run from the repo root while the TS engine exists: bun crates/atlas-core/tests/fixtures/parity.ts
// `data` pins the sha256 of data/atlas.json and data/roads.json the answers came from.
// Each case stores the sha256 of JSON.stringify({ok}) or JSON.stringify({err}) of the TS answer;
// tests/parity.rs checks the Rust engine serialises to the same bytes.
import { Effect } from "effect"
import { Atlas } from "../../../../src/atlas/Atlas.ts"
import { runAtlas } from "../../../../test/harness.ts"
import { QUERIES } from "../../../../test/search-queries.ts"
const viceBeach = { x: 1400, y: 2800 }
const r: Array<{ op: string; params?: unknown }> = []
const add = (op: string, params?: unknown) => r.push(params === undefined ? { op } : { op, params })
add("overview"); add("catalog"); add("types")
for (const g of QUERIES) { add("search", { q: g.q, limit: g.k ?? 5 }); add("search", { q: g.q }) }
for (const q of ["bank", "gun store", "vice city", "flamingo", "zzzzqx", "pay n spray", "Vice", "beach", "mural", "", "the", "café", "Ammu-Nation\"; DROP TABLE places"]) {
  add("search", { q, limit: 5 }); add("search", { q, limit: 200 }); add("search", { q, near: viceBeach, limit: 10 })
}
add("search", { q: "Vice Beach", category: "landmark-residential", near: { x: 1439.09, y: 1662.26 }, limit: 1 })
add("search", { q: "bank in vice city" })
add("search", { q: "card", layer: "collectibles", limit: 20 })
add("search", { q: "store", category: "gun-stores", limit: 20 })
add("search", { q: "fastest bike", near: { x: -3000, y: 500 }, limit: 30 })
for (const goal of ["I want a fast car", "I need to do a robbery", "lose the cops", "make money", "something fun nearby", "Infernus", "boat", "eat", "fly a helicopter", "hunt", "xyz"]) {
  add("suggest", { goal }); add("suggest", { goal, near: viceBeach, limit: 3 })
}
for (const [x, y, radius, extra] of [[1400, 2800, 300, {}], [1400, 2800, undefined, {}], [-3000, 500, 2000, { layer: "collectibles" }], [0, 0, 5000, { category: "atms" }], [1400, 2800, 1500, { limit: 200 }], [-6500, 3967, 50000, { limit: 5 }]] as const) {
  add("nearby", { x, y, ...(radius === undefined ? {} : { radius }), ...extra })
}
for (const id of ["gtavimap:mural_1010_01", "gtadb:L102", "nope", "gtavimap:native_vehicle_andrew_node_thrax", "gta6help:casual-street-drip-drops"]) add("place", id)
for (const p of [{}, { q: "Buffalo" }, { q: "infernus", limit: 1 }, { q: "Pegassi" }, { q: "helicopter", near: viceBeach }, { vehicleClass: "super", onlySpawnable: true, limit: 5 }, { minSwankness: 4, limit: 20 }, { onlySpawnable: true, minSwankness: 2, limit: 3, near: viceBeach }, { vehicleClass: "boat" }, { q: "zzz" }, { vehicleClass: "%" }]) add("vehicles", p)
for (const p of [{}, { q: "pistol" }, { weaponClass: "Shotguns" }, { q: "pistol", near: viceBeach }, { q: "vom feuer" }]) add("weapons", p)
for (const p of [{}, { q: "deer" }, { q: "alligator", near: viceBeach }, { q: "legendary panther" }, { limit: 50 }, { q: "shark", limit: 3 }]) add("wildlife", p)
for (const p of [{ x: 1400, y: 2800 }, { x: 1400, y: 2800, radius: 5000 }, { x: -6500, y: 3967, radius: 300 }, { x: 25000, y: 25000 }, { x: 0, y: 0, radius: 1200 }, { x: -3000, y: 500, radius: 20000 }]) add("area", p)
for (const q of [undefined, "vice", "beach", "port gellhorn", "zzz"]) add("regions", q)
add("route", { from: viceBeach, to: { x: -6500, y: 3967 } })
add("route", { from: { x: 25000, y: 25000 }, to: viceBeach })
add("route", { from: { x: -3000, y: 500 }, to: { x: 1000, y: -2000 } })
add("route", { from: viceBeach, to: viceBeach })
for (const p of [
  {}, { type: "vehicle", where: "mapGroups=Hyper", sort: "topSpeed" }, { type: "mission", chapter: 2, strictChapter: true, limit: 100 },
  { completedMission: "mission:credit-check", type: "vehicle", where: "mapGroups=Hyper" }, { completedMission: "Credit Check", type: "vehicle" }, { completedMission: "nope" },
  { type: "property", where: "price<=500000", sort: "price", order: "asc", limit: 100 }, { type: "property", has: "price", limit: 100 }, { type: "property", where: "price>500000", limit: 100 },
  { type: "property", where: "price>abc" }, { type: "property", where: "foo" }, { type: "property", where: " " }, { type: "property" }, { type: "property", sort: "vehicleCapacity", limit: 3 },
  { type: "vehicle", where: "mapGroups=Hyper", limit: 5 }, { q: "Emerus" }, { q: "jewelry" }, { q: "truck", type: "vehicle" }, { q: "bank vault heist" }, { q: "zzz qqq" },
  { type: "robbery", sort: "payoutMax", limit: 10 }, { type: "robbery", sort: "payoutMax", fields: "payoutMax,securityLevel" }, { type: "mission", inChapter: 3, sort: "order", order: "asc" },
  { type: "robbery", where: "securityLevel!=high", limit: 50 }, { status: "speculative" }, { type: "vehicle", sort: "make", order: "asc", limit: 50 }, { type: "vehicle", sort: "make", limit: 50, offset: 20 },
  { type: "vehicle", chapter: 3 }, { type: "character", status: "confirmed" }, { q: "a" }, { type: "weapon", sort: "price", order: "asc" }, { q: "thrax", sort: "speedRating" }
]) add("entities", p)
for (const id of ["chapter:3", "https://gta.phall.io/chapters/3", "vehicle:thrax", "vehicle:nope", "place:foo", "robbery:native_big_bank_4e0ef11d", "/vehicles/zorrusso", "collectible:scoop-containers", "region:vice-city", "mission:credit-check", "missing-contract-record"]) add("entity", id)
add("layerFeatures", "collectibles"); add("layerFeatures", "stunts"); add("layerFeatures", "nope")
const plans: Array<unknown> = [
  { goal: "availability", target: "vehicle:thrax", state: { chapter: 2, completedMissions: ["No Flusher investigation"] } },
  { goal: "availability", target: "vehicle:thrax", state: { chapter: 3 } },
  { goal: "availability", target: "vehicle:thrax", state: { chapter: 3, completedMissions: ["collectible:waink-no-flusher-tags"] } },
  { goal: "availability", target: "vehicle:thrax", state: { chapter: 3, completedMissions: ["No Flusher investigation"] } },
  { goal: "chapter-plan", state: { chapter: 3 } }, { goal: "chapter-plan", state: { chapter: 4 } }, { goal: "chapter-plan" },
  { goal: "fastest-car" }, { goal: "money-per-hour" }, { goal: "money-per-hour", state: { chapter: 3, completedMissions: ["mission:credit-check"] }, limit: 20 },
  { goal: "chapter-plan", state: { chapter: 3, completedMissions: ["mission:credit-check"] } },
  { goal: "availability", target: "robbery:native_big_bank_4e0ef11d", state: { chapter: 3, completedMissions: ["mission:credit-check"] } },
  { goal: "collectibles", state: { position: { x: 0, y: 0 } } }, { goal: "collectibles" }, { goal: "collectibles", target: "collectible:waink-no-flusher-tags" },
  { goal: "collectibles", target: "nonesuch", state: { collected: [] } },
  { goal: "availability", target: "vehicle:zorrusso", state: { chapter: 3, equipment: ["Key Cloner"], completedMissions: ["mission:steal-the-zorruso-for-randy"] } },
  { goal: "availability", target: "vehicle:zorrusso", state: { ownedVehicles: ["vehicle:zorrusso"] } },
  { goal: "availability", offset: 0, limit: 1 }, { goal: "availability", offset: 1, limit: 1 }, { goal: "availability", offset: 500, limit: 20 },
  { goal: "availability", state: { chapter: 2, ownedVehicles: ["vehicle:thrax", "vehicle:mule"] }, access: "available", offset: 1, limit: 1 },
  { goal: "chapter-plan", state: { chapter: 2, ownedVehicles: ["vehicle:thrax", "vehicle:mule"] }, access: "available" },
  { goal: "availability", target: "vehicle:thrax", state: { chapter: 2 }, access: "blocked" },
  { goal: "availability", target: "property:mitchell-auto-center", state: { chapter: 2, cash: 100 } },
  { goal: "availability", state: { chapter: 4, completedMissions: ["mission:credit-check"], cash: 1000000 }, access: "unknown", limit: 20, offset: 3 },
  { goal: "availability", target: "Thrax" }
]
for (const p of plans) add("plan", p)
const tours: Array<unknown> = [
  { from: viceBeach, stopIds: ["place:gtavimap:mural_1010_01", "place:gtavimap:mural_1010_02"], foundIds: ["place:gtavimap:mural_1010_01"] },
  { from: viceBeach, stopIds: ["gtavimap:mural_1010_01"] },
  { from: viceBeach, stopIds: ["gtavimap:mural_1010_01", "gtavimap:mural_1010_02", "gtadb:L102"], roundTrip: true },
  { from: viceBeach, stopIds: ["missing"] },
  { from: { x: 25000, y: 25000 }, stopIds: ["gtavimap:mural_1010_01"] },
  { from: viceBeach, stopIds: ["old"], foundIds: ["old"], roundTrip: true }
]
for (const p of tours) add("tour", p)
const call = (a: Atlas["Service"], op: string, p: any): Effect.Effect<unknown, any> => {
  switch (op) {
    case "overview": return a.overview
    case "catalog": return a.catalog
    case "types": return a.types
    case "search": return a.search(p)
    case "suggest": return a.suggest(p)
    case "nearby": return a.nearby(p)
    case "place": return a.place(p)
    case "vehicles": return a.vehicles(p)
    case "weapons": return a.weapons(p)
    case "wildlife": return a.wildlife(p)
    case "area": return a.area(p)
    case "regions": return a.regions(p)
    case "route": return a.route(p)
    case "entities": return a.entities(p)
    case "entity": return a.entity(p)
    case "layerFeatures": return a.layerFeatures(p)
    case "plan": return a.plan(p)
    case "tour": return a.tour(p)
  }
  throw new Error(op)
}
const digest = async (path: string) =>
  new Bun.CryptoHasher("sha256").update(await Bun.file(new URL(path, import.meta.url)).bytes()).digest("hex")
const data = { atlas: await digest("../../../../data/atlas.json"), roads: await digest("../../../../data/roads.json") }
const cases: Array<unknown> = []
for (const req of r) {
  const result = await runAtlas(Atlas.use((a) => call(a, req.op, req.params)).pipe(
    Effect.map((ok) => ({ ok })),
    Effect.catch((e: any) => Effect.succeed({ err: JSON.parse(JSON.stringify(e)) }))
  ))
  const sha256 = new Bun.CryptoHasher("sha256").update(JSON.stringify(result)).digest("hex")
  cases.push({ ...req, sha256 })
}
const json = (value: unknown) => JSON.stringify(value, null, 1) + "\n"
await Bun.write(new URL("./parity.json", import.meta.url), json({ data, cases }))
await Bun.write(new URL("./search-queries.json", import.meta.url), json(QUERIES))
process.exit(0)
