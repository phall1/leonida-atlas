import { STOP_COUNT, type StopRecord, type StoredRun } from "./model.ts"

const PREFIX = "leonida:drift:v1:"

const finiteInteger = (value: unknown, maximum: number): value is number =>
  typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= maximum

const parseRecord = (value: unknown): StopRecord | null | undefined => {
  if (value === null) return null
  if (typeof value !== "object" || value === null) return undefined
  if (!("status" in value) || (value.status !== "solved" && value.status !== "skipped")) return undefined
  if (!("attempts" in value) || !finiteInteger(value.attempts, 999)) return undefined
  if (!("hints" in value) || !finiteInteger(value.hints, 2)) return undefined
  if (!("milliseconds" in value) || !finiteInteger(value.milliseconds, 31_536_000_000)) return undefined
  return { status: value.status, attempts: value.attempts, hints: value.hints, milliseconds: value.milliseconds }
}

export const parseRun = (value: unknown, seed: string, ids: ReadonlyArray<string>): StoredRun | null => {
  if (typeof value !== "object" || value === null) return null
  if (!("version" in value) || value.version !== 1 || !("seed" in value) || value.seed !== seed) return null
  if (!("ids" in value) || !Array.isArray(value.ids) || value.ids.length !== ids.length || !value.ids.every((id, index) => id === ids[index])) return null
  if (!("records" in value) || !Array.isArray(value.records) || value.records.length !== STOP_COUNT) return null
  const records = value.records.map(parseRecord)
  if (records.some((record) => record === undefined)) return null
  if (!("startedAt" in value) || !finiteInteger(value.startedAt, Number.MAX_SAFE_INTEGER)) return null
  if (!("completedAt" in value) || !(value.completedAt === null || finiteInteger(value.completedAt, Number.MAX_SAFE_INTEGER))) return null
  const complete = records.every((record) => record !== null)
  if (complete !== (value.completedAt !== null)) return null
  return {
    version: 1,
    seed,
    ids: [...ids],
    records: records as ReadonlyArray<StopRecord | null>,
    startedAt: value.startedAt,
    completedAt: value.completedAt
  }
}

export const freshRun = (seed: string, ids: ReadonlyArray<string>, now: number): StoredRun => ({
  version: 1,
  seed,
  ids: [...ids],
  records: Array.from({ length: STOP_COUNT }, () => null),
  startedAt: now,
  completedAt: null
})

export const readRun = (storage: Pick<Storage, "getItem"> | undefined, seed: string, ids: ReadonlyArray<string>, now: number): StoredRun => {
  try {
    const raw = storage?.getItem(`${PREFIX}${seed}`)
    if (!raw) return freshRun(seed, ids, now)
    return parseRun(JSON.parse(raw), seed, ids) ?? freshRun(seed, ids, now)
  } catch {
    return freshRun(seed, ids, now)
  }
}

export const writeRun = (storage: Pick<Storage, "setItem"> | undefined, run: StoredRun): void => {
  try {
    storage?.setItem(`${PREFIX}${run.seed}`, JSON.stringify(run))
  } catch {
    // Private browsing and storage quotas must not stop an expedition.
  }
}
