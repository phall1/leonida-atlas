import type { PlannerCandidate, PlannerResult } from "../domain/Planner.ts"
import type { Campaign } from "../domain/PlannerCampaign.ts"

function dollars(candidate: PlannerCandidate, key: string) {
  const fact = candidate.facts.find((f) => f.key === key)
  if (!fact?.source || fact.status === "unknown" || fact.unit !== "$") return undefined
  return typeof fact.value === "number" && fact.value >= 0 ? fact.value : undefined
}

/** Compare one visit to each distinct fictional activity, without treating
 * unknown access as permission, gross as net, or travel time as cycle time. */
export function enrichCampaign(plan: PlannerResult): PlannerResult {
  if (plan.goal !== "chapter-plan") return plan
  const candidates = plan.sections.find((s) => s.kind === "gross-takes")?.candidates ?? []
  const stages: Array<Campaign["stages"][number]> = []
  let minimum = 0
  let maximum = 0
  for (const candidate of candidates) {
    if (candidate.availability !== "unknown" && candidate.availability !== "available") continue
    const low = dollars(candidate, "payoutMin")
    const high = dollars(candidate, "payoutMax")
    if (low === undefined || high === undefined || low > high) continue
    stages.push({ id: candidate.id, url: candidate.url, access: candidate.availability })
    minimum += low
    maximum += high
  }
  return {
    ...plan,
    campaign: {
      stages, gross: stages.length ? { minimum, maximum, unit: "$", status: "estimated" } : null,
      net: null, moneyPerHour: null,
      assumptions: "One visit per listed GTA activity, in descending reported maximum take. Gross is the sum of the cited payoutMin and payoutMax facts, conditional on every stage being accessible and yielding its reported take. Costs, completion times and net profit are not established. This does not require or assume advancing the story."
    }
  }
}
