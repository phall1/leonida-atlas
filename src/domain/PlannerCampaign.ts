import { Schema } from "effect"

/** Scenario arithmetic, not a payout forecast. Each stage refers to the
 * candidate whose individual payout facts carry the original source/status. */
export const Campaign = Schema.Struct({
  stages: Schema.Array(Schema.Struct({
    id: Schema.String,
    url: Schema.String,
    access: Schema.Literals(["available", "unknown"])
  })),
  gross: Schema.NullOr(Schema.Struct({
    minimum: Schema.Finite,
    maximum: Schema.Finite,
    unit: Schema.Literal("$"),
    status: Schema.Literal("estimated")
  })),
  net: Schema.Null,
  moneyPerHour: Schema.Null,
  assumptions: Schema.String
})
export type Campaign = typeof Campaign.Type
