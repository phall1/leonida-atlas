import { expect, test } from "bun:test"
import { Camera, wrapAngle } from "../src/web/engine/camera.ts"
import { cluster } from "../src/web/engine/cluster.ts"

const camera = (view: { zoom: number; pitch?: number; bearing?: number }) => {
  const c = new Camera()
  c.width = 390
  c.height = 844
  c.set({ x: 1000, y: -500, zoom: view.zoom, pitch: view.pitch ?? 0, bearing: view.bearing ?? 0 })
  c.update()
  return c
}

test("project and unproject agree at any bearing and pitch", () => {
  for (const bearing of [0, 0.7, -2.4, Math.PI]) {
    for (const pitch of [0, 0.6, 1.0]) {
      const c = camera({ zoom: 14, pitch, bearing })
      for (const [sx, sy] of [[195, 422], [20, 700], [370, 820]] as const) {
        const [x, y] = c.unproject(sx, sy)
        const p = c.project(x, y, 0)!
        expect(p[0]).toBeCloseTo(sx, 2)
        expect(p[1]).toBeCloseTo(sy, 2)
      }
    }
  }
})

test("bearing turns the map: the compass direction at the top is the bearing", () => {
  const c = camera({ zoom: 14, bearing: Math.PI / 2 })
  // Facing east, a point east of the centre is straight up the screen.
  const p = c.project(1000 + 100, -500, 0)!
  expect(p[0]).toBeCloseTo(195, 3)
  expect(p[1]).toBeLessThan(422)
})

test("centred keeps a point in the padded centre when turned", () => {
  const c = camera({ zoom: 15, bearing: 1.1 })
  const padding = { top: 72, right: 28, bottom: 400, left: 28 }
  c.set(c.centred(200, 300, 15, padding))
  c.update()
  const p = c.project(200, 300, 0)!
  expect(p[0]).toBeCloseTo(28 + (390 - 56) / 2, 1)
  expect(p[1]).toBeCloseTo(72 + (844 - 472) / 2, 1)
})

test("angles wrap into (-π, π]", () => {
  expect(wrapAngle(Math.PI)).toBeCloseTo(Math.PI, 10)
  expect(wrapAngle(-Math.PI)).toBeCloseTo(Math.PI, 10)
  expect(wrapAngle(3 * Math.PI / 2)).toBeCloseTo(-Math.PI / 2, 10)
})

test("clusters gather close points in order and average their centre", () => {
  const xs = [100, 110, 300, 104, Number.NaN]
  const ys = [100, 100, 300, 120, 0]
  const groups = cluster(xs, ys, 30)
  expect(groups.map((g) => g.members)).toEqual([[0, 1, 3], [2]])
  expect(groups[0]!.x).toBeCloseTo((100 + 110 + 104) / 3, 6)
  expect(groups[0]!.y).toBeCloseTo((100 + 100 + 120) / 3, 6)
})
