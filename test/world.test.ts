import { describe, expect, test } from "bun:test"
import { Damping, eye, fromHash, limit, MAX_DISTANCE, MIN_DISTANCE, overview, pan, toHash, zoomAt } from "../src/world/camera.ts"
import { toGame, toScene } from "../src/world/scene.ts"
import { goldenHour, sunState } from "../src/world/sun.ts"

describe("world sun", () => {
  test("golden hour is evening with a low warm sun", () => {
    const hours = goldenHour()
    expect(hours).toBeGreaterThan(17)
    expect(hours).toBeLessThan(20)
    const s = sunState(hours)
    expect(s.elevation).toBeCloseTo(5, 0)
    expect(s.golden).toBeGreaterThan(0.5)
    expect(s.night).toBe(0)
    expect(s.light[0]).toBeGreaterThan(s.light[2])
  })

  test("midnight is night, noon is not", () => {
    expect(sunState(0).night).toBe(1)
    expect(sunState(12).night).toBe(0)
    expect(sunState(12).elevation).toBeGreaterThan(70)
    expect(sunState(24.5).hours).toBeCloseTo(0.5, 6)
  })
})

describe("world camera", () => {
  test("scene and game coordinates invert", () => {
    const [sx, , sz] = toScene(1234, -567, 0)
    expect(toGame(sx, sz)).toEqual([1234, -567])
  })

  test("limits clamp distance and pitch", () => {
    expect(limit({ ...overview, distance: 1 }).distance).toBe(MIN_DISTANCE)
    expect(limit({ ...overview, distance: 1e9 }).distance).toBe(MAX_DISTANCE)
    expect(limit({ ...overview, pitch: 3 }).pitch).toBeLessThan(Math.PI / 2)
  })

  test("zoomAt keeps the anchor fixed", () => {
    const view = { ...overview, x: 0, z: 0, distance: 1000 }
    const next = zoomAt(view, 0.5, [200, 0, 100])
    expect(next.distance).toBe(500)
    expect(next.x).toBeCloseTo(100, 6)
    expect(next.z).toBeCloseTo(50, 6)
    expect(next.damping).toBe(Damping.zoom)
  })

  test("pan moves the target by the drag", () => {
    const next = pan({ ...overview, x: 0, z: 0 }, [10, 20], [4, 5])
    expect([next.x, next.z]).toEqual([6, 15])
  })

  test("the eye sits above the target at the view distance", () => {
    const view = { ...overview, x: 0, z: 0, distance: 1000, pitch: 0.6 }
    const [x, y, z] = eye(view)
    expect(Math.hypot(x, y, z)).toBeCloseTo(1000, 6)
    expect(y).toBeGreaterThan(0)
  })

  test("hash round-trips", () => {
    const view = { ...overview, x: 1500, z: -800, distance: 2400, heading: 0.7, pitch: 1.1 }
    const back = fromHash(toHash(view, 18.25))
    expect(back?.hours).toBeCloseTo(18.25, 6)
    expect(back?.view.x).toBe(1500)
    expect(back?.view.heading).toBeCloseTo(0.7, 6)
    expect(fromHash("#nonsense")).toBeUndefined()
  })
})
