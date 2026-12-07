/**
 * Compiles every fetched source plus `data/curated/*.json` into one validated
 * dataset, `data/atlas.json`, which the API, MCP server, AI and web map all
 * read. Run `bun run data:fetch` first.
 */
import { BunRuntime, BunServices } from "@effect/platform-bun"
import { Console, Effect, FileSystem, Path, Schema } from "effect"
import {
  AtlasData,
  type AttributeValue,
  type Category,
  Place,
  type Region,
  type Species,
  type Vehicle,
  type Weapon
} from "../src/domain/Atlas.ts"
import { AreaIndex, regionsFromGtavimap } from "./build/areas.ts"
import {
  categoryIcon,
  categoryIdFromGtavimap,
  categoryLayerOverride,
  gtavimapGroupLayer,
  keywords,
  landmarkTagCategory,
  layers,
  slug,
  vehicleClassName,
  vehicleGroupName
} from "./build/taxonomy.ts"
import { cacheDir, gtabaseManifestFile, hashDatabaseGangFile, hashDatabaseVehicleFile, sources } from "./sources.ts"
import { PipelineError } from "./build/errors.ts"
import { CuratedFile } from "../src/domain/Curated.ts"
import { type AtlasGta, type RobberyProfile, buildKnowledge, chapterMention, parseRobberyProfiles } from "./build/knowledge.ts"
import { applyReviewedFacts, EvidenceFile } from "./build/reviewed-facts.ts"
import { equivalentClaim, missionEvidence, type PageRef, parseMissionPage, parseVehiclePage, vehicleEvidence } from "./build/gtabase-pages.ts"
import { parseGangCompletion, parseModelLabels } from "./build/hash-database.ts"
import { coverageMarkdown } from "./coverage.ts"

const root = new URL("../", import.meta.url).pathname

// ---------------------------------------------------------------- inputs

interface GvMarker {
  readonly key: string
  readonly x: number
  readonly y: number
  readonly z?: number
  readonly descriptionI18nKey?: string
  readonly hidden?: boolean
  readonly doorCode?: string
  readonly mapAnchor?: { x: number; y: number; z: number }
  readonly checklist?: ReadonlyArray<{ kind: string; items: ReadonlyArray<{ label: string; labelI18nKey?: string }> }>
}
interface GvGroup {
  readonly key: string
  readonly group: string
  readonly collectible?: boolean
  readonly collectionSize?: number
  readonly markers: ReadonlyArray<GvMarker>
}
type GtadbEntry = [
  name: string,
  xy: [number, number] | null,
  size: unknown,
  real: string | null,
  latlng: [number, number] | null,
  size2: unknown,
  tags: ReadonlyArray<string> | null,
  ...rest: Array<unknown>
]
interface DfVehicle {
  readonly Name: string
  readonly HexHash: string
  readonly Year?: number
  readonly Swankness?: string
  readonly VehicleClass: string
  readonly Type: string
  readonly GameName?: string
  readonly VehicleMakeName?: string
  readonly Flags?: ReadonlyArray<string>
}

const readJson = <A>(file: string) =>
  Effect.gen(function*() {
    const fs = yield* FileSystem.FileSystem
    return JSON.parse(yield* fs.readFileString(file)) as A
  })

const hasXY = (xy: unknown): xy is [number, number] =>
  Array.isArray(xy) && xy.length >= 2 && Number.isFinite(xy[0]) && Number.isFinite(xy[1])
const round = (n: number, digits = 2) => Math.round(n * 10 ** digits) / 10 ** digits
const titleCase = (s: string) => s.replace(/(^|[\s-])([a-z])/g, (_, p, c: string) => p + c.toUpperCase())

// ---------------------------------------------------------------- build

const program = Effect.gen(function*() {
  const fs = yield* FileSystem.FileSystem
  const path = yield* Path.Path
  const src = (...parts: Array<string>) => path.join(cacheDir, ...parts)
  if (!(yield* fs.exists(src("gtavimap", "en.json")))) {
    return yield* new PipelineError({ message: "Sources missing: run `bun run data:fetch` first" })
  }
  const retrievedAt = new Date((yield* fs.stat(src("gtavimap", "en.json"))).mtime.pipe((m) => m._tag === "Some" ? m.value : new Date())).toISOString()

  const en = yield* readJson<Record<string, string>>(src("gtavimap", "en.json"))
  const t = (key: string) => en[`base.${key}`]?.trim() || undefined

  // Regions and area naming ------------------------------------------------
  const regionFile = yield* readJson<ReadonlyArray<{ key: string; markers: ReadonlyArray<any> }>>(src("gtavimap", "regions.json"))
  const regions: Array<Region> = [...regionsFromGtavimap(regionFile.find((g) => g.key === "districts")?.markers ?? [])]

  const gtadb = Object.entries(yield* readJson<Record<string, GtadbEntry>>(src("gtadb", "landmarks.json")))
  const labelled = gtadb.flatMap(([, entry]) => {
    const [name, xy] = entry
    if (!hasXY(xy)) return []
    const parts = name.split(",").map((s) => s.trim()).filter(Boolean)
    return parts.length > 1 ? [{ x: xy[0], y: xy[1], area: parts.slice(1) }] : []
  })
  const areas = new AreaIndex(labelled, regions)

  // Categories --------------------------------------------------------------
  const categories = new Map<string, Category>()
  const ensureCategory = (c: Omit<Category, "count" | "keywords" | "icon" | "color" | "tone"> & { icon?: string }) => {
    const existing = categories.get(c.id)
    if (existing) return existing
    const layer = layers.find((l) => l.id === c.layer)
    if (!layer) throw new Error(`Unknown layer ${c.layer} for ${c.id}`)
    const category: Category = {
      ...c,
      icon: c.icon ?? categoryIcon[c.id] ?? layer.icon,
      color: layer.color,
      tone: layer.tone,
      count: 0,
      keywords: [...(keywords[c.id] ?? []), ...(keywords[c.layer] ?? [])]
    }
    categories.set(c.id, category)
    return category
  }

  const places = new Map<string, Place>()
  const addPlace = (place: Omit<Place, "area"> & { area?: ReadonlyArray<string> }) => {
    const area = (place.area ?? []).filter((a): a is string => typeof a === "string" && a.length > 0)
    const full: Place = { ...place, area: area.length > 0 ? area : areas.areaOf(place.position.x, place.position.y) }
    if (places.has(full.id)) return
    places.set(full.id, full)
  }

  // Vehicle catalog ------------------------------------------------------------
  const dfVehicles = yield* readJson<ReadonlyArray<DfVehicle>>(src("durtyfree-vi", "vehicles.json"))
  const vehicleByHash = new Map(dfVehicles.map((v) => [v.HexHash.toLowerCase().replace(/^0x/, ""), v]))
  const vehicles = new Map<string, Vehicle>()
  const vehicleRecord = (hash: string, displayName: string | undefined, groupClass: string | undefined, seenOnMap: boolean) => {
    const df = vehicleByHash.get(hash)
    const id = df ? slug(df.Name) : `model-${hash}`
    const existing = vehicles.get(id)
    if (existing) {
      if (displayName && existing.name === existing.model) vehicles.set(id, { ...existing, name: displayName })
      return vehicles.get(id)!
    }
    const make = df?.VehicleMakeName ? titleCase(df.VehicleMakeName) : undefined
    const record: Vehicle = {
      id,
      name: displayName ?? df?.Name ?? hash,
      model: df?.Name ?? hash,
      hash: `0x${hash.toUpperCase()}`,
      ...(make ? { make } : {}),
      vehicleClass: df ? vehicleClassName(df.VehicleClass) : groupClass ?? "Unknown",
      type: df ? df.Type.replace(/^VEHICLE_TYPE_/, "").toLowerCase().replace(/_/g, " ") : "unknown",
      ...(df?.Year ? { year: df.Year } : {}),
      ...(df?.Swankness ? { swankness: Number(df.Swankness.replace(/\D/g, "")) || 0 } : {}),
      flags: (df?.Flags ?? []).map((f) => f.replace(/^FLAG_/, "").toLowerCase()),
      spawnCount: 0,
      sources: df && seenOnMap ? ["durtyfree-vi", "gtavimap"] : df ? ["durtyfree-vi"] : ["gtavimap"]
    }
    vehicles.set(id, record)
    return record
  }

  // GTAVIMap datasets --------------------------------------------------------
  const manifest = yield* readJson<{ datasets: ReadonlyArray<{ id: string; path: string }> }>(src("gtavimap", "datasets.json"))
  for (const dataset of manifest.datasets) {
    const file = src("gtavimap", dataset.path.split("/").pop()!)
    if (!(yield* fs.exists(file))) continue
    const groups = yield* readJson<ReadonlyArray<GvGroup>>(file)
    for (const group of groups) {
      const isVehicle = group.group.startsWith("native_vehicle_") && group.key.startsWith("native_vehicle_model_")
      if (isVehicle) {
        const hash = group.key.slice("native_vehicle_model_".length)
        const groupClass = vehicleGroupName[group.group]
        const spawnNote = t("native_vehicle_spawn_note.desc")
        const vehicle = vehicleRecord(hash, t(`${group.key}.name`), groupClass, true)
        const category = ensureCategory({
          id: `spawn-${slug(groupClass ?? vehicle.vehicleClass)}`,
          layer: "vehicles",
          name: `${groupClass ?? vehicle.vehicleClass} spawns`,
          description: `Spawn points for ${(groupClass ?? vehicle.vehicleClass).toLowerCase()} vehicles, read from the game files. ${t("native_vehicle_spawn_note.desc") ?? "Presence can vary by time and story progress."}`,
          collectible: false
        })
        for (const marker of group.markers) {
          const note = marker.descriptionI18nKey ? t(`${marker.descriptionI18nKey}.desc`) : undefined
          addPlace({
            id: `gtavimap:${marker.key}`,
            name: vehicle.name,
            category: category.id,
            position: { x: round(marker.x), y: round(marker.y), ...(marker.z !== undefined ? { z: round(marker.z) } : {}) },
            ...(note && note !== spawnNote ? { description: note } : {}),
            tags: [slug(vehicle.vehicleClass), ...(vehicle.make ? [slug(vehicle.make)] : []), ...(marker.hidden ? ["story-dependent"] : [])],
            attributes: { model: vehicle.model, vehicleClass: vehicle.vehicleClass, ...(vehicle.make ? { make: vehicle.make } : {}) },
            vehicle: vehicle.id,
            confidence: "game-files",
            sources: ["gtavimap"]
          })
          vehicles.set(vehicle.id, { ...vehicles.get(vehicle.id)!, spawnCount: vehicles.get(vehicle.id)!.spawnCount + 1 })
        }
        continue
      }

      const id = categoryIdFromGtavimap(group.key)
      const layer = categoryLayerOverride[id] ?? gtavimapGroupLayer[group.group] ?? "amenities"
      const name = t(`${group.key}.name`) ?? titleCase(id.replace(/-/g, " "))
      const groupDesc = t(`${group.key}.desc`)
      const category = ensureCategory({
        id,
        layer,
        name,
        description: groupDesc && groupDesc !== name ? groupDesc : `${name} in Leonida.`,
        collectible: group.collectible === true,
        ...(group.collectionSize ? { total: group.collectionSize } : {})
      })
      const markerName = t(`${group.key}.marker_name`)
      const markerDesc = t(`${group.key}.marker_desc`)
      for (const marker of group.markers) {
        const attributes: Record<string, AttributeValue> = {}
        if (marker.doorCode) attributes.doorCode = marker.doorCode
        const challenges = (marker.checklist ?? [])
          .flatMap((c) => c.items.map((i) => i.label || (i.labelI18nKey ? en[i.labelI18nKey] : undefined)))
          .filter((s): s is string => !!s)
        if (challenges.length > 0) attributes.challenges = challenges.join(" · ")
        const anchor = marker.mapAnchor
        if (anchor) attributes.startsAt = `${round(anchor.x)}, ${round(anchor.y)}`
        const description = t(`${marker.key}.desc`) ?? (marker.descriptionI18nKey ? t(`${marker.descriptionI18nKey}.desc`) : undefined) ?? markerDesc
        const hint = t(`${marker.key}.hint`)
        const code = description?.match(/\bcode:?\s*(\d{3,6})\b/i)?.[1]
        if (code && !attributes.doorCode) attributes.code = code
        addPlace({
          id: `gtavimap:${marker.key}`,
          name: t(`${marker.key}.name`) ?? markerName ?? name.replace(/s$/, ""),
          category: category.id,
          position: { x: round(marker.x), y: round(marker.y), ...(marker.z !== undefined ? { z: round(marker.z) } : {}) },
          ...(description && description !== name ? { description } : {}),
          ...(hint ? { hint } : {}),
          tags: [...(marker.hidden ? ["story-dependent"] : []), ...(category.collectible ? ["collectible"] : [])],
          attributes,
          confidence: markerDesc?.includes("estimated") ? "estimated" : "game-files",
          sources: ["gtavimap"]
        })
      }
    }
  }

  // DurtyFree catalog entries without spawns -------------------------------
  for (const df of dfVehicles) {
    const hash = df.HexHash.toLowerCase().replace(/^0x/, "")
    if (vehicles.has(slug(df.Name))) continue
    const make = df.VehicleMakeName ? titleCase(df.VehicleMakeName) : undefined
    vehicleRecord(hash, make && df.GameName ? `${make} ${titleCase(df.GameName)}` : undefined, undefined, false)
  }

  // gtadb landmarks -----------------------------------------------------------
  for (const [key, entry] of gtadb) {
    const [fullName, xy, , real, latlng, , rawTags] = entry
    if (!hasXY(xy)) continue
    const tags = (rawTags ?? []).filter((tag) => !/^(l\d|\/\/)/.test(tag))
    const parts = fullName.split(",").map((s) => s.trim()).filter(Boolean)
    const match = landmarkTagCategory.find(([tag]) => tags.includes(tag))
    const [, catId, catName] = match ?? ["", "landmarks-other", "Other landmarks"]
    const category = ensureCategory({
      id: `landmark-${catId}`,
      layer: "landmarks",
      name: catName,
      description: `${catName} mapped by the GTA VI Mapping Project.`,
      collectible: false
    })
    addPlace({
      id: `gtadb:${key}`,
      name: parts[0] && parts[0] !== "?" ? parts[0] : `Unnamed ${catName.toLowerCase().replace(/s$/, "")}`,
      category: category.id,
      position: { x: round(xy[0]), y: round(xy[1]) },
      area: parts.slice(1),
      tags: tags.map((tag) => tag.replace(/^#/, "")),
      attributes: {},
      ...(real && latlng && Number.isFinite(latlng[0]) ? { realWorld: { name: real, lat: latlng[0], lng: latlng[1] } } : {}),
      confidence: tags.includes("unconfirmed") ? "estimated" : "community",
      sources: ["gtadb"]
    })
  }

  // GTA6Help clothing stores: keep the ones GTAVIMap has no store near ------
  const stores = yield* readJson<{ items: ReadonlyArray<{ key: string; name: string; label: string; kind: string; kindName: string; area: string; county: string; x: number; y: number }> }>(src("gta6help", "stores.json"))
  const shopPlaces = [...places.values()].filter((p) => categories.get(p.category)?.layer === "shops")
  for (const store of stores.items) {
    const near = shopPlaces.find((p) => Math.hypot(p.position.x - store.x, p.position.y - store.y) < 80)
    if (near) {
      places.set(near.id, { ...near, attributes: { ...near.attributes, brand: store.name }, sources: [...new Set([...near.sources, "gta6help"])] })
      continue
    }
    const category = ensureCategory({
      id: slug(store.kind),
      layer: "shops",
      name: `${store.kindName} stores`,
      description: `${store.kindName} clothing and shoe stores.`,
      collectible: false,
      icon: "shirt"
    })
    addPlace({
      id: `gta6help:${slug(store.key)}`,
      name: store.name,
      category: category.id,
      position: { x: store.x, y: store.y },
      area: [store.area, store.county],
      tags: ["clothing"],
      attributes: { brand: store.name },
      confidence: "estimated",
      sources: ["gta6help"]
    })
  }

  // Weapons -------------------------------------------------------------------
  const weaponFile = yield* readJson<{ items: ReadonlyArray<{ slug: string; name: string; manufacturer: string | null; className: string; slot: string | null; unique: boolean; confidence: string }> }>(src("gta6help", "weapons.json"))
  const weapons: Array<Weapon> = weaponFile.items.map((w) => ({
    id: w.slug,
    name: w.name,
    ...(w.manufacturer ? { manufacturer: w.manufacturer } : {}),
    weaponClass: w.className,
    ...(w.slot ? { slot: w.slot } : {}),
    unique: w.unique,
    confidence: w.confidence,
    sources: ["gta6help"]
  }))

  // Wildlife: cluster each species' spawn positions into habitats -------------
  const species: Array<Species> = []
  const wildlifeDir = src("gtavimap", "wildlife")
  const wildlifeFiles = (yield* fs.exists(wildlifeDir)) ? yield* fs.readDirectory(wildlifeDir) : []
  for (const file of wildlifeFiles.sort()) {
    const data = yield* readJson<{ key: string; positions?: ReadonlyArray<[number, number, number]>; points?: ReadonlyArray<{ x: number; y: number }> }>(path.join(wildlifeDir, file))
    const positions = data.positions ?? (data.points ?? []).map((p) => [p.x, p.y, 0] as [number, number, number])
    if (positions.length === 0) continue
    const name = en[`ui.wildlife.${data.key}`] ?? titleCase(data.key.replace(/_/g, " "))
    const group = /legendary/.test(data.key) ? "Legendary" : /rare|mutated/.test(data.key) ? "Rare" : /^(cat|dog)_/.test(data.key) ? "Pets" : /fish|bass|snapper|grouper|tuna|shark|eel|ray|jelly|whale|dolphin|marlin|tarpon|snook|cobia|permit|carp|gar|catfish|drum|herring|mackerel|perch|sunfish|bluegill|pickerel|chubsucker|hogfish|lionfish|parrotfish|damselfish|grunt|porgy|spadefish|stingray|sailfish|swordfish|barracuda|jack/.test(data.key) ? "Aquatic" : "Land & air"
    species.push({ id: slug(data.key), name, group, sources: ["gtavimap"] })
    const category = ensureCategory({
      id: `wildlife-${slug(group)}`,
      layer: "wildlife",
      name: `${group} wildlife`,
      description: `Habitats where ${group.toLowerCase()} animals were recorded spawning, clustered from game positions.`,
      collectible: false,
      icon: group === "Aquatic" ? "fish" : group === "Pets" ? "dog" : group === "Legendary" ? "crown" : "paw-print"
    })
    // Greedy 600 m clustering keeps habitats readable without losing coverage.
    const clusters: Array<{ x: number; y: number; z: number; n: number }> = []
    for (const [x, y, z] of positions) {
      const hit = clusters.find((c) => Math.hypot(c.x / c.n - x, c.y / c.n - y) < 600)
      if (hit) {
        hit.x += x
        hit.y += y
        hit.z += z
        hit.n += 1
      } else clusters.push({ x, y, z, n: 1 })
    }
    clusters.forEach((c, i) =>
      addPlace({
        id: `gtavimap:wildlife-${slug(data.key)}-${i}`,
        name: `${name} habitat`,
        category: category.id,
        position: { x: round(c.x / c.n), y: round(c.y / c.n), z: round(c.z / c.n) },
        description: `${c.n} recorded ${name} spawn position${c.n === 1 ? "" : "s"} within about 600 m.`,
        tags: ["wildlife", slug(data.key), slug(group)],
        attributes: { species: name, speciesId: slug(data.key), spawnPositions: c.n },
        confidence: "game-files",
        sources: ["gtavimap"]
      })
    )
  }

  // Curated additions ---------------------------------------------------------
  const curatedDir = path.join(root, "data", "curated")
  const curatedFiles = (yield* fs.exists(curatedDir)) ? (yield* fs.readDirectory(curatedDir)).filter((f) => f.endsWith(".json") && f !== "schema.json") : []
  for (const file of curatedFiles) {
    const curated = yield* Schema.decodeUnknownEffect(CuratedFile)(yield* readJson<unknown>(path.join(curatedDir, file))).pipe(
      Effect.mapError((e) => new PipelineError({ message: `data/curated/${file}: ${e.message}` }))
    )
    for (const place of curated.places) {
      if (!categories.has(place.category)) return yield* new PipelineError({ message: `data/curated/${file}: unknown category ${place.category} for ${place.id}` })
      places.set(place.id, place)
    }
  }

  // Robbery profiles and chapter notes onto places ------------------------------
  const bundleFile = src("gtavimap", "app.js")
  const profiles = (yield* fs.exists(bundleFile)) ? parseRobberyProfiles(yield* fs.readFileString(bundleFile)) : new Map<string, RobberyProfile>()
  for (const place of places.values()) {
    const attributes: Record<string, AttributeValue> = { ...place.attributes }
    const profile = profiles.get(place.id.replace(/^gtavimap:/, ""))
    if (profile?.security) attributes.securityLevel = profile.security
    if (profile?.totalPayout) {
      attributes.payoutMin = profile.totalPayout[0]
      attributes.payoutMax = profile.totalPayout[1]
    }
    for (const key of ["cashRegisters", "cashDrawers", "safes", "vaults", "depositBoxes"] as const) {
      if (profile?.[key] !== undefined) attributes[key] = profile[key]
    }
    if (profile?.valuables && profile.valuables.length > 0) attributes.valuables = profile.valuables.map((v) => en[v.labelKey] ?? v.labelKey).join(" · ")
    const chapter = chapterMention(place.description) ?? chapterMention(place.hint)
    if (chapter) attributes.availableFromChapter = chapter.chapter
    if (Object.keys(attributes).length !== Object.keys(place.attributes).length) places.set(place.id, { ...place, attributes })
  }

  // Assemble, count and validate ----------------------------------------------
  for (const place of places.values()) {
    const category = categories.get(place.category)!
    categories.set(category.id, { ...category, count: category.count + 1 })
  }
  const usedLayers = new Set([...categories.values()].map((c) => c.layer))
  const ag = (name: string) => readJson<{ rows: ReadonlyArray<never> }>(src("atlasgta", `${name}.json`)).pipe(Effect.map((f) => f.rows))
  const atlasGta: AtlasGta = {
    vehicles: yield* ag("vehicles"),
    missions: yield* ag("missions"),
    properties: yield* ag("properties"),
    characters: yield* ag("characters"),
    collectibles: yield* ag("collectibles"),
    weapons: yield* ag("weapons")
  }
  const agIndex = yield* readJson<{ files: ReadonlyArray<{ last_verified?: string }> }>(src("atlasgta", "index.json"))
  if (!(yield* fs.exists(src(gtabaseManifestFile)))) {
    return yield* new PipelineError({ message: "GTABase pages missing: run `bun run data:fetch` first" })
  }
  const gtabase = yield* readJson<{ retrievedAt: string; pages: ReadonlyArray<PageRef & { kind: "vehicle" | "mission" }> }>(src(gtabaseManifestFile))
  const allSources = Object.values(sources).map((s) => ({
    ...s,
    retrievedAt: s.id === "atlasgta"
      ? agIndex.files.map((f) => f.last_verified ?? "").sort().at(-1) || retrievedAt
      : s.id === "gtabase-vi" ? gtabase.retrievedAt : s.retrievedAt || retrievedAt
  }))
  const sortedPlaces = [...places.values()].sort((a, b) => a.id.localeCompare(b.id))
  const sortedCategories = [...categories.values()].sort((a, b) => a.layer.localeCompare(b.layer) || b.count - a.count)
  const sortedVehicles = [...vehicles.values()].sort((a, b) => a.name.localeCompare(b.name))
  const sortedSpecies = species.sort((a, b) => a.name.localeCompare(b.name))
  const knowledge = buildKnowledge({
    sources: allSources,
    categories: sortedCategories,
    regions,
    places: sortedPlaces,
    vehicles: sortedVehicles,
    weapons,
    species: sortedSpecies,
    profiles,
    labels: en,
    atlasGta,
    modelLabels: parseModelLabels(yield* fs.readFileString(src(hashDatabaseVehicleFile))),
    gangCompletion: parseGangCompletion(yield* fs.readFileString(src(hashDatabaseGangFile)))
  })
  let entities = knowledge
  for (const id of ["powerpyx-vi", "gtabase-vi", "gta6help-guides"] as const) {
    const file = `data/evidence/${id}.json`
    const reviewed = yield* Schema.decodeUnknownEffect(EvidenceFile)(yield* readJson<unknown>(path.join(root, file))).pipe(
      Effect.mapError((e) => new PipelineError({ message: `${file}: ${e.message}` }))
    )
    entities = applyReviewedFacts(entities, reviewed, sources[id], places)
  }
  // GTABase pages: labelled facts only, matched to existing records; every value cites its page.
  const pagesOf = (kind: "vehicle" | "mission") =>
    Effect.forEach(gtabase.pages.filter((page) => page.kind === kind), (page) => Effect.map(fs.readFileString(src(page.file)), (html) => ({ page, html })))
  const vehiclePages = (yield* pagesOf("vehicle")).flatMap(({ page, html }) => parseVehiclePage(html, page.url) ?? [])
  const missionPages = (yield* pagesOf("mission")).flatMap(({ page, html }) => parseMissionPage(html, page.url) ?? [])
  const gtabaseVehicles = vehicleEvidence(vehiclePages, entities)
  const gtabaseMissions = missionEvidence(missionPages, entities)
  const gtabaseSource = allSources.find((s) => s.id === "gtabase-vi")!
  entities = applyReviewedFacts(entities, [...gtabaseVehicles.rows, ...gtabaseMissions.rows], gtabaseSource, places, equivalentClaim)
  yield* Console.log(
    `gtabase-vi: ${vehiclePages.length} vehicle pages (${gtabaseVehicles.unmatched.length} unmatched), ${missionPages.length} mission pages (${gtabaseMissions.unmatched.length} unmatched)`
  )
  const atlas = {
    version: "1",
    builtAt: new Date().toISOString(),
    sources: allSources,
    layers: layers.filter((l) => usedLayers.has(l.id)),
    categories: sortedCategories,
    regions,
    places: sortedPlaces,
    vehicles: sortedVehicles,
    weapons,
    species: sortedSpecies,
    entities
  }
  const valid = yield* Schema.decodeEffect(AtlasData)(atlas).pipe(Effect.mapError((e) => new PipelineError({ message: e.message })))

  yield* fs.writeFileString(path.join(root, "data", "atlas.json"), JSON.stringify(valid))

  // Road graph for routing: node positions in decimetres, edges as CSR.
  const graph = yield* readJson<{ regions: Record<string, { nodes: ReadonlyArray<[number, number, number, ReadonlyArray<number>]> }> }>(src("gtavimap", "road-graph.json"))
  const nodes = graph.regions.main?.nodes ?? []
  const xy: Array<number> = []
  const offsets: Array<number> = [0]
  const targets: Array<number> = []
  for (const [x, y, , edges] of nodes) {
    xy.push(Math.round(x * 10), Math.round(y * 10))
    for (const code of edges) targets.push(code >> 1)
    offsets.push(targets.length)
  }
  yield* fs.writeFileString(path.join(root, "data", "roads.json"), JSON.stringify({ unit: "dm", xy, offsets, targets }))
  yield* fs.writeFileString(path.join(root, "docs", "data-coverage.md"), coverageMarkdown(valid))
  const byLayer = Object.fromEntries(valid.layers.map((l) => [l.id, valid.categories.filter((c) => c.layer === l.id).reduce((n, c) => n + c.count, 0)]))
  yield* Console.log(
    `atlas.json: ${valid.entities.length} entities, ${valid.places.length} places, ${valid.categories.length} categories, ${valid.regions.length} regions, ${valid.vehicles.length} vehicles, ${valid.weapons.length} weapons, ${valid.species.length} species`
  )
  yield* Console.log(byLayer)
})

program.pipe(Effect.provide(BunServices.layer), BunRuntime.runMain)
