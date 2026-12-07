import { expect, test } from "bun:test"
import { buildIndexData, distance, find, intentOf, makeIndex } from "../src/web/Find.ts"

const atlas = (await Bun.file(new URL("../data/atlas.json", import.meta.url)).json()) as Parameters<typeof buildIndexData>[0]
// Through JSON, as the browser receives it.
const index = makeIndex(JSON.parse(JSON.stringify(buildIndexData(atlas))))

test("names match whole, by prefix and with a typo", () => {
  expect(find(index, "thrax").places.map((p) => p.name)).toContain("Truffade Thrax")
  expect(find(index, "thra").places.map((p) => p.name)).toContain("Truffade Thrax")
  expect(find(index, "thraks").things.map((t) => t.name)).toContain("Truffade Thrax")
  expect(find(index, "flamngo").categories.map((c) => c.name)).toContain("Cocaine Flamingos")
  expect(find(index, "gun stor").categories.map((c) => c.name)).toContain("Gun stores")
})

test("player slang reaches the atlas's words and its intents", () => {
  expect(intentOf("fast whips")).toBe("cars")
  expect(intentOf("big score")).toBe("scores")
  expect(intentOf("bird")).toBe("flamingos")
  expect(intentOf("what can i do")).toBe("plan")
  expect(intentOf("thrax")).toBeNull()
  expect(find(index, "bird").categories.map((c) => c.name)).toContain("Cocaine Flamingos")
  expect(find(index, "crib").categories.map((c) => c.name)).toContain("Safehouses")
})

test("'near me' is not a word to match", () => {
  const near = find(index, "gun stores near me")
  expect(near.places.length).toBeGreaterThan(0)
  expect(near.places.every((p) => p.categoryName === "Gun stores")).toBe(true)
})

test("an empty or unknown query finds nothing, quickly", () => {
  const empty = find(index, "   ")
  expect(empty.places.length + empty.things.length + empty.categories.length).toBe(0)
  const none = find(index, "zzqxv")
  expect(none.places.length + none.things.length).toBe(0)
})

test("bounded edit distance", () => {
  expect(distance("thrax", "thraks", 2)).toBe(2)
  expect(distance("flamngo", "flamingo", 1)).toBe(1)
  expect(distance("teh", "the", 1)).toBe(1)
  expect(distance("abc", "xyz", 1)).toBeGreaterThan(1)
})

test("every keystroke answers well inside a frame", () => {
  const typed = "vice city international airport"
  const start = performance.now()
  for (let i = 1; i <= typed.length; i++) find(index, typed.slice(0, i))
  // Generous for CI machines; locally the whole sequence takes ~17 ms.
  expect((performance.now() - start) / typed.length).toBeLessThan(16)
})
