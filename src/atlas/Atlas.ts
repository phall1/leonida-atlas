import { Context, Effect, Layer } from "effect"
import { SqlClient, SqlError, Statement } from "effect/sql"
import type { Category, Layer as AtlasLayer, Place, Region, Source, Species, Vehicle, Weapon } from "../domain/Atlas.ts"
import {
  AVERAGE_SPEED,
  AtlasUnavailable,
  NoRoute,
  PlaceNotFound,
  type AreaParams,
  type AreaReport,
  type Catalog,
  type NearbyParams,
  type Option,
  type Overview,
  type PlaceDetail,
  type PlaceHit,
  type PlannerParams,
  type PlannerResult,
  type Route,
  type RouteParams,
  type SearchParams,
  type SearchResult,
  type SpeciesParams,
  type SpeciesResult,
  type SuggestParams,
  type SuggestResult,
  type TourParams,
  type TourResult,
  type VehicleHit,
  type VehicleParams,
  type VehicleResult,
  type WeaponParams,
  type WeaponResult
} from "../domain/Queries.ts"
import { bearing, compassPoint, distance2d, toLngLat } from "../domain/World.ts"
import type { EntityDetail, EntityNotFound, EntityPage, EntityQuery, EntityType, TypesResult } from "../domain/Knowledge.ts"
import { placeUrl } from "../domain/Catalogue.ts"
import { makeEntityOps } from "./Entities.ts"
import { makePlanner } from "./Planner.ts"
import { enrichCampaign } from "./PlannerCampaign.ts"
import { makeTour } from "./PlannerTour.ts"
import { type RoadGraphData, Roads, simplify } from "./Roads.ts"
import { containedNames, ftsAnd, ftsOr, INTENTS, matchToken, plain, queryTokens, searchPlan, stem, tokenize } from "./Text.ts"

/** Road geometry for routing. The Worker reads it from static assets, Bun from `data/`. */
export class RoadGraph extends Context.Service<RoadGraph, Effect.Effect<Roads, AtlasUnavailable>>()("leonida/atlas/RoadGraph") {
  static readonly fromLoader = (load: () => Promise<RoadGraphData>) =>
    Layer.effect(
      RoadGraph,
      Effect.cached(
        Effect.tryPromise({
          try: async () => new Roads(await load()),
          catch: (cause) => new AtlasUnavailable({ reason: `Road graph unavailable: ${String(cause)}` })
        })
      )
    )

  static readonly layerBun = (file = new URL("../../data/roads.json", import.meta.url).pathname) =>
    RoadGraph.fromLoader(() => Bun.file(file).json() as Promise<RoadGraphData>)
}

interface IndexedCategory {
  readonly category: Category
  readonly own: ReadonlyArray<string>
  readonly specific: ReadonlyArray<string>
  readonly general: ReadonlyArray<string>
}

interface IndexedRegion {
  readonly region: Region
  readonly words: ReadonlyArray<string>
}

interface IndexedVehicle {
  readonly vehicle: Vehicle
  readonly words: ReadonlyArray<string>
}

interface IndexedWeapon {
  readonly weapon: Weapon
  readonly classLower: string
  readonly words: ReadonlyArray<string>
}

interface IndexedSpecies {
  readonly species: Species
  readonly nameWords: ReadonlyArray<string>
  readonly words: ReadonlyArray<string>
}

interface Lookup {
  readonly meta: Record<string, string>
  readonly sources: ReadonlyArray<Source>
  readonly layers: ReadonlyArray<AtlasLayer>
  readonly categories: ReadonlyArray<Category>
  readonly categoryById: ReadonlyMap<string, Category>
  readonly indexedCategories: ReadonlyArray<IndexedCategory>
  readonly regions: ReadonlyArray<Region>
  readonly indexedRegions: ReadonlyArray<IndexedRegion>
  readonly vehicles: ReadonlyArray<IndexedVehicle>
  readonly vehicleById: ReadonlyMap<string, Vehicle>
  readonly vehicleAreasById: ReadonlyMap<string, ReadonlyArray<{ readonly area: string; readonly count: number }>>
  readonly weapons: ReadonlyArray<IndexedWeapon>
  readonly species: ReadonlyArray<IndexedSpecies>
}

export interface GeoFeature {
  readonly type: "Feature"
  readonly id: string
  readonly geometry: { readonly type: "Point"; readonly coordinates: readonly [number, number] }
  readonly properties: { readonly id: string; readonly name: string; readonly category: string; readonly layer: string }
}

const distanceSql = (x: number, y: number, table = "") =>
  `((${table}x - (${x})) * (${table}x - (${x})) + (${table}y - (${y})) * (${table}y - (${y})))`
const num = (n: number) => (Number.isFinite(n) ? n : 0)

const unavailable = (error: SqlError.SqlError) => new AtlasUnavailable({ reason: error.message })
/** A failed query means the store is unavailable; callers see one error type. */
const sqlUnavailable = <A, E, R>(self: Effect.Effect<A, E, R>): Effect.Effect<A, Exclude<E, SqlError.SqlError> | AtlasUnavailable, R> =>
  Effect.mapError(self, (error) => (SqlError.isSqlError(error) ? unavailable(error) : (error as Exclude<E, SqlError.SqlError>)))

/**
 * Every question the atlas answers, over the D1 (or SQLite) store. The HTTP
 * API, the MCP server and the web map are thin adapters over this service.
 */
export class Atlas extends Context.Service<Atlas, {
  readonly overview: Effect.Effect<Overview, AtlasUnavailable>
  readonly catalog: Effect.Effect<Catalog, AtlasUnavailable>
  readonly search: (params: SearchParams) => Effect.Effect<SearchResult, AtlasUnavailable>
  readonly nearby: (params: NearbyParams) => Effect.Effect<ReadonlyArray<PlaceHit>, AtlasUnavailable>
  readonly place: (id: string) => Effect.Effect<PlaceDetail, PlaceNotFound | AtlasUnavailable>
  readonly suggest: (params: SuggestParams) => Effect.Effect<SuggestResult, AtlasUnavailable>
  readonly vehicles: (params: VehicleParams) => Effect.Effect<VehicleResult, AtlasUnavailable>
  readonly weapons: (params: WeaponParams) => Effect.Effect<WeaponResult, AtlasUnavailable>
  readonly wildlife: (params: SpeciesParams) => Effect.Effect<SpeciesResult, AtlasUnavailable>
  readonly area: (params: AreaParams) => Effect.Effect<AreaReport, AtlasUnavailable>
  readonly regions: (q?: string) => Effect.Effect<ReadonlyArray<Region>, AtlasUnavailable>
  readonly route: (params: RouteParams) => Effect.Effect<Route, NoRoute | AtlasUnavailable>
  readonly plan: (params: PlannerParams) => Effect.Effect<PlannerResult, AtlasUnavailable>
  readonly tour: (params: TourParams) => Effect.Effect<TourResult, AtlasUnavailable | NoRoute | PlaceNotFound>
  readonly layerFeatures: (layer: string) => Effect.Effect<ReadonlyArray<GeoFeature>, AtlasUnavailable>
  /** The knowledge layer. */
  readonly types: Effect.Effect<TypesResult, AtlasUnavailable>
  readonly entities: (params: EntityQuery) => Effect.Effect<EntityPage, AtlasUnavailable>
  readonly entity: (id: string) => Effect.Effect<EntityDetail, EntityNotFound | AtlasUnavailable>
  readonly entityIndex: (type?: EntityType) => Effect.Effect<ReadonlyArray<{ readonly id: string; readonly name: string; readonly type: string }>, AtlasUnavailable>
  /** Every place id and name, for sitemaps; or one category's places, for its index page. */
  readonly placeIndex: (category?: string) => Effect.Effect<ReadonlyArray<{ readonly id: string; readonly name: string; readonly category: string }>, AtlasUnavailable>
}>()("leonida/atlas/Atlas") {
  static readonly layer = Layer.effect(
    Atlas,
    Effect.gen(function*() {
      const sql = yield* SqlClient.SqlClient
      const loadRoads = yield* RoadGraph

      // Small tables are read once per isolate and refreshed every few minutes,
      // so a data import shows up without a redeploy.
      const lookup = yield* Effect.cachedWithTTL(
        Effect.gen(function*() {
          const [meta, sources, layers, categories, regions, vehicles, vehicleAreas, weapons, species] = yield* Effect.all([
            sql<{ key: string; value: string }>`SELECT key, value FROM meta`,
            sql<{ json: string }>`SELECT json FROM sources`,
            sql<{ json: string }>`SELECT json FROM layers ORDER BY ord`,
            sql<{ json: string }>`SELECT json FROM categories ORDER BY layer, count DESC`,
            sql<{ json: string }>`SELECT json FROM regions`,
            sql<{ json: string }>`SELECT json FROM vehicles`,
            sql<{ vehicle: string; area: string; n: number }>`SELECT vehicle, area, COUNT(*) AS n FROM places WHERE vehicle IS NOT NULL GROUP BY vehicle, area ORDER BY vehicle, n DESC, area DESC`,
            sql<{ json: string }>`SELECT json FROM weapons ORDER BY class, name`,
            sql<{ json: string }>`SELECT json FROM species ORDER BY name`
          ], { concurrency: 9 })
          const parsedCategories = categories.map((r) => JSON.parse(r.json) as Category)
          const parsedLayers = layers.map((r) => JSON.parse(r.json) as AtlasLayer)
          const layerWords = new Map<string, ReadonlySet<string>>()
          for (const layer of parsedLayers) {
            const lists = parsedCategories.filter((c) => c.layer === layer.id).map((c) => new Set(c.keywords))
            layerWords.set(layer.id, new Set(lists.length > 0 ? [...lists[0]!].filter((k) => lists.every((l) => l.has(k))) : []))
          }
          const indexedCategories: Array<IndexedCategory> = parsedCategories.map((category) => {
            const shared = layerWords.get(category.layer) ?? new Set<string>()
            return {
              category,
              own: tokenize(`${category.name} ${category.id.replace(/-/g, " ")}`).map(stem),
              specific: tokenize(category.keywords.filter((k) => !shared.has(k)).join(" ")).map(stem),
              general: tokenize(`${[...shared].join(" ")} ${parsedLayers.find((x) => x.id === category.layer)?.name ?? ""}`).map(stem)
            }
          })
          const parsedRegions = regions.map((r) => JSON.parse(r.json) as Region)
          const parsedVehicles = vehicles.map((r) => JSON.parse(r.json) as Vehicle)
          const vehicleAreasById = new Map<string, Array<{ readonly area: string; readonly count: number }>>()
          for (const row of vehicleAreas) {
            let list = vehicleAreasById.get(row.vehicle)
            if (!list) {
              list = []
              vehicleAreasById.set(row.vehicle, list)
            }
            if (list.length < 6) list.push({ area: row.area || "Unknown area", count: Number(row.n) })
          }
          return {
            meta: Object.fromEntries(meta.map((r) => [r.key, r.value])),
            sources: sources.map((r) => JSON.parse(r.json) as Source),
            layers: parsedLayers,
            categories: parsedCategories,
            categoryById: new Map(parsedCategories.map((c) => [c.id, c])),
            indexedCategories,
            regions: parsedRegions,
            indexedRegions: parsedRegions.map((region) => ({ region, words: tokenize(region.name).map(stem) })),
            vehicles: parsedVehicles.map((vehicle) => ({
              vehicle,
              words: tokenize(`${vehicle.name} ${vehicle.make ?? ""} ${vehicle.model} ${vehicle.vehicleClass} ${vehicle.type}`).map(stem)
            })),
            vehicleById: new Map(parsedVehicles.map((v) => [v.id, v])),
            vehicleAreasById,
            weapons: weapons.map((r) => {
              const weapon = JSON.parse(r.json) as Weapon
              return {
                weapon,
                classLower: weapon.weaponClass.toLowerCase(),
                words: tokenize(`${weapon.name} ${weapon.manufacturer ?? ""} ${weapon.weaponClass} ${weapon.slot ?? ""}`).map(stem)
              }
            }),
            species: species.map((r) => {
              const sp = JSON.parse(r.json) as Species
              return {
                species: sp,
                nameWords: tokenize(sp.name).map(stem),
                words: tokenize(`${sp.name} ${sp.id.replace(/-/g, " ")} ${sp.group}`).map(stem)
              }
            })
          } satisfies Lookup
        }).pipe(Effect.mapError(unavailable)),
        "5 minutes"
      )

      const knowledge = yield* makeEntityOps(lookup)
      const plan = yield* makePlanner()

      const toHit = (l: Lookup, place: Place, from?: { readonly x: number; readonly y: number }, score?: number): PlaceHit => {
        const category = l.categoryById.get(place.category)
        return {
          place,
          url: placeUrl(place.id),
          categoryName: category?.name ?? place.category,
          layer: category?.layer ?? "unknown",
          ...(from ? { distance: Math.round(distance2d(from, place.position)), direction: compassPoint(bearing(from, place.position)) } : {}),
          ...(score !== undefined ? { score: Math.round(score * 100) / 100 } : {})
        }
      }
      const parsePlaces = (rows: ReadonlyArray<{ json: string }>) => rows.map((r) => JSON.parse(r.json) as Place)

      const matchCategories = (l: Lookup, text: string, limit = 6): ReadonlyArray<Category> => {
        const tokens = queryTokens(text).map(stem)
        if (tokens.length === 0) return []
        return l.indexedCategories
          .map(({ category, own, specific, general }) => {
            const score = tokens.reduce((s, t) => s + Math.max(matchToken(own, t), matchToken(specific, t) * 0.8, matchToken(general, t) * 0.45), 0) / tokens.length
            return { category, score }
          })
          .filter((m) => m.score >= 0.5 && m.category.count > 0)
          .sort((a, b) => b.score - a.score || b.category.count - a.category.count)
          .slice(0, limit)
          .map((m) => m.category)
      }

      const nearestInCategory = (l: Lookup, category: string, from: { readonly x: number; readonly y: number } | undefined, limit: number) =>
        (from
          ? sql<{ json: string }>`SELECT json FROM places WHERE category = ${category} ORDER BY ${sql.literal(distanceSql(num(from.x), num(from.y)))} LIMIT ${limit}`
          : sql<{ json: string }>`SELECT json FROM places WHERE category = ${category} LIMIT ${limit}`
        ).pipe(Effect.map((rows) => parsePlaces(rows).map((p) => toHit(l, p, from))))

      const nearby = Effect.fn("Atlas.nearby")(function*(params: NearbyParams) {
        const l = yield* lookup
        const radius = Math.min(params.radius ?? 1500, 20000)
        const x = num(params.x)
        const y = num(params.y)
        const rows = yield* sql<{ json: string }>`
          SELECT json FROM places
          WHERE x BETWEEN ${x - radius} AND ${x + radius} AND y BETWEEN ${y - radius} AND ${y + radius}
          ${params.layer ? sql`AND layer = ${params.layer}` : sql``}
          ${params.category ? sql`AND category = ${params.category}` : sql``}
          AND ${sql.literal(distanceSql(x, y))} <= ${radius * radius}
          ORDER BY ${sql.literal(distanceSql(x, y))}
          LIMIT ${params.limit ?? 25}`
        return parsePlaces(rows).map((p) => toHit(l, p, { x, y }))
      }, sqlUnavailable)

      // The display column only holds the first two levels. Search the complete area hierarchy.
      const inRegion = (region: Region) => sql`EXISTS (SELECT 1 FROM json_each(p.json, '$.area') WHERE value = ${region.name})`
      const areaBoost = (locations: ReadonlyArray<Region>) => sql.join(" ", false)(locations.map((region, index) =>
        sql`+ CASE WHEN ${inRegion(region)} THEN ${index === 0 ? 6 : 3} ELSE 0 END`))
      const search = Effect.fn("Atlas.search")(function*(params: SearchParams) {
        const l = yield* lookup
        const plan = searchPlan(params.q)
        const locations = containedNames(params.q, l.regions).slice(0, 3)
        const locationWords = new Set(locations.flatMap((region) => plain(region.name).split(" ")))
        const groups = plan.groups.filter(([subject]) => !locationWords.has(subject!))
        const matched = matchCategories(l, plan.text)
        const hinted = plan.categories.flatMap((id) => {
          const category = l.categoryById.get(id)
          return category ? [category] : []
        })
        const categories = [...hinted, ...matched.filter((category) => !hinted.some((hint) => hint.id === category.id))].slice(0, 6)
        const boosted = (hinted.length ? hinted : matched.slice(0, 2)).map((category) => category.id)
        const subjects = plan.groups.map(([token]) => stem(token!))
        const regions = locations.length ? locations : l.indexedRegions.filter((region) =>
          subjects.length > 0 && subjects.every((token) => matchToken(region.words, token) > 0)).slice(0, 5).map((r) => r.region)
        const near = params.near ?? locations[0]?.position
        const limit = params.limit ?? 25
        const categorySql = boosted.length > 0 ? sql`+ CASE WHEN p.category IN ${sql.in(boosted)} THEN ${hinted.length ? 16 : 6} ELSE 0 END` : sql``
        const distancePenalty = near ? sql`- (${sql.literal(distanceSql(num(near.x), num(near.y), "p."))}) / 4.0e8` : sql``
        const rank = sql`${categorySql} ${areaBoost(locations)} ${distancePenalty}`
        const filters = sql`${params.layer ? sql`AND p.layer = ${params.layer}` : sql``} ${params.category ? sql`AND p.category = ${params.category}` : sql``}`
        type Candidates = { readonly rows: ReadonlyArray<{ readonly json: string; readonly score: number }>; readonly count: Effect.Effect<number, SqlError.SqlError> }
        const ftsFrom = (match: string) => sql`FROM places_fts JOIN places p ON p.id = places_fts.id WHERE places_fts MATCH ${match} ${filters}`
        const placesFrom = (where: Statement.Fragment) => sql`FROM places p WHERE ${where} ${filters}`
        const countOf = (from: Statement.Fragment) => sql<{ n: number }>`SELECT COUNT(*) AS n ${from}`.pipe(Effect.map((r) => r[0]?.n ?? 0))
        const run = (score: Statement.Fragment, from: Statement.Fragment) =>
          sql<{ json: string; score: number }>`
            SELECT p.json AS json, (${score} ${rank}) AS score
            ${from}
            ORDER BY score DESC, p.id
            LIMIT ${limit}`.pipe(Effect.map((rows): Candidates => ({ rows, count: countOf(from) })))
        const runFts = (match: string) => run(sql`-bm25(places_fts, 0, 10, 4, 3, 1)`, ftsFrom(match))
        const runPlaces = (where: Statement.Fragment) => run(sql`0`, placesFrom(where))
        const none: Candidates = { rows: [], count: Effect.succeed(0) }
        const candidates = Effect.gen(function*() {
          if (!groups.length) return locations.length ? yield* runPlaces(sql.or(locations.map(inRegion))) : none
          const exact = yield* runFts(ftsAnd(groups))
          if (exact.rows.length) return exact
          if (boosted.length) {
            const byCategory = yield* runPlaces(sql`p.category IN ${sql.in(boosted)}`)
            if (byCategory.rows.length) return byCategory
          }
          return groups.length > 1 ? yield* runFts(ftsOr(groups)) : none
        })
        const { rows, count } = yield* candidates
        // `total` counts every match. A short page is all of them; only a full page needs counting.
        const total = rows.length < limit ? rows.length : yield* count
        const hits = rows.map((r) => toHit(l, JSON.parse(r.json) as Place, params.near, r.score))
        return { query: params.q, total, hits, categories, regions }
      }, sqlUnavailable)

      const vehicleHit = (l: Lookup, vehicle: Vehicle, near: { readonly x: number; readonly y: number } | undefined, spawnLimit: number) =>
        Effect.gen(function*() {
          const spawns = !l.vehicleAreasById.has(vehicle.id)
            ? []
            : near
              ? yield* sql<{ json: string }>`SELECT json FROM places WHERE vehicle = ${vehicle.id} ORDER BY ${sql.literal(distanceSql(num(near.x), num(near.y)))} LIMIT ${spawnLimit}`
              : yield* sql<{ json: string }>`SELECT json FROM places WHERE vehicle = ${vehicle.id} LIMIT ${spawnLimit}`
          return {
            vehicle,
            spawns: parsePlaces(spawns).map((p) => toHit(l, p, near)),
            areas: l.vehicleAreasById.get(vehicle.id) ?? []
          } satisfies VehicleHit
        })

      const vehicles = Effect.fn("Atlas.vehicles")(function*(params: VehicleParams) {
        const l = yield* lookup
        const tokens = params.q ? queryTokens(params.q).map(stem) : []
        const classNeedle = params.vehicleClass ? `%${params.vehicleClass.toLowerCase()}%` : undefined
        // Keep SQLite LIKE semantics (including '%' and '_') and SQL NULL handling.
        const matchingIds = classNeedle === undefined && !params.onlySpawnable && params.minSwankness === undefined
          ? undefined
          : new Set((yield* sql<{ id: string }>`
              SELECT id FROM vehicles WHERE 1 = 1
              ${params.onlySpawnable ? sql`AND spawn_count > 0` : sql``}
              ${classNeedle ? sql`AND (lower(class) LIKE ${classNeedle} OR lower(type) LIKE ${classNeedle})` : sql``}
              ${params.minSwankness !== undefined ? sql`AND swankness >= ${params.minSwankness}` : sql``}
            `).map((row) => row.id))
        const ranked = l.vehicles
          .filter((item) => matchingIds?.has(item.vehicle.id) ?? true)
          .map(({ vehicle: v, words }) => {
            if (tokens.length === 0) return { v, score: (v.swankness ?? 0) + Math.min(v.spawnCount, 20) / 20 }
            return { v, score: tokens.reduce((s, t) => s + matchToken(words, t), 0) / tokens.length + (v.spawnCount > 0 ? 0.1 : 0) }
          })
          .filter((m) => tokens.length === 0 || m.score >= 0.5)
          .sort((a, b) => b.score - a.score || b.v.spawnCount - a.v.spawnCount)
        const top = ranked.slice(0, params.limit ?? 10)
        return {
          total: ranked.length,
          vehicles: yield* Effect.forEach(top, (m) => vehicleHit(l, m.v, params.near, 5), { concurrency: 4 })
        }
      }, sqlUnavailable)

      const weapons = Effect.fn("Atlas.weapons")(function*(params: WeaponParams) {
        const l = yield* lookup
        const tokens = params.q ? queryTokens(params.q).map(stem) : []
        const classNeedle = params.weaponClass?.toLowerCase()
        const list = l.weapons
          .filter((item) => {
            if (classNeedle && !item.classLower.includes(classNeedle)) return false
            return tokens.every((t) => matchToken(item.words, t) > 0)
          })
          .map((item) => item.weapon)
        const [stores, ranges] = yield* Effect.all([nearestInCategory(l, "gun-stores", params.near, 5), nearestInCategory(l, "shooting-ranges", params.near, 2)])
        return { weapons: list, whereToBuy: [...stores, ...ranges] }
      }, sqlUnavailable)

      const wildlife = Effect.fn("Atlas.wildlife")(function*(params: SpeciesParams) {
        const l = yield* lookup
        const tokens = params.q ? queryTokens(params.q).map(stem) : []
        const matches = l.species
          .filter((item) => tokens.every((t) => matchToken(item.words, t) > 0))
          .sort((a, b) => {
            // Whole-word matches ("deer") before prefixes ("killdeer" never, "deerfly" later).
            const exact = (item: IndexedSpecies) => tokens.every((t) => item.nameWords.includes(t)) ? 0 : 1
            return exact(a) - exact(b)
          })
          .map((item) => item.species)
        const near = params.near
        const species = yield* Effect.forEach(matches.slice(0, params.limit ?? 10), (s) =>
          (near
            ? sql<{ json: string }>`SELECT json FROM places WHERE species = ${s.id} ORDER BY ${sql.literal(distanceSql(num(near.x), num(near.y)))} LIMIT 6`
            : sql<{ json: string }>`SELECT json FROM places WHERE species = ${s.id} ORDER BY CAST(json_extract(json, '$.attributes.spawnPositions') AS INTEGER) DESC LIMIT 6`
          ).pipe(Effect.map((habitats) => ({ species: s, habitats: parsePlaces(habitats).map((p) => toHit(l, p, near)) }))), { concurrency: 4 })
        return { species }
      }, sqlUnavailable)

      const suggest = Effect.fn("Atlas.suggest")(function*(params: SuggestParams) {
        const l = yield* lookup
        const tokens = new Set(queryTokens(params.goal).map(stem))
        const limit = params.limit ?? 5
        const picks: Array<{ category: Category; title: string; why: string }> = []
        const seen = new Set<string>()
        let wantsVehicles = false
        const add = (category: Category | undefined, title: string, why: string) => {
          if (!category || seen.has(category.id) || category.count === 0) return
          seen.add(category.id)
          picks.push({ category, title, why })
        }
        const intents = INTENTS.map((intent) => ({ intent, hits: intent.words.filter((w) => tokens.has(stem(w))).length }))
          .filter((m) => m.hits > 0)
          .sort((a, b) => b.hits - a.hits)
        for (const { intent } of intents) {
          if (intent.vehicles) wantsVehicles = true
          for (const id of intent.categories ?? []) add(l.categoryById.get(id), intent.title, intent.why)
          for (const layerId of intent.layers ?? []) {
            for (const category of l.categories.filter((c) => c.layer === layerId).slice(0, 4)) add(category, intent.title, intent.why)
          }
        }
        if (picks.length < 3) for (const category of matchCategories(l, params.goal, 4)) add(category, category.name, category.description)
        const options: Array<Option> = yield* Effect.forEach(picks.slice(0, 8), (pick) =>
          nearestInCategory(l, pick.category.id, params.near, limit).pipe(Effect.map((places) => ({ ...pick, places }))), { concurrency: 4 })
        const near = params.near ? { near: params.near } : {}
        const named = yield* vehicles({ q: params.goal, onlySpawnable: true, limit: 3, ...near })
        const isNamed = named.vehicles.some((v) => tokenize(`${v.vehicle.name} ${v.vehicle.model}`).some((w) => w.length > 2 && tokens.has(stem(w)) && !STOP_VEHICLE.has(w)))
        const fast = /fast|quick|super|exotic|best|nice|expensive|luxury/.test(params.goal.toLowerCase())
        const picked = isNamed
          ? named.vehicles
          : wantsVehicles
            ? (yield* vehicles({ onlySpawnable: true, limit: 5, ...(fast ? { vehicleClass: "super" } : {}), ...near })).vehicles
            : []
        return { goal: params.goal, options, vehicles: picked }
      }, sqlUnavailable)

      const nearestNonEmptyArea = (x: number, y: number) =>
        Effect.gen(function*() {
          const distance = sql.literal(distanceSql(x, y))
          // A point inside the circle cannot be farther than a point outside its bounding box.
          for (const r of [600, 2500]) {
            const rows = yield* sql<{ area: string }>`
              SELECT area FROM places
              WHERE x BETWEEN ${x - r} AND ${x + r} AND y BETWEEN ${y - r} AND ${y + r} AND area != ''
                AND ${distance} <= ${r * r}
              ORDER BY ${distance}, rowid LIMIT 1`
            if (rows.length > 0) return rows[0]!.area
          }
          const rows = yield* sql<{ area: string }>`SELECT area FROM places WHERE area != '' ORDER BY ${distance} LIMIT 1`
          return rows[0]?.area ?? ""
        })

      const area = Effect.fn("Atlas.area")(function*(params: AreaParams) {
        const l = yield* lookup
        const radius = Math.min(params.radius ?? 800, 10000)
        const x = num(params.x)
        const y = num(params.y)
        const inBox = sql`x BETWEEN ${x - radius} AND ${x + radius} AND y BETWEEN ${y - radius} AND ${y + radius} AND ${sql.literal(distanceSql(x, y))} <= ${radius * radius}`
        const fetchHighlights = Effect.gen(function*() {
          // Probe a small inner ring first so large-radius queries (e.g. 5000m) avoid sorting thousands of places.
          if (radius > 1000) {
            const inner = 800
            const innerBox = sql`x BETWEEN ${x - inner} AND ${x + inner} AND y BETWEEN ${y - inner} AND ${y + inner} AND ${sql.literal(distanceSql(x, y))} <= ${inner * inner}`
            const close = yield* sql<{ json: string }>`SELECT json FROM places WHERE ${innerBox} AND layer NOT IN ('vehicles', 'wildlife') AND name NOT LIKE 'Unnamed %' ORDER BY ${sql.literal(distanceSql(x, y))} LIMIT 40`
            const unique = parsePlaces(close).filter((p, i, all) => all.findIndex((q) => q.name === p.name) === i)
            if (unique.length >= 12) return unique.slice(0, 12)
          }
          const rows = yield* sql<{ json: string }>`SELECT json FROM places WHERE ${inBox} AND layer NOT IN ('vehicles', 'wildlife') AND name NOT LIKE 'Unnamed %' ORDER BY ${sql.literal(distanceSql(x, y))} LIMIT 40`
          return parsePlaces(rows).filter((p, i, all) => all.findIndex((q) => q.name === p.name) === i).slice(0, 12)
        })
        const [counts, highlightPlaces, areaStr] = yield* Effect.all([
          sql<{ category: string; n: number }>`SELECT category, COUNT(*) AS n FROM places WHERE category >= '' AND ${inBox} GROUP BY category ORDER BY n DESC`,
          fetchHighlights,
          nearestNonEmptyArea(x, y)
        ], { concurrency: 3 })
        const from = { x, y }
        return {
          area: areaStr.split(", ").filter(Boolean),
          nearestRegions: l.regions
            .map((region) => ({ region, distance: Math.round(distance2d(from, region.position)) }))
            .sort((a, b) => a.distance - b.distance)
            .slice(0, 4),
          counts: counts.map((c) => {
            const category = l.categoryById.get(c.category)
            return { category: c.category, name: category?.name ?? c.category, layer: category?.layer ?? "", count: Number(c.n) }
          }),
          highlights: highlightPlaces.map((p) => toHit(l, p, from))
        }
      }, sqlUnavailable)

      const findPlace = Effect.fn("Atlas.findPlace")(function*(id: string) {
        const l = yield* lookup
        const rows = yield* sql<{ json: string }>`SELECT json FROM places WHERE id = ${id}`.pipe(Effect.mapError(unavailable))
        const found = rows[0]
        if (!found) return yield* new PlaceNotFound({ id })
        const p = JSON.parse(found.json) as Place
        const category = l.categoryById.get(p.category)
        if (!category) return yield* new PlaceNotFound({ id })
        return { hit: toHit(l, p), category, sources: l.sources.filter((s) => p.sources.includes(s.id)) }
      })

      const place = Effect.fn("Atlas.place")(function*(id: string) {
        const found = yield* findPlace(id)
        const p = found.hit.place
        const linkedVehicle = p.vehicle ? (yield* lookup).vehicleById.get(p.vehicle) : undefined
        const near = (yield* nearby({ x: p.position.x, y: p.position.y, radius: 600, limit: 40 })).filter((h) => !h.place.name.startsWith("Unnamed "))
        return {
          ...found,
          ...(linkedVehicle ? { vehicle: linkedVehicle } : {}),
          nearby: near.filter((h) => h.place.id !== id).slice(0, 8)
        } satisfies PlaceDetail
      })

      const route = Effect.fn("Atlas.route")(function*({ from, to }: RouteParams) {
        const roads = yield* loadRoads
        const result = roads.route(from, to)
        if (!result) return yield* new NoRoute({ reason: "No road connects these points." })
        // Name the areas the drive passes, sampled about every 700 m.
        const samples: Array<{ x: number; y: number; at: number; heading: string }> = []
        let travelled = 0
        let since = Infinity
        for (let i = 1; i < result.path.length; i++) {
          const [ax, ay] = result.path[i - 1]!
          const [bx, by] = result.path[i]!
          const leg = Math.hypot(bx - ax, by - ay)
          travelled += leg
          since += leg
          if (since < 700) continue
          since = 0
          samples.push({ x: bx, y: by, at: travelled, heading: compassPoint(bearing({ x: ax, y: ay }, { x: bx, y: by })) })
        }
        const areas = yield* Effect.forEach(samples.slice(0, 40), (s) =>
          sql<{ area: string }>`SELECT area FROM places WHERE area != '' AND x BETWEEN ${s.x - 500} AND ${s.x + 500} AND y BETWEEN ${s.y - 500} AND ${s.y + 500} ORDER BY ${sql.literal(distanceSql(s.x, s.y))} LIMIT 1`.pipe(
            Effect.map((rows) => rows[0]?.area ?? "")
          ), { concurrency: 8 }).pipe(Effect.mapError(unavailable))
        const steps: Array<string> = []
        let last = ""
        samples.slice(0, 40).forEach((s, i) => {
          const name = areas[i]
          if (name && name !== last) {
            steps.push(`${steps.length === 0 ? "Head" : "Continue"} ${s.heading} through ${name} (${(s.at / 1000).toFixed(1)} km)`)
            last = name
          }
        })
        steps.push(`Arrive after ${(result.distance / 1000).toFixed(1)} km`)
        return {
          distance: Math.round(result.distance),
          straight: Math.round(distance2d(from, to)),
          seconds: Math.round(result.distance / AVERAGE_SPEED),
          path: simplify(result.path, 6).map(([x, y]) => [Math.round(x * 10) / 10, Math.round(y * 10) / 10] as const),
          steps
        } satisfies Route
      })

      const layerFeatures = Effect.fn("Atlas.layerFeatures")(function*(layer: string) {
        const rows = yield* sql<{ id: string; name: string; category: string; x: number; y: number }>`SELECT id, name, category, x, y FROM places WHERE layer = ${layer}`
        return rows.map((r) => ({
          type: "Feature" as const,
          id: r.id,
          geometry: { type: "Point" as const, coordinates: toLngLat({ x: r.x, y: r.y }).map((v) => Math.round(v * 1e7) / 1e7) as unknown as readonly [number, number] },
          properties: { id: r.id, name: r.name, category: r.category, layer }
        }))
      }, sqlUnavailable)

      const placeIndex = Effect.fn("Atlas.placeIndex")(function*(category?: string) {
        return yield* (category
          ? sql<{ id: string; name: string; category: string }>`SELECT id, name, category FROM places WHERE category = ${category} ORDER BY name`
          : sql<{ id: string; name: string; category: string }>`SELECT id, name, category FROM places ORDER BY id`)
      }, sqlUnavailable)

      return Atlas.of({
        overview: lookup.pipe(Effect.map((l) => ({
            name: "Leonida Atlas",
            builtAt: l.meta.builtAt ?? "",
            counts: {
              places: l.categories.reduce((n, c) => n + c.count, 0),
              categories: l.categories.length,
              regions: l.regions.length,
              vehicles: Number(l.meta.vehicles ?? 0),
              weapons: Number(l.meta.weapons ?? 0),
              species: Number(l.meta.species ?? 0)
            },
            layers: l.layers.map((layer) => ({ layer, count: l.categories.filter((c) => c.layer === layer.id).reduce((n, c) => n + c.count, 0) })),
            sources: l.sources
          }))),
        catalog: lookup.pipe(Effect.map((l) => ({ layers: l.layers, categories: l.categories, regions: l.regions, sources: l.sources }))),
        search,
        nearby,
        place,
        suggest,
        vehicles,
        weapons,
        wildlife,
        area,
        regions: (q) =>
          lookup.pipe(Effect.map((l) => {
            if (!q) return l.regions
            const tokens = queryTokens(q).map(stem)
            return l.indexedRegions.filter((r) => tokens.every((t) => matchToken(r.words, t) > 0)).map((r) => r.region)
          })),
        route,
        plan: (params) => plan(params).pipe(Effect.map(enrichCampaign)),
        tour: makeTour(loadRoads, findPlace),
        layerFeatures,
        types: knowledge.types,
        entities: knowledge.query,
        entity: knowledge.detail,
        entityIndex: knowledge.index,
        placeIndex
      })
    })
  )
}

/** Words in vehicle names too generic to mean the player named that vehicle. */
const STOP_VEHICLE = new Set(["car", "the", "fast", "van", "bike", "boat", "truck"])

