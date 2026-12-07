import { STOP_COUNT, type ReceiverProgress, type StopRecord, type StoredRun } from "./model.ts"

const PREFIX = "leonida:drift:v1:"

const finiteInteger = (value: unknown, maximum: number): value is number =>
  typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= maximum

const parseReceiver = (value: unknown): ReceiverProgress | undefined => {
  if (typeof value !== "object" || value === null) return undefined
  if (!("attempts" in value) || !finiteInteger(value.attempts, 999)) return undefined
  if (!("hints" in value) || !finiteInteger(value.hints, 2)) return undefined
  return { attempts: value.attempts, hints: value.hints }
}

const parseRecord = (value: unknown): StopRecord | null | undefined => {
  if (value === null) return null
  if (typeof value !== "object" || !("status" in value) || (value.status !== "solved" && value.status !== "skipped")) return undefined
  const receiver = parseReceiver(value)
  if (!receiver) return undefined
  if (!("milliseconds" in value) || !finiteInteger(value.milliseconds, 31_536_000_000)) return undefined
  return { status: value.status, ...receiver, milliseconds: value.milliseconds }
}

export const parseRun = (value: unknown, seed: string, ids: ReadonlyArray<string>): StoredRun | null => {
  if (typeof value !== "object" || value === null) return null
  if (!("version" in value) || value.version !== 1 || !("seed" in value) || value.seed !== seed) return null
  if (!("ids" in value) || !Array.isArray(value.ids) || value.ids.length !== ids.length || !value.ids.every((id, index) => id === ids[index])) return null
  if (!("records" in value) || !Array.isArray(value.records) || value.records.length !== STOP_COUNT) return null
  const records = value.records.map(parseRecord)
  if (records.some((record) => record === undefined)) return null
  const firstPending = records.indexOf(null)
  if (firstPending >= 0 && records.slice(firstPending).some((record) => record !== null)) return null
  if (!("startedAt" in value) || !finiteInteger(value.startedAt, Number.MAX_SAFE_INTEGER)) return null
  if (!("completedAt" in value) || !(value.completedAt === null || finiteInteger(value.completedAt, Number.MAX_SAFE_INTEGER))) return null
  const complete = firstPending < 0
  if (complete !== (value.completedAt !== null)) return null
  const receiver = !complete && "receiver" in value ? parseReceiver(value.receiver) : undefined
  return {
    version: 1,
    seed,
    ids: [...ids],
    records: records as ReadonlyArray<StopRecord | null>,
    startedAt: value.startedAt,
    completedAt: value.completedAt,
    ...(receiver ? { receiver } : {})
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
