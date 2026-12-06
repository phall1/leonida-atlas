import { expect, test } from "bun:test"
import { Roads } from "../src/atlas/Roads.ts"

test("repeated road searches preserve direction, snapping and disconnected results", () => {
  const roads = new Roads({
    unit: "dm",
    xy: [0, 0, 100, 0, 200, 0, 500, 0, 600, 0],
    offsets: [0, 1, 2, 2, 3, 4],
    targets: [1, 2, 4, 3]
  })
  const a = { x: 0, y: 0 }
  const b = { x: 10, y: 0 }
  const c = { x: 60, y: 0 }
  const forward = { distance: 10, path: [[0, 0], [10, 0]], offRoad: 0 } as const
  expect(roads.route(a, b)).toEqual(forward)
  expect(roads.route(b, a)?.path).toEqual([[10, 0], [0, 0]])
  expect(roads.route(a, c)).toBeUndefined()
  // Node 2 has no outgoing edges, so it isn't a snap target.
  expect(roads.route(a, { x: 20, y: 0 })).toEqual({ ...forward, distance: 20, offRoad: 10 })
  expect(roads.route(a, b)).toEqual(forward)
})
