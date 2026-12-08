import { describe, expect, test } from "bun:test"
import { distanceTo, fillPolygon, pushPull, signedDistance, type Grid } from "../scripts/world/raster.ts"
import { Damping, eye, fromHash, limit, MAX_DISTANCE, MIN_DISTANCE, overview, pan, toHash, zoomAt } from "../src/world/camera.ts"
import { decodeTile, encodeTile, FIELD, FIELDS, fieldAt, fieldRange, heightAt, HEIGHTS, tileOrigin, tileSize, type Tile } from "../src/world/format.ts"
import { toGame, toScene } from "../src/world/scene.ts"
import { goldenHour, sunState } from "../src/world/sun.ts"

const sampleTile = (): Tile => {
  const heights = new Float32Array(HEIGHTS * HEIGHTS)
  for (let j = 0; j < HEIGHTS; j++) for (let i = 0; i < HEIGHTS; i++) heights[j * HEIGHTS + i] = i * 0.5 + j * 0.25 - 2
  const fields = new Int8Array(FIELD * FIELD * FIELDS)
  for (let j = 0; j < FIELD; j++) for (let i = 0; i < FIELD; i++) fields[(j * FIELD + i) * FIELDS] = i - 32
  const { x, y } = tileOrigin(3, 10, 12)
  return {
    level: 3,
    col: 10,
    row: 12,
    heights,
    minHeight: -2,
    maxHeight: 23.5,
    fields,
    roads: [{ cls: 1, elevated: true, points: new Float32Array([x + 10, y + 20, 4.5, x + 300, y + 40, 12.2]) }],
    buildings: [{ z: 1.5, height: 87, known: true, kind: 3, name: "Torre Ñandú", footprint: new Float32Array([x + 200, y + 220, x + 224, y + 220, x + 224, y + 236, x + 210, y + 240]) }]
  }
}

describe("world tile format", () => {
  test("encode and decode round-trip within quantisation", () => {
    const tile = sampleTile()
    const back = decodeTile(encodeTile(tile))
    expect([back.level, back.col, back.row]).toEqual([3, 10, 12])
    for (let i = 0; i < tile.heights.length; i += 37) expect(Math.abs(back.heights[i]! - tile.heights[i]!)).toBeLessThan(0.05)
    expect(Array.from(back.fields)).toEqual(Array.from(tile.fields))
    expect(back.roads).toHaveLength(1)
    expect(back.roads[0]!.elevated).toBe(true)
    expect(back.roads[0]!.cls).toBe(1)
    for (let i = 0; i < 6; i++) expect(Math.abs(back.roads[0]!.points[i]! - tile.roads[0]!.points[i]!)).toBeLessThan(0.2)
    const b = back.buildings[0]!
    expect(b.footprint).toHaveLength(8)
    for (let i = 0; i < 8; i++) expect(Math.abs(b.footprint[i]! - tile.buildings[0]!.footprint[i]!)).toBeLessThan(0.05)
    expect(Math.abs(b.height - 87)).toBeLessThan(0.1)
    expect(b.known).toBe(true)
    expect(b.kind).toBe(3)
    expect(b.name).toBe("Torre Ñandú")
  })

  test("heightAt interpolates with the one-sample border", () => {
    const tile = sampleTile()
    const { x, y } = tileOrigin(3, 10, 12)
    const step = tileSize(3) / (HEIGHTS - 3)
    // The tile's south-west corner is sample (1, 1).
    expect(heightAt(tile, x, y)).toBeCloseTo(0.5 + 0.25 - 2, 5)
    expect(heightAt(tile, x + step / 2, y)).toBeCloseTo(0.75 + 0.25 - 2, 5)
  })

  test("fieldAt returns signed metres", () => {
    const tile = sampleTile()
    const { x, y } = tileOrigin(3, 10, 12)
    expect(fieldAt(tile, 0, x, y)).toBeCloseTo((-32 / 127) * fieldRange(3), 5)
    expect(fieldAt(tile, 0, x + tileSize(3) / 2, y)).toBeCloseTo(0, 5)
  })
})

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

describe("world rasters", () => {
  const grid: Grid = { res: 1, w: 32, h: 32 }

  test("signed distance is positive inside a polygon and negative outside", () => {
    const mask = new Uint8Array(grid.w * grid.h)
    const o = { x: -12288, y: -8192 }
    fillPolygon(grid, mask, [[[o.x + 8, o.y + 8], [o.x + 24, o.y + 8], [o.x + 24, o.y + 24], [o.x + 8, o.y + 24]]])
    const sd = signedDistance(grid, mask)
    expect(sd[16 * grid.w + 16]!).toBeGreaterThan(5)
    expect(sd[2 * grid.w + 2]!).toBeLessThan(-5)
    const d = distanceTo(grid, mask, 1)
    expect(d[16 * grid.w + 16]).toBe(0)
    expect(d[16 * grid.w + 2]!).toBeCloseTo(6, 0)
  })

  test("pushPull fills holes from known samples", () => {
    const values = new Float32Array(grid.w * grid.h)
    const weights = new Float32Array(grid.w * grid.h)
    values[0] = 10
    weights[0] = 1
    values[grid.w * grid.h - 1] = 10
    weights[grid.w * grid.h - 1] = 1
    const filled = pushPull(grid, values, weights)
    expect(filled[16 * grid.w + 16]!).toBeCloseTo(10, 3)
    expect(filled[0]!).toBeCloseTo(10, 3)
  })
})
