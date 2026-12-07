/**
 * Instant search on the phone: a compact index of every place name (one row
 * per name and category), every record in the knowledge layer and every
 * category, built at build time from `data/atlas.json` and lazy-loaded after
 * the first paint. A query matches on every keystroke, tolerates typos and
 * speaks the game's slang ("whip", "score", "bird"). Deep questions still go
 * to the API when the player presses Enter.
 *
 * Pure: the build calls `buildIndexData`, the page `makeIndex` and `find`.
 */
import type { IntentId } from "./shell.ts"

/** The serialized index (JSON, a hashed static asset). Tuples keep it small. */
export type IndexData = {
  readonly v: 1
  /** id, name, layer, colour, keywords, places */
  readonly cats: ReadonlyArray<readonly [string, string, string, string, string, number]>
  readonly areas: ReadonlyArray<string>
  /** name, category index, area index (-1: none), x, y, first place id, places with this name */
  readonly places: ReadonlyArray<readonly [string, number, number, number, number, string, number]>
  /** name, type, id, chapter (-1: unknown), extra words to match */
  readonly things: ReadonlyArray<readonly [string, string, string, number, string]>
}

type AtlasLike = {
  readonly layers: ReadonlyArray<{ readonly id: string; readonly color: string }>
  readonly categories: ReadonlyArray<{ readonly id: string; readonly name: string; readonly layer: string; readonly keywords?: ReadonlyArray<string> | undefined; readonly count?: number | undefined }>
  readonly places: ReadonlyArray<{ readonly id: string; readonly name: string; readonly category: string; readonly position: { readonly x: number; readonly y: number }; readonly area: ReadonlyArray<string> }>
  readonly entities: ReadonlyArray<{ readonly id: string; readonly type: string; readonly name: string; readonly facts: ReadonlyArray<{ readonly key: string; readonly value: unknown }> }>
}

/** Fact keys whose words also find a record (a car by its make or class). */
const ALIAS_KEYS = new Set(["make", "displayName", "vehicleClass", "targetKind", "weaponClass", "group", "kind"])

export const buildIndexData = (atlas: AtlasLike): IndexData => {
  const layerColor = new Map(atlas.layers.map((l) => [l.id, l.color]))
  const catIndex = new Map(atlas.categories.map((c, i) => [c.id, i]))
  const areas: Array<string> = []
  const areaIndex = new Map<string, number>()
  const groups = new Map<string, [string, number, number, number, number, string, number]>()
  for (const p of atlas.places) {
    const cat = catIndex.get(p.category)
    if (cat === undefined) continue
    const key = `${p.category}|${p.name.toLowerCase()}`
    const group = groups.get(key)
    if (group) {
      group[6]++
      continue
    }
    const area = p.area[0]
    let a = -1
    if (area !== undefined) {
      a = areaIndex.get(area) ?? areas.length
      if (a === areas.length) {
        areas.push(area)
        areaIndex.set(area, a)
      }
    }
    groups.set(key, [p.name, cat, a, Math.round(p.position.x), Math.round(p.position.y), p.id, 1])
  }
  const counts = new Map<string, number>()
  for (const p of atlas.places) counts.set(p.category, (counts.get(p.category) ?? 0) + 1)
  return {
    v: 1,
    cats: atlas.categories.map((c) => [c.id, c.name, c.layer, layerColor.get(c.layer) ?? "#e2e8f0", (c.keywords ?? []).join(" "), counts.get(c.id) ?? 0]),
    areas,
    places: [...groups.values()],
    things: atlas.entities
      .filter((e) => e.type !== "region")
      .map((e) => {
        const chapter = e.facts.find((f) => f.key === "chapter" && typeof f.value === "number")?.value
        const alias = e.facts.filter((f) => ALIAS_KEYS.has(f.key) && typeof f.value === "string").map((f) => f.value as string).join(" ")
        return [e.name, e.type, e.id, typeof chapter === "number" ? chapter : -1, alias] as const
      })
  }
}

// ---------------------------------------------------------------- words

/** Lower case, no accents or apostrophes, words split on anything else. */
export const words = (text: string): Array<string> =>
  text.toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/['’]/g, "").split(/[^a-z0-9]+/).filter(Boolean)

/** A light plural fold: "flamingos" and "flamingo" are one word, "class" stays. */
export const stem = (word: string) =>
  word.length > 4 && word.endsWith("ies") ? `${word.slice(0, -3)}y` : word.length > 3 && word.endsWith("s") && !word.endsWith("ss") ? word.slice(0, -1) : word

const STOP = new Set(["the", "a", "an", "of", "in", "to", "for", "and", "where", "is", "find", "me", "my", "some", "on", "at", "best", "near", "nearest", "closest"])

/** Player words for what the atlas calls something else; each also searches as itself. */
export const SLANG: Readonly<Record<string, ReadonlyArray<string>>> = {
  whip: ["car", "vehicle"],
  ride: ["car", "vehicle"],
  wheel: ["car", "vehicle"],
  bird: ["flamingo"],
  score: ["robbery", "heist", "bank", "vault", "safe"],
  lick: ["robbery", "heist", "bank"],
  heist: ["robbery", "bank", "vault"],
  rob: ["robbery", "bank", "store"],
  strap: ["gun", "weapon"],
  piece: ["gun", "weapon"],
  gat: ["gun", "weapon"],
  heat: ["gun", "weapon"],
  burner: ["phone", "gun"],
  ammo: ["gun", "ammunation"],
  crib: ["safehouse", "property", "house"],
  pad: ["safehouse", "property"],
  spot: ["safehouse", "property"],
  cop: ["police"],
  popo: ["police"],
  chopper: ["helicopter"],
  heli: ["helicopter"],
  bike: ["motorcycle", "bicycle"],
  drip: ["clothing", "clothes"],
  fit: ["clothing", "clothes"],
  threads: ["clothing", "clothes"],
  ink: ["tattoo"],
  trim: ["barber"],
  haircut: ["barber"],
  grub: ["restaurant", "food"],
  eat: ["restaurant", "food"],
  gas: ["fuel", "gas"],
  mod: ["customs", "mod"],
  tune: ["customs", "mod"],
  alien: ["ufo"],
  gator: ["alligator"],
  gem: ["collectible", "treasure"],
  loot: ["treasure", "safe", "vault"]
}

/** Words that, alone or with a "fast"/"best", ask for one of the four precomputed answers. */
const INTENT_SLANG: ReadonlyArray<readonly [IntentId, ReadonlySet<string>]> = [
  ["cars", new Set(["car", "whip", "ride", "supercar", "hypercar", "fastest", "fast", "quickest"])],
  ["scores", new Set(["score", "heist", "lick", "robbery", "biggest", "money", "payout"])],
  ["flamingos", new Set(["flamingo", "bird", "cocaine"])],
  ["plan", new Set(["plan", "chapter", "next", "todo"])]
]

/** Words that sharpen an intent without changing it ("fast whips", "big scores"). */
const QUALIFIERS = new Set(["fast", "fastest", "quickest", "top", "biggest", "big", "pink", "good", "sick"])

// ---------------------------------------------------------------- index

type Doc = { readonly kind: 0 | 1 | 2; readonly i: number; readonly name: string; readonly words: ReadonlyArray<string>; readonly boost: number }

export type Index = {
  readonly data: IndexData
  readonly docs: ReadonlyArray<Doc>
  /** word → documents containing it */
  readonly postings: ReadonlyMap<string, ReadonlyArray<number>>
  /** every word, sorted, for prefix ranges */
  readonly sorted: ReadonlyArray<string>
  /** words by length, for typo matching */
  readonly byLength: ReadonlyArray<ReadonlyArray<string>>
}

export const makeIndex = (data: IndexData): Index => {
  const docs: Array<Doc> = []
  const unnamed = /^unnamed\b/i
  data.places.forEach(([name, cat, area, , , , count], i) => {
    const c = data.cats[cat]
    const own = words(name).map(stem)
    const extra = [...words(c?.[1] ?? ""), ...(area >= 0 ? words(data.areas[area] ?? "") : [])].map(stem)
    docs.push({ kind: 0, i, name: words(name).join(" "), words: [...own, ...extra.map((w) => `~${w}`)], boost: (unnamed.test(name) ? -2 : 0) + Math.log2(count + 1) * 0.08 })
  })
  data.things.forEach(([name, type, , , alias], i) => {
    docs.push({ kind: 1, i, name: words(name).join(" "), words: [...words(name).map(stem), ...[...words(alias), ...words(type)].map((w) => `~${stem(w)}`)], boost: 0.35 })
  })
  data.cats.forEach(([, name, , , keywords], i) => {
    docs.push({ kind: 2, i, name: words(name).join(" "), words: [...words(name).map(stem), ...words(keywords).map((w) => `~${stem(w)}`)], boost: 0.6 })
  })
  const postings = new Map<string, Array<number>>()
  docs.forEach((doc, d) => {
    for (const w of new Set(doc.words)) {
      const list = postings.get(w)
      if (list) list.push(d)
      else postings.set(w, [d])
    }
  })
  // Typo and prefix matching look at the bare words; `~` marks a secondary word (category, area, alias).
  const bare = new Set<string>()
  for (const w of postings.keys()) bare.add(w.startsWith("~") ? w.slice(1) : w)
  const sorted = [...bare].sort()
  const byLength: Array<Array<string>> = []
  for (const w of sorted) (byLength[w.length] ??= []).push(w)
  return { data, docs, postings, sorted, byLength }
}

// ---------------------------------------------------------------- matching

/** Damerau-Levenshtein distance, giving up past `max`. */
export const distance = (a: string, b: string, max: number): number => {
  if (Math.abs(a.length - b.length) > max) return max + 1
  let prev2: Array<number> = []
  let prev = Array.from({ length: b.length + 1 }, (_, j) => j)
  for (let i = 1; i <= a.length; i++) {
    const row = [i]
    let best = i
    for (let j = 1; j <= b.length; j++) {
      const cost = a[i - 1] === b[j - 1] ? 0 : 1
      let v = Math.min(prev[j]! + 1, row[j - 1]! + 1, prev[j - 1]! + cost)
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) v = Math.min(v, prev2[j - 2]! + 1)
      row.push(v)
      if (v < best) best = v
    }
    if (best > max) return max + 1
    prev2 = prev
    prev = row
  }
  return prev[b.length]!
}

const lowerBound = (sorted: ReadonlyArray<string>, key: string) => {
  let lo = 0
  let hi = sorted.length
  while (lo < hi) {
    const mid = (lo + hi) >> 1
    if (sorted[mid]! < key) lo = mid + 1
    else hi = mid
  }
  return lo
}

/** Index words a query word matches, with how well: exact 3, prefix 2, one typo 1.4, two 0.9. */
const matches = (index: Index, q: string, last: boolean): Map<string, number> => {
  const out = new Map<string, number>()
  const add = (w: string, s: number) => {
    if ((out.get(w) ?? 0) < s) out.set(w, s)
  }
  if (index.postings.has(q) || index.postings.has(`~${q}`)) add(q, 3)
  // Prefixes: as typed (the last word), or a shortened word anywhere ("rob" → "robbery").
  if (q.length >= (last ? 1 : 3)) {
    for (let k = lowerBound(index.sorted, q); k < index.sorted.length && index.sorted[k]!.startsWith(q); k++) {
      const w = index.sorted[k]!
      if (w !== q) add(w, 2 - Math.min(0.6, (w.length - q.length) * 0.05))
    }
  }
  if (q.length >= 4) {
    const max = q.length >= 8 ? 2 : 1
    for (let len = q.length - max; len <= q.length + max; len++) {
      for (const w of index.byLength[len] ?? []) {
        if (out.has(w)) continue
        const d = distance(q, w, max)
        if (d <= max) add(w, d === 1 ? 1.4 : 0.9)
      }
    }
    // A typo in a word still being typed: compare against the start of longer words.
    if (last && q.length >= 5) {
      for (let len = q.length + 2; len < index.byLength.length; len++) {
        for (const w of index.byLength[len] ?? []) {
          if (!out.has(w) && distance(q, w.slice(0, q.length), 1) <= 1) add(w, 1.1)
        }
      }
    }
  }
  return out
}

// ---------------------------------------------------------------- results

export type FoundPlace = {
  readonly id: string
  readonly name: string
  readonly category: string
  readonly categoryName: string
  readonly layer: string
  readonly color: string
  readonly area: string | null
  readonly x: number
  readonly y: number
  readonly count: number
}
export type FoundThing = { readonly id: string; readonly name: string; readonly type: string; readonly chapter: number | null }
export type FoundCategory = { readonly id: string; readonly name: string; readonly layer: string; readonly color: string; readonly count: number }
export type Found = {
  readonly query: string
  readonly intent: IntentId | null
  readonly places: ReadonlyArray<FoundPlace>
  readonly things: ReadonlyArray<FoundThing>
  readonly categories: ReadonlyArray<FoundCategory>
}

const empty = (query: string): Found => ({ query, intent: null, places: [], things: [], categories: [] })

/** The intent a query's words point at, if they are only intent words (and "fast", "best"…). */
export const intentOf = (query: string): IntentId | null => {
  if (/^\s*what (can|should|do) i do\b/i.test(query)) return "plan"
  const ws = words(query).map(stem).filter((w) => !STOP.has(w))
  if (ws.length === 0 || ws.length > 3) return null
  return INTENT_SLANG.find(([, set]) => ws.some((w) => set.has(w)) && ws.every((w) => set.has(w) || QUALIFIERS.has(w)))?.[0] ?? null
}

/**
 * Everything the index knows that matches `query`: every word must match
 * (as typed, as a prefix, with a typo, or through slang), ranked by how well.
 */
export const find = (index: Index, query: string, limits = { places: 8, things: 6, categories: 3 }): Found => {
  const raw = words(query).map(stem)
  const terms = raw.filter((w) => !STOP.has(w))
  const ws = terms.length > 0 ? terms : raw
  if (ws.length === 0) return empty(query)
  const scores = new Map<number, number>()
  ws.forEach((w, n) => {
    const last = n === ws.length - 1
    const variants = new Map<string, number>([[w, 1]])
    for (const alt of SLANG[w] ?? []) variants.set(stem(alt), 0.85)
    const best = new Map<number, number>()
    for (const [variant, weight] of variants) {
      for (const [word, s] of matches(index, variant, last)) {
        for (const [key, factor] of [[word, 1], [`~${word}`, 0.55]] as const) {
          for (const d of index.postings.get(key) ?? []) {
            const v = s * weight * factor
            if ((best.get(d) ?? 0) < v) best.set(d, v)
          }
        }
      }
    }
    if (n === 0) {
      for (const [d, v] of best) scores.set(d, v)
    } else {
      for (const [d, v] of scores) {
        const add = best.get(d)
        if (add === undefined) scores.delete(d)
        else scores.set(d, v + add)
      }
    }
  })
  const phrase = ws.join(" ")
  const ranked = [...scores].map(([d, s]) => {
    const doc = index.docs[d]!
    const bonus = doc.name === phrase ? 4 : doc.name.startsWith(phrase) ? 2 : 0
    return { doc, score: s + bonus + doc.boost }
  }).sort((a, b) => b.score - a.score || a.doc.name.length - b.doc.name.length)

  const { data } = index
  const places: Array<FoundPlace> = []
  const things: Array<FoundThing> = []
  const categories: Array<FoundCategory> = []
  for (const { doc } of ranked) {
    if (doc.kind === 0 && places.length < limits.places) {
      const [name, cat, area, x, y, id, count] = data.places[doc.i]!
      const c = data.cats[cat]!
      places.push({ id, name, category: c[0], categoryName: c[1], layer: c[2], color: c[3], area: area >= 0 ? data.areas[area] ?? null : null, x, y, count })
    } else if (doc.kind === 1 && things.length < limits.things) {
      const [name, type, id, chapter] = data.things[doc.i]!
      things.push({ id, name, type, chapter: chapter >= 0 ? chapter : null })
    } else if (doc.kind === 2 && categories.length < limits.categories) {
      const [id, name, layer, color, , count] = data.cats[doc.i]!
      categories.push({ id, name, layer, color, count })
    }
    if (places.length >= limits.places && things.length >= limits.things && categories.length >= limits.categories) break
  }
  return { query, intent: intentOf(query), places, things, categories }
}
