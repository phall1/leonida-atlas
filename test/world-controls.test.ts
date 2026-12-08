import { describe, expect, test } from "bun:test"
import {
  Damping,
  DRONE_CLEARANCE,
  DRONE_PITCH,
  DRONE_REACH,
  droneMove,
  droneSpeed,
  eye,
  fly,
  fromHash,
  look,
  lookDirection,
  type MapView,
  north,
  overview,
  rayGround,
  toDrone,
  toOrbit
} from "../src/world/camera.ts"
import { approach, easeAxes, keyAxes } from "../src/world/controls.ts"
import { formatAt, mapHref, mapViewOf, parseAt, worldHash, worldHref, worldViewOf } from "../src/world/handoff.ts"
import { declutter, LABEL_GROUPS, layerColor } from "../src/world/labels.ts"

const flat = (height = 0) => () => height
const view = (over: Partial<MapView> = {}): MapView => ({ ...overview, x: 0, y: 0, z: 0, distance: 1000, heading: 0, pitch: 0.8, ...over })
const close = (a: ReadonlyArray<number>, b: ReadonlyArray<number>, digits = 6) => a.forEach((v, i) => expect(v).toBeCloseTo(b[i]!, digits))

describe("world keyboard orbit", () => {
  test("forward moves away from the camera, along the ground, faster when higher", () => {
    // Heading 0 faces north: forward is −z.
    const low = fly(view({ distance: 500 }), { forward: 1, right: 0, up: 0, turn: 0 }, 0.1)
    const high = fly(view({ distance: 5000 }), { forward: 1, right: 0, up: 0, turn: 0 }, 0.1)
    expect(low.z).toBeLessThan(0)
    expect(low.x).toBeCloseTo(0, 6)
    expect(Math.abs(high.z)).toBeGreaterThan(Math.abs(low.z) * 5)
  })

  test("right strafes east when facing north; heading turns the view anticlockwise", () => {
    expect(fly(view(), { forward: 0, right: 1, up: 0, turn: 0 }, 0.1).x).toBeGreaterThan(0)
    // Facing west (heading π/2), forward is −x.
    expect(fly(view({ heading: Math.PI / 2 }), { forward: 1, right: 0, up: 0, turn: 0 }, 0.1).x).toBeLessThan(0)
  })

  test("up zooms in, turn right lowers the heading, and the move scales with dt", () => {
    const v = view()
    expect(fly(v, { forward: 0, right: 0, up: 1, turn: 0 }, 0.1).distance).toBeLessThan(v.distance)
    expect(fly(v, { forward: 0, right: 0, up: 0, turn: 1 }, 0.1).heading).toBeLessThan(0)
    const one = fly(v, { forward: 1, right: 0, up: 0, turn: 0 }, 0.02)
    const two = fly(v, { forward: 1, right: 0, up: 0, turn: 0 }, 0.04)
    expect(two.z).toBeCloseTo(one.z * 2, 6)
  })

  test("north faces north by the nearest whole turn", () => {
    expect(north(view({ heading: 0.4 })).heading).toBe(0)
    expect(north(view({ heading: 2 * Math.PI + 0.3 })).heading).toBeCloseTo(2 * Math.PI, 9)
  })

  test("held keys ease in and out at any frame rate", () => {
    expect(approach(0, 1, 0, 7)).toBe(0)
    expect(approach(0, 1, 10, 7)).toBeCloseTo(1, 6)
    // Two half steps land where one whole step does.
    expect(approach(approach(0, 1, 0.05, 7), 1, 0.05, 7)).toBeCloseTo(approach(0, 1, 0.1, 7), 9)
  })

  test("axes ease toward the keys, boosted, and settle to rest", () => {
    const speed = { forward: 0, right: 0, up: 0, turn: 0 }
    const want = { forward: 1, right: 0, up: 0, turn: 0 }
    expect(easeAxes(speed, want, 3, 0.05)).toBe(true)
    expect(speed.forward).toBeGreaterThan(0)
    for (let i = 0; i < 100; i++) easeAxes(speed, want, 3, 0.05)
    expect(speed.forward).toBeCloseTo(3, 3)
    const rest = { forward: 0, right: 0, up: 0, turn: 0 }
    let moving = true
    for (let i = 0; i < 200 && moving; i++) moving = easeAxes(speed, rest, 1, 0.05)
    expect(moving).toBe(false)
    expect(speed.forward).toBe(0)
  })

  test("keys map to axes by mode, by physical key", () => {
    expect(keyAxes(new Set(["KeyW", "KeyD"]), false)).toEqual({ forward: 1, right: 1, up: 0, turn: 0 })
    expect(keyAxes(new Set(["KeyE"]), false).turn).toBe(1)
    expect(keyAxes(new Set(["KeyE"]), true).up).toBe(1)
    expect(keyAxes(new Set(["Space", "KeyR"]), true).up).toBe(1)
    expect(keyAxes(new Set(["KeyW", "KeyS"]), true).forward).toBe(0)
    expect(keyAxes(new Set(["KeyC"]), true).up).toBe(-1)
  })
})

describe("world drone", () => {
  test("entering keeps the eye and the look direction", () => {
    const orbit = view({ x: 100, z: -200, heading: 0.7, pitch: 1.1 })
    const drone = toDrone(orbit)
    close(eye(drone), eye(orbit))
    close(lookDirection(drone), lookDirection(orbit))
    expect(drone.distance).toBe(DRONE_REACH)
  })

  test("look turns round the eye and clamps the pitch, and can look up", () => {
    const drone = toDrone(view({ pitch: 1.2 }))
    const turned = look(drone, 0.5, 0.3)
    close(eye(turned), eye(drone))
    expect(turned.heading).toBeCloseTo(0.5, 9)
    expect(look(drone, 0, 10).pitch).toBe(DRONE_PITCH.max)
    expect(look(drone, 0, -10).pitch).toBe(DRONE_PITCH.min)
    // Past π/2 the camera looks above the horizon.
    expect(lookDirection(look(drone, 0, 1))[1]).toBeGreaterThan(0)
    expect(turned.damping).toBe(Damping.look)
  })

  test("forward flies along the view: level flight stays level, diving loses height", () => {
    const level = toDrone(view({ y: 300, pitch: Math.PI / 2 }))
    const [, y0] = eye(level)
    const moved = droneMove(level, { forward: 1, right: 0, up: 0, boost: false }, 1, flat())
    expect(eye(moved)[1]).toBeCloseTo(y0, 6)
    expect(eye(moved)[2]).toBeLessThan(eye(level)[2])
    const diving = toDrone(view({ pitch: 0.5 }))
    expect(eye(droneMove(diving, { forward: 1, right: 0, up: 0, boost: false }, 0.5, flat()))[1]).toBeLessThan(eye(diving)[1])
  })

  test("speed follows the height above the ground, and Shift boosts four times", () => {
    expect(droneSpeed(1000)).toBeGreaterThan(droneSpeed(10) * 10)
    const drone = toDrone(view({ y: 300, pitch: Math.PI / 2 }))
    const e = eye(drone)
    const step = (boost: boolean) => Math.abs(eye(droneMove(drone, { forward: 1, right: 0, up: 0, boost }, 0.1, flat()))[2] - e[2])
    expect(step(true)).toBeCloseTo(step(false) * 4, 6)
    // Over a hill the same height above sea is less height above ground: slower.
    const overHill = Math.abs(eye(droneMove(drone, { forward: 1, right: 0, up: 0, boost: false }, 0.1, flat(e[1] - 50)))[2] - e[2])
    expect(overHill).toBeLessThan(step(false))
  })

  test("the drone never goes below the ground plus its clearance", () => {
    const low = toDrone(view({ distance: 30, pitch: 0.3 }))
    let v = low
    for (let i = 0; i < 50; i++) v = droneMove(v, { forward: 1, right: 0, up: -1, boost: true }, 0.1, flat(5))
    expect(eye(v)[1]).toBeCloseTo(5 + DRONE_CLEARANCE, 6)
  })

  test("a ray meets the ground where it should", () => {
    const hit = rayGround([0, 100, 0], [0, -Math.SQRT1_2, -Math.SQRT1_2], flat(0))
    close(hit!, [0, 0, -100], 3)
    expect(rayGround([0, 100, 0], [0, 1, 0], flat(0))).toBeUndefined()
  })

  test("leaving orbits the point looked at, from where the drone is", () => {
    const drone = toDrone(view({ x: 500, z: 500, distance: 800, heading: 0.3, pitch: 0.9 }))
    const orbit = toOrbit(drone, flat(0))
    close(eye(orbit), eye(drone), 3)
    expect(orbit.heading).toBeCloseTo(0.3, 6)
    expect(orbit.y).toBeCloseTo(0, 3)
    // Looking at the sky: a point on the ground ahead instead.
    const sky = toOrbit(look(drone, 0, 1.2), flat(0))
    expect(sky.distance).toBeGreaterThan(0)
    expect(sky.y).toBeCloseTo(0, 6)
    expect(Number.isFinite(sky.pitch)).toBe(true)
  })
})

describe("world 2D hand-off", () => {
  test("2D map to 3D and back keeps the centre, bearing and zoom", () => {
    const map = { x: -684, y: -732, zoom: 15, pitch: 0.9, bearing: 0.8 }
    const pose = worldViewOf(map, 900)
    expect(pose.heading).toBeCloseTo(-0.8, 9)
    const back = mapViewOf(pose, 900)
    close([back.x, back.y, back.zoom, back.bearing, back.pitch], [map.x, map.y, map.zoom, map.bearing, map.pitch], 6)
  })

  test("a flat 2D map opens tilted in 3D, and zoom in means closer", () => {
    expect(worldViewOf({ x: 0, y: 0, zoom: 14, pitch: 0, bearing: 0 }, 900).pitch).toBeGreaterThan(0.5)
    expect(worldViewOf({ x: 0, y: 0, zoom: 16, pitch: 0, bearing: 0 }, 900).distance).toBeCloseTo(worldViewOf({ x: 0, y: 0, zoom: 15, pitch: 0, bearing: 0 }, 900).distance / 2, 6)
  })

  test("the 3D hash from the 2D map opens the 3D world there", () => {
    const href = worldHref({ x: 1000, y: 2000, zoom: 14, pitch: 0.5, bearing: 0.8 }, 900, 12)
    const opened = fromHash(href.slice(href.indexOf("#")))
    expect(opened?.hours).toBeCloseTo(12, 6)
    expect(opened?.view.x).toBe(1000 + 3584)
    expect(opened?.view.z).toBe(-(2000 - 768))
    expect(worldHash({ x: 1, z: 2, distance: 3, heading: 0.5, pitch: 1 }, 6)).toBe("#1,2,3,0.50,1.00,6.00")
  })

  test("?at= round-trips and rejects junk", () => {
    const map = { x: 120, y: -340, zoom: 13.5, pitch: 0.4, bearing: -1.2 }
    const parsed = parseAt(formatAt(map))!
    close([parsed.x, parsed.y, parsed.zoom, parsed.bearing, parsed.pitch], [map.x, map.y, map.zoom, map.bearing, map.pitch], 2)
    expect(parseAt("1,2,3")).toBeUndefined()
    expect(parseAt("a,b,c,d,e")).toBeUndefined()
    expect(parseAt(null)).toBeUndefined()
    expect(parseAt("0,0,99,0,9")?.zoom).toBe(19.5)
    expect(mapHref({ x: 0, z: 0, distance: 1000, heading: 0, pitch: 0.5 }, 900)).toStartWith("/?at=-3584,768,")
  })
})

describe("world labels", () => {
  const box = (x: number, y: number, w = 100, h = 22) => ({ box: [x, y, w, h] as const })

  test("greedy placement keeps the first of overlapping labels", () => {
    const a = box(0, 0)
    const b = box(50, 10)
    const c = box(300, 0)
    expect(declutter([a, b, c], 10)).toEqual([a, c])
    expect(declutter([b, a, c], 10)).toEqual([b, c])
  })

  test("placement stops at the pool size and avoids the HUD", () => {
    expect(declutter([box(0, 0), box(200, 0), box(400, 0)], 2)).toHaveLength(2)
    expect(declutter([box(0, 0), box(200, 0)], 10, [[0, 0, 150, 40]])).toEqual([box(200, 0)])
  })

  test("every place layer belongs to one group, in the theme's tones", () => {
    const layers = LABEL_GROUPS.flatMap((g) => g.layers)
    expect(new Set(layers).size).toBe(layers.length)
    expect(layerColor("robberies", "#000")).toBe("var(--tone-clay)")
    expect(layerColor("unknown-layer", "#123456")).toBe("#123456")
  })
})
