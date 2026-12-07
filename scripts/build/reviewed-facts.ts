import { Schema } from "effect"
import type { Place, Source } from "../../src/domain/Atlas.ts"
import { entityUrl, parseEntityId, placeUrl, TYPES, typeSpec } from "../../src/domain/Catalogue.ts"
import { type Entity, type Fact, type Relation, FactValue } from "../../src/domain/Knowledge.ts"

export const EvidenceFile = Schema.Array(Schema.Struct({
  ids: Schema.NonEmptyArray(Schema.String),
  reference: Schema.String.check(Schema.isPattern(/^https:\/\/(?:www\.powerpyx\.com|www\.gtabase\.com|gta6help\.com)\/[a-z0-9/-]+$/)),
  note: Schema.optionalKey(Schema.String),
  newEntity: Schema.optionalKey(Schema.Struct({ name: Schema.String, summary: Schema.String })),
  facts: Schema.Record(Schema.String, FactValue),
  links: Schema.optionalKey(Schema.Array(Schema.Struct({ rel: Schema.String, target: Schema.String })))
}))
type Evidence = typeof EvidenceFile.Type[number]

const noteFor = (row: Evidence) => row.note ? `${row.note} ${row.reference}` : row.reference

const createEntity = (id: string, row: Evidence): Entity => {
  const parsed = parseEntityId(id)
  const spec = TYPES.find(({ type }) => type === parsed?.type)
  if (!parsed || !spec || row.ids.length !== 1 || !row.newEntity) throw new Error(`Reviewed evidence targets missing entity ${id}`)
  return {
    id,
    type: spec.type,
    ...row.newEntity,
    url: entityUrl(spec.type, parsed.key),
    facts: spec.attributes.map(({ key, label, unit }) => ({ key, label, ...(unit ? { unit } : {}), value: null, status: "unknown" })),
    relations: [],
    verification: "unknown",
    sources: [],
    gameVersion: "unknown",
    updatedAt: "",
    chapter: null
  }
}

/** Says whether two differently written values for one fact make the same claim. */
export type Equivalence = (key: string, existing: FactValue, incoming: FactValue) => boolean
const exactOnly: Equivalence = () => false

const applyFact = (fact: Fact, row: Evidence, source: string, equivalent: Equivalence): Fact => {
  const value = row.facts[fact.key]
  if (value === undefined) return fact
  if (value === null || value === "" || (Array.isArray(value) && !value.length)) throw new Error(`Empty reviewed fact ${row.ids.join(",")}.${fact.key}`)
  const claim = { value, status: "community-reported" as const, source, note: noteFor(row) }
  if (fact.status === "unknown") return { ...fact, ...claim }
  if (JSON.stringify(fact.value) === JSON.stringify(value) || equivalent(fact.key, fact.value, value)) {
    const support = fact.corroboratedBy ?? []
    if (fact.source === source || support.some((claim) => claim.source === source)) return fact
    return { ...fact, corroboratedBy: [...support, { source, note: claim.note }] }
  }
  const alternatives = fact.alternatives ?? []
  if (alternatives.some((other) => JSON.stringify(other) === JSON.stringify(claim))) return fact
  return { ...fact, alternatives: [...alternatives, claim] }
}

const addLink = (entity: Entity, target: Pick<Entity, "id" | "name" | "url">, rel: string, source: string, note: string): Entity => {
  if (entity.relations.some((link) => link.rel === rel && link.target === target.id)) return entity
  const link: Relation = { rel, target: target.id, targetName: target.name, targetUrl: target.url, status: "community-reported", source, note }
  return { ...entity, relations: [...entity.relations, link], sources: [...new Set([...entity.sources, source])].sort() }
}

const applyRow = (entity: Entity, row: Evidence, source: Source, equivalent: Equivalence): Entity => {
  const spec = typeSpec(entity.type)
  for (const key of Object.keys(row.facts)) {
    if (!spec.attributes.some((attribute) => attribute.key === key)) throw new Error(`Unknown fact key ${entity.id}.${key}`)
  }
  const facts = entity.facts.map((fact) => applyFact(fact, row, source.id, equivalent))
  const chapterValue = facts.find(({ key }) => key === (entity.type === "mission" ? "chapter" : "availableFromChapter"))?.value
  const chapter = typeof chapterValue === "number" ? chapterValue : entity.chapter
  return {
    ...entity,
    facts,
    chapter,
    verification: entity.verification === "confirmed" ? "confirmed" : "community-reported",
    sources: [...new Set([...entity.sources, source.id])].sort(),
    updatedAt: [entity.updatedAt, source.retrievedAt].sort().at(-1)!
  }
}

const linkChapter = (entities: Map<string, Entity>, id: string, row: Evidence, source: string) => {
  const entity = entities.get(id)!
  const chapterKey = entity.type === "mission" ? "chapter" : "availableFromChapter"
  // Link the selected value only, never a disputed alternative.
  if (entity.chapter === null || row.facts[chapterKey] !== entity.chapter) return
  const chapter = entities.get(`chapter:${entity.chapter}`)
  if (!chapter) throw new Error(`Unknown chapter ${entity.chapter} for reviewed record ${id}`)
  const isMission = entity.type === "mission"
  entities.set(id, addLink(entity, chapter, isMission ? "part-of" : "available-from", source, noteFor(row)))
  entities.set(chapter.id, addLink(chapter, entity, isMission ? "includes" : "unlocks", source, noteFor(row)))
}

/** Enrich only specifically reviewed record IDs; never infer eligibility from a map category. */
export const applyReviewedFacts = (
  knowledge: ReadonlyArray<Entity>,
  evidence: typeof EvidenceFile.Type,
  source: Source,
  places: ReadonlyMap<string, Place>,
  equivalent: Equivalence = exactOnly
): ReadonlyArray<Entity> => {
  const entities = new Map(knowledge.map((entity) => [entity.id, entity]))
  const expectedOrigin = new URL(source.url).origin
  for (const row of evidence) {
    if (new URL(row.reference).origin !== expectedOrigin) throw new Error(`Invalid citation for ${source.id}: ${row.reference}`)
    for (const id of row.ids) entities.set(id, applyRow(entities.get(id) ?? createEntity(id, row), row, source, equivalent))
  }
  for (const row of evidence) {
    for (const id of row.ids) {
      linkChapter(entities, id, row, source.id)
      for (const link of row.links ?? []) {
        const place = link.target.startsWith("place:") ? places.get(link.target.slice("place:".length)) : undefined
        const target = place ? { id: link.target, name: place.name, url: placeUrl(place.id) } : entities.get(link.target)
        if (!target) throw new Error(`Reviewed relation from ${id} targets missing entity ${link.target}`)
        entities.set(id, addLink(entities.get(id)!, target, link.rel, source.id, noteFor(row)))
      }
    }
  }
  return [...entities.values()].sort((a, b) => a.id.localeCompare(b.id))
}
