/** Separates the statements of the store import script (`bun run data:sql`), so they run one at a time. */
export const STATEMENT_SEPARATOR = "\n-- @@\n"

// Bound transaction work by both statement count and decompressed SQL bytes.
// Single CREATE INDEX or FTS maintenance statements cannot be split here.
const MAX_BATCH_STATEMENTS = 100
const MAX_BATCH_BYTES = 1_000_000

export async function* importBatches(reader: ReadableStreamDefaultReader<string>) {
  const encoder = new TextEncoder()
  let buffer = ""
  let batch: Array<string> = []
  let bytes = 0
  try {
    for (;;) {
      const { done, value } = await reader.read()
      if (value) buffer += value
      const parts = buffer.split(STATEMENT_SEPARATOR)
      buffer = done ? "" : parts.pop()!
      for (const statement of parts) {
        if (!statement.trim()) continue
        const size = encoder.encode(statement).byteLength
        if (batch.length === MAX_BATCH_STATEMENTS || (batch.length > 0 && bytes + size > MAX_BATCH_BYTES)) {
          yield batch
          batch = []
          bytes = 0
        }
        batch.push(statement)
        bytes += size
      }
      if (done) break
    }
    if (batch.length > 0) yield batch
  } finally {
    await reader.cancel().catch(() => {})
    reader.releaseLock()
  }
}
