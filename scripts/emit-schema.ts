/** Writes data/curated/schema.json, the JSON Schema editors use to check curated additions. */
import { Schema } from "effect"
import { CuratedFile } from "../src/domain/Curated.ts"

const file = new URL("../data/curated/schema.json", import.meta.url).pathname
const document = Schema.toJsonSchemaDocument(CuratedFile)
const jsonSchema = {
  $schema: "https://json-schema.org/draft/2020-12/schema",
  title: "Leonida Atlas curated places",
  ...document.schema,
  ...(Object.keys(document.definitions).length > 0 ? { $defs: document.definitions } : {})
}
await Bun.write(file, `${JSON.stringify(jsonSchema, null, 2)}\n`)
console.log("data/curated/schema.json written")
