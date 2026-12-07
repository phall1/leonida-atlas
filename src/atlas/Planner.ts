import { Effect } from "effect"
import { SqlClient } from "effect/sql"
import type { Entity, EntityType, Fact, Relation } from "../domain/Knowledge.ts"
import type { PlannerCandidate, PlannerGate, PlannerParams, PlannerResult, PlayerState } from "../domain/Planner.ts"
import { AtlasUnavailable } from "../domain/Queries.ts"
import { collectibleLocations } from "./PlannerCollectibles.ts"

const fact = (e: Entity, key: string) => e.facts.find((f) => f.key === key)
const recorded = (f: Fact | undefined) => f?.source && f.status !== "unknown" ? f.value : null
const numeric = (e: Entity, key: string) => {
  const value = recorded(fact(e, key))
  return typeof value === "number" ? value : undefined
}
const group = (e: Entity, name: string) => {
  const groups = recorded(fact(e, "mapGroups"))
  return Array.isArray(groups) && groups.includes(name)
}
const referenceSet = (refs?: readonly string[]) => refs && new Set(refs.map((ref) => ref.trim().toLowerCase()))
function indexState(state: PlayerState = {}) {
  const inventory: Partial<Record<EntityType, ReadonlySet<string> | undefined>> = {
    vehicle: referenceSet(state.ownedVehicles), property: referenceSet(state.ownedProperties),
    mission: referenceSet(state.completedMissions), equipment: referenceSet(state.equipment)
  }
  return { ...state, inventory }
}
type IndexedState = ReturnType<typeof indexState>
const listed = (e: Entity, refs?: ReadonlySet<string>) => refs?.has(e.id) === true || refs?.has(e.name.toLowerCase()) === true
const descending = (key: string) => (a: Entity, b: Entity) =>
  (numeric(b, key) ?? -Infinity) - (numeric(a, key) ?? -Infinity) || a.id.localeCompare(b.id)
const gate = (e: Entity, requirement: string, status: PlannerGate["status"], f?: Fact): PlannerGate => ({
  id: e.id, requirement, status, verification: f?.status ?? "unknown", url: e.url, ...(f?.source ? { source: f.source } : {})
})
const check = (met: boolean | undefined): PlannerGate["status"] => met === undefined ? "unknown" : met ? "met" : "unmet"
const chapterFact = (e: Entity) => fact(e, e.type === "mission" ? "chapter" : "availableFromChapter")
const credible = (f: { source?: string; status: Fact["status"] } | undefined) =>
  !!f?.source && (f.status === "confirmed" || f.status === "community-reported")

function chapterGate(e: Entity, state: PlayerState) {
  const f = chapterFact(e)
  const number = recorded(f)
  if (typeof number !== "number") return gate(e, "Earliest chapter is not sourced.", "unknown")
  if (!credible(f)) return gate(e, `Chapter ${number} is not verified.`, "unknown", f)
  return gate(e, `Chapter ${number} or later`, check(state.chapter === undefined ? undefined : state.chapter >= number), f)
}

const prerequisiteRels = ["requires", "prerequisite", "requires-mission", "requires-equipment", "unlocked-by"]
const prerequisite = (r: Relation) => prerequisiteRels.includes(r.rel)

function dependencyGates(e: Entity, state: IndexedState, linked: ReadonlyMap<string, Entity>, path: readonly string[]): PlannerGate[] {
  return e.relations.filter(prerequisite).flatMap((edge): PlannerGate[] => {
    const dep = linked.get(edge.target)
    const evidence = { id: e.id, url: e.url, requiredId: edge.target, requiredUrl: edge.targetUrl, verification: edge.status, ...(edge.source ? { source: edge.source } : {}) }
    const label = `${e.name} requires ${edge.targetName}`
    if (!dep || !credible(edge)) return [{ ...evidence, requirement: `${label}: unverified prerequisite`, status: "unknown" }]
    if (path.includes(dep.id)) return [{ ...evidence, requirement: `${label}: cyclic prerequisite`, status: "unknown" }]
    const items = state.inventory[dep.type]
    const status = check(items && listed(dep, items))
    const current = { ...evidence, requirement: label, status }
    if (status === "met") return [current]
    return [current, chapterGate(dep, state), ...dependencyGates(dep, state, linked, [...path, dep.id])]
  })
}

function randyEquipment(e: Entity, state: PlayerState): PlannerGate[] {
  const route = e.relations.find((r) => r.rel === "spawns-at" && r.note?.includes("Requires the Key Cloner"))
  if (!route?.source || !credible(route)) return []
  return [{
    requirement: "Key Cloner for the documented Randy job spawn",
    status: check(state.equipment?.some((id) => ["key cloner", "equipment:key-cloner"].includes(id.toLowerCase()))),
    id: route.target, url: route.targetUrl, verification: route.status, source: route.source
  }]
}

function routeRequirements(e: Entity, state: PlayerState): PlannerGate[] {
  const f = chapterFact(e)
  const note = f?.note ?? ""
  if (e.id === "vehicle:furia" && note.includes("moving into the Y Hotel"))
    return [gate(e, "Story move into the Y Hotel is unverified.", "unknown", f)]
  if (e.id === "vehicle:kayak" && note.includes("Ultimate Edition"))
    return [gate(e, "Ultimate Edition entitlement is unverified.", "unknown", f)]
  return e.id === "vehicle:zorrusso" ? randyEquipment(e, state) : []
}

function garageGate(e: Entity, state: PlayerState) {
  const f = chapterFact(e)
  if (e.id !== "vehicle:thrax" || !credible(f) || !/complete the no flusher investigation/i.test(f?.note ?? "")) return
  const done = state.completedMissions?.some((ref) => ["no flusher investigation", "activity:no-flusher-investigation"].includes(ref.trim().toLowerCase()))
  return gate(e, "Complete the No Flusher investigation", check(done), f)
}

// Only collapse a prose prerequisite when the entire claim is accounted for
// by a verified graph edge. "Finish X and the other missions" is not just X.
function singleMissionUnlock(e: Entity) {
  if (e.type !== "mission" && e.type !== "robbery") return false
  const requirement = fact(e, "prerequisites")
  if (!credible(requirement) || !Array.isArray(requirement?.value) || requirement.value.length !== 1) return false
  const claim = requirement.value[0]
  return e.relations.some((r) => r.rel === "requires-mission" && credible(r) && claim === `Finish ${r.targetName}.`)
}

function accessGates(e: Entity, state: IndexedState, linked: ReadonlyMap<string, Entity>): PlannerGate[] {
  if (listed(e, state.inventory[e.type])) return [{ id: e.id, requirement: e.type === "mission" ? "Already completed" : "Already owned", status: "met", verification: "confirmed", source: "player-state", url: e.url }]
  const gates = [chapterGate(e, state)]
  gates.push(...dependencyGates(e, state, linked, [e.id]))
  // This is the documented Andrew Node acquisition path. A tag, the tag set,
  // a spawn or an unrelated mission in Chapter 3 does not complete it.
  const garage = garageGate(e, state)
  if (garage) return [...gates, garage]
  if (singleMissionUnlock(e)) return gates
  if (e.type === "property") {
    const price = numeric(e, "price")
    if (price !== undefined) gates.push(gate(e, `Purchase price: $${price}`, check(state.cash === undefined ? undefined : state.cash >= price), fact(e, "price")))
  }
  gates.push(...routeRequirements(e, state))
  gates.push(gate(e, "The available evidence does not establish all conditions for this activity or acquisition.", "unknown"))
  return gates
}

function mappedPlaces(e: Entity, found: ReadonlySet<string>, distances: ReadonlyMap<string, number>): PlannerCandidate["places"] {
  const locations = e.relations.filter((r) => (r.rel === "spawns-at" || r.rel === "located-at") && !found.has(r.target))
  if (distances.size) locations.sort((a, b) => (distances.get(a.target) ?? Infinity) - (distances.get(b.target) ?? Infinity))
  if (e.id === "vehicle:thrax") locations.sort((a, b) => Number(!!b.note?.includes("No Flusher")) - Number(!!a.note?.includes("No Flusher")))
  return locations.slice(0, 3).map((r) => ({
    id: r.target, name: r.targetName, url: r.targetUrl, status: r.status, ...(r.source ? { source: r.source } : {}),
    ...(distances.has(r.target) ? { straightLineMetres: distances.get(r.target)! } : {})
  }))
}

function verdict(e: Entity, state: IndexedState, gates: readonly PlannerGate[]): PlannerCandidate["availability"] {
  if (e.type === "mission" && listed(e, state.inventory.mission)) return "completed"
  if (gates.some((g) => g.status === "unmet")) return "blocked"
  return gates.every((g) => g.status === "met") ? "available" : "unknown"
}

function candidate(e: Entity, state: IndexedState, keys: readonly string[], places: PlannerCandidate["places"], linked: ReadonlyMap<string, Entity>): PlannerCandidate {
  const gates = accessGates(e, state, linked)
  const routeScope: Record<string, string> = {
    "vehicle:thrax": "Andrew Node garage acquisition only; other spawns are unverified.",
    "vehicle:zorrusso": "Randy job spawn only; other spawns are unverified."
  }
  return {
    id: e.id, name: e.name, url: e.url, gates,
    availability: verdict(e, state, gates),
    scope: listed(e, state.inventory[e.type]) ? "Player-reported ownership or completion"
      : singleMissionUnlock(e) ? "Documented chapter and mission unlock only; equipment and rewards are separate."
      : routeScope[e.id] ?? "Entity",
    context: e.relations.filter((r) => ["named-in-mission", "offered-by"].includes(r.rel)).map((r) => ({
      relation: r.rel, id: r.target, name: r.targetName, url: r.targetUrl, verification: r.status, ...(r.source ? { source: r.source } : {})
    })),
    facts: e.facts.filter((f) => keys.includes(f.key)), places
  }
}

const grossKeys = ["payoutMin", "payoutMax", "availableFromChapter", "prerequisites", "requiredEquipment", "lootEquipment"]
const grossNote = "Gross in-game takes, highest reported maximum first. With a chapter, only records with a sourced chapter at or below it and no known unmet gates are shortlisted. Unknown progress is conditional. Equipment used for loot is not necessarily an entry prerequisite."
const carKeys = ["topSpeed", "speedRating", "accelerationRating", "mapGroups", "storyDependent", "price", "listedStoryPrice", "theftSecurity", "tracker", "availableFromChapter"]
function collectibleProgress(sets: readonly Entity[], found: ReadonlySet<string>, supplied: boolean) {
  const mapped = new Set(sets.flatMap((e) => e.relations.filter((r) => r.rel === "located-at" && r.target.startsWith("place:")).map((r) => r.target)))
  const matched = Array.from(mapped).filter((id) => found.has(id)).length
  return {
    mapped: mapped.size, found: supplied ? matched : null, remaining: supplied ? mapped.size - matched : null,
    note: "Counts distinct Atlas place IDs in the selected sets. Clearing every mapped place does not establish 100% in-game completion."
  }
}
const unknowns = {
  "fastest-car": ["Speed ratings are not measured top speeds. Missing speeds prevent a definitive fastest-car ranking."],
  "money-per-hour": ["No sourced activity cycle times, costs or repeatability establish net money per hour."],
  "chapter-plan": [
    "Cargo capacity is GTABase's published trunk storage value where known (unit not stated) and is unknown for some trucks, so the truck ranking is not definitive. Speed ratings are 0-10 in-game ratings, not measured top speeds.",
    "Gross takes and story rewards do not establish net profit or income per hour.",
    "Vehicle bays measure storage slots, not cargo volume or guaranteed free space."
  ],
  collectibles: ["Mapped places may cover only part of a set; a location is not proof of chapter access."],
  availability: ["Missing access evidence is unknown. Published mission order is not a prerequisite chain."]
}

function planRows(es: readonly Entity[], params: PlannerParams, distances: ReadonlyMap<string, number>, linked: ReadonlyMap<string, Entity>, availabilityTotal: number, state: IndexedState): PlannerResult {
  const sections: Array<PlannerResult["sections"][number]> = []
  const found = new Set(state.collected?.map((id) => `place:${id.replace(/^place:/, "")}`))
  const locations = new Map<string, PlannerCandidate["places"]>()
  const places = (e: Entity) => locations.get(e.id) ?? mappedPlaces(e, found, distances)
  const add = (kind: string, note: string, rows: readonly Entity[], keys: readonly string[], total = rows.length) => {
    sections.push({ kind, note, total, candidates: rows.slice(0, params.limit ?? 3).map((e) => candidate(e, state, keys, places(e), linked)) })
  }
  const ofType = (type: EntityType) => es.filter((e) => e.type === type)
  const usableByChapter = (e: Entity) => {
    if (listed(e, state.inventory[e.type])) return true
    if (state.chapter === undefined) return true
    const chapter = chapterFact(e)
    if (!credible(chapter) || typeof chapter?.value !== "number" || chapter.value > state.chapter) return false
    return !accessGates(e, state, linked).some((g) => g.status === "unmet")
  }
  const vehicles = ofType("vehicle")
  let progress: PlannerResult["collectibleProgress"]
  if (params.goal === "chapter-plan") {
    const hypercars = vehicles.filter((e) => group(e, "Hyper")).sort((a, b) => Number(!!recorded(chapterFact(b))) - Number(!!recorded(chapterFact(a))) || descending("speedRating")(a, b))
    add("hypercar", "Documented chapter gates first, then the highest 0-10 speed rating. Hyper is a map group; ratings are not measured speeds.", hypercars, carKeys)
    const trucks = vehicles.filter((e) => group(e, "Truck")).sort((a, b) => (numeric(b, "cargoCapacity") ?? -Infinity) - (numeric(a, "cargoCapacity") ?? -Infinity) || descending("seats")(a, b))
    add("truck", "Mapped Truck group, highest published cargo capacity first; unknown capacity sorts last. Ties use passenger seats, which are not cargo.", trucks, ["mapGroups", "cargoCapacity", "seats", "price", "listedStoryPrice", "tracker"])
    add("storage", "Known vehicle bay counts, limited to owned or chapter-compatible properties when a chapter is supplied.", ofType("property").filter((e) => numeric(e, "vehicleCapacity") !== undefined && usableByChapter(e)).sort(descending("vehicleCapacity")), ["vehicleCapacity", "price", "unlockRequirement", "availableFromChapter"])
    add("missions", "Missions in this chapter, highest documented cash reward first. Rewards are conditional; story order does not prove access.", ofType("mission").filter((e) => e.chapter === state.chapter).sort(descending("cashReward")), ["chapter", "prerequisites", "rewards", "cashReward", "requiredEquipment", "crew"])
  }
  if (params.goal === "chapter-plan" || params.goal === "money-per-hour") {
    add("gross-takes", grossNote, ofType("robbery").filter((e) => numeric(e, "payoutMin") !== undefined && numeric(e, "payoutMax") !== undefined && usableByChapter(e)).sort(descending("payoutMax")), grossKeys)
  }
  if (params.goal === "fastest-car") {
    const cars = vehicles.filter((e) => recorded(fact(e, "type")) === "car")
    const key = cars.some((e) => numeric(e, "topSpeed") !== undefined) ? "topSpeed" : "speedRating"
    add("cars", key === "speedRating" ? "Top speeds are unknown. Showing sourced speed ratings as a proxy." : "Highest sourced top speeds first.", cars.filter((e) => numeric(e, key) !== undefined).sort(descending(key)), carKeys)
  }
  if (params.goal === "collectibles") {
    const collectibles = ofType("collectible")
    progress = collectibleProgress(collectibles, found, state.collected !== undefined)
    const sets = collectibles.filter((e) => {
      const remaining = mappedPlaces(e, found, distances)
      locations.set(e.id, remaining)
      return remaining.length > 0
    })
    if (state.position) sets.sort((a, b) => (places(a)[0]?.straightLineMetres ?? Infinity) - (places(b)[0]?.straightLineMetres ?? Infinity))
    add("collectibles", "Remaining mapped places. With a position, nearest first by straight-line metres, not road distance.", sets, ["total", "mapped", "access", "reward"])
  }
  if (params.goal === "availability") add("availability", `Page offset ${params.offset ?? 0}. Check each documented gate against supplied state.`, es, ["availableFromChapter", "chapter", "prerequisites", "unlockRequirement"], availabilityTotal)
  return {
    goal: params.goal, sections, unknowns: unknowns[params.goal],
    ...(progress ? { collectibleProgress: progress } : {})
  }
}

export const makePlanner = Effect.fn("makePlanner")(function*() {
  const sql = yield* SqlClient.SqlClient
  const types: Record<PlannerParams["goal"], readonly EntityType[]> = {
    "fastest-car": ["vehicle"], collectibles: ["collectible"], "money-per-hour": ["robbery"],
    "chapter-plan": ["vehicle", "property", "robbery", "mission"], availability: []
  }
  const loadPrerequisites = (entities: readonly Entity[]) => Effect.gen(function*() {
    const linked = new Map(entities.map((e) => [e.id, e]))
    if (!entities.some((e) => e.relations.some(prerequisite))) return linked
    const deps = yield* sql<{ json: string }>`SELECT json FROM entities WHERE id IN
      (SELECT dst FROM entity_links WHERE rel IN ${sql.in(prerequisiteRels)})`
    for (const row of deps) {
      const entity = JSON.parse(row.json) as Entity
      linked.set(entity.id, entity)
    }
    return linked
  })
  return Effect.fn("Atlas.plan")(function*(params: PlannerParams) {
    const scope = types[params.goal]
    const pageInSql = params.goal === "availability" && !params.access
    const target = params.target?.trim()
    const targetFilter = target ? sql`AND (id = ${target} OR lower(name) = ${target.toLowerCase()})` : sql``
    const rows = yield* sql<{ json: string }>`
      SELECT json FROM entities WHERE 1 = 1
      ${scope.length ? sql`AND type IN ${sql.in(scope)}` : sql``}
      ${targetFilter}
      ORDER BY chapter IS NULL, chapter, id
      ${pageInSql ? sql`LIMIT ${params.limit ?? 3} OFFSET ${params.offset ?? 0}` : sql``}
    `
    const selected = rows.map((r) => JSON.parse(r.json) as Entity)
    const { entities, distances } = params.goal === "collectibles"
      ? yield* collectibleLocations(sql, selected, params.state?.position)
      : { entities: selected, distances: new Map<string, number>() }
    const linked = yield* loadPrerequisites(entities)
    const state = indexState(params.state)
    const matching = params.access ? entities.filter((e) => verdict(e, state, accessGates(e, state, linked)) === params.access) : entities
    const counts = pageInSql ? yield* sql<{ n: number }>`SELECT count(*) AS n FROM entities WHERE 1 = 1 ${targetFilter}` : []
    const page = params.goal === "availability" && !pageInSql ? matching.slice(params.offset ?? 0) : matching
    return planRows(page, params, distances, linked, counts[0]?.n ?? matching.length, state)
  }, Effect.mapError((err) => new AtlasUnavailable({ reason: err.message })))
})
