import { expect, test } from "bun:test"
import { Schema } from "effect"
import { AtlasData } from "../src/domain/Atlas.ts"
import { TYPES } from "../src/domain/Catalogue.ts"
import { Entity, EntityType } from "../src/domain/Knowledge.ts"

test("the full published dataset survives a schema and JSON round trip without loss", async () => {
  const wire: unknown = await Bun.file(new URL("../data/atlas.json", import.meta.url)).json()
  const atlas = Schema.decodeUnknownSync(AtlasData)(wire)
  const encoded = Schema.encodeSync(AtlasData)(atlas)
  expect(JSON.parse(JSON.stringify(encoded))).toEqual(wire)

  const types = new Set(atlas.entities.map((entity) => entity.type))
  expect(TYPES.map((spec) => spec.type).sort()).toEqual([...EntityType.literals].sort())
  for (const spec of TYPES) {
    if (!types.has(spec.type)) expect(spec.gap, `missing ${spec.type} without a documented gap`).toBeTruthy()
  }
  for (const entity of atlas.entities) {
    for (const fact of entity.facts) {
      if (fact.status === "unknown") expect(fact.value).toBeNull()
      else expect(fact.source, `${entity.id}:${fact.key}`).toBeTruthy()
    }
  }
})

test.each(EntityType.literals)("%s accepts a minimal fact-free entity on the wire", (type) => {
  const wire = {
    id: `${type}:test`, type, name: "Schema fixture", url: "https://example.invalid/fixture",
    summary: "", verification: "unknown" as const, facts: [], relations: [], sources: [], gameVersion: "test", updatedAt: "test", chapter: null
  }
  expect(Schema.encodeSync(Entity)(Schema.decodeUnknownSync(Entity)(wire))).toEqual(wire)
})
