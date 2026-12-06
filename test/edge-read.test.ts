import { expect, test } from "bun:test"
import { Roads } from "../src/atlas/Roads.ts"
import { Atlas } from "../src/atlas/Atlas.ts"
import type { AtlasData } from "../src/domain/Atlas.ts"
import { root, runAtlas } from "./harness.ts"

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

test("area uses the exact circle and finds the nearest named area even outside the map", async () => {
  const data = (await Bun.file(`${root}data/atlas.json`).json()) as AtlasData
  const center = { x: 1400, y: 2800 }
  const radius = 5000
  const counts = new Map<string, number>()
  for (const place of data.places) {
    const dx = place.position.x - center.x
    const dy = place.position.y - center.y
    if (dx * dx + dy * dy <= radius * radius) counts.set(place.category, (counts.get(place.category) ?? 0) + 1)
  }
  const area = await runAtlas(Atlas.use((atlas) => atlas.area({ ...center, radius })))
  expect(new Map(area.counts.map((entry) => [entry.category, entry.count]))).toEqual(counts)

  const far = { x: 100_000, y: 120_000 }
  const distance = (place: AtlasData["places"][number]) => (place.position.x - far.x) ** 2 + (place.position.y - far.y) ** 2
  const nearest = data.places.filter((place) => place.area.length > 0).reduce((a, b) => distance(a) <= distance(b) ? a : b)
  expect((await runAtlas(Atlas.use((atlas) => atlas.area(far)))).area).toEqual(nearest.area)
})
