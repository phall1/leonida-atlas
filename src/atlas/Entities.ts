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

const isKnown = (f: Fact | undefined) => f !== undefined && f.status !== "unknown" && f.value !== null

export type WhereOp = "=" | "!=" | ">" | ">=" | "<" | "<="
export interface Where {
  readonly key: string
  readonly op: WhereOp
  readonly value: string
}

const WHERE = /^\s*([A-Za-z][\w.]*)\s*(>=|<=|!=|=|>|<)\s*(.+?)\s*$/
const RANGE_OPS: ReadonlySet<WhereOp> = new Set([">", ">=", "<", "<="])

/** A number as people write one: `1000000`, `1,000,000`, `$50000`, `8.5`. */
const toNumber = (v: string): number | undefined => {
  const cleaned = v.replace(/[$,_\s]/g, "")
  if (cleaned === "") return undefined
  const n = Number(cleaned)
  return Number.isFinite(n) ? n : undefined
}

/**
 * `key=value`, `key!=value` (case-insensitive, any element of a list), or a
 * numeric range `key>n`, `key>=n`, `key<n`, `key<=n`. Undefined when the
 * filter cannot be read, so the caller can say so instead of ignoring it.
 */
export const parseWhere = (raw: string): Where | undefined => {
  const m = WHERE.exec(raw)
  if (!m) return undefined
  const op = m[2] as WhereOp
  if (RANGE_OPS.has(op) && toNumber(m[3]!) === undefined) return undefined
  return { key: m[1]!, op, value: m[3]!.toLowerCase() }
}

/** Whether a known fact value passes the filter. Range filters match numeric values only. */
export const matchesWhere = (value: NonNullable<Fact["value"]>, where: Where): boolean => {
  const values = Array.isArray(value) ? value : [value]
  const equals = (v: string | number | boolean) =>
    typeof v === "number" ? v === toNumber(where.value) : String(v).toLowerCase() === where.value
  if (where.op === "=") return values.some(equals)
  if (where.op === "!=") return !values.some(equals)
  const bound = toNumber(where.value)!
  return values.some((v) => {
    const n = typeof v === "number" ? v : typeof v === "string" ? toNumber(v) : undefined
    if (n === undefined) return false
    switch (where.op) {
      case ">": return n > bound
      case ">=": return n >= bound
      case "<": return n < bound
      default: return n <= bound
    }
  })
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

interface IndexedEntity {
  readonly entity: Entity
  readonly nameLower: string
  readonly search: string
  readonly factMap: ReadonlyMap<string, Fact>
  readonly summary: RelatedEntity
}

interface EntityCache {
  readonly all: ReadonlyArray<IndexedEntity>
  readonly byId: ReadonlyMap<string, IndexedEntity>
  readonly byType: ReadonlyMap<string, ReadonlyArray<IndexedEntity>>
  readonly backlinksByDst: ReadonlyMap<string, ReadonlyArray<{ readonly rel: string; readonly from: RelatedEntity }>>
  readonly indexAll: ReadonlyArray<{ readonly id: string; readonly name: string; readonly type: string }>
  readonly indexByType: ReadonlyMap<string, ReadonlyArray<{ readonly id: string; readonly name: string; readonly type: string }>>
  readonly types: TypesResult
}

export const makeEntityOps = Effect.fn("makeEntityOps")(function*(lookup: Effect.Effect<EntityLookup, AtlasUnavailable>) {
  const sql = yield* SqlClient.SqlClient

  // The entire knowledge layer (~2,000 entities) is cached in isolate memory and refreshed every 5 minutes,
  // avoiding repeated JSON parsing and SQLite scans on every query.
  const store = yield* Effect.cachedWithTTL(
    Effect.gen(function*() {
      const [rows, linkRows] = yield* Effect.all([
        sql<{ search: string; json: string }>`SELECT search, json FROM entities ORDER BY type, name`,
        sql<{ src: string; rel: string; dst: string }>`SELECT src, rel, dst FROM entity_links ORDER BY rowid`
      ], { concurrency: 2 })

      const all: Array<IndexedEntity> = []
      const byId = new Map<string, IndexedEntity>()
      const byType = new Map<string, Array<IndexedEntity>>()
      const indexAll: Array<{ readonly id: string; readonly name: string; readonly type: string }> = []
      const indexByType = new Map<string, Array<{ readonly id: string; readonly name: string; readonly type: string }>>()

      for (const row of rows) {
        const entity = JSON.parse(row.json) as Entity
        // Preserve the first matching fact, as Array.find did.
        const factMap = new Map([...entity.facts].reverse().map((fact) => [fact.key, fact]))
        const indexed: IndexedEntity = {
          entity,
          nameLower: entity.name.toLowerCase(),
          search: row.search,
          factMap,
          summary: summarise(entity)
        }
        all.push(indexed)
        byId.set(entity.id, indexed)

        let typeList = byType.get(entity.type)
        if (!typeList) {
          typeList = []
          byType.set(entity.type, typeList)
        }
        typeList.push(indexed)

        const idxEntry = { id: entity.id, name: entity.name, type: entity.type }
        indexAll.push(idxEntry)
        let idxList = indexByType.get(entity.type)
        if (!idxList) {
          idxList = []
          indexByType.set(entity.type, idxList)
        }
        idxList.push(idxEntry)

      }

      const backlinksByDst = new Map<string, Array<{ readonly rel: string; readonly from: RelatedEntity }>>()
      for (const link of linkRows) {
        const from = byId.get(link.src)?.summary
        if (!from) continue
        let list = backlinksByDst.get(link.dst)
        if (!list) {
          list = []
          backlinksByDst.set(link.dst, list)
        }
        if (list.length < 200) list.push({ rel: link.rel, from })
      }

      const types: TypesResult = {
        types: TYPES.map((spec) => {
          const list = byType.get(spec.type) ?? []
          return {
            type: spec.type,
            name: spec.plural,
            description: spec.description,
            count: list.length,
            url: `${SITE}/${spec.path}`,
            attributes: spec.attributes.map((attr) => {
              const known = list.filter((e) => isKnown(e.factMap.get(attr.key))).length
              return { key: attr.key, label: attr.label, ...(attr.unit ? { unit: attr.unit } : {}), description: attr.description, known, unknown: list.length - known }
            }),
            relations: spec.relations,
            ...(spec.gap ? { gap: spec.gap } : {})
          }
        }),
        statuses: STATUS_MEANINGS.map((s) => ({ status: s.status, meaning: s.meaning }))
      }

      return {
        all,
        byId,
        byType,
        backlinksByDst,
        indexAll,
        indexByType,
        types
      } satisfies EntityCache
    }).pipe(Effect.mapError(unavailable)),
    "5 minutes"
  )

  const types = store.pipe(Effect.map((s) => s.types))

  const missionChapter = (ref: string) =>
    Effect.gen(function*() {
      const rows = ref.startsWith("mission:")
        ? yield* sql<{ chapter: number | null }>`SELECT chapter FROM entities WHERE id = ${ref}`
        : yield* sql<{ chapter: number | null }>`SELECT chapter FROM entities WHERE type = 'mission' AND lower(name) = ${ref.toLowerCase()}`
      return rows[0]?.chapter ?? undefined
    })

  const query = Effect.fn("Atlas.entities")(function*(params: EntityQuery) {
    const s = yield* store
    const tokens = params.q ? queryTokens(params.q).map(stem).filter((t) => t.length > 1) : []
    const missionCh = params.completedMission ? yield* missionChapter(params.completedMission) : undefined
    const chapter = missionCh ?? params.chapter

    const base = params.type ? (s.byType.get(params.type) ?? []) : s.all
    const chapterFiltered = base.filter((item) => {
      const ch = item.entity.chapter
      if (chapter !== undefined) {
        if (params.strictChapter ? (ch === null || ch > chapter) : (ch !== null && ch > chapter)) return false
      }
      if (params.inChapter !== undefined && ch !== params.inChapter) return false
      return true
    })

    // Every word first; if nothing has them all, any word, best matches first.
    let matched: Array<IndexedEntity>
    if (tokens.length === 0) {
      matched = chapterFiltered
    } else {
      matched = chapterFiltered.filter((item) => tokens.every((t) => item.search.includes(t)))
      if (matched.length === 0 && tokens.length > 1) {
        const scored: Array<{ readonly item: IndexedEntity; readonly hits: number }> = []
        for (const item of chapterFiltered) {
          let hits = 0
          for (const t of tokens) if (item.search.includes(t)) hits++
          if (hits > 0) scored.push({ item, hits })
        }
        scored.sort((a, b) => b.hits - a.hits)
        matched = scored.map((x) => x.item)
      }
    }

    const whereText = params.where?.trim() || undefined
    const where = whereText ? parseWhere(whereText) : undefined
    const badWhere = whereText !== undefined && where === undefined
    let list = badWhere ? [] : matched
    if (params.status) {
      list = list.filter((item) => item.entity.facts.some((f) => f.status === params.status) || item.entity.relations.some((r) => r.status === params.status))
    }
    if (params.has) {
      const hasKey = params.has
      list = list.filter((item) => isKnown(item.factMap.get(hasKey)))
    }
    if (where) {
      list = list.filter((item) => {
        const fact = item.factMap.get(where.key)
        return isKnown(fact) && matchesWhere(fact!.value!, where)
      })
    }
    if (tokens.length > 0 && !params.sort) {
      // Name matches before matches deeper in the record (stable, so OR ranking survives).
      const inName = (item: IndexedEntity) => tokens.some((t) => item.nameLower.includes(t)) ? 0 : 1
      list = [...list].sort((a, b) => inName(a) - inName(b))
    }

    const coverageKeys = [...new Set([params.sort, params.has, where?.key, chapter !== undefined ? "availableFromChapter" : undefined].filter((k): k is string => !!k))]
    const coverage: Array<Coverage> = coverageKeys.map((key) => {
      const known = key === "availableFromChapter" ? list.filter((item) => item.entity.chapter !== null).length : list.filter((item) => isKnown(item.factMap.get(key))).length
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
    if (badWhere) {
      coverage.push({
        key: "where",
        known: 0,
        unknown: 0,
        note: `Could not read where="${whereText}", so nothing matched. Write key=value, key!=value, or a numeric range key>n, key>=n, key<n, key<=n (e.g. payoutMax>=100000). Fact keys are listed in /api/types.`
      })
    }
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
      const sortKey = params.sort
      const dir = params.order === "asc" ? 1 : -1
      list = [...list].sort((a, b) => {
        const fa = a.factMap.get(sortKey)
        const fb = b.factMap.get(sortKey)
        if (!isKnown(fa) || !isKnown(fb)) return Number(!isKnown(fa)) - Number(!isKnown(fb))
        return dir * compare(fa!.value, fb!.value)
      })
    }
    const offset = params.offset ?? 0
    const limit = params.limit ?? 20
    const keep = params.fields ? new Set(params.fields.split(",").map((f) => f.trim()).filter(Boolean)) : undefined
    const slim = (e: Entity): Entity => keep ? { ...e, facts: e.facts.filter((f) => keep.has(f.key)), relations: [] } : e
    const items = list.slice(offset, offset + limit).map((item) => slim(item.entity))
    return {
      total: list.length,
      offset,
      limit,
      ...(offset + limit < list.length ? { nextOffset: offset + limit } : {}),
      coverage,
      items
    } satisfies EntityPage
  }, Effect.mapError((e) => (SqlError.isSqlError(e) ? unavailable(e) : e)))

  const resolve = (s: EntityCache, l: EntityLookup, targets: ReadonlyArray<string>) =>
    Effect.gen(function*() {
      // Entity ids are ASCII slugs. SQLite returned IN lookups in primary-key order.
      const entitySummaries = [...targets]
        .sort()
        .filter((t) => !t.startsWith("place:") && !t.startsWith("category:"))
        .flatMap((t) => {
          const found = s.byId.get(t)
          return found ? [found.summary] : []
        })
      const placeIds = targets.filter((t) => t.startsWith("place:")).map((t) => t.slice(6))
      const places = placeIds.length === 0 ? [] : (yield* sql<{ json: string }>`SELECT json FROM places WHERE id IN ${sql.in(placeIds)}`).map((r) => JSON.parse(r.json) as Place)
      const categories = targets.filter((t) => t.startsWith("category:")).flatMap((t) => {
        const c = l.categoryById.get(t.slice(9))
        return c ? [{ id: t, type: "category", name: c.name, url: `${SITE}/categories/${c.id}`, summary: c.description, verification: "confirmed" as const }] : []
      })
      return [
        ...entitySummaries,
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
    const [s, l] = yield* Effect.all([store, lookup])
    const id = normaliseId(rawId)
    const found = s.byId.get(id)
    if (!found) {
      const parsed = parseEntityId(id)
      return yield* new EntityNotFound({
        id,
        hint: parsed?.type === "place"
          ? `Places are served at /api/places/${parsed.key}.`
          : `Ids look like 'vehicle:thrax' or 'robbery:native_big_bank_4e0ef11d'. Search with /api/entities?q=... ; types: ${TYPES.map((t) => t.type).join(", ")}.`
      })
    }
    const entity = found.entity
    const related = yield* resolve(s, l, [...new Set(entity.relations.map((r) => r.target))]).pipe(Effect.mapError(unavailable))
    const referencedBy = s.backlinksByDst.get(id) ?? []
    return {
      entity,
      related,
      referencedBy,
      unknown: entity.facts.filter((f) => f.status === "unknown").map((f) => f.key),
      citations: l.sources.filter((src) => entity.sources.includes(src.id)).map((src) => ({ id: src.id, name: src.name, url: src.url, license: src.license, retrievedAt: src.retrievedAt }))
    } satisfies EntityDetail
  })

  /** Every entity id and type, for sitemaps and index pages. */
  const index = (type?: EntityType) =>
    store.pipe(Effect.map((s) => (type ? (s.indexByType.get(type) ?? []) : s.indexAll)))

  return { types, query, detail, index }
})
