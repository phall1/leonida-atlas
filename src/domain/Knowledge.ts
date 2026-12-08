import { Schema } from "effect"
import { Position } from "./World.ts"

/**
 * The knowledge layer: first-class entities (vehicles, robberies, characters,
 * chapters...) with stable ids, canonical URLs, facts that each carry their
 * own provenance, and explicit relations. A fact no source records is listed
 * with `status: "unknown"` and a null value, never guessed.
 */

export const EntityType = Schema.Literals([
  "vehicle",
  "weapon",
  "species",
  "character",
  "robbery",
  "property",
  "business",
  "collectible",
  "chapter",
  "mission",
  "equipment",
  "mechanic",
  "reward",
  "region"
])
export type EntityType = typeof EntityType.Type

/**
 * How a fact is known:
 * - `confirmed`: read from the game files (datamined).
 * - `community-reported`: written or mapped by a community source.
 * - `estimated`: computed or positioned approximately.
 * - `speculative`: a source says it is unconfirmed.
 * - `unknown`: no source in this atlas records it. The value is null.
 */
export const Verification = Schema.Literals(["confirmed", "community-reported", "estimated", "speculative", "unknown"])
export type Verification = typeof Verification.Type

const KnownFactValue = Schema.Union([Schema.String, Schema.Finite, Schema.Boolean, Schema.Array(Schema.String)])
export const FactValue = Schema.NullOr(KnownFactValue)
export type FactValue = typeof FactValue.Type

export const Fact = Schema.Struct({
  key: Schema.String,
  label: Schema.String,
  value: FactValue,
  unit: Schema.optionalKey(Schema.String),
  status: Verification,
  source: Schema.optionalKey(Schema.String),
  note: Schema.optionalKey(Schema.String),
  corroboratedBy: Schema.optionalKey(Schema.Array(Schema.Struct({
    source: Schema.String,
    note: Schema.optionalKey(Schema.String)
  }))),
  /** Other sourced values for the same field. The primary value remains the one used for filtering and sorting. */
  alternatives: Schema.optionalKey(Schema.Array(Schema.Struct({
    value: KnownFactValue,
    status: Schema.Literals(["confirmed", "community-reported", "estimated", "speculative"]),
    source: Schema.String,
    note: Schema.optionalKey(Schema.String)
  })))
})
export type Fact = typeof Fact.Type

export const Relation = Schema.Struct({
  /** e.g. `spawns-at`, `located-at`, `has-valuable`, `available-from`, `offers`, `sold-at`, `part-of`. */
  rel: Schema.String,
  /** An entity id (`vehicle:t20`) or a place id (`place:gtavimap:...`). */
  target: Schema.String,
  targetName: Schema.String,
  targetUrl: Schema.String,
  status: Verification,
  source: Schema.optionalKey(Schema.String),
  note: Schema.optionalKey(Schema.String)
})
export type Relation = typeof Relation.Type

export const Entity = Schema.Struct({
  /** `<type>:<key>`, stable across builds. */
  id: Schema.String,
  type: EntityType,
  name: Schema.String,
  /** Canonical HTML page; the same URL serves Markdown for `Accept: text/markdown`. */
  url: Schema.String,
  summary: Schema.String,
  facts: Schema.Array(Fact),
  relations: Schema.Array(Relation),
  /** The strongest status among the entity's known facts. */
  verification: Verification,
  sources: Schema.Array(Schema.String),
  /** Game build the facts were read from, or "unknown". */
  gameVersion: Schema.String,
  /** When the underlying sources were last retrieved (ISO 8601). */
  updatedAt: Schema.String,
  position: Schema.optionalKey(Position),
  area: Schema.optionalKey(Schema.Array(Schema.String)),
  /** Earliest story chapter it is available in; null when no source says. */
  chapter: Schema.NullOr(Schema.Finite)
})
export type Entity = typeof Entity.Type

/** What a type's records can say, and how many records actually say it. */
export const AttributeInfo = Schema.Struct({
  key: Schema.String,
  label: Schema.String,
  unit: Schema.optionalKey(Schema.String),
  description: Schema.String,
  known: Schema.Finite,
  unknown: Schema.Finite
})
export type AttributeInfo = typeof AttributeInfo.Type

export const TypeInfo = Schema.Struct({
  type: EntityType,
  name: Schema.String,
  description: Schema.String,
  count: Schema.Finite,
  url: Schema.String,
  attributes: Schema.Array(AttributeInfo),
  relations: Schema.Array(Schema.String),
  /** Why a type is empty or thin, when it is. */
  gap: Schema.optionalKey(Schema.String)
})
export type TypeInfo = typeof TypeInfo.Type

export const TypesResult = Schema.Struct({ types: Schema.Array(TypeInfo), statuses: Schema.Array(Schema.Struct({ status: Verification, meaning: Schema.String })) })
export type TypesResult = typeof TypesResult.Type

export const EntityQuery = Schema.Struct({
  type: Schema.optionalKey(EntityType),
  q: Schema.optionalKey(Schema.String.annotate({ description: "Words to match in name, summary and facts, e.g. 'Emerus', 'jewelry', 'truck'" })),
  chapter: Schema.optionalKey(Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 20 })).annotate({
    description: "Only what is available by this story chapter. Records whose chapter is unknown are kept and flagged unless strictChapter is true."
  })),
  strictChapter: Schema.optionalKey(Schema.Boolean.annotate({ description: "Drop records whose chapter is unknown" })),
  inChapter: Schema.optionalKey(Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 20 })).annotate({
    description: "Only records that belong to exactly this chapter, e.g. the missions of Chapter 3 (chapter=3 means 'available by Chapter 3', which includes Chapters 1 and 2)."
  })),
  completedMission: Schema.optionalKey(Schema.String.annotate({
    description: "A mission id or name the player has just completed, e.g. 'mission:credit-check'. Sets `chapter` to that mission's chapter."
  })),
  status: Schema.optionalKey(Verification.annotate({ description: "Only records with at least one fact of this status" })),
  has: Schema.optionalKey(Schema.String.annotate({ description: "Only records where this fact key is known, e.g. 'payoutMax'" })),
  where: Schema.optionalKey(Schema.String.annotate({ description: "Fact filter: key=value or key!=value (case-insensitive, any list element), or a numeric range key>n, key>=n, key<n, key<=n. E.g. 'mapGroups=Hyper', 'securityLevel=high', 'payoutMax>=100000', 'price<50000'. Unknown values never match." })),
  sort: Schema.optionalKey(Schema.String.annotate({ description: "Fact key to sort by, e.g. 'payoutMax', 'swankness', 'topSpeed'. Unknown values sort last." })),
  order: Schema.optionalKey(Schema.Literals(["asc", "desc"])),
  limit: Schema.optionalKey(Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 100 }))),
  offset: Schema.optionalKey(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0))),
  fields: Schema.optionalKey(Schema.String.annotate({
    description: "Comma-separated fact keys to return, e.g. 'payoutMax,securityLevel'; drops other facts and relations to keep results small. Use get_entity for the full record."
  }))
})
export type EntityQuery = typeof EntityQuery.Type

export const Coverage = Schema.Struct({
  key: Schema.String,
  known: Schema.Finite,
  unknown: Schema.Finite,
  note: Schema.String
})
export type Coverage = typeof Coverage.Type

export const EntityPage = Schema.Struct({
  total: Schema.Finite,
  offset: Schema.Finite,
  limit: Schema.Finite,
  /** Offset of the next page, absent on the last page. */
  nextOffset: Schema.optionalKey(Schema.Finite),
  /** How many matching records know the sort, `has` and `where` keys: an empty ranking says the data is missing, not that the answer is zero. */
  coverage: Schema.Array(Coverage),
  items: Schema.Array(Entity)
})
export type EntityPage = typeof EntityPage.Type

export const RelatedEntity = Schema.Struct({
  id: Schema.String,
  type: Schema.String,
  name: Schema.String,
  url: Schema.String,
  summary: Schema.String,
  verification: Verification,
  position: Schema.optionalKey(Position),
  area: Schema.optionalKey(Schema.Array(Schema.String))
})
export type RelatedEntity = typeof RelatedEntity.Type

export const EntityDetail = Schema.Struct({
  entity: Entity,
  /** Every relation target resolved, so one call gives the surrounding context. */
  related: Schema.Array(RelatedEntity),
  /** Entities that point at this one (reverse relations). */
  referencedBy: Schema.Array(Schema.Struct({ rel: Schema.String, from: RelatedEntity })),
  /** Fact keys this type records but this entity has no source for. */
  unknown: Schema.Array(Schema.String),
  citations: Schema.Array(Schema.Struct({ id: Schema.String, name: Schema.String, url: Schema.String, license: Schema.String, retrievedAt: Schema.String }))
})
export type EntityDetail = typeof EntityDetail.Type

export class EntityNotFound extends Schema.TaggedError<EntityNotFound, { readonly brand: unique symbol }>()(
  "EntityNotFound",
  { id: Schema.String, hint: Schema.String },
  { httpApiStatus: 404 }
) {}
