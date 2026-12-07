import { describe, expect, test } from "bun:test"
import {
  angleDelta,
  DECELERATION,
  decayDuration,
  decayOffset,
  decayVelocity,
  nearestDetent,
  project,
  rubberBand,
  rubberBandInverse,
  rubberClamp,
  SPRING,
  springAt,
  springSettled,
  VelocityTracker
} from "../src/web/engine/physics.ts"

describe("decay", () => {
  test("velocity falls by the deceleration rate every millisecond", () => {
    expect(decayVelocity(2, 1)).toBeCloseTo(2 * DECELERATION, 10)
    expect(decayVelocity(2, 1000)).toBeCloseTo(2 * DECELERATION ** 1000, 10)
  })

  test("offset converges on UIKit's projection", () => {
    // 1 px/ms (1000 pt/s) projects 499 px at the normal rate, as UIKit's formula gives.
    expect(project(1)).toBeCloseTo(499, 6)
    expect(decayOffset(1, 60_000)).toBeCloseTo(-1 / Math.log(DECELERATION), 3)
    // The closed form agrees with stepping frame by frame, at 60 and at 120 Hz.
    for (const dt of [1000 / 60, 1000 / 120]) {
      let x = 0, v = 1.5
      const steps = Math.round(600 / dt)
      for (let i = 0; i < steps; i++) {
        x += decayOffset(v, dt)
        v = decayVelocity(v, dt)
      }
      expect(x).toBeCloseTo(decayOffset(1.5, steps * dt), 6)
    }
  })

  test("duration is how long until the speed drops under the stop speed", () => {
    const t = decayDuration(2, 0.01)
    expect(decayVelocity(2, t)).toBeCloseTo(0.01, 8)
    expect(decayDuration(0.005, 0.01)).toBe(0)
  })
})

describe("rubber band", () => {
  test("is linear-ish at first, then never passes the dimension", () => {
    expect(rubberBand(0, 100)).toBe(0)
    expect(rubberBand(10, 100)).toBeLessThan(10)
    expect(rubberBand(10, 100)).toBeGreaterThan(4)
    expect(rubberBand(1e9, 100)).toBeLessThan(100)
    expect(rubberBand(-50, 100)).toBeCloseTo(-rubberBand(50, 100), 10)
  })

  test("the inverse undoes it", () => {
    for (const x of [1, 20, 200, -80]) expect(rubberBandInverse(rubberBand(x, 300), 300)).toBeCloseTo(x, 6)
  })

  test("clamp only bends outside the range", () => {
    expect(rubberClamp(50, 0, 100, 200)).toBe(50)
    expect(rubberClamp(120, 0, 100, 200)).toBeGreaterThan(100)
    expect(rubberClamp(120, 0, 100, 200)).toBeLessThan(120)
    expect(rubberClamp(-20, 0, 100, 200)).toBeLessThan(0)
  })
})

describe("spring", () => {
  test("starts where it is told and comes to rest at the target", () => {
    const [x0, v0] = springAt(SPRING, 100, 0, 0)
    expect(x0).toBeCloseTo(100, 8)
    expect(v0).toBeCloseTo(0, 8)
    const [x, v] = springAt(SPRING, 100, 0, 3000)
    expect(springSettled(x, v)).toBe(true)
  })

  test("its velocity is the derivative of its position", () => {
    for (const spring of [SPRING, { response: 400, damping: 1 }, { response: 400, damping: 1.3 }]) {
      for (const t of [0, 40, 160, 500]) {
        const h = 0.001
        const [a] = springAt(spring, 80, -0.6, t - h)
        const [b] = springAt(spring, 80, -0.6, t + h)
        expect(springAt(spring, 80, -0.6, t)[1]).toBeCloseTo((b - a) / (2 * h), 4)
      }
    }
  })

  test("underdamped overshoots a little, critical does not", () => {
    let min = Infinity
    for (let t = 0; t < 2000; t += 4) min = Math.min(min, springAt(SPRING, 100, 0, t)[0])
    expect(min).toBeLessThan(0)
    expect(min).toBeGreaterThan(-5)
    let minCritical = Infinity
    for (let t = 0; t < 2000; t += 4) minCritical = Math.min(minCritical, springAt({ response: 420, damping: 1 }, 100, 0, t)[0])
    expect(minCritical).toBeGreaterThanOrEqual(-1e-9)
  })
})

describe("detents", () => {
  const detents = [0, 300, 700]
  test("a slow release stays on the nearest", () => {
    expect(nearestDetent(320, 0, detents)).toBe(300)
    expect(nearestDetent(520, 0.05, detents)).toBe(700)
  })
  test("a flick carries past the nearest", () => {
    expect(nearestDetent(320, 1.2, detents)).toBe(700)
    expect(nearestDetent(320, -1.2, detents)).toBe(0)
  })
})

describe("velocity tracker", () => {
  test("fits the slope of steady motion and ignores old samples", () => {
    const tracker = new VelocityTracker(100)
    for (let t = 0; t <= 300; t += 8) tracker.add(t, t < 150 ? 0 : (t - 150) * 2)
    expect(tracker.velocity()).toBeCloseTo(2, 6)
  })
  test("a finger that stopped before lifting has no velocity", () => {
    const tracker = new VelocityTracker()
    for (let t = 0; t <= 80; t += 8) tracker.add(t, t)
    expect(tracker.velocity(80)).toBeCloseTo(1, 6)
    expect(tracker.velocity(300)).toBe(0)
  })
})

test("angles wrap the short way round", () => {
  expect(angleDelta(0.1, -0.1)).toBeCloseTo(-0.2, 10)
  expect(angleDelta(Math.PI - 0.1, -Math.PI + 0.1)).toBeCloseTo(0.2, 10)
})
