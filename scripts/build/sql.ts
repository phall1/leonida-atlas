import { STATEMENT_SEPARATOR } from "../../src/atlas/Store.ts"
import type { AtlasData } from "../../src/domain/Atlas.ts"

export { STATEMENT_SEPARATOR }

const q = (value: string | number | null | undefined): string => {
  if (value === null || value === undefined) return "NULL"
  if (typeof value === "number") return Number.isFinite(value) ? String(value) : "NULL"
  return `'${value.replace(/'/g, "''")}'`
}

const inserts = (table: string, columns: ReadonlyArray<string>, rows: ReadonlyArray<ReadonlyArray<string | number | null | undefined>>) => {
  const out: Array<string> = []
  for (let i = 0; i < rows.length; i += 40) {
    const chunk = rows.slice(i, i + 40).map((row) => `(${row.map(q).join(",")})`)
    out.push(`INSERT INTO ${table} (${columns.join(",")}) VALUES\n${chunk.join(",\n")};`)
  }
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
  const tables = ["meta", "sources", "layers", "categories", "regions", "places", "places_fts", "vehicles", "weapons", "species"]
  const statements: Array<string> = [
    ...tables.map((t) => `DROP TABLE IF EXISTS ${t};`),
    ...schema.replace(/--[^\n]*\n/g, "\n").split(";").map((s) => s.trim()).filter(Boolean).map((s) => `${s};`),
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
    ...inserts(
      "vehicles",
      ["id", "name", "make", "model", "class", "type", "swankness", "spawn_count", "json"],
      atlas.vehicles.map((v) => [v.id, v.name, v.make ?? null, v.model, v.vehicleClass, v.type, v.swankness ?? null, v.spawnCount, JSON.stringify(v)])
    ),
    ...inserts("weapons", ["id", "name", "class", "json"], atlas.weapons.map((w) => [w.id, w.name, w.weaponClass, JSON.stringify(w)])),
    ...inserts("species", ["id", "name", "grp", "json"], atlas.species.map((s) => [s.id, s.name, s.group, JSON.stringify(s)])),
    ...inserts("meta", ["key", "value"], [
      ["builtAt", atlas.builtAt],
      ["vehicles", String(atlas.vehicles.length)],
      ["weapons", String(atlas.weapons.length)],
      ["species", String(atlas.species.length)],
      ["version", version]
    ])
  ]
  for (const statement of statements) {
    if (statement.includes(STATEMENT_SEPARATOR)) throw new Error("A value contains the statement separator")
  }
  return statements.join(STATEMENT_SEPARATOR) + "\n"
}
