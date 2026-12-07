/**
 * Plain-HTML parsing of selected GTABase GTA VI pages: vehicle pages in the
 * classes the acceptance question ranks, and story mission pages. Only the
 * labelled facts are read (ratings, prices, seats, storage, chapter, giver,
 * cash rewards, named unlocks, the missions a page says must come first).
 * Descriptions, walkthrough prose and images are never read.
 */
import type { Entity, FactValue } from "../../src/domain/Knowledge.ts"
import type { EvidenceFile } from "./reviewed-facts.ts"

export const GTABASE = "https://www.gtabase.com"
/** Vehicle classes fetched: hypercars and supercars, sports cars, and the classes that carry cargo. */
export const GTABASE_VEHICLE_CLASSES = ["super", "sports", "commercial", "industrial", "vans", "pickups"] as const

export interface PageRef {
  readonly url: string
  readonly file: string
}

type Evidence = typeof EvidenceFile.Type[number]

// ---------------------------------------------------------------- html helpers

const ENTITIES: Record<string, string> = { amp: "&", quot: "\"", apos: "'", lt: "<", gt: ">", nbsp: " ", rsquo: "'", lsquo: "'" }

export const textOf = (html: string) =>
  html
    .replace(/<[^>]+>/g, " ")
    .replace(/&#0*39;|&#x27;/g, "'")
    .replace(/&#(\d+);/g, (_, n: string) => String.fromCodePoint(Number(n)))
    .replace(/&([a-z]+);/g, (whole, name: string) => ENTITIES[name] ?? whole)
    .replace(/[‘’]/g, "'")
    .replace(/\s+/g, " ")
    .trim()

/** Every `field-label` / `field-value` pair on a page, keyed by label; the first occurrence wins. */
export const fieldsOf = (html: string): ReadonlyMap<string, string> => {
  const fields = new Map<string, string>()
  const pair = /<(?:span|div) class="field-label[^"]*">\s*([^<]+?)\s*<\/(?:span|div)>\s*<(?:span|div) class="field-value[^"]*">([\s\S]*?)<\/li>/g
  for (const m of html.matchAll(pair)) {
    const label = textOf(m[1]!)
    if (!fields.has(label)) fields.set(label, textOf(m[2]!))
  }
  return fields
}

const money = (text: string | undefined) => {
  const m = text?.match(/^\$\s?([\d,]+)$/)
  return m ? Number(m[1]!.replace(/,/g, "")) : undefined
}
const integer = (text: string | undefined) => (text && /^\d+$/.test(text) ? Number(text) : undefined)
const ratingOf = (text: string | undefined) => {
  if (!text || !/^\d+(\.\d+)?$/.test(text)) return undefined
  const n = Number(text)
  return n >= 0 && n <= 10 ? n : undefined
}
const yesNo = (text: string | undefined) => (text === "Yes" ? true : text === "No" ? false : undefined)

// ---------------------------------------------------------------- list pages

/** Vehicle page paths linked from a class ranking page, in page order. */
export const vehicleLinks = (html: string): ReadonlyArray<string> =>
  [...new Set([...html.matchAll(/href="(\/(?:vehicles\/gta-6|gta-6\/vehicles)\/[a-z0-9-]+)"/g)].map((m) => m[1]!))]

/** Mission page paths and names from the missions index (the name is the tile image's alt text). */
export const missionLinks = (html: string): ReadonlyArray<{ readonly path: string; readonly name: string }> => {
  const out = new Map<string, string>()
  for (const m of html.matchAll(/<a href="(\/gta-6\/missions\/[a-z0-9-]+)" class="items-row">[\s\S]*?alt="([^"]+)"/g)) {
    if (!out.has(m[1]!)) out.set(m[1]!, textOf(m[2]!))
  }
  return [...out].map(([path, name]) => ({ path, name }))
}

// ---------------------------------------------------------------- vehicle pages

export interface GtabaseVehicle {
  readonly url: string
  readonly name: string
  readonly make?: string
  readonly vehicleClass?: string
  readonly year?: number
  readonly seats?: number
  readonly storage?: number
  readonly security?: string
  readonly tracker?: string
  readonly registrable?: boolean
  readonly storyPrice?: number
  readonly sellValue?: number
  readonly speed?: number
  readonly acceleration?: number
  readonly asphaltHandling?: number
  readonly offRoadHandling?: number
  readonly strength?: number
}

export const parseVehiclePage = (html: string, url: string): GtabaseVehicle | undefined => {
  const name = html.match(/<h2 class="module field-group-title">[\s\S]*?<\/span>([^<]+?): GTA 6 Info<\/h2>/)?.[1]
  if (!name) return undefined
  const f = fieldsOf(html)
  const present = (o: Record<string, string | number | boolean | undefined>) =>
    Object.fromEntries(Object.entries(o).filter(([, v]) => v !== undefined && v !== ""))
  return present({
    url,
    name: textOf(name),
    make: f.get("Manufacturer"),
    vehicleClass: f.get("Vehicle Class"),
    year: integer(f.get("Model Year")),
    seats: integer(f.get("Seats")),
    storage: integer(f.get("Storage")),
    security: f.get("Security"),
    tracker: f.get("Tracker"),
    registrable: yesNo(f.get("Can Be Registered")),
    storyPrice: money(f.get("Story Mode Price")),
    sellValue: money(f.get("Sell Value (Stolen)")),
    speed: ratingOf(f.get("Speed")),
    acceleration: ratingOf(f.get("Acceleration")),
    asphaltHandling: ratingOf(f.get("Asphalt Handling")),
    offRoadHandling: ratingOf(f.get("Off-Road Handling")),
    strength: ratingOf(f.get("Strength"))
  }) as unknown as GtabaseVehicle
}

// ---------------------------------------------------------------- mission pages

export interface GtabaseMission {
  readonly url: string
  readonly name: string
  readonly chapter?: number
  readonly giver?: string
  /** Mission names the "How To Unlock" field says must be completed first. */
  readonly after: ReadonlyArray<string>
  readonly rewards: ReadonlyArray<{ readonly label: string; readonly value: string }>
}

/** "Completing Company Property and Cooties, then answering…" gives ["Company Property", "Cooties"]. */
export const completedMissions = (unlock: string | undefined): ReadonlyArray<string> => {
  const clause = unlock?.match(/^(?:After )?Complet(?:ing|e)\s+(.+?)(?:[.;]|,\s*(?:then|as|which|and then|after)\b|$)/i)?.[1]
  if (!clause) return []
  return clause.split(/,\s*|\s+and\s+/).map((part) => part.trim()).filter(Boolean)
}

export const parseMissionPage = (html: string, url: string): GtabaseMission | undefined => {
  const name = html.match(/<title>([^<|]+?)\s*\|/)?.[1]
  if (!name || !/GTA 6 Info<\/h2>/.test(html)) return undefined
  const f = fieldsOf(html)
  const chapter = Number(f.get("Chapter")?.match(/^Chapter (\d)$/)?.[1])
  const rewards = [...html.matchAll(/<span class="mission-reward__value">([\s\S]*?)<\/span><span class="mission-reward__label">([\s\S]*?)<\/span>/g)]
    .map((m) => ({ label: textOf(m[2]!), value: textOf(m[1]!) }))
  return {
    url,
    name: textOf(name),
    ...(chapter > 0 ? { chapter } : {}),
    ...(f.get("Mission Giver") ? { giver: f.get("Mission Giver")! } : {}),
    after: completedMissions(f.get("How To Unlock")),
    rewards
  }
}

interface CashPart {
  readonly amount: number
  readonly conditional: boolean
  readonly text: string
}

/** "$150,000 (perfect heist) or $100,000" gives a conditional $150,000 and a plain $100,000. */
export const cashParts = (value: string): ReadonlyArray<CashPart> =>
  value.split(/\s+(?:or|\+)\s+/).flatMap((part) => {
    const m = part.trim().match(/^\$([\d,]+)\s*(.*)$/)
    if (!m) return []
    const amount = Number(m[1]!.replace(/,/g, ""))
    const rest = m[2]!.trim()
    const qualifier = rest.match(/^\(([^)]+)\)$/)?.[1]
    const conditional = rest !== ""
    const text = `$${amount.toLocaleString("en-US")}${!conditional ? "" : qualifier && qualifier.split(" ").length <= 3 ? ` (${qualifier})` : /bonus/i.test(rest) ? " bonus (conditional)" : " (conditional)"}`
    return [{ amount, conditional, text }]
  })

/** Unlock names with explanations in brackets removed; long descriptive phrases are left out. */
const unlockName = (value: string) => {
  const name = value.replace(/\s*\([^)]*\)/g, "").replace(/^Unlocks\s+/i, "").trim()
  return name && name.split(/\s+/).length <= 8 ? name : undefined
}

// ---------------------------------------------------------------- matching

const ordered = (name: string) => name.toLowerCase().normalize("NFKD").replace(/\p{M}/gu, "").replace(/[^a-z0-9]/g, "")
/** Case-, accent- and punctuation-insensitive name key: "Clonin’ Keys, Makin’ GS" = "Clonin' Keys, Makin' Gs". */
export const nameKeyOf = ordered
const withoutYear = (name: string) => name.replace(/(^|\s)'\d\d(?=\s|$)/g, " ").trim()
/** Order-insensitive name key without model-year tokens: "Phantom 1776" = "1776 Phantom", "Cheetah '95" = "Cheetah". */
const tokens = (name: string) => withoutYear(name).toLowerCase().normalize("NFKD").replace(/\p{M}/gu, "").split(/[^a-z0-9]+/).filter(Boolean).sort().join(" ")
const factValue = (entity: Entity, key: string) => entity.facts.find((fact) => fact.key === key)?.value

const sameMake = (a: string, b: string) => {
  const x = ordered(a)
  const y = ordered(b)
  return x === y || (x.length >= 4 && y.length >= 4 && (x.startsWith(y) || y.startsWith(x)))
}

/** The single vehicle record a GTABase page describes, or undefined when none or several match. */
export const vehicleMatcher = (entities: ReadonlyArray<Entity>) => {
  const vehicles = entities.filter((entity) => entity.type === "vehicle")
  return (page: GtabaseVehicle): Entity | undefined => {
    const name = tokens(page.name)
    const full = tokens(`${page.make ?? ""} ${page.name}`)
    const hits = vehicles.filter((entity) => {
      const own = tokens(entity.name)
      if (own === full) return true
      const makes = [factValue(entity, "make"), factValue(entity, "displayMake")].filter((v): v is string => typeof v === "string")
      if (makes.length > 0 && !(page.make && makes.some((make) => sameMake(make, page.make!)))) return false
      const display = factValue(entity, "displayName")
      const bare = makes.map((make) => tokens(entity.name.replace(new RegExp(`^('\\d\\d\\s+)?${make.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s+`, "i"), "")))
      return [own, typeof display === "string" ? tokens(display) : "", ...bare].includes(name)
    })
    if (hits.length <= 1) return hits[0]
    const byYear = hits.filter((entity) => factValue(entity, "year") === page.year)
    return byYear.length === 1 ? byYear[0] : undefined
  }
}

const byName = (entities: ReadonlyArray<Entity>, type: Entity["type"]) => {
  const names = new Map<string, Entity | null>()
  for (const entity of entities.filter((e) => e.type === type)) {
    const key = ordered(entity.name)
    names.set(key, names.has(key) ? null : entity)
  }
  return (name: string) => names.get(ordered(name)) ?? undefined
}

// ---------------------------------------------------------------- evidence rows

const known = (facts: Record<string, FactValue | undefined>) =>
  Object.fromEntries(Object.entries(facts).filter(([, value]) => value !== undefined && value !== null)) as Record<string, FactValue>

export const STORAGE_NOTE = "GTABase's 'Storage' value for the vehicle's trunk; the source does not state the unit."

export const vehicleEvidence = (pages: ReadonlyArray<GtabaseVehicle>, entities: ReadonlyArray<Entity>) => {
  const match = vehicleMatcher(entities)
  const rows: Array<Evidence> = []
  const unmatched: Array<string> = []
  for (const page of pages) {
    const entity = match(page)
    if (!entity) {
      unmatched.push(page.url)
      continue
    }
    const reference = page.url
    rows.push({
      ids: [entity.id],
      reference,
      facts: known({
        speedRating: page.speed,
        accelerationRating: page.acceleration,
        asphaltHandlingRating: page.asphaltHandling,
        offRoadHandlingRating: page.offRoadHandling,
        strengthRating: page.strength,
        seats: page.seats,
        registrable: page.registrable,
        listedStoryPrice: page.storyPrice,
        sellValue: page.sellValue,
        theftSecurity: page.security,
        tracker: page.tracker
      })
    })
    if (page.storage !== undefined) rows.push({ ids: [entity.id], reference, note: STORAGE_NOTE, facts: { cargoCapacity: page.storage } })
  }
  return { rows: rows.filter((row) => Object.keys(row.facts).length > 0), unmatched }
}

export const missionEvidence = (pages: ReadonlyArray<GtabaseMission>, entities: ReadonlyArray<Entity>) => {
  const mission = byName(entities, "mission")
  const character = byName(entities, "character")
  const equipment = byName(entities, "equipment")
  const rows: Array<Evidence> = []
  const unmatched: Array<string> = []
  for (const page of pages) {
    const entity = mission(page.name)
    if (!entity) {
      unmatched.push(page.url)
      continue
    }
    const cash = page.rewards.filter((r) => r.label === "Cash").flatMap((r) => cashParts(r.value))
    const base = cash.filter((part) => !part.conditional)
    const unlocks = page.rewards.filter((r) => r.label === "Unlocked").map((r) => unlockName(r.value)).filter((n): n is string => !!n)
    const prior = page.after.map((name) => mission(name)).filter((m): m is Entity => !!m && m.id !== entity.id)
    const giver = page.giver ? character(page.giver) ?? character(page.giver.split(" ")[0]!) : undefined
    const gear = unlocks.map((name) => equipment(name)).filter((e): e is Entity => !!e)
    rows.push({
      ids: [entity.id],
      reference: page.url,
      facts: known({
        chapter: page.chapter,
        giver: page.giver,
        cashReward: base.length === 1 ? base[0]!.amount : undefined,
        rewards: cash.length + unlocks.length > 0 ? [...cash.map((part) => part.text), ...unlocks.map((name) => `Unlocks ${name}`)] : undefined,
        prerequisites: prior.length > 0 ? prior.map((m) => `Complete ${m.name}.`) : undefined
      }),
      links: [
        ...prior.map((m) => ({ rel: "requires-mission", target: m.id })),
        ...(giver ? [{ rel: "given-by", target: giver.id }] : []),
        ...gear.map((e) => ({ rel: "rewards", target: e.id }))
      ]
    })
    for (const e of gear) rows.push({ ids: [e.id], reference: page.url, facts: {}, links: [{ rel: "requires-mission", target: entity.id }] })
  }
  return { rows, unmatched }
}

// ---------------------------------------------------------------- claim equivalence

const dollars = (value: FactValue) =>
  [...(Array.isArray(value) ? value.join(" ") : String(value)).matchAll(/\$([\d,]+)/g)].map((m) => Number(m[1]!.replace(/,/g, ""))).sort((a, b) => a - b).join()
const words = (value: string) => new Set(value.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean))

/**
 * Two differently worded claims that say the same thing are corroboration, not
 * a conflict: reward lists whose cash amounts do not differ, a giver named in
 * full or by first name, or prerequisite text that names the same missions.
 */
export const equivalentClaim = (key: string, existing: FactValue, incoming: FactValue): boolean => {
  if (existing === null || incoming === null) return false
  // Reward lists differ in detail between outlets; only different cash amounts are a disagreement.
  if (key === "rewards") return dollars(existing) === "" || dollars(incoming) === "" || dollars(existing) === dollars(incoming)
  if (key === "giver" && typeof existing === "string" && typeof incoming === "string") {
    const [a, b] = [words(existing), words(incoming)]
    return [...a].every((w) => b.has(w)) || [...b].every((w) => a.has(w))
  }
  if (key === "prerequisites" && Array.isArray(existing) && Array.isArray(incoming)) {
    const text = ordered(existing.join(" "))
    const names = incoming.map((line) => line.match(/^Complete (.+)\.$/)?.[1]).filter((n): n is string => !!n)
    return names.length > 0 && names.every((name) => text.includes(ordered(name)))
  }
  return false
}
