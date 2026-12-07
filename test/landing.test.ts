import { expect, test } from "bun:test"
import { answerSub, FLAMINGOS, intentFigure, landingHtml } from "../src/web/shell.ts"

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

test("every number says what it counts", () => {
  expect(answerSub("cars", 441)).toBe("441 cars, ranked by speed")
  expect(answerSub("scores", 763)).toBe("763 targets, ranked by take")
  expect(answerSub("flamingos", 125)).toBe("Found 0 of 125")
  expect(answerSub("flamingos", 125, { found: 12 })).toBe("Found 12 of 125")
  expect(answerSub("plan", 5)).toBe("5 chapters, planned")
  expect(answerSub("plan", 5, { chapter: 3 })).toBe("Chapter 3 of 5, planned")
  // No number, no count: the static line.
  expect(answerSub("cars", undefined)).toBe("Ranked by speed")
  const set = { avif: "a", webp: "w", src: "s", width: 1, height: 1 }
  const html = landingHtml({ hero: { tall: set, wide: set }, figures: { scores: 763 } })
  expect(html).toContain(`<span data-sub="scores">763 targets, ranked by take</span>`)
})
