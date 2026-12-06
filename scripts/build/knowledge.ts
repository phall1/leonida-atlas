/**
 * Builds the knowledge layer (entities with facts, provenance and relations)
 * from the compiled places and catalogues plus GTA Atlas's structured rows.
 * Deterministic: the same inputs always give the same entities. A fact no
 * source gives is emitted as `unknown` with a null value.
 */
import type { Category, Place, Region, Source, Species, Vehicle, Weapon } from "../../src/domain/Atlas.ts"
import { entityUrl, placeUrl, SITE, typeSpec } from "../../src/domain/Catalogue.ts"
import type { Entity, EntityType, Fact, FactValue, Relation, Verification } from "../../src/domain/Knowledge.ts"
import type { parseGangCompletion, parseModelLabels } from "./hash-database.ts"
import { slug } from "./taxonomy.ts"

// ---------------------------------------------------------------- inputs

/** GTAVIMap's robbery profile for one marker, as its app bundle defines it. */
export interface RobberyProfile {
  readonly security?: string
  readonly totalPayout?: readonly [number, number]
  readonly cashRegisters?: number
  readonly cashDrawers?: number
  readonly safes?: number
  readonly vaults?: number
  readonly depositBoxes?: number
  readonly valuables?: ReadonlyArray<{ readonly id: string; readonly labelKey: string; readonly safe?: boolean }>
}

const PROFILE_KEYS = /^(security|totalPayout|cashRegisters|cashDrawers|safes|vaults|depositBoxes|valuables)$/

/**
 * Reads the robbery profiles out of GTAVIMap's minified bundle: object
 * literals such as `Rn={security:\`high\`,totalPayout:[135e3,205e3],...}`
 * and the map from marker keys to them (`native_big_bank_4e0ef11d:Rn`). The
 * literals are converted to JSON text and parsed; nothing is evaluated.
 */
export const parseRobberyProfiles = (bundle: string): Map<string, RobberyProfile> => {
  const byName = new Map<string, RobberyProfile>()
  const literal = /([A-Za-z_$][\w$]*)=\{([A-Za-z]+):/g
  for (let m = literal.exec(bundle); m; m = literal.exec(bundle)) {
    if (!PROFILE_KEYS.test(m[2]!)) continue
    const start = m.index + m[1]!.length + 1
    let depth = 0
    let i = start
    for (; i < bundle.length; i++) {
      const c = bundle[i]
      if (c === "`") i = bundle.indexOf("`", i + 1)
      else if (c === "{" || c === "[") depth++
      else if ((c === "}" || c === "]") && --depth === 0) break
    }
    const json = bundle
      .slice(start, i + 1)
      .replace(/`([^`]*)`/g, (_, s: string) => JSON.stringify(s))
      .replace(/!0/g, "true")
      .replace(/!1/g, "false")
      .replace(/([{,])([A-Za-z_$][\w$]*):/g, "$1\"$2\":")
    try {
      byName.set(m[1]!, JSON.parse(json) as RobberyProfile)
    } catch {
      // A literal that uses variables is code, not a profile.
    }
  }
  const profiles = new Map<string, RobberyProfile>()
  const assignment = /(native_[a-z0-9_]+):([A-Za-z_$][\w$]*)(?=[,}])/g
  for (let m = assignment.exec(bundle); m; m = assignment.exec(bundle)) {
    const profile = byName.get(m[2]!)
    if (profile) profiles.set(m[1]!, profile)
  }
  return profiles
}

const WORD_NUMBERS: Record<string, number> = { one: 1, two: 2, three: 3, four: 4, five: 5, six: 6 }

/** The earliest chapter a sentence says something is available in, with the sentence. */
export const chapterMention = (text: string | undefined): { readonly chapter: number; readonly note: string } | undefined => {
  if (!text) return undefined
  const hits = [...text.matchAll(/\bchapter\s+(\d+|one|two|three|four|five|six)\b/gi)].map((m) => Number(m[1]) || WORD_NUMBERS[m[1]!.toLowerCase()] || 0).filter((n) => n > 0)
  if (hits.length === 0) return undefined
  return { chapter: Math.min(...hits), note: text.trim() }
}

interface AgRow {
  readonly slug: string
  readonly name: string
  readonly confidence?: string
  readonly last_verified?: string
  readonly sources?: ReadonlyArray<string>
}
interface AgAcquisition {
  readonly method: string
  readonly detail?: string | null
}
export interface AtlasGta {
  readonly vehicles: ReadonlyArray<AgRow & {
    readonly class?: string | null
    readonly manufacturer?: string | null
    readonly seats?: number | null
    readonly price?: number | null
    readonly register_cost?: number | null
    readonly sell_value?: number | null
    readonly storable?: boolean | null
    readonly acquisition?: ReadonlyArray<AgAcquisition>
    readonly stats?: Record<string, number | string | null>
  }>
  readonly missions: ReadonlyArray<AgRow & {
    readonly order: number
    readonly strand?: string | null
    readonly giver?: string | null
    readonly prerequisites?: ReadonlyArray<unknown>
    readonly recommended_loadout?: ReadonlyArray<unknown>
    readonly objectives?: ReadonlyArray<{ readonly text: string }>
  }>
  readonly properties: ReadonlyArray<AgRow & {
    readonly property_type: string
    readonly price?: number | null
    readonly vehicle_capacity?: number | null
    readonly income?: { readonly amount?: number | null; readonly period?: string | null } | null
    readonly features?: ReadonlyArray<string>
    readonly unlock_requirement?: string | null
  }>
  readonly characters: ReadonlyArray<AgRow & {
    readonly role?: string | null
    readonly affiliations?: ReadonlyArray<string>
    readonly region?: string | null
    readonly voice_actor?: string | null
  }>
  readonly collectibles: ReadonlyArray<AgRow & {
    readonly set_total?: number | null
    readonly access?: string | null
    readonly reward?: string | null
  }>
  readonly weapons: ReadonlyArray<AgRow & {
    readonly acquisition?: ReadonlyArray<AgAcquisition>
    readonly manufacturer?: string | null
    readonly price?: number | null
    readonly stats?: Record<string, number | string | null>
  }>
}

export interface KnowledgeInput {
  readonly sources: ReadonlyArray<Source>
  readonly categories: ReadonlyArray<Category>
  readonly regions: ReadonlyArray<Region>
  readonly places: ReadonlyArray<Place>
  readonly vehicles: ReadonlyArray<Vehicle>
  readonly weapons: ReadonlyArray<Weapon>
  readonly species: ReadonlyArray<Species>
  readonly profiles: ReadonlyMap<string, RobberyProfile>
  readonly labels: Readonly<Record<string, string>>
  readonly atlasGta: AtlasGta
  readonly modelLabels: ReturnType<typeof parseModelLabels>
  readonly gangCompletion: ReturnType<typeof parseGangCompletion>
}

// ---------------------------------------------------------------- helpers

interface FactIn {
  readonly value: FactValue
  readonly status: Exclude<Verification, "unknown">
  readonly source: string
  readonly note?: string
  readonly alternatives?: NonNullable<Fact["alternatives"]>
}

const RANK: Record<Verification, number> = { confirmed: 4, "community-reported": 3, estimated: 2, speculative: 1, unknown: 0 }

/** GTA Atlas marks rows confirmed (checked against the game or two outlets) or likely. */
const agStatus = (row: AgRow): Exclude<Verification, "unknown"> => (row.confidence === "confirmed" ? "confirmed" : row.confidence === "likely" ? "community-reported" : "speculative")
const placeStatus = (place: Place): Exclude<Verification, "unknown"> =>
  place.confidence === "game-files" ? "confirmed" : place.confidence === "community" ? "community-reported" : "estimated"

/** Name key that ignores order, punctuation and case: "Interstate Benson '97" = "'97 Interstate Benson". */
const nameKey = (name: string) =>
  name.toLowerCase().normalize("NFKD").replace(/[^a-z0-9 ]+/g, " ").split(/\s+/).filter(Boolean).sort().join(" ")

const editDistance = (a: string, b: string) => {
  const row = Array.from({ length: b.length + 1 }, (_, i) => i)
  for (let i = 1; i <= a.length; i++) {
    let prev = row[0]!
    row[0] = i
    for (let j = 1; j <= b.length; j++) {
      const tmp = row[j]!
      row[j] = Math.min(row[j]! + 1, row[j - 1]! + 1, prev + (a[i - 1] === b[j - 1] ? 0 : 1))
      prev = tmp
    }
  }
  return row[b.length]!
}

/** Finds a row by name: exact key first, then a near spelling (Cartwright / Cartright). */
const matcher = <R extends { readonly name: string }>(rows: ReadonlyArray<R>) => {
  const exact = new Map(rows.map((r) => [nameKey(r.name), r]))
  return (name: string): R | undefined => {
    const key = nameKey(name)
    const hit = exact.get(key)
    if (hit) return hit
    if (key.length < 8) return undefined
    let best: R | undefined
    let bestDistance = 3
    for (const [k, r] of exact) {
      const d = editDistance(k, key)
      if (d < bestDistance) {
        best = r
        bestDistance = d
      }
    }
    return best
  }
}

const usable = (value: unknown): value is string | number | boolean | ReadonlyArray<string> =>
  value !== null && value !== undefined && value !== "" && !(Array.isArray(value) && value.length === 0)

const PLACEHOLDER = /we have not pinned|not .* yet\b/i

const acquisitionDetails = (entries: ReadonlyArray<AgAcquisition> | undefined) =>
  [...new Set((entries ?? []).flatMap(({ method, detail }) =>
    detail?.trim() && !PLACEHOLDER.test(detail) ? [`${method}: ${detail.trim()}`] : []))]

/** Accept name matches only when both catalogues identify a single record by that name. */
const exactCatalogueMatches = <T, R extends T>(
  rows: ReadonlyArray<R>,
  catalogue: ReadonlyArray<T>,
  key: (row: T) => string
) => {
  const unique = <I extends T>(items: ReadonlyArray<I>) => {
    const names = new Map<string, I | null>()
    for (const item of items) {
      const normalized = key(item)
      if (normalized) names.set(normalized, names.has(normalized) ? null : item)
    }
    return names
  }
  const sourceNames = unique(rows)
  const catalogueNames = unique(catalogue)
  return (row: T) => {
    const normalized = key(row)
    return catalogueNames.get(normalized) ? sourceNames.get(normalized) ?? undefined : undefined
  }
}

const orderedName = (name: string) => name.toLowerCase().normalize("NFKD").replace(/\p{M}/gu, "").replace(/[^a-z0-9]/g, "")
const vehicleMatchKey = (row: { readonly name: string }) => nameKey(row.name)
const weaponMatchKey = (row: { readonly name: string }) => orderedName(row.name)

const brandAbbreviations: Readonly<Record<string, string>> = {
  armureriedebelgique: "adb",
  bohemiazbranindustries: "bzi",
  fairviewfirearms: "fairview",
  haunersindustries: "hauners"
}

const brandedWeapon = ({ name, manufacturer }: { readonly name: string; readonly manufacturer?: string | null }) => {
  if (!manufacturer) return ""
  const maker = orderedName(manufacturer)
  const brand = brandAbbreviations[maker] ?? maker
  const display = orderedName(name)
  const prefix = [maker, brand].find((value) => display.startsWith(value))
  return `${brand}:${prefix ? display.slice(prefix.length) : display}`
}

const fromAtlasGta = (row: AgRow | undefined, value: FactValue | undefined, note?: string): FactIn | undefined =>
  row && usable(value) ? { value, status: agStatus(row), source: "atlasgta", ...(note ? { note } : {}) } : undefined

const rating = (value: unknown) => typeof value === "number" && Number.isFinite(value) && value >= 0 && value <= 10 ? value : undefined
const count = (value: unknown) => typeof value === "number" && Number.isSafeInteger(value) && value >= 0 ? value : undefined
const fromGameLabels = (value: FactValue | undefined, note: string): FactIn | undefined =>
  usable(value) ? { value, source: "nothgm", status: "confirmed", note } : undefined

const weaponRatings = (row: AtlasGta["weapons"][number] | undefined) => {
  const stats = row?.stats
  if (!stats || typeof stats.measured_by !== "string" || !stats.measured_by.endsWith(", published ratings")) return {}
  const rated = (key: string) => fromAtlasGta(row, rating(stats[key]), String(stats.measured_by))
  return {
    damageRating: rated("damage"),
    accuracyRating: rated("accuracy"),
    rangeRating: rated("range"),
    handlingRating: rated("handling_rating"),
    overallRating: rated("overall_rating"),
    magazineSize: fromAtlasGta(row, count(stats.clip_size), String(stats.measured_by))
  }
}

export const buildKnowledge = (input: KnowledgeInput): ReadonlyArray<Entity> => {
  const sourceDate = new Map(input.sources.map((s) => [s.id, s.retrievedAt]))
  const categoryById = new Map(input.categories.map((c) => [c.id, c]))
  const entities = new Map<string, Entity>()
  // Places in the named-vehicle categories (Randy's cars, standout vehicles) carry
  // a name, not a model link: match it to the catalogue by name.
  const vehicleExact = matcher(input.vehicles)
  const tails = new Map<string, Array<Vehicle>>()
  for (const v of input.vehicles) {
    const tail = v.name.toLowerCase().split(/\s+/).at(-1)!
    tails.set(tail, [...(tails.get(tail) ?? []), v])
  }
  const vehicleOf = (place: Place): { readonly id: string; readonly name: string; readonly exact: boolean } | undefined => {
    if (place.vehicle) return { id: place.vehicle, name: place.name, exact: true }
    if (!/vehicle/.test(place.category)) return undefined
    const exact = vehicleExact(place.name)
    if (exact) return { id: exact.id, name: exact.name, exact: true }
    const byTail = tails.get(place.name.toLowerCase().split(/\s+/).at(-1)!)
    return byTail?.length === 1 ? { id: byTail[0]!.id, name: byTail[0]!.name, exact: false } : undefined
  }
  const label = (key: string) => input.labels[key] ?? key.split(".").pop()!.replace(/_/g, " ")

  const placeRel = (rel: string, place: Place, source: string, note?: string): Relation => ({
    rel,
    target: `place:${place.id}`,
    targetName: place.name,
    targetUrl: placeUrl(place.id),
    status: placeStatus(place),
    source,
    ...(note ? { note } : {})
  })
  const entityRel = (rel: string, type: EntityType, key: string, name: string, status: Exclude<Verification, "unknown">, source: string, note?: string): Relation => ({
    rel,
    target: `${type}:${key}`,
    targetName: name,
    targetUrl: entityUrl(type, key),
    status,
    source,
    ...(note ? { note } : {})
  })
  const categoryRel = (rel: string, category: Category, source: string): Relation => ({
    rel,
    target: `category:${category.id}`,
    targetName: category.name,
    targetUrl: `${SITE}/categories/${category.id}`,
    status: "confirmed",
    source
  })

  const put = (args: {
    readonly type: EntityType
    readonly key: string
    readonly name: string
    readonly summary: string
    readonly facts: Record<string, FactIn | undefined>
    readonly relations?: ReadonlyArray<Relation>
    readonly position?: Place["position"]
    readonly area?: ReadonlyArray<string>
    readonly verifiedAt?: ReadonlyArray<string>
  }) => {
    const spec = typeSpec(args.type)
    const facts: Array<Fact> = spec.attributes.map((attr) => {
      const f = args.facts[attr.key]
      const base = { key: attr.key, label: attr.label, ...(attr.unit ? { unit: attr.unit } : {}) }
      if (!f || !usable(f.value)) return { ...base, value: null, status: "unknown" as const }
      return { ...base, ...f }
    })
    const relations = args.relations ?? []
    const known = facts.filter((f) => f.status !== "unknown")
    const statuses = [...known.map((f) => f.status), ...relations.map((r) => r.status)]
    const verification = statuses.reduce<Verification>((best, s) => (RANK[s] > RANK[best] ? s : best), "unknown")
    const sources = [...new Set([...known.flatMap((f) => [f.source!, ...(f.alternatives ?? []).map((a) => a.source)]), ...relations.map((r) => r.source).filter((s): s is string => !!s)])].sort()
    const dates = [...sources.map((s) => sourceDate.get(s) ?? ""), ...(args.verifiedAt ?? [])].filter(Boolean).sort()
    const chapter = facts.find((f) => f.key === "availableFromChapter" || (args.type === "mission" && f.key === "chapter"))?.value
    const entity: Entity = {
      id: `${args.type}:${args.key}`,
      type: args.type,
      name: args.name,
      url: entityUrl(args.type, args.key),
      summary: args.summary,
      facts,
      relations,
      verification,
      sources,
      gameVersion: sources.includes("durtyfree-vi") ? "1.0.2.1" : "unknown",
      updatedAt: dates.at(-1) ?? "",
      ...(args.position ? { position: args.position } : {}),
      ...(args.area && args.area.length > 0 ? { area: args.area } : {}),
      chapter: typeof chapter === "number" ? chapter : args.type === "chapter" ? Number(args.key) : null
    }
    entities.set(entity.id, entity)
    return entity
  }

  // Chapters and missions (GTA Atlas) ------------------------------------------
  const missions = [...input.atlasGta.missions].sort((a, b) => a.order - b.order)
  const chapterOf = (strand: string | null | undefined) => {
    const m = strand?.match(/^Chapter\s+(\d+):\s*(.+)$/i)
    return m ? { number: Number(m[1]), title: m[2]!.trim() } : undefined
  }
  const chapters = new Map<number, { title: string; missions: Array<(typeof missions)[number]> }>()
  for (const mission of missions) {
    const ch = chapterOf(mission.strand)
    if (!ch) continue
    const entry = chapters.get(ch.number) ?? { title: ch.title, missions: [] }
    entry.missions.push(mission)
    chapters.set(ch.number, entry)
  }
  missions.forEach((mission, i) => {
    const ch = chapterOf(mission.strand)
    const status = agStatus(mission)
    const prev = missions[i - 1]
    const next = missions[i + 1]
    const orderNote = "Published story order (GTA Atlas, after PC Gamer); not a confirmed prerequisite."
    put({
      type: "mission",
      key: mission.slug,
      name: mission.name,
      summary: `Story mission${ch ? ` in Chapter ${ch.number}: ${ch.title}` : ""}, number ${mission.order} in the published order.`,
      facts: {
        chapter: ch ? { value: ch.number, status, source: "atlasgta" } : undefined,
        order: { value: mission.order, status, source: "atlasgta" },
        giver: mission.giver ? { value: mission.giver, status, source: "atlasgta" } : undefined,
        objectives: { value: (mission.objectives ?? []).map((o) => o.text), status, source: "atlasgta" }
      },
      relations: [
        ...(ch ? [entityRel("part-of", "chapter", String(ch.number), `Chapter ${ch.number}: ${ch.title}`, status, "atlasgta")] : []),
        ...(prev ? [entityRel("follows", "mission", prev.slug, prev.name, status, "atlasgta", orderNote)] : []),
        ...(next ? [entityRel("precedes", "mission", next.slug, next.name, status, "atlasgta", orderNote)] : [])
      ],
      verifiedAt: mission.last_verified ? [mission.last_verified] : []
    })
  })

  // Characters --------------------------------------------------------------------
  const characterKeys = new Map<string, string>()
  for (const c of input.atlasGta.characters) {
    const status = agStatus(c)
    characterKeys.set(c.name.toLowerCase(), c.slug)
    characterKeys.set(c.name.split(/\s+/)[0]!.toLowerCase(), c.slug)
    put({
      type: "character",
      key: c.slug,
      name: c.name,
      summary: `${c.role ? `${c.role[0]!.toUpperCase()}${c.role.slice(1)} character` : "Character"}${(c.affiliations ?? []).length > 0 ? ` (${c.affiliations!.join(", ")})` : ""}.`,
      facts: {
        role: c.role ? { value: c.role, status, source: "atlasgta" } : undefined,
        affiliations: { value: c.affiliations ?? [], status, source: "atlasgta" },
        homeRegion: c.region ? { value: c.region.replace(/-/g, " "), status, source: "atlasgta" } : undefined,
        voiceActor: c.voice_actor ? { value: c.voice_actor, status, source: "atlasgta" } : undefined
      },
      verifiedAt: c.last_verified ? [c.last_verified] : []
    })
  }
  // Contacts mapped by GTAVIMap, and the vehicles they hand out.
  const contactVehicles = (first: string) =>
    input.places.flatMap((p) => {
      const v = p.category === `${first}-vehicles` ? vehicleOf(p) : undefined
      return v ? [{ place: p, vehicle: v }] : []
    })
  for (const place of input.places.filter((p) => p.category === "contacts")) {
    if (/'s\b|lockup/i.test(place.name)) continue
    const first = place.name.split(/\s+/)[0]!.toLowerCase()
    const key = characterKeys.get(first) ?? slug(place.name)
    const existing = entities.get(`character:${key}`)
    const vehiclesOffered = [...new Map(contactVehicles(first).map((x) => [x.vehicle.id, x])).values()]
    const relations: Array<Relation> = [
      ...(existing?.relations ?? []),
      placeRel("located-at", place, "gtavimap", "Contact location; access can depend on story progress."),
      ...vehiclesOffered.map(({ place: p, vehicle: v }) =>
        entityRel("offers", "vehicle", v.id, v.name, v.exact ? "confirmed" : "estimated", "gtavimap", `Listed under ${categoryById.get(p.category)?.name ?? p.category} as "${p.name}".`))
    ]
    const facts: Record<string, FactIn | undefined> = existing
      ? Object.fromEntries(existing.facts.filter((f) => f.status !== "unknown").map((f) => [f.key, { value: f.value, status: f.status as Exclude<Verification, "unknown">, source: f.source!, ...(f.note ? { note: f.note } : {}) }]))
      : { role: { value: "contact", status: "confirmed", source: "gtavimap" } }
    put({
      type: "character",
      key,
      name: existing?.name ?? place.name,
      summary: existing ? `${existing.summary} Contact on the map in ${place.area.join(", ")}.` : `Contact in ${place.area.join(", ")}.`,
      facts,
      relations,
      position: place.position,
      area: place.area
    })
  }

  // Robbery targets -----------------------------------------------------------------
  const rewardsFound = new Map<string, { name: string; robberies: Array<{ key: string; name: string }> }>()
  const vehicleByTail = input.vehicles.filter((v) => v.spawnCount > 0 || v.make)
  const robberyCategories = new Set(input.categories.filter((c) => c.layer === "robberies" && c.id !== "contacts").map((c) => c.id))
  for (const place of input.places) {
    const key = place.id.replace(/^gtavimap:/, "")
    const profile = input.profiles.get(key)
    if (!robberyCategories.has(place.category) && !profile) continue
    const category = categoryById.get(place.category)!
    const src = "gtavimap"
    const reported = (value: FactValue | undefined): FactIn | undefined => (value === undefined ? undefined : { value, status: "community-reported", source: src })
    const chapter = chapterMention(place.description) ?? chapterMention(place.hint)
    const unconfirmed = /unconfirmed/i.test(place.description ?? "") || /unconfirmed/i.test(category.description)
    const valuables = (profile?.valuables ?? []).map((v) => label(v.labelKey))
    for (const name of valuables) {
      if (/^(safe( \d)?|safes|locked safe)$/i.test(name)) continue
      const rk = slug(name)
      const entry = rewardsFound.get(rk) ?? { name, robberies: [] }
      entry.robberies.push({ key, name: place.name })
      rewardsFound.set(rk, entry)
    }
    const code = place.attributes.code ?? place.attributes.doorCode
    const payout = profile?.totalPayout
    const ownerHash = /^native_(?:criminal|operation)_compound_([0-9a-f]{8})$/.exec(key)?.[1]
    const completion = ownerHash ? input.gangCompletion.get(ownerHash) : undefined
    put({
      type: "robbery",
      key,
      name: place.name,
      summary: `${category.name} target in ${place.area.join(", ") || "Leonida"}${profile?.security ? `, ${profile.security} security` : ""}${payout ? `, take $${payout[0].toLocaleString("en-US")}-$${payout[1].toLocaleString("en-US")}` : ""}.`,
      facts: {
        targetKind: { value: category.name, status: unconfirmed ? "speculative" : placeStatus(place), source: src, ...(unconfirmed ? { note: "The source says availability in free roam is unconfirmed." } : {}) },
        securityLevel: reported(profile?.security),
        payoutMin: reported(payout?.[0]),
        payoutMax: reported(payout?.[1]),
        cashRegisters: reported(profile?.cashRegisters),
        cashDrawers: reported(profile?.cashDrawers),
        safes: reported(profile?.safes),
        vaults: reported(profile?.vaults),
        depositBoxes: reported(profile?.depositBoxes),
        valuables: reported(valuables.length > 0 ? valuables : undefined),
        code: code !== undefined ? { value: String(code), status: placeStatus(place), source: src } : undefined,
        countsForCompletion: fromGameLabels(completion?.counts, `Matched story-save owner ${ownerHash ?? ""} (${completion?.name ?? ""}).`),
        availableFromChapter: chapter ? { value: chapter.chapter, status: "community-reported", source: src, note: chapter.note } : undefined
      },
      relations: [
        placeRel("located-at", place, src),
        ...valuables.filter((n) => !/^(safe( \d)?|safes|locked safe)$/i.test(n)).map((n) => entityRel("has-valuable", "reward", slug(n), n, "community-reported", src)),
        ...(category.layer === "crime" ? [entityRel("part-of", "business", category.id, category.name, "confirmed", src)] : []),
        ...(chapter ? [entityRel("available-from", "chapter", String(chapter.chapter), `Chapter ${chapter.chapter}`, "community-reported", src, chapter.note)] : [])
      ],
      position: place.position,
      area: place.area
    })
  }

  // Rewards (named valuables) -----------------------------------------------------
  for (const [key, reward] of rewardsFound) {
    const tail = reward.name.split(/\s+/).at(-1)!.toLowerCase()
    const vehicle = vehicleByTail.find((v) => v.name.toLowerCase().split(/\s+/).at(-1) === tail && v.make)
    const kind = /safe|stash/i.test(reward.name) ? "safe or cash" : /weapon|shotgun/i.test(reward.name) ? "weapon" : vehicle ? "vehicle" : "item"
    put({
      type: "reward",
      key,
      name: reward.name,
      summary: `Valuable found in ${reward.robberies.length} robbery target${reward.robberies.length === 1 ? "" : "s"} (GTAVIMap).`,
      facts: {
        kind: { value: kind, status: kind === "vehicle" ? "estimated" : "community-reported", source: "gtavimap", ...(kind === "vehicle" ? { note: `Inferred from the name matching the ${vehicle!.name}.` } : {}) },
        foundIn: { value: reward.robberies.length, status: "community-reported", source: "gtavimap" }
      },
      relations: [
        ...reward.robberies.map((r) => entityRel("found-in", "robbery", r.key, r.name, "community-reported", "gtavimap")),
        ...(kind === "vehicle" ? [entityRel("is-vehicle", "vehicle", vehicle!.id, vehicle!.name, "estimated", "gtavimap", "A variant of this model, matched by name.")] : [])
      ]
    })
  }

  // Vehicles -----------------------------------------------------------------------
  const agVehicle = exactCatalogueMatches(input.atlasGta.vehicles, input.vehicles, vehicleMatchKey)
  const spawnsByVehicle = new Map<string, Array<Place>>()
  for (const place of input.places) {
    const v = vehicleOf(place)
    if (!v) continue
    const list = spawnsByVehicle.get(v.id) ?? []
    list.push(place)
    spawnsByVehicle.set(v.id, list)
  }
  const rewardsByVehicle = new Map<string, Array<Relation>>()
  for (const reward of entities.values()) {
    if (reward.type !== "reward") continue
    const is = reward.relations.find((r) => r.rel === "is-vehicle")
    if (!is) continue
    const list = rewardsByVehicle.get(is.target) ?? []
    list.push(...reward.relations.filter((r) => r.rel === "found-in").map((r) => ({ ...r, rel: "valuable-in", status: "estimated" as const, note: `As the valuable "${reward.name}".` })))
    rewardsByVehicle.set(is.target, list)
  }
  for (const v of input.vehicles) {
    const spawns = spawnsByVehicle.get(v.id) ?? []
    const ag = agVehicle(v)
    const fromAg = (value: FactValue | undefined, note?: string) => fromAtlasGta(ag, value, note)
    const df: Exclude<Verification, "unknown"> = "confirmed"
    const dfSource = v.sources.includes("durtyfree-vi") ? "durtyfree-vi" : "gtavimap"
    const groups = [...new Set(spawns.map((p) => categoryById.get(p.category)?.name.replace(/ spawns$/, "")).filter((n): n is string => !!n))].sort()
    const chapters = spawns.map((p) => chapterMention(p.description) ?? chapterMention(p.hint)).filter((c) => !!c)
    const agChapter = (ag?.acquisition ?? []).map((x) => chapterMention(x.detail ?? undefined)).find((c) => !!c)
    const chapter = [...chapters, ...(agChapter ? [agChapter] : [])].sort((a, b) => a.chapter - b.chapter)[0]
    const acquisition = acquisitionDetails(ag?.acquisition)
    const stats = ag?.stats ?? {}
    const mappedSpawns = spawns.filter((place) => place.vehicle === v.id)
    const mappedAcquisition: FactIn | undefined = mappedSpawns.length > 0
      ? { value: ["Mapped spawn locations: see spawns-at relations."], status: "confirmed", source: "gtavimap", note: "A mapped spawn does not establish when the vehicle can be driven or kept." }
      : undefined
    const otherMake = fromAg(ag?.manufacturer)
    const makeConflict = otherMake && typeof otherMake.value === "string" && v.make && orderedName(otherMake.value) !== orderedName(v.make)
      ? [{ value: otherMake.value, status: otherMake.status, source: otherMake.source }]
      : undefined
    const labelEntry = input.modelLabels.get(v.hash.toLowerCase().replace(/^0x/, ""))
    const gameLabel = labelEntry?.model.toLowerCase() === v.model.toLowerCase() ? labelEntry : undefined
    const modelNote = `Matched release model ${v.model} (${v.hash}).`
    const offeredBy = spawns.filter((p) => p.category.endsWith("-vehicles") && p.category !== "standout-vehicles" && p.category !== "unique-vehicle-spawns")
    put({
      type: "vehicle",
      key: v.id,
      name: v.name,
      summary: `${v.make ? `${v.make} ` : ""}${v.vehicleClass.toLowerCase()} ${v.type}${groups.length > 0 ? `, in the ${groups.join(", ")} spawn group${groups.length === 1 ? "" : "s"}` : ""}; ${v.spawnCount} mapped spawn point${v.spawnCount === 1 ? "" : "s"}.`,
      facts: {
        make: v.make ? { value: v.make, status: df, source: dfSource, ...(makeConflict ? { alternatives: makeConflict } : {}) } : otherMake,
        displayName: fromGameLabels(gameLabel?.name, modelNote),
        displayMake: fromGameLabels(gameLabel?.make, modelNote),
        vehicleClass: { value: v.vehicleClass, status: df, source: dfSource },
        mapGroups: groups.length > 0 ? { value: groups, status: "confirmed", source: "gtavimap" } : undefined,
        type: { value: v.type, status: df, source: dfSource },
        year: v.year !== undefined ? { value: v.year, status: df, source: dfSource } : undefined,
        swankness: v.swankness !== undefined ? { value: v.swankness, status: df, source: dfSource } : undefined,
        spawnCount: { value: v.spawnCount, status: "confirmed", source: "gtavimap" },
        storyDependent: spawns.length > 0 ? { value: spawns.some((p) => p.tags.includes("story-dependent")), status: "confirmed", source: "gtavimap" } : undefined,
        topSpeed: fromAg(typeof stats.top_speed_kmh === "number" && stats.top_speed_kmh > 0 ? stats.top_speed_kmh : undefined),
        speedRating: fromAg(rating(stats.speed_rating), "GTABase rating, 0-10"),
        accelerationRating: fromAg(rating(stats.acceleration)),
        brakingRating: fromAg(rating(stats.braking)),
        tractionRating: fromAg(rating(stats.traction)),
        offRoadHandlingRating: fromAg(rating(stats.off_road_handling)),
        strengthRating: fromAg(rating(stats.strength)),
        seats: fromAg(ag?.seats),
        price: fromAg(ag?.price),
        registerCost: fromAg(ag?.register_cost),
        sellValue: fromAg(ag?.sell_value),
        storable: fromAg(ag?.storable),
        howToObtain: fromAg(acquisition) ?? mappedAcquisition,
        availableFromChapter: chapter ? { value: chapter.chapter, status: "community-reported", source: chapters.includes(chapter) ? "gtavimap" : "atlasgta", note: chapter.note } : undefined
      },
      relations: [
        ...spawns.slice(0, 25).map((p) => placeRel("spawns-at", p, "gtavimap", p.description)),
        ...offeredBy.map((p) => {
          const first = p.category.replace(/-vehicles$/, "")
          const key = characterKeys.get(first) ?? first
          return entityRel("offered-by", "character", key, first[0]!.toUpperCase() + first.slice(1), "confirmed", "gtavimap")
        }).filter((r, i, all) => all.findIndex((x) => x.target === r.target) === i),
        ...(rewardsByVehicle.get(`vehicle:${v.id}`) ?? []),
        ...(chapter ? [entityRel("available-from", "chapter", String(chapter.chapter), `Chapter ${chapter.chapter}`, "community-reported", chapters.includes(chapter) ? "gtavimap" : "atlasgta", chapter.note)] : [])
      ],
      verifiedAt: ag?.last_verified ? [ag.last_verified] : []
    })
  }

  // Missions that name a vehicle ("Steal the Zorruso for Randy") ------------------------
  for (const mission of missions) {
    const words = mission.name.toLowerCase().split(/[^a-z0-9]+/).filter((w) => w.length >= 5)
    for (const [tail, models] of tails) {
      if (tail.length < 5 || models.length !== 1 || (models[0]!.swankness ?? 0) < 4 || !words.some((w) => editDistance(w, tail) <= 1)) continue
      const v = entities.get(`vehicle:${models[0]!.id}`)
      const m = entities.get(`mission:${mission.slug}`)
      if (!v || !m) continue
      const note = "The mission's name mentions this model; matched by name."
      entities.set(m.id, { ...m, relations: [...m.relations, entityRel("involves-vehicle", "vehicle", models[0]!.id, v.name, "estimated", "atlasgta", note)] })
      entities.set(v.id, { ...v, relations: [...v.relations, entityRel("named-in-mission", "mission", mission.slug, mission.name, "estimated", "atlasgta", note)] })
    }
  }

  // Weapons -------------------------------------------------------------------------
  const agWeapon = exactCatalogueMatches(input.atlasGta.weapons, input.weapons, weaponMatchKey)
  const agBrandedWeapon = exactCatalogueMatches(input.atlasGta.weapons, input.weapons, brandedWeapon)
  const gunStores = categoryById.get("gun-stores")
  for (const w of input.weapons) {
    const ag = agBrandedWeapon(w) ?? agWeapon(w)
    const purchase = (ag?.acquisition ?? []).find((x) => x.method === "purchase")
    const ws: Exclude<Verification, "unknown"> = w.confidence === "confirmed" ? "confirmed" : "community-reported"
    put({
      type: "weapon",
      key: w.id,
      name: w.name,
      summary: `${w.manufacturer ? `${w.manufacturer} ` : ""}${w.weaponClass.toLowerCase()}${w.unique ? " (unique)" : ""}.`,
      facts: {
        manufacturer: w.manufacturer ? { value: w.manufacturer, status: ws, source: "gta6help" } : undefined,
        weaponClass: { value: w.weaponClass, status: ws, source: "gta6help" },
        slot: w.slot ? { value: w.slot, status: ws, source: "gta6help" } : undefined,
        unique: { value: w.unique, status: ws, source: "gta6help" },
        price: fromAtlasGta(ag, count(ag?.price)),
        howToObtain: fromAtlasGta(ag, acquisitionDetails(ag?.acquisition)),
        ...weaponRatings(ag)
      },
      relations: /\bAmmu-Nation\b/i.test(purchase?.detail ?? "") && gunStores ? [categoryRel("sold-at", gunStores, "atlasgta")] : [],
      verifiedAt: ag?.last_verified ? [ag.last_verified] : []
    })
  }

  // Species ---------------------------------------------------------------------------
  const habitats = new Map<string, Array<Place>>()
  for (const place of input.places) {
    const id = place.attributes.speciesId
    if (typeof id !== "string") continue
    const list = habitats.get(id) ?? []
    list.push(place)
    habitats.set(id, list)
  }
  for (const s of input.species) {
    const list = habitats.get(s.id) ?? []
    put({
      type: "species",
      key: s.id,
      name: s.name,
      summary: `${s.group} species with ${list.length} mapped habitat${list.length === 1 ? "" : "s"}.`,
      facts: { group: { value: s.group, status: "confirmed", source: "gtavimap" }, habitats: { value: list.length, status: "confirmed", source: "gtavimap" } },
      relations: list.slice(0, 10).map((p) => placeRel("lives-at", p, "gtavimap"))
    })
  }

  // Properties ------------------------------------------------------------------------
  const propertyPlaces = input.places.filter((p) => ["purchasable-garages", "garages", "landmark-safehouses"].includes(p.category))
  const placeFor = matcher(propertyPlaces)
  const usedPlaces = new Set<string>()
  for (const row of input.atlasGta.properties) {
    const status = agStatus(row)
    const place = placeFor(row.name)
    if (place) usedPlaces.add(place.id)
    put({
      type: "property",
      key: row.slug,
      name: row.name,
      summary: `${row.property_type[0]!.toUpperCase()}${row.property_type.slice(1)}${row.price ? ` for $${row.price.toLocaleString("en-US")}` : ""}${row.vehicle_capacity ? `, holds ${row.vehicle_capacity} vehicle${row.vehicle_capacity === 1 ? "" : "s"}` : ""}.`,
      facts: {
        propertyType: { value: row.property_type, status, source: "atlasgta" },
        price: row.price ? { value: row.price, status, source: "atlasgta" } : undefined,
        vehicleCapacity: row.vehicle_capacity ? { value: row.vehicle_capacity, status, source: "atlasgta" } : undefined,
        income: row.income?.amount ? { value: `$${row.income.amount}${row.income.period ? ` per ${row.income.period}` : ""}`, status, source: "atlasgta" } : undefined,
        features: { value: row.features ?? [], status, source: "atlasgta" },
        unlockRequirement: row.unlock_requirement ? { value: row.unlock_requirement, status, source: "atlasgta" } : undefined
      },
      relations: place ? [placeRel("located-at", place, "gtavimap", "Matched by name.")] : [],
      ...(place ? { position: place.position, area: place.area } : {}),
      verifiedAt: row.last_verified ? [row.last_verified] : []
    })
  }
  for (const place of propertyPlaces) {
    if (usedPlaces.has(place.id)) continue
    const type = place.category === "landmark-safehouses" ? "safehouse" : "garage"
    put({
      type: "property",
      key: slug(place.name),
      name: place.name,
      summary: `${type === "garage" ? "Garage" : "Safehouse"} in ${place.area.join(", ") || "Leonida"}.${place.description ? ` ${place.description}` : ""}`,
      facts: { propertyType: { value: type, status: placeStatus(place), source: place.sources[0]! } },
      relations: [placeRel("located-at", place, place.sources[0]!)],
      position: place.position,
      area: place.area
    })
  }

  // Criminal operations -----------------------------------------------------------------
  for (const category of input.categories.filter((c) => c.layer === "crime")) {
    const sites = input.places.filter((p) => p.category === category.id)
    put({
      type: "business",
      key: category.id,
      name: category.name,
      summary: `${category.description} ${sites.length} mapped site${sites.length === 1 ? "" : "s"}.`,
      facts: {
        sites: { value: sites.length, status: "confirmed", source: "gtavimap" },
        kind: { value: /lab/i.test(category.name) ? "lab" : category.id === "criminals" || category.id === "additional-illegal-operations" || category.id === "final-chapter" ? "operation sites" : "gang", status: "estimated", source: "gtavimap", note: "Classified by this atlas from the category name." }
      },
      relations: sites.slice(0, 30).map((p) => input.profiles.has(p.id.replace(/^gtavimap:/, ""))
        ? entityRel("has-target", "robbery", p.id.replace(/^gtavimap:/, ""), p.name, "confirmed", "gtavimap")
        : placeRel("located-at", p, "gtavimap"))
    })
  }

  // Collectible sets ----------------------------------------------------------------------
  const agCollectible = matcher(input.atlasGta.collectibles)
  for (const category of input.categories.filter((c) => c.collectible)) {
    const ag = agCollectible(category.name) ?? agCollectible(category.name.replace(/^cards? /i, ""))
    const status = ag ? agStatus(ag) : "community-reported"
    const items = input.places.filter((p) => p.category === category.id)
    put({
      type: "collectible",
      key: category.id,
      name: category.name,
      summary: `Collectible set${category.total ? ` of ${category.total}` : ""}; ${items.length} mapped.`,
      facts: {
        total: category.total ? { value: category.total, status: "confirmed", source: "gtavimap" } : ag?.set_total ? { value: ag.set_total, status, source: "atlasgta" } : undefined,
        mapped: { value: items.length, status: "confirmed", source: "gtavimap" },
        access: ag?.access ? { value: ag.access, status, source: "atlasgta" } : undefined,
        reward: ag?.reward ? { value: ag.reward, status, source: "atlasgta" } : undefined
      },
      relations: items.slice(0, 40).map((p) => placeRel("located-at", p, "gtavimap")),
      verifiedAt: ag?.last_verified ? [ag.last_verified] : []
    })
  }

  // Regions --------------------------------------------------------------------------------
  const regionById = new Map(input.regions.map((r) => [r.id, r]))
  for (const r of input.regions) {
    const parent = r.parent ? regionById.get(r.parent) : undefined
    put({
      type: "region",
      key: r.id,
      name: r.name,
      summary: `${r.kind[0]!.toUpperCase()}${r.kind.slice(1)}${parent ? ` in ${parent.name}` : ""} of Leonida.`,
      facts: { kind: { value: r.kind, status: "confirmed", source: r.sources[0] ?? "gtavimap" } },
      relations: parent ? [entityRel("part-of", "region", parent.id, parent.name, "confirmed", r.sources[0] ?? "gtavimap")] : [],
      position: r.position
    })
  }

  // Chapters last, so they can list what becomes available in each ------------------------
  for (const [number, chapter] of [...chapters].sort((a, b) => a[0] - b[0])) {
    const unlocks = [...entities.values()].filter((e) => e.chapter === number && e.type !== "mission")
    put({
      type: "chapter",
      key: String(number),
      name: `Chapter ${number}: ${chapter.title}`,
      summary: `Story chapter ${number}, ${chapter.missions.length} missions in the published order.`,
      facts: {
        number: { value: number, status: "community-reported", source: "atlasgta" },
        title: { value: chapter.title, status: "community-reported", source: "atlasgta" },
        missionCount: { value: chapter.missions.length, status: "community-reported", source: "atlasgta" }
      },
      relations: [
        ...chapter.missions.map((m) => entityRel("includes", "mission", m.slug, m.name, agStatus(m), "atlasgta", `Number ${m.order} in the story order.`)),
        ...unlocks.map((e) => {
          const fact = e.facts.find((f) => f.key === "availableFromChapter")
          return entityRel("unlocks", e.type, e.id.slice(e.type.length + 1), e.name, "community-reported", fact?.source ?? "gtavimap", fact?.note)
        })
      ]
    })
  }

  return [...entities.values()].sort((a, b) => a.id.localeCompare(b.id))
}
