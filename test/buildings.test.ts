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
import { type BuildingsFile, buildingProblems, BuildingsFile as BuildingsFileSchema, footprintProblems, heightProblems } from "../src/domain/Buildings.ts"
import { HeightKind, METRES_PER_DEGREE, UNKNOWN_HEIGHT } from "../src/world/format.ts"
import { heightStatus, heightText } from "../src/world/buildingText.ts"
import { buildingGeometry, insideFootprint } from "../src/world/meshes.ts"
import { applyHeights, buildingFiles, dedupe, heightFiles, loadBuildings, loadHeights, PODIUM_RATIO, roofEvidence, toWorldBuilding } from "../scripts/world/buildings.ts"
import { parseGtamaplib } from "../scripts/buildings-heights.ts"
import { isBuilding, roadCover } from "../scripts/buildings-trace.ts"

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

describe("data/buildings/heights", () => {
  test("every heights file decodes and passes the contract", async () => {
    const files = heightFiles(`${root}data/buildings/heights`)
    expect(files.length).toBeGreaterThan(0)
    expect(await loadHeights(context, files)).toHaveLength(files.length)
  })

  test("a height is one of above-ground or above-sea, with a status and a note", () => {
    const one = (h: Record<string, unknown>) => heightProblems({ source: "community", heights: [{ id: "community:a", at: [0, 0], status: "estimated", note: "measured in game", ...h } as never] }, context)
    expect(one({ height: 30 })).toEqual([])
    expect(one({ top: 30 })).toEqual([])
    expect(one({})[0]).toContain("exactly one")
    expect(one({ height: 30, top: 32 })[0]).toContain("exactly one")
    expect(one({ height: 30, status: "unknown" })[0]).toContain("not evidence")
    expect(one({ height: 30, note: "" })[0]).toContain("note")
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

  test("an unknown height stands one storey, flagged unknown", () => {
    const b = toWorldBuilding({ id: "community:a", footprint: square(0, 0, 20), height: { status: "unknown" }, base: 3 }, () => 0)
    expect(b.known).toBe(false)
    expect(b.z).toBe(3)
    expect(b.height).toBe(UNKNOWN_HEIGHT)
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

  const plain = (x: number, y: number, size: number, base = 0) => toWorldBuilding({ id: "community:x", footprint: square(x, y, size), height: { status: "unknown" }, base }, () => 0)

  test("evidence on a footprint gives it a height: measured beats estimated, a roof point counts from the base", () => {
    const { buildings, raised } = applyHeights([plain(0, 0, 30, 2), plain(100, 0, 30)], [
      { x: 15, y: 15, height: 60, status: "estimated" },
      { x: 16, y: 16, top: 52, status: "community-reported" },
      { x: 131, y: 15, height: 20, status: "estimated" }, // 1 m outside the edge: still this building's
      { x: 300, y: 300, height: 90, status: "confirmed" } // on no footprint
    ])
    expect(raised).toBe(2)
    expect(buildings[0]).toMatchObject({ height: 50, known: true })
    expect(buildings[1]).toMatchObject({ height: 20, known: true })
  })

  test("each height carries how it is known and the game's name, which the card words", () => {
    const named = toWorldBuilding({ id: "community:n", footprint: square(0, 0, 30), height: { status: "unknown" }, name: "Heath Tower" }, () => 0)
    expect(named).toMatchObject({ kind: HeightKind.unknown, name: "Heath Tower" })
    const { buildings } = applyHeights([plain(0, 0, 30), plain(100, 0, 30)], [
      { x: 15, y: 15, height: 60, status: "estimated", name: "Piker Financial Center" },
      { x: 115, y: 15, top: 40, status: "community-reported" }
    ])
    expect(buildings[0]).toMatchObject({ kind: HeightKind.counterpart, name: "Piker Financial Center" })
    expect(buildings[1]).toMatchObject({ kind: HeightKind.measured, name: "" })
    expect(roofEvidence([plain(0, 0, 30)], [{ x: 10, y: 10, z: 30 }]).buildings[0]!.kind).toBe(HeightKind.places)
    expect(heightText(191.4, HeightKind.counterpart)).toContain("About 191 m")
    expect(heightText(4, HeightKind.unknown)).toContain("unknown")
    expect(heightStatus(HeightKind.places)).toBe("lower bound")
  })

  test("a place on a podium or a complex does not raise it", () => {
    const podium = plain(0, 0, 100)
    const { buildings, podiums } = applyHeights([podium], [{ x: 70, y: 70, height: 150, area: 900, status: "estimated" }])
    expect(roofEvidence(buildings, [{ x: 10, y: 10, z: 80 }], podiums).raised).toBe(0)
    // Over MAX_BLOCK with no plan area: neither the point nor places raise it.
    const complex = plain(0, 0, 100)
    const point = applyHeights([complex], [{ x: 50, y: 50, top: 90, status: "community-reported" }])
    expect(point.raised).toBe(0)
    expect(roofEvidence(point.buildings, [{ x: 10, y: 10, z: 80 }], point.podiums).raised).toBe(0)
  })

  test("street-level evidence is ignored and a recorded height is kept", () => {
    const known = toWorldBuilding({ id: "community:k", footprint: square(0, 0, 30), height: { value: 12, status: "confirmed" } }, () => 0)
    const { buildings } = applyHeights([known, plain(100, 0, 30)], [{ x: 15, y: 15, height: 80, status: "estimated" }, { x: 115, y: 15, top: 2, status: "estimated" }])
    expect(buildings[0]!.height).toBe(12)
    expect(buildings[1]!.known).toBe(false)
  })

  test("a footprint far larger than its evidence's plan area is a podium with a tower on it", () => {
    const podium = plain(0, 0, 100)
    const { buildings } = applyHeights([podium], [{ x: 70, y: 70, height: 150, area: 900, status: "estimated" }])
    expect(buildings).toHaveLength(2)
    expect(buildings[0]!.known).toBe(false)
    const tower = buildings[1]!
    expect(tower).toMatchObject({ height: 150, known: true })
    // A 30 m copy of the podium's outline, around the evidence, inside the podium.
    const coords = Array.from(tower.footprint)
    const xs = coords.filter((_, i) => i % 2 === 0)
    const ys = coords.filter((_, i) => i % 2 === 1)
    expect(Math.max(...xs) - Math.min(...xs)).toBeCloseTo(30, 0)
    expect(Math.min(...xs, ...ys)).toBeGreaterThanOrEqual(-0.01)
    expect(Math.max(...xs, ...ys)).toBeLessThanOrEqual(100.01)
    expect(insideFootprint(tower.footprint, 70, 70)).toBe(true)
    // Within the ratio it is one block.
    expect(applyHeights([plain(0, 0, 40)], [{ x: 20, y: 20, height: 50, area: (40 * 40) / PODIUM_RATIO + 1, status: "estimated" }]).buildings).toHaveLength(1)
  })

  test("two sources tracing one building keep one footprint: a recorded height first, then the larger", () => {
    const traced = plain(0, 0, 30)
    const bigger = plain(-2, -2, 34)
    const measured = toWorldBuilding({ id: "community:m", footprint: square(1, 1, 28), height: { value: 40, status: "confirmed" } }, () => 0)
    expect(dedupe([traced, bigger]).buildings).toEqual([bigger])
    expect(dedupe([traced, bigger, measured]).buildings).toEqual([measured])
    expect(dedupe([traced, plain(60, 0, 30)]).dropped).toBe(0)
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

describe("height and footprint sources", () => {
  test("gtamaplib: live triangulated points, not commented ones or single-view guesses", () => {
    const points = parseGtamaplib([
      "landmarks = {",
      '    "1800 Club": (-336.786, 1029.407, 161.576),  # d=0.892 via Vice City Postcard & Vice City 03 (Basketball)',
      '    #"Asia Brickell Key": (-102.538, -863.761, 184.052),  # d=0.885 via Skyline & Vice Beach (B)',
      '    "Alligator A (F)": (-3777.679, -4037.743, 0.000),  # via Grassrivers 04 (Police Chase)',
      "}"
    ].join("\n"))
    expect(points).toEqual([{ name: "1800 Club", x: -336.786, y: 1029.407, z: 161.576, miss: 0.892, via: "Vice City Postcard & Vice City 03 (Basketball)" }])
  })

  test("the day map's building fill is told from ground, roads and water", () => {
    expect(isBuilding(150, 166, 191)).toBe(true) // fill
    expect(isBuilding(173, 186, 204)).toBe(true) // lighter roof
    expect(isBuilding(157, 163, 175)).toBe(false) // ground
    expect(isBuilding(208, 208, 216)).toBe(false) // road
    expect(isBuilding(74, 160, 185)).toBe(false) // water
  })

  test("a shape lying along a road is a carriageway, not a building", () => {
    const onRoad = roadCover([{ half: 7, points: [[0, 0], [200, 0]] }])
    expect(onRoad([[10, -4], [100, -4], [100, 4], [10, 4]])).toBe(true)
    expect(onRoad([[10, 20], [60, 20], [60, 60], [10, 60]])).toBe(false)
  })
})
