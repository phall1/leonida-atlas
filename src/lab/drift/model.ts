/** Deterministic game logic for DRIFT. Nothing here invents or enriches Atlas facts. */

import { fromLngLat } from "../../domain/World.ts"

export const STOP_COUNT = 5

export interface FeatureCollection {
  readonly type: "FeatureCollection"
  readonly features: ReadonlyArray<SignalFeature>
}

export interface SignalFeature {
  readonly type: "Feature"
  readonly id: string
  readonly geometry: { readonly type: "Point"; readonly coordinates: readonly [number, number] }
  readonly properties: {
    readonly id: string
    readonly name: string
    readonly category: string
    readonly layer: string
  }
}

export interface SignalPlace {
  readonly id: string
  readonly name: string
  readonly category: string
  readonly x: number
  readonly y: number
}

export const CLUE_KINDS = ["alternate", "vowels", "mirror", "caesar", "scramble"] as const
export type ClueKind = (typeof CLUE_KINDS)[number]

export interface Cipher {
  readonly kind: ClueKind
  readonly title: string
  readonly instruction: string
  readonly text: string
  readonly tuning?: true
}

export type StopStatus = "solved" | "skipped"

export interface StopRecord {
  readonly status: StopStatus
  readonly attempts: number
  readonly hints: number
  readonly milliseconds: number
}

export interface StoredRun {
  readonly version: 1
  readonly seed: string
  readonly ids: ReadonlyArray<string>
  readonly records: ReadonlyArray<StopRecord | null>
  readonly startedAt: number
  readonly completedAt: number | null
  readonly receiver?: ReceiverProgress
}

export interface ReceiverProgress {
  readonly attempts: number
  readonly hints: number
}

export const dailySeed = (date: Date): string => date.toISOString().slice(0, 10)

export const cleanSeed = (value: string): string | null => {
  const seed = value.trim().toLowerCase().replace(/[^a-z0-9_-]+/g, "-").replace(/^-+/, "").slice(0, 48).replace(/-+$/, "")
  return /[a-z0-9]/.test(seed) ? seed : null
}

/** FNV-1a: tiny, stable across browsers, and sufficient for replayable puzzle selection. */
export const hashSeed = (seed: string): number => {
  let hash = 0x811c9dc5
  for (const char of seed) {
    hash ^= char.codePointAt(0) ?? 0
    hash = Math.imul(hash, 0x01000193)
  }
  return hash >>> 0
}

export type Random = () => number

export const randomFor = (seed: string): Random => {
  let state = hashSeed(seed)
  return () => {
    state = (state + 0x6d2b79f5) >>> 0
    let value = state
    value = Math.imul(value ^ (value >>> 15), value | 1)
    value ^= value + Math.imul(value ^ (value >>> 7), value | 61)
    return ((value ^ (value >>> 14)) >>> 0) / 4_294_967_296
  }
}

const shuffle = <A>(items: ReadonlyArray<A>, random: Random): Array<A> => {
  const out = [...items]
  for (let index = out.length - 1; index > 0; index--) {
    const other = Math.floor(random() * (index + 1))
    ;[out[index], out[other]] = [out[other]!, out[index]!]
  }
  return out
}

export const normalizeAnswer = (value: string): string =>
  value.normalize("NFKD").replace(/[\u0300-\u036f]/g, "").toLowerCase().replace(/&/g, " and ").replace(/[^a-z0-9]+/g, " ").trim()

const isSignalFeature = (feature: SignalFeature): boolean =>
  feature.geometry.type === "Point" && feature.geometry.coordinates.length === 2 && feature.geometry.coordinates.every(Number.isFinite) &&
  feature.properties.name.trim().length >= 3 && feature.properties.id.length > 0

export const toSignal = (feature: SignalFeature): SignalPlace => ({
  id: feature.properties.id,
  name: feature.properties.name.trim(),
  category: feature.properties.category,
  ...fromLngLat(...feature.geometry.coordinates)
})

const byId = (a: SignalPlace, b: SignalPlace): number => Number(a.id > b.id) - Number(a.id < b.id)

/** Repeated names make a name cipher ambiguous, so they never become targets. */
export const eligibleSignals = (features: ReadonlyArray<SignalFeature>): Array<SignalPlace> => {
  const byName = new Map<string, Array<SignalFeature>>()
  for (const feature of features) {
    if (!isSignalFeature(feature)) continue
    const key = normalizeAnswer(feature.properties.name)
    const group = byName.get(key) ?? []
    group.push(feature)
    byName.set(key, group)
  }
  return [...byName.values()]
    .filter((group) => group.length === 1)
    .map((group) => toSignal(group[0]!))
    .sort(byId)
}

export const distance = (a: Pick<SignalPlace, "x" | "y">, b: Pick<SignalPlace, "x" | "y">): number => Math.hypot(a.x - b.x, a.y - b.y)

const nextSignal = (pool: ReadonlyArray<SignalPlace>, previous: SignalPlace, random: Random): SignalPlace => {
  const desired = 1_600 + random() * 2_800
  return pool
    .map((place) => ({ place, score: Math.abs(distance(previous, place) - desired) + random() * 1_400 }))
    .sort((a, b) => a.score - b.score || byId(a.place, b.place))[0]!.place
}

/** A varied, spatially coherent chain. The same seed and feature set always replay exactly. */
export const generateRoute = (signals: ReadonlyArray<SignalPlace>, seed: string): Array<SignalPlace> => {
  const count = STOP_COUNT
  if (signals.length < count) throw new Error(`DRIFT needs at least ${count} unambiguous places`)
  const ordered = [...signals].sort(byId)
  const random = randomFor(`${seed}:route:v1`)
  const first = ordered[Math.floor(random() * ordered.length)]!
  const route = [first]
  const usedIds = new Set([first.id])
  const usedCategories = new Set([first.category])
  while (route.length < count) {
    const remaining = ordered.filter((place) => !usedIds.has(place.id))
    const freshCategory = remaining.filter((place) => !usedCategories.has(place.category))
    const next = nextSignal(freshCategory.length > 0 ? freshCategory : remaining, route.at(-1)!, random)
    route.push(next)
    usedIds.add(next.id)
    usedCategories.add(next.category)
  }
  return route
}

const mapWords = (value: string, transform: (word: string) => string): string => value.replace(/[a-z]+/gi, transform)

const alternate = (name: string): string =>
  mapWords(name, (word) => {
    let index = 0
    return word.replace(/[a-z]/gi, (letter) => (index++ % 2 === 0 ? letter : "·"))
  })

const vowels = (name: string): string =>
  mapWords(name, (word) => `${word[0] ?? ""}${word.slice(1).replace(/[aeiou]/gi, "")}`)

const mirror = (name: string): string => mapWords(name, (word) => Array.from(word).reverse().join(""))

export const shiftLetters = (name: string, shift: number): string =>
  name.replace(/[a-z]/gi, (letter) => {
    const base = letter === letter.toUpperCase() ? 65 : 97
    return String.fromCharCode(base + ((letter.charCodeAt(0) - base + shift % 26 + 26) % 26))
  })

const scramble = (name: string, random: Random): string =>
  mapWords(name, (word) => {
    if (word.length < 4) return word
    const original = word.slice(1, -1)
    const shuffled = shuffle(Array.from(original), random).join("")
    const middle = shuffled === original ? original.split("").reverse().join("") : shuffled
    return `${word[0]}${middle}${word.at(-1)}`
  })

export const createCipher = (name: string, kind: ClueKind, seed: string): Cipher => {
  switch (kind) {
    case "alternate":
      return { kind, title: "ALTERNATE CARRIER", instruction: "Every second letter dropped. Word order survived.", text: alternate(name) }
    case "vowels":
      return { kind, title: "VOWEL COLLAPSE", instruction: "Vowels erased. Initial letters survived.", text: vowels(name) }
    case "mirror":
      return { kind, title: "MIRROR PHASE", instruction: "Each word reflected. Spaces and punctuation survived.", text: mirror(name) }
    case "caesar": {
      const shift = 1 + (hashSeed(`${seed}:caesar`) % 25)
      return { kind, title: "OFF FREQUENCY", instruction: "Every letter shifted by the same amount. Sweep the dial until the words come through.", text: shiftLetters(name, shift), tuning: true }
    }
    case "scramble": {
      const text = scramble(name, randomFor(`${seed}:scramble:${name}`))
      if (text !== name) return { kind, title: "INTERIOR STATIC", instruction: "Word edges held. Interior letters scrambled.", text }
      const words = name.split(" ")
      return { kind, title: "PHASE SWAP", instruction: "The first word wrapped around to the end. Move it back.", text: [...words.slice(1), words[0]].join(" ") }
    }
  }
}

export const cipherRoute = (route: ReadonlyArray<SignalPlace>, seed: string): Array<Cipher> =>
  route.map((place, index) => createCipher(place.name, CLUE_KINDS[index % CLUE_KINDS.length]!, `${seed}:${index}`))

/** A plaintext fragment used by the second hint; spaces and punctuation remain visible. */
export const plaintextFragment = (name: string, seed: string): string => {
  const random = randomFor(`${seed}:fragment:${name}`)
  let letterIndex = 0
  return name.replace(/[a-z]/gi, (letter) => {
    const index = letterIndex++
    return index === 0 || random() < 0.62 ? letter : "·"
  })
}

const editDistance = (a: string, b: string): number => {
  let previous = Array.from({ length: b.length + 1 }, (_, index) => index)
  for (let row = 1; row <= a.length; row++) {
    const current = [row]
    for (let column = 1; column <= b.length; column++) {
      current[column] = Math.min(
        current[column - 1]! + 1,
        previous[column]! + 1,
        previous[column - 1]! + (a[row - 1] === b[column - 1] ? 0 : 1)
      )
    }
    previous = current
  }
  return previous[b.length]!
}

export const signalStrength = (answer: string, target: string): number => {
  const a = normalizeAnswer(answer)
  const b = normalizeAnswer(target)
  if (!a || !b) return 0
  return Math.max(0, Math.round(100 * (1 - editDistance(a, b) / Math.max(a.length, b.length))))
}

export const isCorrectAnswer = (answer: string, target: string): boolean => {
  const normalized = normalizeAnswer(answer)
  return normalized.length > 0 && normalized === normalizeAnswer(target)
}

export const suggestedNames = (
  signals: ReadonlyArray<SignalPlace>,
  category: string,
  query: string,
  limit = 5
): Array<string> => {
  const normalized = normalizeAnswer(query)
  if (normalized.length < 2) return []
  const names = new Set(signals.filter((place) => place.category === category).map((place) => place.name))
  return [...names]
    .map((name) => {
      const key = normalizeAnswer(name)
      return { name, prefix: key.startsWith(normalized), includes: key.includes(normalized), strength: signalStrength(normalized, key) }
    })
    .filter((candidate) => candidate.includes || candidate.strength >= 55)
    .sort((a, b) => Number(b.prefix) - Number(a.prefix) || b.strength - a.strength || a.name.localeCompare(b.name))
    .slice(0, limit)
    .map((candidate) => candidate.name)
}

/** Paid assist: show a few sourced names without marking which one is the answer. */
export const bandScan = (signals: ReadonlyArray<SignalPlace>, target: SignalPlace, seed: string): Array<string> => {
  const random = randomFor(`${seed}:scan:${target.id}`)
  const others = signals.filter((place) => place.id !== target.id)
  const sameBand = shuffle(others.filter((place) => place.category === target.category), random)
  const otherBands = shuffle(others.filter((place) => place.category !== target.category), random)
  return shuffle([target, ...[...sameBand, ...otherBands].slice(0, 3)], random).map((place) => place.name)
}

export const scoreRecord = (record: StopRecord): number =>
  record.status === "skipped" ? 0 : Math.max(100, 1_000 - record.hints * 150 - record.attempts * 100)

export const totalScore = (records: ReadonlyArray<StopRecord | null>): number =>
  records.reduce((total, record) => total + (record ? scoreRecord(record) : 0), 0)

export const scoreRank = (score: number): string =>
  score >= 4_800 ? "GHOST IN THE STATIC" : score >= 3_500 ? "SIGNAL RUNNER" : score >= 2_000 ? "FIELD OPERATIVE" : "WANDERER"

export const shareGlyph = (record: StopRecord | null): string =>
  !record || record.status === "skipped" ? "⬜" : record.attempts === 0 && record.hints === 0 ? "🟩" : "🟨"

export const shareText = (seed: string, records: ReadonlyArray<StopRecord | null>, url: string): string => {
  const score = totalScore(records)
  return `DRIFT / LEONIDA ${seed}\n${records.map(shareGlyph).join("")} ${score}/5000 · ${scoreRank(score)}\nFive real places. Zero spoilers.\n${url}`
}

export const formatDistance = (metres: number): string => metres < 1_000 ? `${Math.round(metres)} m` : `${(metres / 1_000).toFixed(1)} km`

export const formatDuration = (milliseconds: number): string => {
  const minutes = Math.floor(milliseconds / 60_000)
  const seconds = Math.floor(milliseconds / 1_000) % 60
  return minutes > 0 ? `${minutes}m ${seconds.toString().padStart(2, "0")}s` : `${seconds}s`
}
