/** Writes the JSON Schemas editors use to check contributed data: data/curated, data/buildings and its heights. */
import { Schema } from "effect"
import { BuildingsFile, HeightsFile } from "../src/domain/Buildings.ts"
import { CuratedFile } from "../src/domain/Curated.ts"

const write = async (path: string, title: string, schema: Schema.Top) => {
  const document = Schema.toJsonSchemaDocument(schema)
  const jsonSchema = {
    $schema: "https://json-schema.org/draft/2020-12/schema",
    title,
    ...document.schema,
    ...(Object.keys(document.definitions).length > 0 ? { $defs: document.definitions } : {})
  }
  await Bun.write(new URL(`../${path}`, import.meta.url).pathname, `${JSON.stringify(jsonSchema, null, 2)}\n`)
  console.log(`${path} written`)
}

await write("data/curated/schema.json", "Leonida Atlas curated places", CuratedFile)
await write("data/buildings/schema.json", "Leonida Atlas buildings", BuildingsFile)
await write("data/buildings/schema-heights.json", "Leonida Atlas building height evidence", HeightsFile)
