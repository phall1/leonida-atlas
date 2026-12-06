/** bun test/benchmark-planner.ts http://localhost:19147 — HTTP only; no database or fixtures. */
import type { PlannerResult } from "../src/domain/Planner.ts"
import type { EntityDetail } from "../src/domain/Knowledge.ts"

const base = new URL(process.argv[2] ?? "http://localhost:8791")
const request = async (path: string) => {
  const response = await fetch(new URL(path, base))
  if (!response.ok) throw new Error(`${path}: HTTP ${response.status}`)
  return response.text()
}

const path = "/api/plan?chapter=3&goal=chapter-plan&limit=4"
const first = await request(path)
const plan = JSON.parse(first) as PlannerResult
const elapsed: number[] = []
for (let i = 0; i < 20; i++) {
  const start = performance.now()
  const next = await request(path)
  elapsed.push(performance.now() - start)
  if (next !== first) throw new Error("Identical chapter requests returned different plans.")
}
elapsed.sort((a, b) => a - b)

// Independently resolve the entity evidence for the answer without consulting a checkout.
let factsChecked = 0
const ids = new Set<string>()
for (const section of plan.sections) {
  for (const candidate of section.candidates) {
    const { entity } = JSON.parse(await request(`/api/entities/${encodeURIComponent(candidate.id)}`)) as EntityDetail
    if (entity.id !== candidate.id || entity.url !== candidate.url) throw new Error(`Bad citation: ${candidate.id}`)
    ids.add(entity.id)
    for (const claim of candidate.facts) {
      const original = entity.facts.find((fact) => fact.key === claim.key)
      if (JSON.stringify(original) !== JSON.stringify(claim)) throw new Error(`Fact mismatch: ${entity.id}/${claim.key}`)
      factsChecked++
    }
  }
}
console.log(JSON.stringify({
  request: path, bytes: Buffer.byteLength(first), verifiedEntities: ids.size, verifiedFacts: factsChecked,
  warmRequests: elapsed.length, medianMs: (elapsed[9]! + elapsed[10]!) / 2, p95Ms: elapsed[18],
  campaign: plan.campaign,
  sections: plan.sections.map((section) => ({
    kind: section.kind, total: section.total, first: section.candidates[0]?.url,
    access: section.candidates[0]?.availability
  })),
  unknowns: plan.unknowns
}, null, 2))
