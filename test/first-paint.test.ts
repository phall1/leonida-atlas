import { expect, test } from "bun:test"
import { readFileSync } from "node:fs"
import { INTENT_TITLE, suggestionLabel } from "../src/web/Intents.ts"
import { assetsScript, INTENTS, SEARCH_PLACEHOLDER, shellCss, shellHtml } from "../src/web/shell.ts"

const svg = readFileSync(new URL("../src/web/shell.svg", import.meta.url), "utf8")

test("the first paint is the map: the island and one search field, no landing", () => {
  const html = shellHtml(svg)
  expect(html).toContain("<svg")
  expect(html).toContain(`>${SEARCH_PLACEHOLDER}<`)
  expect(SEARCH_PLACEHOLDER).toBe("Search Leonida")
  for (const gone of ["landing", "hero", "answer", "wordmark", "Open the map"]) expect(html).not.toContain(gone)
  // The island stays small enough to inline.
  expect(Bun.gzipSync(svg).length).toBeLessThan(24_000)
})

test("the server-rendered summary stays in the page, hidden only while the app is up", () => {
  expect(shellCss()).toContain("#about{visibility:hidden}")
  const page = readFileSync(new URL("../index.html", import.meta.url), "utf8")
  expect(page).toContain(`<main id="about">`)
})

test("the built asset URLs travel as inert JSON", () => {
  const script = assetsScript({ intents: { cars: "/assets/intent-cars-1.json" }, searchIndex: "/assets/search-1.json" })
  const json = script.slice(script.indexOf(">") + 1, script.lastIndexOf("</script>"))
  expect(JSON.parse(json)).toEqual({ intents: { cars: "/assets/intent-cars-1.json" }, index: "/assets/search-1.json" })
  expect(assetsScript({ intents: { plan: "</script><b>" } })).not.toContain("</script><b>")
})

test("suggestions are plain words", () => {
  const labels = INTENTS.map((i) => suggestionLabel(i.id, { found: 12, total: 125 }))
  expect(labels).toEqual(["Fastest cars", "Robbery targets", "Flamingos (12/125)", "Plan by chapter"])
  for (const title of Object.values(INTENT_TITLE)) {
    expect(title).not.toMatch(/[!?]/)
    expect(title).not.toMatch(/cocaine|biggest|what can/i)
  }
})
