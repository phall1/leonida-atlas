import { expect, test } from "bun:test"
import { FLAMINGOS, intentFigure, landingHtml } from "../src/web/shell.ts"

test("each answer leads with the size of its precomputed answer", () => {
  expect(intentFigure("cars", { page: { total: 441 } })).toBe(441)
  expect(intentFigure("scores", { page: { total: 763 } })).toBe(763)
  expect(intentFigure("flamingos", null)).toBe(FLAMINGOS.total)
  expect(intentFigure("plan", { chapters: [1, 2, 3] })).toBe(3)
  expect(intentFigure("cars", null)).toBeUndefined()
  expect(intentFigure("plan", { chapters: [] })).toBeUndefined()
})

test("the landing is a ranked list with one primary action, not a tile grid", () => {
  const set = { avif: "a", webp: "w", src: "s", width: 1, height: 1 }
  const html = landingHtml({ hero: { tall: set, wide: set }, figures: { cars: 1441 } })
  expect(html).toContain(`<span class="answer-n">1,441</span>`)
  expect(html.match(/class="answer"/g)?.length).toBe(4)
  expect(html.match(/class="go"/g)?.length).toBe(1)
  expect(html).not.toContain("tile")
})
