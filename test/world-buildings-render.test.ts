/**
 * The 3D world's building rendering (card text and extrusion), split from the
 * pipeline's buildings test when the pipeline moved to `pipeline/`. Goes away
 * with `src/world` once `atlas-world` ports it.
 */
import { describe, expect, test } from "bun:test"
import { HeightKind } from "../src/world/format.ts"
import { heightStatus, heightText } from "../src/world/buildingText.ts"
import { buildingGeometry, insideFootprint } from "../src/world/meshes.ts"
import { toWorldBuilding } from "../pipeline/world/buildings.ts"

describe("world buildings", () => {
  test("the card words each height by how it is known", () => {
    expect(heightText(191.4, HeightKind.counterpart)).toContain("About 191 m")
    expect(heightText(4, HeightKind.unknown)).toContain("unknown")
    expect(heightStatus(HeightKind.places)).toBe("lower bound")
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
