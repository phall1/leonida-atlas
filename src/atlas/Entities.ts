/**
 * Queries over the knowledge layer: filter, sort and page entities, resolve
 * an entity with everything it points at (and everything that points at it),
 * and describe each type's attributes with how many records know them.
 */
import { Effect } from "effect"
import { SqlClient, SqlError } from "effect/sql"
import type { Category, Place, Source } from "../domain/Atlas.ts"
import { parseEntityId, placeUrl, SITE, STATUS_MEANINGS, TYPES, typeByPath } from "../domain/Catalogue.ts"
import {
  AtlasUnavailable
} from "../domain/Queries.ts"
import {
  type Coverage,
  type Entity,
  type EntityDetail,
  EntityNotFound,
  type EntityPage,
  type EntityQuery,
  type EntityType,
  type Fact,
  type RelatedEntity,
  type TypesResult
} from "../domain/Knowledge.ts"
import { queryTokens, stem } from "./Text.ts"

const unavailable = (error: SqlError.SqlError) => new AtlasUnavailable({ reason: error.message })

const compare = (a: Fact["value"], b: Fact["value"]) =>
  typeof a === "number" && typeof b === "number" ? a - b : String(a).localeCompare(String(b))

const factOf = (entity: Entity, key: string) => entity.facts.find((f) => f.key === key)
const isKnown = (f: Fact | undefined) => f !== undefined && f.status !== "unknown" && f.value !== null

const matchesWhere = (entity: Entity, where: { readonly key: string; readonly value: string }) => {
  const fact = factOf(entity, where.key)
  if (!isKnown(fact)) return false
  const want = where.value.toLowerCase()
  const value = fact!.value
  return Array.isArray(value) ? value.some((v) => v.toLowerCase() === want) : String(value).toLowerCase() === want
}

export const summarise = (e: Entity): RelatedEntity => ({
  id: e.id,
  type: e.type,
  name: e.name,
  url: e.url,
  summary: e.summary,
  verification: e.verification,
  ...(e.position ? { position: e.position } : {}),
  ...(e.area ? { area: e.area } : {})
})

export interface EntityLookup {
  readonly sources: ReadonlyArray<Source>
  readonly categoryById: ReadonlyMap<string, Category>
}

export const makeEntityOps = Effect.fn("makeEntityOps")(function*(lookup: Effect.Effect<EntityLookup, AtlasUnavailable>) {
  const sql = yield* SqlClient.SqlClient
  const parse = (rows: ReadonlyArray<{ json: string }>) => rows.map((r) => JSON.parse(r.json) as Entity)

  const loadByIds = (ids: ReadonlyArray<string>) =>
    ids.length === 0 ? Effect.succeed([] as Array<Entity>) : sql<{ json: string }>`SELECT json FROM entities WHERE id IN ${sql.in(ids)}`.pipe(Effect.map(parse))

  // Type statistics read every entity, so they are computed once per isolate and refreshed with the data.
  const types = yield* Effect.cachedWithTTL(
    Effect.gen(function*() {
      const rows = yield* sql<{ type: string; json: string }>`SELECT type, json FROM entities`
      const byType = new Map<string, Array<Entity>>()
      for (const row of rows) byType.set(row.type, [...(byType.get(row.type) ?? []), JSON.parse(row.json) as Entity])
      return {
        types: TYPES.map((spec) => {
          const list = byType.get(spec.type) ?? []
          return {
            type: spec.type,
            name: spec.plural,
            description: spec.description,
            count: list.length,
            url: `${SITE}/${spec.path}`,
            attributes: spec.attributes.map((attr) => {
              const known = list.filter((e) => isKnown(factOf(e, attr.key))).length
              return { key: attr.key, label: attr.label, ...(attr.unit ? { unit: attr.unit } : {}), description: attr.description, known, unknown: list.length - known }
            }),
            relations: spec.relations,
            ...(spec.gap ? { gap: spec.gap } : {})
          }
        }),
        statuses: STATUS_MEANINGS.map((s) => ({ status: s.status, meaning: s.meaning }))
      } satisfies TypesResult
    }).pipe(Effect.mapError(unavailable)),
    "5 minutes"
  )

  const missionChapter = (ref: string) =>
    Effect.gen(function*() {
      const id = ref.startsWith("mission:") ? ref : undefined
      const rows = id
        ? yield* sql<{ chapter: number | null }>`SELECT chapter FROM entities WHERE id = ${id}`
        : yield* sql<{ chapter: number | null }>`SELECT chapter FROM entities WHERE type = 'mission' AND lower(name) = ${ref.toLowerCase()}`
      return rows[0]?.chapter ?? undefined
    })

  const query = Effect.fn("Atlas.entities")(function*(params: EntityQuery) {
    const tokens = params.q ? queryTokens(params.q).map(stem).filter((t) => t.length > 1) : []
    const missionCh = params.completedMission ? yield* missionChapter(params.completedMission) : undefined
    const chapter = missionCh ?? params.chapter
    const select = (combine: "and" | "or") => sql<{ json: string; search: string }>`
      SELECT json, search FROM entities WHERE 1 = 1
      ${params.type ? sql`AND type = ${params.type}` : sql``}
      ${chapter !== undefined ? (params.strictChapter ? sql`AND chapter IS NOT NULL AND chapter <= ${chapter}` : sql`AND (chapter IS NULL OR chapter <= ${chapter})`) : sql``}
      ${params.inChapter !== undefined ? sql`AND chapter = ${params.inChapter}` : sql``}
      ${tokens.length > 0 ? sql`AND ${sql[combine](tokens.map((t) => sql`search LIKE ${`%${t}%`}`))}` : sql``}
      ORDER BY type, name`
    // Every word first; if nothing has them all, any word, best matches first.
    let rows = yield* select("and")
    if (rows.length === 0 && tokens.length > 1) {
      const hits = (search: string) => tokens.filter((t) => search.includes(t)).length
      rows = [...(yield* select("or"))].sort((a, b) => hits(b.search) - hits(a.search))
    }
    const where = params.where?.includes("=") ? { key: params.where.slice(0, params.where.indexOf("=")).trim(), value: params.where.slice(params.where.indexOf("=") + 1).trim() } : undefined
    let list = parse(rows)
    if (params.status) list = list.filter((e) => e.facts.some((f) => f.status === params.status) || e.relations.some((r) => r.status === params.status))
    if (params.has) list = list.filter((e) => isKnown(factOf(e, params.has!)))
    if (where) list = list.filter((e) => matchesWhere(e, where))
    if (tokens.length > 0 && !params.sort) {
      // Name matches before matches deeper in the record (stable, so OR ranking survives).
      const inName = (e: Entity) => tokens.some((t) => e.name.toLowerCase().includes(t)) ? 0 : 1
      list = [...list].sort((a, b) => inName(a) - inName(b))
    }
    const coverageKeys = [...new Set([params.sort, params.has, where?.key, chapter !== undefined ? "availableFromChapter" : undefined].filter((k): k is string => !!k))]
    const coverage: Array<Coverage> = coverageKeys.map((key) => {
      const known = key === "availableFromChapter" ? list.filter((e) => e.chapter !== null).length : list.filter((e) => isKnown(factOf(e, key))).length
      const unknown = list.length - known
      return {
        key,
        known,
        unknown,
        note: known === 0
          ? `No matching record has a source for "${key}". Ranking or filtering on it cannot answer the question; say it is unknown.`
          : unknown > 0
            ? `${unknown} of ${list.length} matching records have no source for "${key}"; they are ${key === params.sort ? "sorted last" : "kept and flagged"}, not treated as zero.`
            : `Every matching record has "${key}".`
      }
    })
    if (params.completedMission) {
      coverage.push({
        key: "completedMission",
        known: missionCh === undefined ? 0 : 1,
        unknown: missionCh === undefined ? 1 : 0,
        note: missionCh === undefined
          ? `No mission matches "${params.completedMission}", so no chapter filter was applied. List missions with type=mission.`
          : `"${params.completedMission}" is in Chapter ${missionCh}: results are limited to what is available by Chapter ${missionCh}.`
      })
    }
    if (params.sort) {
      const dir = params.order === "asc" ? 1 : -1
      list = [...list].sort((a, b) => {
        const fa = factOf(a, params.sort!)
        const fb = factOf(b, params.sort!)
        if (!isKnown(fa) || !isKnown(fb)) return Number(!isKnown(fa)) - Number(!isKnown(fb))
        return dir * compare(fa!.value, fb!.value)
      })
    }
    const offset = params.offset ?? 0
    const limit = params.limit ?? 20
    const keep = params.fields ? new Set(params.fields.split(",").map((f) => f.trim()).filter(Boolean)) : undefined
    const slim = (e: Entity): Entity => keep ? { ...e, facts: e.facts.filter((f) => keep.has(f.key)), relations: [] } : e
    const items = list.slice(offset, offset + limit).map(slim)
    return {
      total: list.length,
      offset,
      limit,
      ...(offset + limit < list.length ? { nextOffset: offset + limit } : {}),
      coverage,
      items
    } satisfies EntityPage
  }, Effect.mapError((e) => (SqlError.isSqlError(e) ? unavailable(e) : e)))

  const resolve = (l: EntityLookup, targets: ReadonlyArray<string>) =>
    Effect.gen(function*() {
      const entityIds = targets.filter((t) => !t.startsWith("place:") && !t.startsWith("category:"))
      const placeIds = targets.filter((t) => t.startsWith("place:")).map((t) => t.slice(6))
      const entities = yield* loadByIds(entityIds)
      const places = placeIds.length === 0 ? [] : (yield* sql<{ json: string }>`SELECT json FROM places WHERE id IN ${sql.in(placeIds)}`).map((r) => JSON.parse(r.json) as Place)
      const categories = targets.filter((t) => t.startsWith("category:")).flatMap((t) => {
        const c = l.categoryById.get(t.slice(9))
        return c ? [{ id: t, type: "category", name: c.name, url: `${SITE}/categories/${c.id}`, summary: c.description, verification: "confirmed" as const }] : []
      })
      return [
        ...entities.map(summarise),
        ...places.map((p): RelatedEntity => ({
          id: `place:${p.id}`,
          type: "place",
          name: p.name,
          url: placeUrl(p.id),
          summary: `${l.categoryById.get(p.category)?.name ?? p.category} in ${p.area.join(", ") || "Leonida"}.${p.description ? ` ${p.description}` : ""}`,
          verification: p.confidence === "game-files" ? "confirmed" : p.confidence === "community" ? "community-reported" : "estimated",
          position: p.position,
          area: p.area
        })),
        ...categories
      ]
    })

  /** Accepts `vehicle:thrax`, or a canonical URL such as https://gta.phall.io/vehicles/thrax. */
  const normaliseId = (raw: string) => {
    const path = raw.replace(/^https?:\/\/[^/]+\//, "").replace(/^\//, "")
    const [segment, ...rest] = path.split("/")
    const spec = segment ? typeByPath(segment) : undefined
    return spec && rest.length > 0 ? `${spec.type}:${decodeURIComponent(rest.join("/"))}` : raw
  }

  const detail = Effect.fn("Atlas.entity")(function*(rawId: string) {
    const l = yield* lookup
    const id = normaliseId(rawId)
    const rows = yield* sql<{ json: string }>`SELECT json FROM entities WHERE id = ${id}`.pipe(Effect.mapError(unavailable))
    const found = rows[0]
    if (!found) {
      const parsed = parseEntityId(id)
      return yield* new EntityNotFound({
        id,
        hint: parsed?.type === "place"
          ? `Places are served at /api/places/${parsed.key}.`
          : `Ids look like 'vehicle:thrax' or 'robbery:native_big_bank_4e0ef11d'. Search with /api/entities?q=... ; types: ${TYPES.map((t) => t.type).join(", ")}.`
      })
    }
    const entity = JSON.parse(found.json) as Entity
    const related = yield* resolve(l, [...new Set(entity.relations.map((r) => r.target))]).pipe(Effect.mapError(unavailable))
    const backlinks = yield* sql<{ src: string; rel: string }>`SELECT src, rel FROM entity_links WHERE dst = ${id} LIMIT 200`.pipe(Effect.mapError(unavailable))
    const sources = yield* loadByIds([...new Set(backlinks.map((b) => b.src))]).pipe(Effect.mapError(unavailable))
    const byId = new Map(sources.map((e) => [e.id, summarise(e)]))
    return {
      entity,
      related,
      referencedBy: backlinks.flatMap((b) => {
        const from = byId.get(b.src)
        return from ? [{ rel: b.rel, from }] : []
      }),
      unknown: entity.facts.filter((f) => f.status === "unknown").map((f) => f.key),
      citations: l.sources.filter((s) => entity.sources.includes(s.id)).map((s) => ({ id: s.id, name: s.name, url: s.url, license: s.license, retrievedAt: s.retrievedAt }))
    } satisfies EntityDetail
  })

  /** Every entity id and type, for sitemaps and index pages. */
  const index = (type?: EntityType) =>
    (type
      ? sql<{ id: string; name: string; type: string }>`SELECT id, name, type FROM entities WHERE type = ${type} ORDER BY name`
      : sql<{ id: string; name: string; type: string }>`SELECT id, name, type FROM entities ORDER BY type, name`
    ).pipe(Effect.mapError(unavailable))

  return { types, query, detail, index }
})
