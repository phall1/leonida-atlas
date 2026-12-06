import { describe, expect, test } from "bun:test"
import { containedNames, ftsAnd, rewritePhrases, searchPlan } from "../src/atlas/Text.ts"

const regions = [
  { name: "Leonida", kind: "state" },
  { name: "Vice City", kind: "city" },
  { name: "Vice Beach", kind: "city" },
  { name: "Ocean Beach", kind: "neighborhood" },
  { name: "Downtown", kind: "neighborhood" },
  { name: "Port Gellhorn", kind: "city" },
  { name: "Gellhorn", kind: "district" },
  { name: "Starfish Island", kind: "island" }
]

describe("search plan", () => {
  test("rewrites player phrases into index words", () => {
    expect(rewritePhrases("ammu-nation")).toBe("gun store")
    expect(rewritePhrases("Pay 'n' Spray")).toBe("pay spray")
    expect(rewritePhrases("lose the cops")).toBe("pay spray")
    expect(rewritePhrases("police station")).toBe("policestation")
  })

  test("a gun-shop query hints gun stores and cannot inject FTS", () => {
    const plan = searchPlan(`ammu-nation"; DROP TABLE places`)
    expect(plan.categories).toContain("gun-stores")
    expect(plan.groups.every((group) => group.every((token) => /^[a-z0-9]+$/.test(token)))).toBe(true)
    expect(ftsAnd(plan.groups)).not.toContain("DROP")
  })

  test("fastest bike is a motorcycle, not a supercar", () => {
    const plan = searchPlan("fastest bike")
    expect(plan.modifiers).toContain("fastest")
    expect(plan.categories).toContain("spawn-motorcycle")
    expect(plan.categories).not.toContain("spawn-super")
    expect(plan.groups.flat()).toContain("motorcycle")
  })

  test("the most specific place name in the query wins", () => {
    const beach = containedNames("flamingo near ocean beach", regions)
    expect(beach[0]?.name).toBe("Ocean Beach")
    const port = containedNames("airfield in port gellhorn", regions)
    expect(port.map((r) => r.name)).toEqual(["Port Gellhorn"])
    const both = containedNames("bank downtown vice city", regions)
    expect(both[0]?.name).toBe("Downtown")
    expect(both.some((r) => r.name === "Vice City")).toBe(true)
  })
})
