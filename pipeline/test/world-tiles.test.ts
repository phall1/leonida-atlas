import { describe, expect, test } from "bun:test"
import { distanceTo, fillPolygon, pushPull, signedDistance, type Grid } from "../world/raster.ts"
import { decodePack, decodeTile, encodePack, encodeTile, FIELD, FIELDS, fieldAt, fieldRange, heightAt, HEIGHTS, tileOrigin, tileSize, type Tile } from "../world/format.ts"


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

  test("residual coding is lossless at the extremes", () => {
    const tile = sampleTile()
    for (let i = 0; i < tile.heights.length; i++) tile.heights[i] = i % 7 === 0 ? tile.maxHeight : i % 5 === 0 ? tile.minHeight : tile.heights[i]!
    for (let i = 0; i < tile.fields.length; i++) tile.fields[i] = i % 3 === 0 ? 127 : i % 3 === 1 ? -127 : 0
    const back = decodeTile(encodeTile(tile))
    expect(Array.from(back.fields)).toEqual(Array.from(tile.fields))
    for (let i = 0; i < tile.heights.length; i++) expect(Math.abs(back.heights[i]! - tile.heights[i]!)).toBeLessThan(0.001)
  })

  test("packs hold their tiles in order", () => {
    const a = encodeTile(sampleTile())
    const b = encodeTile({ ...sampleTile(), col: 11, roads: [], buildings: [] })
    const back = decodePack(encodePack([a, b]))
    expect(back.map((t) => decodeTile(t).col)).toEqual([10, 11])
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
