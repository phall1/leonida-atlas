/**
 * Recorded buildings: every file in `data/buildings/` passes the contract the
 * world build enforces, and the contract, importer and extrusion behave. The
 * shapes below are synthetic test geometry, not map data.
 */
import { describe, expect, test } from "bun:test"
import { mkdtempSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { Schema } from "effect"
import { type BuildingsFile, buildingProblems, BuildingsFile as BuildingsFileSchema, footprintProblems } from "../src/domain/Buildings.ts"
import { METRES_PER_DEGREE } from "../src/world/format.ts"
import { buildingGeometry, insideFootprint } from "../src/world/meshes.ts"
import { buildingFiles, loadBuildings, roofEvidence, toWorldBuilding } from "../scripts/world/buildings.ts"

const root = new URL("../", import.meta.url).pathname
const atlas = (await Bun.file(`${root}data/atlas.json`).json()) as { sources: Array<{ id: string }>; places: Array<{ id: string }> }
const context = { sources: new Set(atlas.sources.map((s) => s.id)), places: new Set(atlas.places.map((p) => p.id)) }

const square = (x: number, y: number, s: number) => [[x, y], [x + s, y], [x + s, y + s], [x, y + s]] as Array<[number, number]>
const file = (buildings: BuildingsFile["buildings"]): BuildingsFile => ({ source: "community", buildings })

describe("data/buildings", () => {
  test("every file decodes and passes the contract", async () => {
    const files = buildingFiles(`${root}data/buildings`)
    expect(await loadBuildings(context, files)).toHaveLength(files.length)
  })
})

describe("building contract", () => {
  test("a sound building has no problems", () => {
    expect(buildingProblems(file([{ id: "community:a", footprint: square(0, 0, 20), height: { value: 30, status: "community-reported" } }]), context)).toEqual([])
    expect(buildingProblems(file([{ id: "community:b", footprint: square(0, 0, 20), height: { status: "unknown" } }]), context)).toEqual([])
  })

  test("a height's value and status agree", () => {
    expect(buildingProblems(file([{ id: "community:a", footprint: square(0, 0, 20), height: { value: 30, status: "unknown" } }]), context)).toHaveLength(1)
    expect(buildingProblems(file([{ id: "community:a", footprint: square(0, 0, 20), height: { status: "estimated" } }]), context)).toHaveLength(1)
  })

  test("ids, sources, places and duplicates are checked", () => {
    expect(buildingProblems({ source: "nobody", buildings: [] }, context)[0]).toContain("unknown source")
    const twice = file([
      { id: "community:a", footprint: square(0, 0, 20), height: { status: "unknown" } },
      { id: "community:a", footprint: square(50, 0, 20), height: { status: "unknown" }, place: "no-such-place" }
    ])
    const problems = buildingProblems(twice, context)
    expect(problems.some((p) => p.includes("duplicate id"))).toBe(true)
    expect(problems.some((p) => p.includes("unknown place"))).toBe(true)
    expect(buildingProblems(file([{ id: "other:a", footprint: square(0, 0, 20), height: { status: "unknown" } }]), context)[0]).toContain("ids look like")
  })

  test("footprints are open, inside Leonida, of real size and simple", () => {
    expect(footprintProblems([[0, 0], [1, 0]])).toHaveLength(1)
    expect(footprintProblems([...square(0, 0, 20), [0, 0]])[0]).toContain("leave the ring open")
    expect(footprintProblems(square(50_000, 0, 20))[0]).toContain("outside Leonida")
    expect(footprintProblems(square(0, 0, 1))[0]).toContain("smaller")
    expect(footprintProblems([[0, 0], [20, 20], [20, 0], [0, 20]])).toContain("footprint crosses itself")
  })

  test("the schema rejects a malformed file", () => {
    expect(() => Schema.decodeUnknownSync(BuildingsFileSchema)({ source: "community", buildings: [{ id: "community:a", footprint: [[0]], height: { status: "unknown" } }] })).toThrow()
  })
})

describe("world buildings", () => {
  test("a clockwise footprint is turned counter-clockwise and stands on the ground", () => {
    const b = toWorldBuilding({ id: "community:a", footprint: [...square(0, 0, 20)].reverse(), height: { value: 30, status: "estimated" } }, (x) => 5 + x / 100)
    expect(b.z).toBeCloseTo(5)
    expect(b.known).toBe(true)
    let area = 0
    for (let i = 0; i < 4; i++) area += b.footprint[i * 2]! * b.footprint[((i + 1) % 4) * 2 + 1]! - b.footprint[((i + 1) % 4) * 2]! * b.footprint[i * 2 + 1]!
    expect(area).toBeGreaterThan(0)
  })

  test("an unknown height is a low plate, flagged unknown", () => {
    const b = toWorldBuilding({ id: "community:a", footprint: square(0, 0, 20), height: { status: "unknown" }, base: 3 }, () => 0)
    expect(b.known).toBe(false)
    expect(b.z).toBe(3)
    expect(b.height).toBeLessThan(2)
  })

  test("a place recorded on an unknown-height building raises it to that place, never higher", () => {
    const plate = toWorldBuilding({ id: "community:a", footprint: square(0, 0, 20), height: { status: "unknown" }, base: 2 }, () => 0)
    const known = toWorldBuilding({ id: "community:b", footprint: square(100, 0, 20), height: { value: 10, status: "estimated" }, base: 0 }, () => 0)
    const { buildings, raised } = roofEvidence([plate, known], [
      { x: 10, y: 10, z: 42 },
      { x: 30, y: 10, z: 90 }, // outside the footprint
      { x: 110, y: 10, z: 80 } // a recorded height is kept
    ])
    expect(raised).toBe(1)
    expect(buildings[0]).toMatchObject({ height: 40, known: true })
    expect(buildings[1]).toMatchObject({ height: 10 })
    const street = roofEvidence([plate], [{ x: 10, y: 10, z: 3 }])
    expect(street.buildings[0]!.known).toBe(false)
  })

  test("extrusion makes a wall per edge and a triangulated roof", () => {
    const b = toWorldBuilding({ id: "community:l", footprint: [[0, 0], [30, 0], [30, 10], [10, 10], [10, 30], [0, 30]], height: { value: 12, status: "estimated" } }, () => 0)
    const g = buildingGeometry([b])
    // 6 walls × 2 triangles, and an L-shaped roof of 4 triangles.
    expect(g.getIndex()!.count / 3).toBe(12 + 4)
    expect(g.getAttribute("building").count).toBe(6 * 4 + 6)
    expect(insideFootprint(b.footprint, 5, 25)).toBe(true)
    expect(insideFootprint(b.footprint, 20, 20)).toBe(false)
  })
})

describe("buildings:import", () => {
  const run = async (geojson: unknown, ...flags: Array<string>) => {
    const dir = mkdtempSync(join(tmpdir(), "buildings-"))
    await Bun.write(join(dir, "in.geojson"), JSON.stringify(geojson))
    const out = join(dir, "out.json")
    const proc = Bun.spawnSync(["bun", "scripts/buildings-import.ts", join(dir, "in.geojson"), "--source", "community", "--out", out, ...flags], { cwd: root })
    return { code: proc.exitCode, stderr: proc.stderr.toString(), out: (await Bun.file(out).exists()) ? ((await Bun.file(out).json()) as BuildingsFile) : undefined }
  }
  const polygon = (props: Record<string, unknown>) => ({
    type: "Feature",
    properties: props,
    geometry: { type: "Polygon", coordinates: [[...square(100, 200, 25), [100, 200] as [number, number]].map(([x, y]) => [x / METRES_PER_DEGREE, y / METRES_PER_DEGREE])] }
  })

  test("converts traced polygons to game metres", async () => {
    const { code, out } = await run({ type: "FeatureCollection", features: [polygon({ id: "Tower One", height: 40 })] }, "--status", "community-reported")
    expect(code).toBe(0)
    const b = out!.buildings[0]!
    expect(b.id).toBe("community:tower-one")
    expect(b.footprint).toHaveLength(4)
    expect(b.footprint[0]![0]).toBeCloseTo(100, 1)
    expect(b.height).toEqual({ value: 40, status: "community-reported" })
  })

  test("a height without a status is refused, not guessed", async () => {
    const { code, stderr, out } = await run({ type: "FeatureCollection", features: [polygon({ height: 40 })] })
    expect(code).toBe(1)
    expect(stderr).toContain("height_status")
    expect(out).toBeUndefined()
  })

  test("a footprint without a height is recorded as unknown", async () => {
    const { code, out } = await run({ type: "FeatureCollection", features: [polygon({ name: "Hangar" })] })
    expect(code).toBe(0)
    expect(out!.buildings[0]!.height).toEqual({ status: "unknown" })
  })
})
