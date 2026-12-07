import { describe, expect, test } from "bun:test"
import { Schema } from "effect"
import { Category, Layer } from "../src/domain/Atlas.ts"

// Right after a deploy the old store can still serve records from before tones.
describe("tone compatibility", () => {
  const category = { id: "c", layer: "l", name: "C", description: "", icon: "star", color: "#c9a24b", collectible: false, count: 1, keywords: [] }
  const layer = { id: "l", name: "L", description: "", color: "#c9a24b", icon: "star", dense: false, order: 0 }

  test("a record without a tone decodes as the neutral tone", () => {
    expect(Schema.decodeSync(Category)(category).tone).toBe("bone")
    expect(Schema.decodeSync(Layer)(layer).tone).toBe("bone")
  })

  test("a record with a tone keeps it, and encoding always writes it", () => {
    const decoded = Schema.decodeSync(Category)({ ...category, tone: "sage" })
    expect(decoded.tone).toBe("sage")
    expect(Schema.encodeSync(Category)(decoded).tone).toBe("sage")
  })
})
