import { expect, test } from "bun:test"
import { Effect, Schema } from "effect"
import { makeTour } from "../src/atlas/PlannerTour.ts"
import { Roads } from "../src/atlas/Roads.ts"
import { TourParams, TourResult } from "../src/domain/PlannerTour.ts"
import { PlaceNotFound, type PlaceHit } from "../src/domain/Queries.ts"

// U-shaped road, with an isolated two-node island. The nearest stop by
// straight line ("end") is the farthest stop along the road.
const roads = new Roads({
  unit: "dm",
  xy: [0, 0, 0, 1000, 100, 1000, 100, 0, 4000, 0, 4010, 0],
  offsets: [0, 1, 2, 3, 4, 5, 6],
  targets: [1, 2, 3, 2, 5, 4]
})
const from = { x: 0, y: 0 }
function hit(id: string, x: number, y: number): PlaceHit {
  return {
    place: { id, name: id, position: { x, y }, area: [], category: "cards", attributes: {}, tags: [], sources: ["fixture"], confidence: "community" },
    url: `/places/${id}`, categoryName: "Cards", layer: "collectibles"
  }
}
const stops = [hit("bend", 0, 100), hit("corner", 10, 100), hit("end", 10, 0), hit("island", 400, 0)]
const tour = makeTour(Effect.succeed(roads), (id) => {
  const stop = stops.find((s) => s.place.id === id)
  return stop ? Effect.succeed({ hit: stop }) : Effect.fail(new PlaceNotFound({ id }))
})

test("optimizes the open tour on road distances and reports provenance and time assumptions", () => {
  const result = Effect.runSync(tour({ from, stopIds: ["end", "corner", "bend", "end"] }))
  expect(Schema.is(TourResult)(result)).toBe(true)
  expect(result.stops.map((s) => s.place.id)).toEqual(["bend", "corner", "end"])
  expect(result.distance).toBe(210)
  expect(result.seconds).toBe(Math.round(210 / 24))
  expect(result.stops[0]?.place.sources).toEqual(["fixture"])
  expect(result.status).toBe("estimated")
  expect(result.caveat).toContain("24 m/s")
  expect(result.legs.at(-1)?.path).toEqual([[10, 100], [10, 0]])
})

test("includes the return leg, deduplicates found stops, and ignores unrelated progress", () => {
  const result = Effect.runSync(tour({ from, stopIds: ["place:end", "missing", "place:missing"], foundIds: ["place:missing", "unrelated"], roundTrip: true }))
  expect(result.skippedFoundIds).toEqual(["missing"])
  expect(result.legs.map(({ fromId, toId }) => [fromId, toId])).toEqual([[null, "end"], ["end", null]])
  expect(result.distance).toBe(420)
  expect(result.legs[1]?.path).toEqual([...result.legs[0]!.path].reverse())
})

test("all-found tour does not load the graph or look up skipped IDs", () => {
  const empty = makeTour(Effect.die("unexpected road lookup"), () => Effect.die("unexpected place lookup"))
  const result = Effect.runSync(empty({ from, stopIds: ["old-id"], foundIds: ["old-id"], roundTrip: true }))
  expect(result.legs).toEqual([])
  expect(result.stops).toEqual([])
  expect(result.distance).toBe(0)
})

test("rejects missing or disconnected stops rather than dropping them", () => {
  expect(Effect.runSync(Effect.flip(tour({ from, stopIds: ["end", "missing"] })))._tag).toBe("PlaceNotFound")
  expect(Effect.runSync(Effect.flip(tour({ from, stopIds: ["bend", "island"] })))._tag).toBe("NoRoute")
})

test("enforces the stop cap in the schema and direct service", () => {
  const params = { from, stopIds: Array<string>(9).fill("end") }
  expect(Schema.is(TourParams)(params)).toBe(false)
  expect(Effect.runSync(Effect.flip(tour(params)))._tag).toBe("NoRoute")
})

test("finds the global optimum when taking the closest road stop first would cost more", () => {
  const line = new Roads({ unit: "dm", xy: [-300, 0, 0, 0, 100, 0, 500, 0], offsets: [0, 1, 2, 3, 4], targets: [1, 2, 3, 2] })
  const optimize = makeTour(Effect.succeed(line), (id) => Effect.succeed({ hit: hit(id, Number(id), 0) }))
  const result = Effect.runSync(optimize({ from, stopIds: ["10", "50", "-30"] }))
  expect(result.stops.map((s) => s.place.id)).toEqual(["-30", "10", "50"])
  expect(result.distance).toBe(110)
})

test("leg paths include off-road connectors at the actual endpoints", () => {
  const origin = { x: 2, y: 1 }
  const result = Effect.runSync(tour({ from: origin, stopIds: ["bend"], roundTrip: true }))
  expect(result.legs[0]!.path[0]).toEqual([2, 1])
  expect(result.legs[1]!.path.at(-1)).toEqual([2, 1])
  expect(result.distance).toBeCloseTo(2 * (100 + Math.hypot(2, 1)))
})
