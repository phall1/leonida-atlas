import { Effect } from "effect"
import { MAX_TOUR_STOPS, type TourLeg, type TourParams, type TourResult } from "../domain/PlannerTour.ts"
import { AVERAGE_SPEED, NoRoute, type AtlasUnavailable, type Near, type PlaceDetail, type PlaceNotFound } from "../domain/Queries.ts"
import { type Roads, type RouteResult, simplify } from "./Roads.ts"

// The existing graph is traversed in both directions. Compute each unordered
// pair once; retain its unrounded distance for ordering and geometry for legs.
function roadPairs(roads: Roads, points: ReadonlyArray<Near>) {
  const pairs = new Map<number, RouteResult>()
  const size = points.length
  for (let i = 0; i < size; i++) {
    for (let j = i + 1; j < size; j++) {
      const a = points[i]!
      const b = points[j]!
      const pair = a.x === b.x && a.y === b.y
        ? { distance: 0, path: [[a.x, a.y] as const], offRoad: 0 }
        : roads.route(a, b)
      if (!pair) return undefined
      pairs.set(i * size + j, pair)
    }
  }
  return (a: number, b: number) => pairs.get(Math.min(a, b) * size + Math.max(a, b))!
}

// Held–Karp: solve each (current stop, remaining stop set) once. Node 0
// is the origin; equal-cost alternatives prefer the earlier input stop.
function optimalOrder(count: number, pair: (a: number, b: number) => RouteResult, roundTrip: boolean) {
  const states = 1 << count
  const costs = new Float64Array((count + 1) * states).fill(NaN)
  const choices = new Uint8Array(costs.length)
  function cost(at: number, remaining: number): number {
    if (!remaining) return roundTrip ? pair(at, 0).distance : 0
    const state = at * states + remaining
    if (!Number.isNaN(costs[state]!)) return costs[state]!
    let best = Infinity
    for (let next = 1; next <= count; next++) {
      const bit = 1 << (next - 1)
      if (!(remaining & bit)) continue
      const distance = pair(at, next).distance + cost(next, remaining ^ bit)
      if (distance < best) {
        best = distance
        choices[state] = next
      }
    }
    costs[state] = best
    return best
  }
  let remaining = states - 1
  cost(0, remaining)
  const order: number[] = []
  let at = 0
  while (remaining) {
    at = choices[at * states + remaining]!
    order.push(at)
    remaining ^= 1 << (at - 1)
  }
  return order
}

function legPath(route: RouteResult, reverse: boolean, from: Near, to: Near) {
  const path = simplify(route.path, 6)
  if (reverse) path.reverse()
  const first = path[0]!
  const last = path[path.length - 1]!
  if (first[0] !== from.x || first[1] !== from.y) path.unshift([from.x, from.y])
  if (last[0] !== to.x || last[1] !== to.y) path.push([to.x, to.y])
  return path
}

export const makeTour = (
  loadRoads: Effect.Effect<Roads, AtlasUnavailable>,
  place: (id: string) => Effect.Effect<Pick<PlaceDetail, "hit">, AtlasUnavailable | PlaceNotFound>
) => Effect.fn("Atlas.tour")(function*(params: TourParams) {
  if (params.stopIds.length > MAX_TOUR_STOPS) return yield* new NoRoute({ reason: `Tours accept at most ${MAX_TOUR_STOPS} stops.` })
  const rawPlaceId = (id: string) => id.replace(/^place:/, "")
  const requested = [...new Set(params.stopIds.map(rawPlaceId))]
  const found = new Set(params.foundIds?.map(rawPlaceId))
  const stops = yield* Effect.forEach(requested.filter((id) => !found.has(id)), (id) => place(id).pipe(Effect.map((detail) => detail.hit)))
  const roundTrip = params.roundTrip ?? false
  const base = {
    from: params.from,
    roundTrip,
    skippedFoundIds: requested.filter((id) => found.has(id)),
    status: "estimated",
    roadSource: "gtavimap",
    roadSourceUrl: "https://jeanropke.github.io/GTAVIMap/",
    caveat: `Shortest distance for these stops on the mapped road graph, including straight connectors to roads. Time assumes ${AVERAGE_SPEED} m/s; traffic, terrain and time at stops are not modeled.`
  } as const
  if (!stops.length) return { ...base, stops, legs: [], distance: 0, seconds: 0 } satisfies TourResult
  const roads = yield* loadRoads
  const points = [params.from, ...stops.map((stop) => stop.place.position)]
  const pair = roadPairs(roads, points)
  if (!pair) return yield* new NoRoute({ reason: "No connected road tour reaches every requested stop." })
  const order = optimalOrder(stops.length, pair, roundTrip)
  const ids = [null, ...stops.map((stop) => stop.place.id)]
  const legs: TourLeg[] = []
  let total = 0
  let previous = 0
  for (const next of roundTrip ? [...order, 0] : order) {
    const route = pair(previous, next)
    const path = legPath(route, previous > next, points[previous]!, points[next]!)
    legs.push({ fromId: ids[previous]!, toId: ids[next]!, path, distance: route.distance })
    total += route.distance
    previous = next
  }
  return { ...base, stops: order.map((i) => stops[i - 1]!), legs, distance: total, seconds: Math.round(total / AVERAGE_SPEED) } satisfies TourResult
})
