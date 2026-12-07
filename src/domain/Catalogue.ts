import type { EntityType } from "./Knowledge.ts"

/** The canonical origin. Entity and place URLs are absolute so a copied record still cites its page. */
export const SITE = "https://gta.phall.io"

export interface AttributeSpec {
  readonly key: string
  readonly label: string
  readonly unit?: string
  readonly description: string
}

export interface TypeSpec {
  readonly type: EntityType
  readonly name: string
  readonly plural: string
  /** URL segment: `/vehicles/<key>`. */
  readonly path: string
  readonly description: string
  readonly attributes: ReadonlyArray<AttributeSpec>
  readonly relations: ReadonlyArray<string>
  readonly gap?: string
}

const a = (key: string, label: string, description: string, unit?: string): AttributeSpec => ({ key, label, description, ...(unit ? { unit } : {}) })

const chapterAttr = a("availableFromChapter", "Available from chapter", "Earliest story chapter in which it is available.")

/**
 * Every entity type, the facts it can carry and the relations it can have.
 * Facts listed here that no source provides for a record are emitted as
 * `unknown`, so a reader can tell missing data from a negative answer.
 */
export const TYPES: ReadonlyArray<TypeSpec> = [
  {
    type: "vehicle",
    name: "Vehicle",
    plural: "Vehicles",
    path: "vehicles",
    description: "Every vehicle model in the game files, with its class, the GTAVIMap spawn groups it appears in, published ratings and how to get it.",
    attributes: [
      a("make", "Make", "Manufacturer."),
      a("displayName", "Game display name", "English vehicle name read from the released game's labels, joined by model hash."),
      a("displayMake", "Game display make", "Vehicle make from the released game's labels, joined by model hash."),
      a("vehicleClass", "Game class", "Class from the game files (Super, Sports, Commercial...)."),
      a("mapGroups", "Map groups", "GTAVIMap spawn groups the model appears in, e.g. Hyper or Truck."),
      a("type", "Type", "car, bike, boat, heli, plane..."),
      a("year", "Model year", "Model year from the game files."),
      a("swankness", "Swankness", "Game-file desirability rating, 1 (beater) to 5 (exotic). Not a speed measure."),
      a("spawnCount", "Mapped spawn points", "Spawn points mapped on this atlas."),
      a("storyDependent", "Story-dependent spawns", "Some spawns only appear at certain story stages."),
      a("topSpeed", "Top speed", "Measured top speed.", "km/h"),
      a("speedRating", "Speed rating", "In-game 0-10 speed rating as published by GTABase, directly or via GTA Atlas. Not a measured top speed.", "/10"),
      a("accelerationRating", "Acceleration rating", "GTABase 0-10 acceleration rating.", "/10"),
      a("brakingRating", "Braking rating", "GTABase 0-10 braking rating.", "/10"),
      a("tractionRating", "Traction rating", "GTABase 0-10 traction rating.", "/10"),
      a("asphaltHandlingRating", "Asphalt handling rating", "Published 0-10 handling rating for asphalt.", "/10"),
      a("offRoadHandlingRating", "Off-road handling rating", "Published off-road handling rating.", "/10"),
      a("strengthRating", "Strength rating", "GTABase 0-10 strength rating.", "/10"),
      a("seats", "Seats", "Number of seats."),
      a("cargoCapacity", "Cargo capacity", "How much a vehicle can carry (loot, goods), as published; the fact's note gives the source's unit. Not passenger seats."),
      a("storable", "Storable", "Whether a source explicitly says it can be stored in a garage."),
      a("registrable", "Registrable", "Whether a source explicitly says the model can be registered; registration can have story gates."),
      a("theftSecurity", "Theft security", "Published lock security when stealing it, e.g. Advanced (Key Cloner)."),
      a("tracker", "Tracker", "Published tracker fitted when stolen: None, Standard or Advanced."),
      a("price", "Purchase price", "Price to buy it in story mode.", "$"),
      a("listedStoryPrice", "Listed story-mode price", "Published story-mode price when the source does not specify the transaction.", "$"),
      a("registerCost", "Registration cost", "Cost to register it to a garage.", "$"),
      a("registrationRequirement", "Registration requirement", "Sourced conditions to register the vehicle after obtaining it."),
      a("sellValue", "Sell value", "What a dealer pays for it.", "$"),
      a("howToObtain", "How to obtain", "Sourced acquisition methods and locations; a spawn does not guarantee ownership."),
      a("missionUse", "Mission use", "How the model is used or obtained in a named mission, separate from free-roam ownership."),
      chapterAttr
    ],
    relations: ["spawns-at", "offered-by", "valuable-in", "available-from", "variant-of", "has-variant", "registration-unlocked-by"]
  },
  {
    type: "weapon",
    name: "Weapon",
    plural: "Weapons",
    path: "weapons",
    description: "Weapons by manufacturer and class, with how to get them and published prices.",
    attributes: [
      a("manufacturer", "Manufacturer", "Manufacturer."),
      a("weaponClass", "Class", "Pistols, Rifles, Shotguns..."),
      a("slot", "Inventory slot", "Inventory slot."),
      a("unique", "Unique", "A one-off weapon."),
      a("price", "Price", "Ammu-Nation price in story mode, read from the acquisition text.", "$"),
      a("howToObtain", "How to obtain", "Purchase, mission, reward or pickup, as published."),
      a("damage", "Damage", "Damage stat."),
      a("damageRating", "Damage rating", "Published damage rating, separate from raw hit damage.", "/10"),
      a("accuracyRating", "Accuracy rating", "Published accuracy rating.", "/10"),
      a("rangeRating", "Range rating", "Published range rating, not distance.", "/10"),
      a("handlingRating", "Handling rating", "Published handling rating.", "/10"),
      a("overallRating", "Overall rating", "Published overall weapon rating.", "/10"),
      a("magazineSize", "Magazine size", "Published standard magazine capacity.", "rounds"),
      chapterAttr
    ],
    relations: ["sold-at"]
  },
  {
    type: "species",
    name: "Species",
    plural: "Wildlife",
    path: "wildlife",
    description: "Animal species with their recorded spawn habitats.",
    attributes: [a("group", "Group", "Land & air, Aquatic, Rare, Legendary, Pets."), a("habitats", "Habitats", "Number of mapped habitats.")],
    relations: ["lives-at"]
  },
  {
    type: "character",
    name: "Character",
    plural: "Characters",
    path: "characters",
    description: "The cast: protagonists, supporting characters and contacts, with affiliations and the places and vehicles linked to them.",
    attributes: [
      a("role", "Role", "protagonist, supporting, contact or cast."),
      a("affiliations", "Affiliations", "Crews, businesses and organisations."),
      a("homeRegion", "Home region", "Region they are associated with."),
      a("voiceActor", "Voice actor", "Credited performer, where published."),
      chapterAttr
    ],
    relations: ["located-at", "offers", "gives-mission"]
  },
  {
    type: "robbery",
    name: "Robbery target",
    plural: "Robbery targets",
    path: "robberies",
    description: "Places that can be robbed: banks, jewellers, stores, compounds and safes, with GTAVIMap's security level, take value and valuables where it records them.",
    attributes: [
      a("targetKind", "Kind", "Bank, big bank, jewelry store, convenience store, compound..."),
      a("securityLevel", "Security level", "low, medium, high or extreme (GTAVIMap)."),
      a("payoutMin", "Take value (min)", "Lower end of the total take (GTAVIMap).", "$"),
      a("payoutMax", "Take value (max)", "Upper end of the total take (GTAVIMap).", "$"),
      a("cashRegisters", "Cash registers", "Number of cash registers."),
      a("cashDrawers", "Cash drawers", "Number of cash drawers."),
      a("safes", "Safes", "Number of safes."),
      a("vaults", "Vaults", "Number of vaults."),
      a("depositBoxes", "Safe deposit boxes", "Number of safe deposit boxes."),
      a("valuables", "Valuables", "Named valuables inside, such as vehicles, custom weapons or office safes."),
      a("code", "Code", "Door or safe code, where published."),
      a("requiredEquipment", "Required equipment", "Gear needed to do it."),
      a("lootEquipment", "Loot equipment", "Gear needed to handle or sell loot from this robbery rather than to enter."),
      a("prerequisites", "Prerequisites", "Missions or conditions that unlock it."),
      a("crewSize", "Crew size", "People needed."),
      a("countsForCompletion", "Counts for 100% completion", "Whether the underlying gang operation counts toward story completion."),
      chapterAttr
    ],
    relations: ["located-at", "has-valuable", "part-of"]
  },
  {
    type: "property",
    name: "Property",
    plural: "Properties",
    path: "properties",
    description: "Garages and safehouses, with price, vehicle capacity and income where published.",
    attributes: [
      a("propertyType", "Type", "garage or safehouse."),
      a("price", "Price", "Purchase price.", "$"),
      a("basePrice", "Price before discounts", "Reported purchase price before any player discounts.", "$"),
      a("vehicleCapacity", "Vehicle capacity", "Vehicles it can store."),
      a("income", "Income", "Passive income."),
      a("features", "Features", "Published features."),
      a("unlockRequirement", "Unlock requirement", "What must happen before it can be bought."),
      chapterAttr
    ],
    relations: ["located-at"]
  },
  {
    type: "business",
    name: "Criminal operation",
    plural: "Criminal operations",
    path: "businesses",
    description: "Gangs, illegal operations and businesses that buy stolen goods.",
    attributes: [
      a("sites", "Sites", "Number of mapped sites."),
      a("kind", "Kind", "Gang, lab, compound or fence."),
      a("acceptedGoods", "Accepted goods", "Types of loot or vehicles the business buys and any reported relative prices."),
      a("prerequisites", "Prerequisites", "Conditions that unlock the service."),
      chapterAttr
    ],
    relations: ["located-at", "has-target", "operated-by", "requires-mission", "available-from"]
  },
  {
    type: "collectible",
    name: "Collectible set",
    plural: "Collectible sets",
    path: "collectibles",
    description: "Sets to complete (cards, flamingos, doubloons...) with totals, mapped locations and rewards.",
    attributes: [
      a("total", "Set size", "Items in the set."),
      a("mapped", "Mapped", "Items with a position on this atlas."),
      a("access", "Access", "How the items are picked up, as published."),
      a("reward", "Reward", "What completing it gives."),
      chapterAttr
    ],
    relations: ["located-at"]
  },
  {
    type: "chapter",
    name: "Story chapter",
    plural: "Story chapters",
    path: "chapters",
    description: "The story's chapters, their missions in order, and what sources say becomes available in each.",
    attributes: [a("number", "Number", "Chapter number."), a("title", "Title", "Chapter title."), a("missionCount", "Missions", "Missions listed in the chapter.")],
    relations: ["includes", "unlocks"]
  },
  {
    type: "mission",
    name: "Mission",
    plural: "Missions",
    path: "missions",
    description: "Story missions with chapter and published order. Prerequisites, rewards and equipment are listed where a source has them.",
    attributes: [
      a("chapter", "Chapter", "Story chapter."),
      a("order", "Story order", "Position in the published story order."),
      a("giver", "Mission giver", "Character who gives it."),
      a("prerequisites", "Prerequisites", "What must be done first."),
      a("rewards", "Rewards", "Cash or unlocks."),
      a("cashReward", "Base cash reward", "Published base cash reward, excluding conditional bonuses.", "$"),
      a("crew", "Named crew", "Named participants in the mission crew."),
      a("requiredEquipment", "Required equipment", "Gear used for a required objective; may be supplied by the mission."),
      a("recommendedLoadout", "Recommended loadout", "Equipment to bring."),
      a("objectives", "Objectives", "Published objectives.")
    ],
    relations: ["part-of", "follows", "precedes", "given-by", "requires-mission", "unlocks", "rewards"]
  },
  {
    type: "equipment",
    name: "Equipment",
    plural: "Equipment",
    path: "equipment",
    description: "Heist and mission gear other than weapons.",
    attributes: [a("price", "Price", "Price.", "$"), a("howToObtain", "How to obtain", "Where to get it."), chapterAttr],
    relations: ["sold-at", "required-by", "requires-mission", "available-from"]
  },
  {
    type: "mechanic",
    name: "Mechanic",
    plural: "Mechanics",
    path: "mechanics",
    description: "Game systems such as wanted levels, heat or laundering.",
    attributes: [],
    relations: [],
    gap: "No machine-readable source with reuse permission documents GTA VI's mechanics yet."
  },
  {
    type: "reward",
    name: "Reward",
    plural: "Rewards",
    path: "rewards",
    description: "Named valuables found in robbery targets (unique vehicles, custom weapons, safes), linked to where they are.",
    attributes: [a("kind", "Kind", "vehicle, weapon, safe or cash."), a("foundIn", "Found in", "Number of robbery targets holding it.")],
    relations: ["found-in", "is-vehicle"]
  },
  {
    type: "region",
    name: "Region",
    plural: "Regions",
    path: "regions",
    description: "Counties, cities, districts and neighbourhoods of Leonida.",
    attributes: [a("kind", "Kind", "state, county, city, district, neighborhood, island, nature.")],
    relations: ["part-of"]
  }
]

export const typeSpec = (type: EntityType): TypeSpec => TYPES.find((t) => t.type === type)!
export const typeByPath = (path: string): TypeSpec | undefined => TYPES.find((t) => t.path === path)

/** Keeps ids readable in URLs (`gtadb:L12` stays as is) and escapes anything else. */
export const pathSegment = (key: string) => key.replace(/[^A-Za-z0-9:._~-]/g, (c) => encodeURIComponent(c))

export const entityUrl = (type: EntityType, key: string) => `${SITE}/${typeSpec(type).path}/${pathSegment(key)}`
export const placeUrl = (placeId: string) => `${SITE}/places/${pathSegment(placeId)}`

/** Splits `vehicle:t20` into its type and key. */
export const parseEntityId = (id: string): { readonly type: string; readonly key: string } | undefined => {
  const i = id.indexOf(":")
  return i > 0 ? { type: id.slice(0, i), key: id.slice(i + 1) } : undefined
}

export const STATUS_MEANINGS = [
  { status: "confirmed", meaning: "Read from the game files, or marked confirmed by the publishing source after checking the game." },
  { status: "community-reported", meaning: "Mapped or written by a community source and not independently checked." },
  { status: "estimated", meaning: "Computed or positioned approximately." },
  { status: "speculative", meaning: "The source itself says it is unconfirmed." },
  { status: "unknown", meaning: "No source this atlas uses records it. The value is null. This is not a negative answer." }
] as const
