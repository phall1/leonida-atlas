/**
 * Checks contributed data in `data/curated/*.json` the way the build will:
 * every file decodes, ids are unique and namespaced, categories exist, every
 * place cites a source, and positions sit inside Leonida.
 */
import { describe, expect, test } from "bun:test"
import { readdirSync } from "node:fs"
import { Schema } from "effect"
import type { AtlasData } from "../src/domain/Atlas.ts"
import { CuratedFile } from "../src/domain/Curated.ts"

const root = new URL("../", import.meta.url).pathname
const dir = `${root}data/curated`
const files = readdirSync(dir).filter((f) => f.endsWith(".json") && f !== "schema.json")
const atlas = (await Bun.file(`${root}data/atlas.json`).json()) as AtlasData
const categories = new Set(atlas.categories.map((c) => c.id))
const sources = new Set(atlas.sources.map((s) => s.id))
/** Generous bounds around the known map, in game metres. */
const BOUNDS = { minX: -8000, maxX: 8000, minY: -8000, maxY: 12000 }

describe("curated data", () => {
  const seen = new Map<string, string>()
  for (const file of files) {
    test(file, async () => {
      const curated = Schema.decodeUnknownSync(CuratedFile)(await Bun.file(`${dir}/${file}`).json())
      for (const place of curated.places) {
        const where = `${file}: ${place.id}`
        expect(place.id, `${where}: ids look like "curated:<slug>"`).toMatch(/^curated:[a-z0-9][a-z0-9-]*$/)
        expect(seen.get(place.id), `${where}: duplicate id`).toBeUndefined()
        seen.set(place.id, file)
        expect(categories.has(place.category), `${where}: unknown category "${place.category}" (see /categories)`).toBe(true)
        expect(place.name.trim().length, `${where}: empty name`).toBeGreaterThan(0)
        expect(place.sources.length, `${where}: list at least one source id ("community" for your own observation)`).toBeGreaterThan(0)
        for (const source of place.sources) expect(sources.has(source), `${where}: unknown source id "${source}" (known: ${[...sources].join(", ")})`).toBe(true)
        if (place.sources.includes("community")) {
          expect(place.description ?? place.hint ?? "", `${where}: say how you know (a description or hint)`).not.toBe("")
        }
        const { x, y } = place.position
        expect(x >= BOUNDS.minX && x <= BOUNDS.maxX && y >= BOUNDS.minY && y <= BOUNDS.maxY, `${where}: position outside Leonida`).toBe(true)
      }
    })
  }
})
