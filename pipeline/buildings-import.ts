/**
 * Converts traced building footprints (GeoJSON) into a buildings file
 * (`data/buildings/<source>.json`, see `pipeline/domain/Buildings.ts`), checks it and
 * prints what it found. Coordinates follow the basemap: lng = x / 111319.49,
 * lat = y / 111319.49 (trace over /basemap in QGIS or any GIS tool).
 *
 *   bun run buildings:import traced.geojson --source community [--status community-reported] [--out data/buildings/community.json]
 *   bun run buildings:import surface.json --source open-gta6-map --crs open-gta6-map --layer building --skip-invalid
 *
 * `--crs` names the input coordinates: `lnglat` (the default, the basemap's)
 * or `open-gta6-map` (that project's map units: game x = u·32 − 16384,
 * y = 16384 − v·32). `--layer` keeps features whose `layer` property matches.
 * `--skip-invalid` drops footprints that fail the contract and lists them,
 * instead of refusing the file. A feature without an `id` is named by its
 * centroid, so ids survive the source reordering its features.
 *
 * Polygon and MultiPolygon features become buildings; holes are dropped.
 * Feature properties read: `id`, `name`, `place`, `base` (metres), `height`
 * (metres) and `height_status`. A height without a status takes `--status`;
 * with neither the import stops, because a height's provenance is not guessed.
 */
import { Schema } from "effect"
import { type Building, BuildingHeight, type BuildingsFile, buildingProblems } from "./domain/Buildings.ts"
import { Verification } from "./domain/Knowledge.ts"
import { ATLAS_JSON, BUILDINGS } from "./paths.ts"
import { METRES_PER_DEGREE } from "./world/format.ts"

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
const out = flag("out") ?? `${BUILDINGS}/${source}.json`

type Feature = { readonly id?: string | number; readonly geometry: { readonly type: string; readonly coordinates: any } | null; readonly properties: Record<string, unknown> | null }
const collection = (await Bun.file(input).json()) as { readonly features: ReadonlyArray<Feature> }

const slug = (v: unknown) => String(v).toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "")
const CRS: Record<string, (p: ReadonlyArray<number>) => readonly [number, number]> = {
  lnglat: ([lng, lat]) => [lng! * METRES_PER_DEGREE, lat! * METRES_PER_DEGREE],
  "open-gta6-map": ([u, v]) => [u! * 32 - 16384, 16384 - v! * 32]
}
const crs = CRS[flag("crs") ?? "lnglat"]
if (!crs) {
  console.error(`--crs must be one of: ${Object.keys(CRS).join(", ")}`)
  process.exit(2)
}
const layer = flag("layer")
const skipInvalid = args.includes("--skip-invalid")
const round = (v: number) => Math.round(v * 100) / 100
const toMetres = (p: ReadonlyArray<number>) => {
  const [x, y] = crs(p)
  return [round(x), round(y)] as const
}
const openRing = (ring: ReadonlyArray<ReadonlyArray<number>>) => {
  const pts = ring.map(toMetres)
  const [first, last] = [pts[0], pts.at(-1)]
  return first && last && first[0] === last[0] && first[1] === last[1] ? pts.slice(0, -1) : pts
}
const outerRings = (g: NonNullable<Feature["geometry"]>): Array<ReadonlyArray<ReadonlyArray<number>>> =>
  g.type === "Polygon" ? [g.coordinates[0]] : g.type === "MultiPolygon" ? g.coordinates.map((p: Array<unknown>) => p[0]) : []

const errors: Array<string> = []
const buildings: Array<Building> = []
const used = new Set<string>()
/** A unique id: the feature's own, else its centroid in metres. */
const idFor = (named: unknown, ring: ReadonlyArray<readonly [number, number]>) => {
  const cx = ring.reduce((a, p) => a + p[0], 0) / ring.length
  const cy = ring.reduce((a, p) => a + p[1], 0) / ring.length
  const base = typeof named === "string" || typeof named === "number" ? slug(named) : `${cx < 0 ? "w" : "e"}${Math.abs(Math.round(cx))}-${cy < 0 ? "s" : "n"}${Math.abs(Math.round(cy))}`
  let id = `${source}:${base}`
  for (let k = 2; used.has(id); k++) id = `${source}:${base}-${k}`
  used.add(id)
  return id
}
collection.features.forEach((f) => {
  if (!f.geometry) return
  const props = f.properties ?? {}
  if (layer !== undefined && props["layer"] !== layer) return
  const rings = outerRings(f.geometry)
  rings.forEach((ring) => {
    const footprint = openRing(ring)
    const id = idFor(props["id"] ?? f.id, footprint)
    const value = typeof props["height"] === "number" ? props["height"] : undefined
    const status = (props["height_status"] as string | undefined) ?? (value === undefined ? "unknown" : defaultStatus)
    if (status === undefined) {
      errors.push(`${id}: a height needs height_status or --status`)
      return
    }
    buildings.push({
      id,
      footprint,
      height: Schema.decodeUnknownSync(BuildingHeight)(value === undefined ? { status } : { value, status }),
      ...(typeof props["base"] === "number" ? { base: props["base"] } : {}),
      ...(typeof props["name"] === "string" ? { name: props["name"] } : {}),
      ...(typeof props["place"] === "string" ? { place: props["place"] } : {})
    })
  })
})

const atlas = (await Bun.file(ATLAS_JSON).json()) as { sources: Array<{ id: string }>; places: Array<{ id: string }> }
const context = { sources: new Set(atlas.sources.map((s) => s.id)), places: new Set(atlas.places.map((p) => p.id)) }
let kept = buildings
if (skipInvalid) {
  const dropped: Array<string> = []
  kept = buildings.filter((b) => {
    const own = buildingProblems({ source, buildings: [b] }, context)
    if (own.length > 0) dropped.push(...own)
    return own.length === 0
  })
  if (dropped.length > 0) console.warn(`skipped ${buildings.length - kept.length} footprints:\n  ${dropped.slice(0, 20).join("\n  ")}${dropped.length > 20 ? `\n  … ${dropped.length - 20} more` : ""}`)
}
const file: BuildingsFile = { $schema: "./schema.json", source, buildings: kept }
const problems = [...errors, ...buildingProblems(file, context)]
if (problems.length > 0) {
  console.error(`${problems.length} problems, nothing written:\n  ${problems.slice(0, 50).join("\n  ")}`)
  process.exit(1)
}
await Bun.write(out, `${JSON.stringify(file, null, 2)}\n`)
const known = kept.filter((b) => b.height.value !== undefined).length
console.log(`${out}: ${kept.length} buildings, ${known} with a height. Run bun run world:build to see them in 3D.`)
