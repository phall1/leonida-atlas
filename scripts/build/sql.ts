import { STATEMENT_SEPARATOR } from "../../src/atlas/Store.ts"
import type { AtlasData } from "../../src/domain/Atlas.ts"
import type { Entity } from "../../src/domain/Knowledge.ts"

export { STATEMENT_SEPARATOR }

const q = (value: string | number | null | undefined): string => {
  if (value === null || value === undefined) return "NULL"
  if (typeof value === "number") return Number.isFinite(value) ? String(value) : "NULL"
  return `'${value.replace(/'/g, "''")}'`
}

/** Words people use for a record beyond what its facts say: "hypercar", "heist", "lorry". */
const synonyms = (e: Entity): ReadonlyArray<string> => {
  const fact = (key: string) => e.facts.find((f) => f.key === key)?.value
  const groups = fact("mapGroups")
  const words: Array<string> = [e.type]
  if (Array.isArray(groups) && groups.includes("Hyper")) words.push("hypercar", "hyper car", "supercar", "fastest", "exotic")
  if (fact("vehicleClass") === "Super") words.push("supercar", "super car", "exotic", "sports car")
  if (Array.isArray(groups) && groups.includes("Truck")) words.push("truck", "lorry", "hauler", "cargo")
  if (fact("vehicleClass") === "Commercial" || fact("vehicleClass") === "Industrial") words.push("truck", "cargo")
  if (e.type === "robbery") words.push("heist", "rob", "robbery", "score", "target", "loot")
  if (e.type === "property") words.push("garage", "storage", "safehouse", "real estate", "buy")
  if (e.type === "mission") words.push("mission", "story", `chapter ${String(fact("chapter") ?? "")}`)
  if (e.type === "reward") words.push("valuable", "loot", "reward")
  if (e.type === "weapon") words.push("gun", "weapon", "equipment", "gear")
  return words
}

const entitySearchText = (e: Entity) =>
  [e.name, e.summary, ...(e.area ?? []), ...e.facts.filter((f) => f.value !== null).map((f) => String(f.value)), ...synonyms(e)].join(" ").toLowerCase()

/** Durable Object SQLite rejects statements over 100 KB, so rows are batched by size as well as count. */
const MAX_STATEMENT = 90_000
const MAX_ROWS_PER_INSERT = 250

const inserts = (table: string, columns: ReadonlyArray<string>, rows: ReadonlyArray<ReadonlyArray<string | number | null | undefined>>) => {
  const out: Array<string> = []
  const head = `INSERT INTO ${table} (${columns.join(",")}) VALUES\n`
  let chunk: Array<string> = []
  let size = head.length
  for (const row of rows) {
    const tuple = `(${row.map(q).join(",")})`
    const tupleBytes = Buffer.byteLength(tuple)
    if (tupleBytes + head.length > MAX_STATEMENT) throw new Error(`A ${table} row is over ${MAX_STATEMENT} bytes`)
    if (chunk.length > 0 && (chunk.length >= MAX_ROWS_PER_INSERT || size + tupleBytes + 2 > MAX_STATEMENT)) {
      out.push(`${head}${chunk.join(",\n")};`)
      chunk = []
      size = head.length
    }
    chunk.push(tuple)
    size += tupleBytes + 2
  }
  if (chunk.length > 0) out.push(`${head}${chunk.join(",\n")};`)
  return out
}


/**
 * The whole store as one script: drop every table, create the schema, insert
 * every row, and record the data version last. Importing it always leaves the
 * store matching `data/atlas.json`; a half-finished import has no version, so
 * it is retried.
 */
export const atlasToSql = (atlas: AtlasData, schema: string, version: string): string => {
  const categories = new Map(atlas.categories.map((c) => [c.id, c]))
  const layers = new Map(atlas.layers.map((l) => [l.id, l]))
  const vehicles = new Map(atlas.vehicles.map((v) => [v.id, v]))
  const tables = ["meta", "sources", "layers", "categories", "regions", "places", "places_fts", "vehicles", "weapons", "species", "entities", "entity_links"]
  const schemaStatements = schema.replace(/--[^\n]*\n/g, "\n").split(";").map((s) => s.trim()).filter(Boolean).map((s) => `${s};`)
  const createTables = schemaStatements.filter((s) => !s.toUpperCase().startsWith("CREATE INDEX"))
  const createIndexes = schemaStatements.filter((s) => s.toUpperCase().startsWith("CREATE INDEX"))
  const statements: Array<string> = [
    ...tables.map((t) => `DROP TABLE IF EXISTS ${t};`),
    ...createTables,
    ...inserts("sources", ["id", "json"], atlas.sources.map((s) => [s.id, JSON.stringify(s)])),
    ...inserts("layers", ["id", "ord", "json"], atlas.layers.map((l) => [l.id, l.order, JSON.stringify(l)])),
    ...inserts("categories", ["id", "layer", "count", "json"], atlas.categories.map((c) => [c.id, c.layer, c.count, JSON.stringify(c)])),
    ...inserts("regions", ["id", "name", "kind", "x", "y", "json"], atlas.regions.map((r) => [r.id, r.name, r.kind, r.position.x, r.position.y, JSON.stringify(r)])),
    ...inserts(
      "places",
      ["id", "name", "category", "layer", "x", "y", "area", "vehicle", "species", "json"],
      atlas.places.map((p) => [
        p.id,
        p.name,
        p.category,
        categories.get(p.category)?.layer ?? "",
        p.position.x,
        p.position.y,
        p.area.slice(0, 2).join(", "),
        p.vehicle ?? null,
        typeof p.attributes.speciesId === "string" ? p.attributes.speciesId : null,
        JSON.stringify(p)
      ])
    ),
    ...inserts(
      "places_fts",
      ["id", "name", "kind", "area", "extra"],
      atlas.places.map((p) => {
        const category = categories.get(p.category)
        const layer = category ? layers.get(category.layer) : undefined
        const vehicle = p.vehicle ? vehicles.get(p.vehicle) : undefined
        return [
          p.id,
          p.name,
          [category?.name, layer?.name, ...(category?.keywords ?? [])].filter(Boolean).join(" "),
          p.area.join(" "),
          [
            p.tags.join(" "),
            Object.values(p.attributes).join(" "),
            vehicle ? `${vehicle.make ?? ""} ${vehicle.model} ${vehicle.vehicleClass}` : "",
            p.realWorld?.name ?? "",
            p.hint ?? "",
            p.description ?? ""
          ].join(" ")
        ]
      })
    ),
    `INSERT INTO places_fts(places_fts) VALUES('optimize');`,
    ...inserts(
      "vehicles",
      ["id", "name", "make", "model", "class", "type", "swankness", "spawn_count", "json"],
      atlas.vehicles.map((v) => [v.id, v.name, v.make ?? null, v.model, v.vehicleClass, v.type, v.swankness ?? null, v.spawnCount, JSON.stringify(v)])
    ),
    ...inserts("weapons", ["id", "name", "class", "json"], atlas.weapons.map((w) => [w.id, w.name, w.weaponClass, JSON.stringify(w)])),
    ...inserts("species", ["id", "name", "grp", "json"], atlas.species.map((s) => [s.id, s.name, s.group, JSON.stringify(s)])),
    ...inserts(
      "entities",
      ["id", "type", "name", "chapter", "search", "json"],
      atlas.entities.map((e) => [
        e.id,
        e.type,
        e.name,
        e.chapter,
        entitySearchText(e),
        JSON.stringify(e)
      ])
    ),
    ...inserts("entity_links", ["src", "rel", "dst"], atlas.entities.flatMap((e) => e.relations.map((r) => [e.id, r.rel, r.target]))),
    ...createIndexes,
    ...inserts("meta", ["key", "value"], [
      ["builtAt", atlas.builtAt],
      ["vehicles", String(atlas.vehicles.length)],
      ["weapons", String(atlas.weapons.length)],
      ["species", String(atlas.species.length)],
      ["entities", String(atlas.entities.length)],
      ["version", version]
    ])
  ]
  for (const statement of statements) {
    if (statement.includes(STATEMENT_SEPARATOR)) throw new Error("A value contains the statement separator")
  }
  return statements.join(STATEMENT_SEPARATOR) + "\n"
}
