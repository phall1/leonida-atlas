import { describe, expect, test } from "bun:test"
import { constellation, project, type Feature } from "../src/lab/flamingo-sky/sky.ts"

const feature = (id: string, x: number, y: number, category = "cocaine-flamingos"): Feature => ({
  id, geometry: { coordinates: [x, y] }, properties: { category, name: id }
})

describe("flamingo sky", () => {
  test("filters other categories, preserves orientation and handles empty data", () => {
    expect(project([])).toEqual([])
    const stars = project([feature("a", 0, 0), feature("b", 10, 20), feature("c", 2, 2, "other")])
    expect(stars).toHaveLength(2)
    expect(stars[0]!.x).toBeLessThan(stars[1]!.x)
    expect(stars[0]!.y).toBeGreaterThan(stars[1]!.y)
  })
  test("a seed gives a reproducible connected chart regardless of input order", () => {
    const stars = project(Array.from({ length: 30 }, (_, i) => feature(`${i}`, i, i * i)))
    const chart = constellation(stars, "hello")
    expect(chart).toEqual(constellation([...stars].reverse(), "hello"))
    expect(chart.stars).toHaveLength(18)
    expect(chart.edges).toHaveLength(17)
    expect(constellation(stars, "another").stars).not.toEqual(chart.stars)
    expect(constellation([], "hello").edges).toEqual([])
  })
})
