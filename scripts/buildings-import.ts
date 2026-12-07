/**
 * Converts traced building footprints (GeoJSON) into a buildings file
 * (`data/buildings/<source>.json`, see `src/domain/Buildings.ts`), checks it and
 * prints what it found. Coordinates follow the basemap: lng = x / 111319.49,
 * lat = y / 111319.49 (trace over /basemap in QGIS or any GIS tool).
 *
 *   bun run buildings:import traced.geojson --source community [--status community-reported] [--out data/buildings/community.json]
 *
 * Polygon and MultiPolygon features become buildings; holes are dropped.
 * Feature properties read: `id`, `name`, `place`, `base` (metres), `height`
 * (metres) and `height_status`. A height without a status takes `--status`;
 * with neither the import stops, because a height's provenance is not guessed.
 */
import { Schema } from "effect"
import { type Building, BuildingHeight, type BuildingsFile, buildingProblems } from "../src/domain/Buildings.ts"
import { Verification } from "../src/domain/Knowledge.ts"
import { METRES_PER_DEGREE } from "../src/world/format.ts"

const args = process.argv.slice(2)
const flag = (name: string) => {
  const i = args.indexOf(`--${name}`)
  return i >= 0 ? args[i + 1] : undefined
}
const input = args.find((a, i) => !a.startsWith("--") && !args[i - 1]?.startsWith("--"))
const source = flag("source")
if (!input || !source) {
  console.error("usage: bun run buildings:import <file.geojson> --source <source id> [--status <status>] [--out <file>]")
  process.exit(2)
}
const defaultStatus = flag("status")
if (defaultStatus !== undefined && !Schema.is(Verification)(defaultStatus)) {
  console.error(`--status must be one of: ${Verification.literals.join(", ")}`)
  process.exit(2)
}
const out = flag("out") ?? `data/buildings/${source}.json`

type Feature = { readonly id?: string | number; readonly geometry: { readonly type: string; readonly coordinates: any } | null; readonly properties: Record<string, unknown> | null }
const collection = (await Bun.file(input).json()) as { readonly features: ReadonlyArray<Feature> }

const slug = (v: unknown) => String(v).toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "")
const toMetres = ([lng, lat]: ReadonlyArray<number>) => [Math.round(lng! * METRES_PER_DEGREE * 100) / 100, Math.round(lat! * METRES_PER_DEGREE * 100) / 100] as const
const openRing = (ring: ReadonlyArray<ReadonlyArray<number>>) => {
  const pts = ring.map(toMetres)
  const [first, last] = [pts[0], pts.at(-1)]
  return first && last && first[0] === last[0] && first[1] === last[1] ? pts.slice(0, -1) : pts
}
const outerRings = (g: NonNullable<Feature["geometry"]>): Array<ReadonlyArray<ReadonlyArray<number>>> =>
  g.type === "Polygon" ? [g.coordinates[0]] : g.type === "MultiPolygon" ? g.coordinates.map((p: Array<unknown>) => p[0]) : []

const errors: Array<string> = []
const buildings: Array<Building> = []
collection.features.forEach((f, n) => {
  if (!f.geometry) return
  const props = f.properties ?? {}
  const rings = outerRings(f.geometry)
  rings.forEach((ring, k) => {
    const named = props["id"]
    const base = typeof named === "string" || typeof named === "number" ? String(named) : String(f.id ?? n + 1)
    const id = `${source}:${slug(rings.length > 1 ? `${base}-${k + 1}` : base)}`
    const value = typeof props["height"] === "number" ? props["height"] : undefined
    const status = (props["height_status"] as string | undefined) ?? (value === undefined ? "unknown" : defaultStatus)
    if (status === undefined) {
      errors.push(`${id}: a height needs height_status or --status`)
      return
    }
    buildings.push({
      id,
      footprint: openRing(ring),
      height: Schema.decodeUnknownSync(BuildingHeight)(value === undefined ? { status } : { value, status }),
      ...(typeof props["base"] === "number" ? { base: props["base"] } : {}),
      ...(typeof props["name"] === "string" ? { name: props["name"] } : {}),
      ...(typeof props["place"] === "string" ? { place: props["place"] } : {})
    })
  })
})

const file: BuildingsFile = { $schema: "./schema.json", source, buildings }
const atlas = (await Bun.file("data/atlas.json").json()) as { sources: Array<{ id: string }>; places: Array<{ id: string }> }
const problems = [...errors, ...buildingProblems(file, { sources: new Set(atlas.sources.map((s) => s.id)), places: new Set(atlas.places.map((p) => p.id)) })]
if (problems.length > 0) {
  console.error(`${problems.length} problems, nothing written:\n  ${problems.slice(0, 50).join("\n  ")}`)
  process.exit(1)
}
await Bun.write(out, `${JSON.stringify(file, null, 2)}\n`)
const known = buildings.filter((b) => b.height.value !== undefined).length
console.log(`${out}: ${buildings.length} buildings, ${known} with a height. Run bun run world:build to see them in 3D.`)
