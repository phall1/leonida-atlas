import { expect, test } from "bun:test"
import type { Entity } from "../src/domain/Knowledge.ts"
import { intentFor, money, takeOf, uniqueByName } from "../src/web/Intents.ts"

test("intent words rank instead of matching places", () => {
  expect(intentFor("fast car")).toBe("cars")
  expect(intentFor("  Fastest   cars ")).toBe("cars")
  expect(intentFor("hypercars")).toBe("cars")
  expect(intentFor("rob something")).toBe("scores")
  expect(intentFor("biggest heists")).toBe("scores")
  expect(intentFor("flamingos")).toBe("flamingos")
  expect(intentFor("what can I do now?")).toBe("plan")
  expect(intentFor("Robbery targets")).toBe("scores")
  expect(intentFor("plan by chapter")).toBe("plan")
  expect(intentFor("car wash")).toBeNull()
  expect(intentFor("fleeca")).toBeNull()
})

test("money reads at a glance", () => {
  expect(money(1250)).toBe("$1,250")
  expect(money(135_000)).toBe("$135k")
  expect(money(1_200_000)).toBe("$1.2M")
  expect(money(2_000_000)).toBe("$2M")
})

const entity = (facts: Record<string, number>) =>
  ({ facts: Object.entries(facts).map(([key, value]) => ({ key, value })) }) as unknown as Entity

test("a take is a range, a ceiling or nothing", () => {
  expect(takeOf(entity({ payoutMin: 135_000, payoutMax: 205_000 }))).toBe("$135k–205k")
  expect(takeOf(entity({ payoutMin: 20_000, payoutMax: 20_000 }))).toBe("$20k")
  expect(takeOf(entity({ payoutMax: 5000 }))).toBe("up to $5,000")
  expect(takeOf(entity({}))).toBeNull()
})

test("a ranking names each model once, keeping the best", () => {
  const rows = [{ name: "Pegassi Vitello", r: 1 }, { name: "Thrax", r: 2 }, { name: "pegassi vitello", r: 3 }]
  expect(uniqueByName(rows).map((r) => r.r)).toEqual([1, 2])
})
