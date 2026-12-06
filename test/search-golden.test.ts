import { beforeAll, describe, expect, test } from "bun:test"
import type { PlaceHit } from "../src/domain/Queries.ts"
import { Atlas } from "../src/atlas/Atlas.ts"
import { ensureDb, runAtlas } from "./harness.ts"
import { QUERIES, type GoldenQuery } from "./search-queries.ts"

beforeAll(() => ensureDb(), 180_000)

const accepts = (hit: PlaceHit, spec: GoldenQuery) => {
  if (spec.category && !spec.category.includes(hit.place.category)) return false
  if (spec.prefix && !hit.place.category.startsWith(spec.prefix)) return false
  if (spec.layer && hit.layer !== spec.layer) return false
  if (spec.area && !hit.place.area.some((area) => area.toLowerCase().includes(spec.area!.toLowerCase()))) return false
  if (spec.name && !new RegExp(spec.name, "i").test(hit.place.name)) return false
  if (spec.nameNot && new RegExp(spec.nameNot, "i").test(hit.place.name)) return false
  return true
}

describe("search relevance", () => {
  test("area searches include ancestors beyond the two-level display label", async () => {
    const result = await runAtlas(Atlas.use((atlas) => atlas.search({
      q: "Vice Beach", category: "landmark-residential", near: { x: 1439.09, y: 1662.26 }, limit: 1
    })))
    expect(result.hits[0]?.place.id).toBe("gtadb:L102")
    expect(result.hits[0]?.place.area.slice(2)).toContain("Vice Beach")
  })

  test("a named region does not fabricate the player's distance", async () => {
    const result = await runAtlas(Atlas.use((atlas) => atlas.search({ q: "bank in vice city" })))
    expect(result.hits.length).toBeGreaterThan(0)
    expect(result.hits.every((hit) => hit.distance === undefined)).toBe(true)
  })

  test("100+ player queries rank a relevant place in the top hits", async () => {
    expect(QUERIES.length).toBeGreaterThanOrEqual(100)
    const failures: Array<string> = []
    let graded = 0
    for (const spec of QUERIES) {
      const k = spec.k ?? 5
      const need = spec.min ?? 1
      const result = await runAtlas(Atlas.use((atlas) => atlas.search({ q: spec.q, limit: k })))
      const matched = result.hits.slice(0, k).filter((hit) => accepts(hit, spec)).length
      graded += Math.min(1, matched / need)
      if (matched < need) {
        const shown = result.hits.slice(0, 3).map((hit) => `${hit.place.category} | ${hit.place.name} | ${hit.place.area.slice(0, 2).join(" > ")}`).join(" || ")
        failures.push(`${spec.q} (${matched}/${need}): ${shown || "no hits"}`)
      }
    }
    const score = graded / QUERIES.length
    expect(failures, `relevance ${score.toFixed(3)} over ${QUERIES.length}\n${failures.join("\n")}`).toEqual([])
    expect(score).toBe(1)
  }, 180_000)
})
