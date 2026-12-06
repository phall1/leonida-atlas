import type { AtlasData } from "../src/domain/Atlas.ts"
import { STATUS_MEANINGS, TYPES } from "../src/domain/Catalogue.ts"

const cell = (value: unknown) => String(value).replaceAll("|", "\\|").replace(/\r?\n/g, " ")

export const coverageMarkdown = (atlas: Pick<AtlasData, "entities">) => {
  const lines = [
    "# Gameplay data coverage",
    "",
    "Generated from `data/atlas.json` with `bun scripts/coverage.ts > docs/data-coverage.md`.",
    "",
    "Counts are of Atlas entity records, not a claim about the complete in-game roster.",
    "Unknown means the selected fact has no supported value. Secondary claims are",
    "counted separately and do not change filtering or sorting.",
    "",
    `Snapshot: **${atlas.entities.length.toLocaleString("en-US")} entities**.`,
    ""
  ]
  const disagreements: Array<string> = []
  for (const type of TYPES) {
    const records = atlas.entities.filter((entity) => entity.type === type.type)
    if (!records.length && !type.attributes.length) continue
    lines.push(`## ${type.plural} (${records.length})`, "")
    if (!type.attributes.length) continue
    lines.push(
      "| Field | Confirmed | Community-reported | Estimated | Speculative | Unknown | Corroborated | Disputed |",
      "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
    )
    for (const { key } of type.attributes) {
      const counts = new Map(STATUS_MEANINGS.map(({ status }) => [status, 0]))
      let corroborated = 0
      let disputed = 0
      for (const entity of records) {
        const fact = entity.facts.find((value) => value.key === key)
        const status = fact?.status ?? "unknown"
        counts.set(status, counts.get(status)! + 1)
        if (fact?.corroboratedBy?.length) corroborated++
        if (!fact?.alternatives?.length) continue
        disputed++
        const primary = `${cell(JSON.stringify(fact.value))} (${cell(fact.source)}, ${fact.status})`
        const other = fact.alternatives.map((claim) => `${cell(JSON.stringify(claim.value))} (${cell(claim.source)}, ${claim.status})`).join("; ")
        disagreements.push(`| [${cell(entity.id)}](${entity.url}) | \`${key}\` | ${primary} | ${other} |`)
      }
      lines.push(`| \`${key}\` | ${[...counts.values(), corroborated, disputed].join(" | ")} |`)
    }
    lines.push("")
  }
  if (disagreements.length) {
    lines.push("## Disagreements", "", "| Entity | Field | Selected value | Other reported values |", "| --- | --- | --- | --- |", ...disagreements, "")
  }
  return lines.join("\n")
}

if (import.meta.main) {
  const atlas = await Bun.file(new URL("../data/atlas.json", import.meta.url)).json() as AtlasData
  process.stdout.write(coverageMarkdown(atlas))
}
