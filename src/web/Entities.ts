/**
 * Reading the knowledge layer for the UI: which entities describe a place,
 * which facts are worth a line on a card, and how each status looks.
 */
import type { Entity, EntityDetail, Fact, Verification } from "../domain/Knowledge.ts"
import type { PlaceDetail } from "../domain/Queries.ts"

const slug = (s: string) =>
  s.normalize("NFKD").replace(/[̀-ͯ]/g, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "")

const PROPERTY_CATEGORIES = new Set(["purchasable-garages", "garages", "landmark-safehouses"])

/**
 * The entity ids that may describe this place, most specific first: the
 * robbery target at it, the property, the vehicle that spawns there, the
 * species, the business or collectible set it belongs to. Ids that do not
 * exist come back as 404s and are ignored.
 */
export const entityIdsFor = (detail: PlaceDetail): ReadonlyArray<string> => {
  const p = detail.hit.place
  const ids: Array<string> = []
  if (p.id.startsWith("gtavimap:") && (detail.hit.layer === "crime" || detail.hit.layer === "robberies")) {
    ids.push(`robbery:${p.id.slice("gtavimap:".length)}`)
  }
  if (PROPERTY_CATEGORIES.has(p.category)) ids.push(`property:${slug(p.name)}`)
  if (detail.vehicle) ids.push(`vehicle:${detail.vehicle.id}`)
  const species = p.attributes["speciesId"]
  if (typeof species === "string") ids.push(`species:${species}`)
  if (detail.category.collectible) ids.push(`collectible:${p.category}`)
  else if (detail.hit.layer === "crime") ids.push(`business:${p.category}`)
  return ids
}

/** Facts that answer "how do I get it / what's in it", in card order; bookkeeping keys are left out. */
const HIDDEN = new Set(["mapped", "targetKind", "sites", "kind", "type", "availableFromChapter", "chapter", "habitats", "storyDependent", "order"])

export const shownFacts = (entity: Entity): ReadonlyArray<Fact> =>
  entity.facts.filter((f) => f.value !== null && !HIDDEN.has(f.key) && !(Array.isArray(f.value) && f.value.length === 0))

/** The story chapter it opens up in, and how that is known. */
export const chapterOf = (entity: Entity): { readonly chapter: number | null; readonly status: Verification } => {
  const fact = entity.facts.find((f) => f.key === "availableFromChapter" || f.key === "chapter")
  if (fact && typeof fact.value === "number") return { chapter: fact.value, status: fact.status }
  if (entity.chapter !== null) return { chapter: entity.chapter, status: fact?.status ?? "estimated" }
  return { chapter: null, status: "unknown" }
}

const money = (n: number) => `$${n.toLocaleString("en-US")}`

export const factValue = (fact: Fact): string => {
  const v = fact.value
  if (v === null) return "?"
  if (typeof v === "boolean") return v ? "Yes" : "No"
  if (Array.isArray(v)) return v.join(", ")
  if (typeof v === "number") {
    if (fact.unit === "$") return money(v)
    if (!fact.unit) return v.toLocaleString("en-US")
    return `${v.toLocaleString("en-US")}${fact.unit.startsWith("/") ? "" : " "}${fact.unit}`
  }
  return String(v)
}

/** Payout ranges read better as one line. */
export const mergedFacts = (entity: Entity): ReadonlyArray<{ readonly key: string; readonly label: string; readonly value: string; readonly status: Verification; readonly source?: string | undefined }> => {
  const facts = shownFacts(entity)
  const min = facts.find((f) => f.key === "payoutMin")
  const max = facts.find((f) => f.key === "payoutMax")
  const rest = facts.filter((f) => f.key !== "payoutMin" && f.key !== "payoutMax")
  const out = rest.map((f) => ({ key: f.key, label: f.label, value: factValue(f), status: f.status, source: f.source }))
  if (min && max && typeof min.value === "number" && typeof max.value === "number") {
    out.unshift({ key: "payout", label: "Take", value: min.value === max.value ? money(max.value) : `${money(min.value)}–${money(max.value)}`, status: max.status, source: max.source })
  } else if (max) out.unshift({ key: max.key, label: max.label, value: factValue(max), status: max.status, source: max.source })
  return out
}

/** Status colours, as theme tokens (DESIGN.md, "Category colour"): one dot per fact, named for screen readers. */
export const STATUS_COLOR: Record<Verification, string> = {
  confirmed: "var(--tone-sage)",
  "community-reported": "var(--tone-brass)",
  estimated: "var(--tone-slate)",
  speculative: "var(--tone-dusk)",
  unknown: "var(--unknown)"
}

export const STATUS_NAME: Record<Verification, string> = {
  confirmed: "Confirmed from game files",
  "community-reported": "Community reported",
  estimated: "Estimated",
  speculative: "Unconfirmed",
  unknown: "Unknown"
}

export const TYPE_NAME: Record<string, string> = {
  vehicle: "Vehicle",
  weapon: "Weapon",
  species: "Wildlife",
  character: "Character",
  robbery: "Robbery",
  property: "Property",
  business: "Operation",
  collectible: "Collectible set",
  chapter: "Chapter",
  mission: "Mission",
  equipment: "Equipment",
  mechanic: "Mechanic",
  reward: "Valuable",
  region: "Region",
  place: "Place"
}

/** Places an entity points at on the map (spawns, sites, habitats), as `{ id, name, area }` with the bare place id. */
export const placesOf = (detail: EntityDetail) =>
  detail.related
    .filter((r) => r.type === "place" && r.position)
    .map((r) => ({ id: r.id.replace(/^place:/, ""), name: r.name, area: r.area?.[0] ?? null, x: r.position!.x, y: r.position!.y }))

/** Other entities it is linked to, either way round, without duplicates or places. */
export const linkedEntities = (detail: EntityDetail) => {
  const seen = new Set<string>([detail.entity.id])
  const out: Array<{ readonly id: string; readonly name: string; readonly type: string; readonly rel: string }> = []
  for (const r of detail.related) {
    if (r.type === "place" || seen.has(r.id)) continue
    seen.add(r.id)
    const rel = detail.entity.relations.find((x) => x.target === r.id)?.rel ?? ""
    out.push({ id: r.id, name: r.name, type: r.type, rel })
  }
  for (const { rel, from } of detail.referencedBy) {
    if (from.type === "place" || seen.has(from.id)) continue
    seen.add(from.id)
    out.push({ id: from.id, name: from.name, type: from.type, rel })
  }
  return out
}
