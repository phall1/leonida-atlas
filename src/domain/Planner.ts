import { Schema } from "effect"
import { Fact, Verification } from "./Knowledge.ts"
import { Position } from "./World.ts"
import { Campaign } from "./PlannerCampaign.ts"

export const PlannerGoal = Schema.Literals(["fastest-car", "money-per-hour", "collectibles", "availability", "chapter-plan"])
export type PlannerGoal = typeof PlannerGoal.Type

const Id = Schema.NonEmptyString.check(Schema.isMaxLength(256))
const Ids = Schema.Array(Id).check(Schema.isMaxLength(32000))
export const PlayerState = Schema.Struct({
  chapter: Schema.optionalKey(Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 5 }))),
  completedMissions: Schema.optionalKey(Ids.annotate({ description: "Completed mission IDs or exact names; use 'No Flusher investigation' for that activity. An omitted list means unknown." })),
  equipment: Schema.optionalKey(Ids),
  ownedVehicles: Schema.optionalKey(Ids),
  ownedProperties: Schema.optionalKey(Ids),
  collected: Schema.optionalKey(Ids.annotate({ description: "Collected place IDs, with or without the place: prefix." })),
  position: Schema.optionalKey(Position),
  cash: Schema.optionalKey(Schema.Finite.check(Schema.isGreaterThanOrEqualTo(0)))
})
export type PlayerState = typeof PlayerState.Type

const Availability = Schema.Literals(["available", "completed", "blocked", "unknown"])
export const PlannerParams = Schema.Struct({
  goal: PlannerGoal,
  state: Schema.optionalKey(PlayerState),
  access: Schema.optionalKey(Availability.annotate({ description: "Only candidates with this evaluated access verdict. Applied before ranking or paging; unknown does not count as available." })),
  target: Schema.optionalKey(Id.annotate({ description: "Exact entity ID or name. For collectibles, restrict to this set." })),
  offset: Schema.optionalKey(Schema.Int.check(Schema.isBetween({ minimum: 0, maximum: 1000000 })).annotate({ description: "Availability page offset (default 0)." })),
  limit: Schema.optionalKey(Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 20 })).annotate({ description: "Maximum candidates per section (default 3)." }))
})
export type PlannerParams = typeof PlannerParams.Type

const Gate = Schema.Struct({
  id: Schema.String.annotate({ description: "Record cited for this requirement." }),
  requiredId: Schema.optionalKey(Schema.String),
  requiredUrl: Schema.optionalKey(Schema.String),
  requirement: Schema.String,
  status: Schema.Literals(["met", "unmet", "unknown"]),
  verification: Verification,
  source: Schema.optionalKey(Schema.String),
  url: Schema.String
})
export type PlannerGate = typeof Gate.Type

const Candidate = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  url: Schema.String,
  availability: Availability,
  scope: Schema.String,
  gates: Schema.Array(Gate),
  context: Schema.Array(Schema.Struct({ relation: Schema.String, id: Schema.String, name: Schema.String, url: Schema.String, verification: Verification, source: Schema.optionalKey(Schema.String) })).annotate({ description: "Related mission or character evidence. An association is not a prerequisite or guaranteed reward." }),
  facts: Schema.Array(Fact),
  places: Schema.Array(Schema.Struct({ id: Schema.String, name: Schema.String, url: Schema.String, status: Verification, source: Schema.optionalKey(Schema.String), straightLineMetres: Schema.optionalKey(Schema.Finite) }))
})
export type PlannerCandidate = typeof Candidate.Type

const Section = Schema.Struct({
  kind: Schema.String,
  note: Schema.String,
  total: Schema.Int,
  candidates: Schema.Array(Candidate)
})
export const PlannerResult = Schema.Struct({
  goal: PlannerGoal,
  campaign: Schema.optionalKey(Campaign),
  collectibleProgress: Schema.optionalKey(Schema.Struct({
    mapped: Schema.Int,
    found: Schema.NullOr(Schema.Int),
    remaining: Schema.NullOr(Schema.Int),
    note: Schema.String
  })),
  sections: Schema.Array(Section),
  unknowns: Schema.Array(Schema.String)
})
export type PlannerResult = typeof PlannerResult.Type
