import { describe, expect, test } from "bun:test"
import { decodeLand, fitBounds, LEONIDA_BOUNDS, routeBounds } from "../src/lab/drift/geo.ts"
import {
  bandScan,
  cipherRoute,
  cleanSeed,
  CLUE_KINDS,
  createCipher,
  dailySeed,
  distance,
  eligibleSignals,
  formatDistance,
  formatDuration,
  generateRoute,
  isCorrectAnswer,
  normalizeAnswer,
  plaintextFragment,
  scoreRank,
  shareText,
  shiftLetters,
  signalStrength,
  suggestedNames,
  toSignal,
  totalScore,
  type SignalFeature,
  type SignalPlace,
  type StopRecord
} from "../src/lab/drift/model.ts"
import { freshRun, parseRun, readRun, writeRun } from "../src/lab/drift/storage.ts"

const feature = (id: string, name: string, category: string, x: number, y: number): SignalFeature => ({
  type: "Feature",
  id,
  geometry: { type: "Point", coordinates: [x / 111_319.490793, y / 111_319.490793] },
  properties: { id, name, category, layer: "collectibles" }
})

const signals: Array<SignalPlace> = Array.from({ length: 240 }, (_, index) =>
  toSignal(feature(`test:${index}`, `Signal ${index.toString().padStart(3, "0")} ${index % 2 ? "Blue" : "Gold"}`, `category-${index % 12}`, (index % 20) * 430 - 4_000, Math.floor(index / 20) * 510 - 2_500)))

describe("DRIFT deterministic engine", () => {
  test("daily seeds use UTC and shared seeds are safe URLs", () => {
    expect(dailySeed(new Date("2026-12-06T23:59:59-05:00"))).toBe("2026-12-07")
    expect(cleanSeed("  Vice & Sunshine / 06  ")).toBe("vice-sunshine-06")
    expect(cleanSeed("///")).toBeNull()
    expect(cleanSeed("___")).toBeNull()
    expect(cleanSeed("x".repeat(80))).toHaveLength(48)
    const truncated = cleanSeed(`${"x".repeat(47)}-more`)!
    expect(cleanSeed(truncated)).toBe(truncated)
  })

  test("target filtering removes ambiguous and malformed names", () => {
    const features = [
      feature("a", "Unique Signal", "cards", 0, 0),
      feature("b", "Repeated Signal", "cards", 1, 1),
      feature("c", "Repeated Signal", "cards", 2, 2),
      feature("d", "  Padded Signal  ", "books", 3, 3),
      feature("bad", "Not finite", "books", Number.NaN, 0)
    ]
    expect(eligibleSignals(features).map((place) => place.name)).toEqual(["Unique Signal", "Padded Signal"])
    expect(eligibleSignals([...features].reverse())).toEqual(eligibleSignals(features))
  })

  test("routes replay exactly, ignore input order and vary by seed", () => {
    const a = generateRoute(signals, "2026-12-06")
    const b = generateRoute([...signals].reverse(), "2026-12-06")
    const c = generateRoute(signals, "another-frequency")
    expect(a).toEqual(b)
    expect(a.map((place) => place.id)).not.toEqual(c.map((place) => place.id))
    expect(new Set(a.map((place) => place.id)).size).toBe(5)
    expect(new Set(a.map((place) => place.category)).size).toBe(5)
    expect(a.slice(1).every((place, index) => distance(place, a[index]!) > 0)).toBe(true)
  })

  test("a tiny pool fails explicitly instead of making a broken hunt", () => {
    expect(() => generateRoute(signals.slice(0, 4), "seed")).toThrow("at least 5")
  })

  test("every route receives five different, replayable ciphers", () => {
    const route = generateRoute(signals, "cipher-test")
    const ciphers = cipherRoute(route, "cipher-test")
    expect(ciphers.map((cipher) => cipher.kind)).toEqual([...CLUE_KINDS])
    expect(ciphers).toEqual(cipherRoute(route, "cipher-test"))
    for (const [index, cipher] of ciphers.entries()) {
      expect(cipher.text.length).toBeGreaterThan(0)
      expect(cipher.instruction.length).toBeGreaterThan(10)
      expect(cipher.text).not.toBe(route[index]!.name)
    }
  })

  test("the tuning dial has exactly one readable position and wraps across the alphabet", () => {
    const cipher = createCipher("Az-Z", "caesar", "fixed")
    expect(cipher.tuning).toBe(true)
    expect(cipher.text).toContain("-")
    const guesses = Array.from({ length: 26 }, (_, offset) => shiftLetters(cipher.text, -offset))
    expect(guesses.filter((guess) => guess === "Az-Z")).toHaveLength(1)
    expect(shiftLetters("Az-Z", -1)).toBe("Zy-Y")
  })

  test("plaintext hints retain layout and reveal only a fragment", () => {
    const fragment = plaintextFragment("President Blunt - Blue", "hint-seed")
    expect(fragment).toHaveLength("President Blunt - Blue".length)
    expect(fragment[0]).toBe("P")
    expect(fragment).toContain("·")
    expect(fragment).toContain(" - ")
    expect(fragment).toBe(plaintextFragment("President Blunt - Blue", "hint-seed"))
  })
})

describe("DRIFT receiver rules", () => {
  test("answers ignore case, accents and punctuation, not missing letters", () => {
    expect(normalizeAnswer("  Café & Bar — Blue! ")).toBe("cafe and bar blue")
    expect(isCorrectAnswer("president blunt blue", "President Blunt - Blue")).toBe(true)
    expect(isCorrectAnswer("Prsdnt Blnt Bl", "President Blunt - Blue")).toBe(false)
    expect(isCorrectAnswer("", "President Blunt - Blue")).toBe(false)
  })

  test("signal strength rewards proximity without locking a wrong answer", () => {
    expect(signalStrength("", "Anything")).toBe(0)
    expect(signalStrength("President Blunt Blue", "President Blunt - Blue")).toBe(100)
    expect(signalStrength("President Blunt", "President Blunt - Blue")).toBeGreaterThan(60)
    expect(signalStrength("zzzz", "President Blunt - Blue")).toBeLessThan(30)
  })

  test("suggestions stay in category and rank prefixes first", () => {
    const pool = [
      ...signals,
      toSignal(feature("special", "Signal Alpha", "special", 0, 0)),
      toSignal(feature("other", "Signal Alpha Other", "other", 0, 0))
    ]
    const names = suggestedNames(pool, "special", "sig")
    expect(names).toEqual(["Signal Alpha"])
    expect(suggestedNames(pool, "special", "s")).toEqual([])
  })

  test("a paid scan includes the true name among replayable, distinct names", () => {
    const target = signals[0]!
    const names = bandScan(signals, target, "fixed")
    expect(new Set(names).size).toBe(4)
    expect(names).toContain(target.name)
    expect(names).toEqual(bandScan(signals, target, "fixed"))
    const categoryByName = new Map(signals.map((place) => [place.name, place.category]))
    expect(names.map((name) => categoryByName.get(name))).toEqual(Array(4).fill(target.category))
  })

  test("score and share output penalize assistance and never spoil names", () => {
    const clean: StopRecord = { status: "solved", attempts: 0, hints: 0, milliseconds: 10_000 }
    const assisted: StopRecord = { status: "solved", attempts: 2, hints: 1, milliseconds: 20_000 }
    const skipped: StopRecord = { status: "skipped", attempts: 0, hints: 2, milliseconds: 30_000 }
    const records = [clean, assisted, skipped, clean, clean]
    expect(totalScore(records)).toBe(3_650)
    expect(scoreRank(totalScore(records))).toBe("SIGNAL RUNNER")
    const text = shareText("test-seed", records, "https://gta.phall.io/lab/drift/?seed=test-seed")
    expect(text).toContain("🟩🟨⬜🟩🟩")
    expect(text).toContain("3650/5000")
    expect(text).not.toContain("President")
    expect(text).not.toContain("Signal 000")
  })

  test("formatting is compact on a phone", () => {
    expect(formatDistance(840)).toBe("840 m")
    expect(formatDistance(2_450)).toBe("2.5 km")
    expect(formatDuration(9_000)).toBe("9s")
    expect(formatDuration(125_000)).toBe("2m 05s")
  })
})

describe("DRIFT saved runs", () => {
  const ids = signals.slice(0, 5).map((place) => place.id)

  test("storage round trips and a corrupt payload starts fresh", () => {
    const values = new Map<string, string>()
    const storage = { getItem: (key: string) => values.get(key) ?? null, setItem: (key: string, value: string) => void values.set(key, value) }
    const run = freshRun("seed", ids, 100)
    writeRun(storage, run)
    expect(readRun(storage, "seed", ids, 200)).toEqual(run)
    values.set("leonida:drift:v1:seed", "{broken")
    expect(readRun(storage, "seed", ids, 200)).toEqual(freshRun("seed", ids, 200))
  })

  test("a changed route cannot attach old progress to new places", () => {
    const run = freshRun("seed", ids, 100)
    expect(parseRun(run, "seed", [...ids].reverse())).toBeNull()
  })

  test("completion state and records must agree", () => {
    const record: StopRecord = { status: "solved", attempts: 0, hints: 0, milliseconds: 0 }
    const run = { ...freshRun("seed", ids, 100), records: [record, record, record, record, record] }
    expect(parseRun(run, "seed", ids)).toBeNull()
    expect(parseRun({ ...run, completedAt: 200 }, "seed", ids)?.completedAt).toBe(200)
  })

  test("refresh preserves spent hints and bad locks on the next unsolved stop", () => {
    const run = { ...freshRun("seed", ids, 100), receiver: { attempts: 2, hints: 1 } }
    const parsed = parseRun(JSON.parse(JSON.stringify(run)), "seed", ids)
    expect(parsed?.receiver).toEqual({ attempts: 2, hints: 1 })
    expect(parseRun({ ...run, receiver: { attempts: -1, hints: 50 } }, "seed", ids)?.receiver).toBeUndefined()
  })
})

describe("DRIFT chart geometry", () => {
  test("the island is fitted without distortion and north points up", () => {
    const projection = fitBounds(LEONIDA_BOUNDS, 800, 600, 20)
    const [x, y] = projection.project({ x: 0, y: 0 })
    expect(Number.isFinite(x)).toBe(true)
    expect(Number.isFinite(y)).toBe(true)
    const north = projection.project({ x: 0, y: 100 })
    expect(north[1]).toBeLessThan(y)
    expect(north[0]).toBe(x)
    expect(projection.scale).toBeGreaterThan(0)
  })

  test("route bounds contain every stop with a margin", () => {
    const route = signals.slice(0, 5)
    const bounds = routeBounds(route, 100)
    for (const place of route) {
      expect(place.x).toBeGreaterThanOrEqual(bounds.minX)
      expect(place.x).toBeLessThanOrEqual(bounds.maxX)
      expect(place.y).toBeGreaterThanOrEqual(bounds.minY)
      expect(place.y).toBeLessThanOrEqual(bounds.maxY)
    }
  })

  test("malformed coastline payloads fail at the boundary", () => {
    expect(() => decodeLand({ nope: true })).toThrow()
    expect(decodeLand({ type: "FeatureCollection", features: [] }).features).toEqual([])
    expect(() => decodeLand({
      type: "FeatureCollection",
      features: [{ type: "Feature", geometry: { type: "Polygon", coordinates: [[["east", 0]]] } }]
    })).toThrow()
  })
})

describe("DRIFT real Atlas material", () => {
  test("the shipped dataset has enough unambiguous collectible names", async () => {
    const atlas = await Bun.file(new URL("../data/atlas.json", import.meta.url)).json() as {
      places: Array<{ id: string; name: string; category: string; position: { x: number; y: number } }>
      categories: Array<{ id: string; layer: string }>
    }
    const collectibleCategories = new Set(atlas.categories.filter((category) => category.layer === "collectibles").map((category) => category.id))
    const features = atlas.places
      .filter((place) => collectibleCategories.has(place.category))
      .map((place) => feature(place.id, place.name, place.category, place.position.x, place.position.y))
    const pool = eligibleSignals(features)
    expect(pool.length).toBeGreaterThan(700)
    for (const seed of ["2026-12-06", "2026-12-07", "tailfin", "swamp-static"]) {
      const route = generateRoute(pool, seed)
      expect(route).toHaveLength(5)
      expect(new Set(route.map((place) => place.id)).size).toBe(5)
      expect(cipherRoute(route, seed).every((cipher, index) => cipher.text !== route[index]!.name)).toBe(true)
    }
  })
})
