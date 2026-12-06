/**
 * Builds `public/data/scene3d.json` for the 3D view: every place with a known
 * height, and the coastline and roads from the traced basemap, in scene units
 * (game metres / SCALE, centred on the map, Y up). Run by `bun run assets`.
 */
import { mkdir } from "node:fs/promises"

const SCALE = 50
const METRES_PER_DEGREE = 111319.490793

type Position = { readonly x: number; readonly y: number; readonly z?: number }
type Atlas = {
  readonly layers: ReadonlyArray<{ readonly id: string; readonly color: string }>
  readonly categories: ReadonlyArray<{ readonly id: string; readonly layer: string }>
  readonly places: ReadonlyArray<{ readonly category: string; readonly position: Position }>
}
type Lines = { readonly features: ReadonlyArray<{ readonly geometry: { readonly type: string; readonly coordinates: any }; readonly properties: Record<string, unknown> }> }

const atlas = (await Bun.file("data/atlas.json").json()) as Atlas
const meta = (await Bun.file("public/basemap/meta.json").json()) as { bounds: { minX: number; minY: number; maxX: number; maxY: number } }
const roads = (await Bun.file("public/basemap/roads.geojson").json()) as Lines
const land = (await Bun.file("public/basemap/land.geojson").json()) as Lines

const cx = (meta.bounds.minX + meta.bounds.maxX) / 2
const cy = (meta.bounds.minY + meta.bounds.maxY) / 2
const round = (v: number) => Math.round(v * 100) / 100
/** Game metres to scene units: x east, y up (height, doubled so relief reads), z south. */
const toScene = (x: number, y: number, z: number) => [round((x - cx) / SCALE), round((z * 2) / SCALE), round(-(y - cy) / SCALE)]
const fromDegrees = ([lng, lat]: ReadonlyArray<number>) => [lng! * METRES_PER_DEGREE, lat! * METRES_PER_DEGREE] as const

/** A polyline as segment pairs, which one line node draws in a single call. */
const segments = (coords: ReadonlyArray<ReadonlyArray<number>>, z: number, out: Array<number>) => {
  for (let i = 1; i < coords.length; i++) {
    const [ax, ay] = fromDegrees(coords[i - 1]!)
    const [bx, by] = fromDegrees(coords[i]!)
    out.push(...toScene(ax, ay, z), ...toScene(bx, by, z))
  }
}

const roadsByClass: Record<"major" | "minor", Array<number>> = { major: [], minor: [] }
for (const f of roads.features) {
  const cls = f.properties.class === "major" ? "major" : "minor"
  if (f.properties.class === "track") continue
  segments(f.geometry.coordinates, Number(f.properties.z ?? 0), roadsByClass[cls])
}

const coast: Array<number> = []
for (const f of land.features) {
  const rings = f.geometry.type === "Polygon" ? [f.geometry.coordinates[0]] : f.geometry.coordinates.map((p: any) => p[0])
  for (const ring of rings) segments(ring, 0, coast)
}

const layerOf = new Map(atlas.categories.map((c) => [c.id, c.layer]))
const layerIndex = new Map(atlas.layers.map((l, i) => [l.id, i]))
const places: Array<number> = []
const layers: Array<number> = []
for (const p of atlas.places) {
  if (p.position.z === undefined) continue
  const layer = layerIndex.get(layerOf.get(p.category) ?? "")
  if (layer === undefined) continue
  places.push(...toScene(p.position.x, p.position.y, p.position.z))
  layers.push(layer)
}

await mkdir("public/data", { recursive: true })
const out = {
  scale: SCALE,
  center: { x: cx, y: cy },
  layers: atlas.layers.map((l) => ({ id: l.id, color: l.color })),
  coast,
  major: roadsByClass.major,
  minor: roadsByClass.minor,
  places,
  placeLayers: layers
}
await Bun.write("public/data/scene3d.json", JSON.stringify(out))
console.log(`scene3d: ${layers.length} places, ${(roadsByClass.major.length + roadsByClass.minor.length) / 6} road segments, ${coast.length / 6} coast segments`)
