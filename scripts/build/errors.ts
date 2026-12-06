import { Schema } from "effect"

/** A data pipeline step that cannot continue; the message says what to fix. */
export class PipelineError extends Schema.TaggedError<PipelineError, { readonly brand: unique symbol }>()("PipelineError", { message: Schema.String }) {}
