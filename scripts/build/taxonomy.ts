import type { Layer } from "../../src/domain/Atlas.ts"
import { defaultTheme } from "../../src/theme/load.ts"

/**
 * Category colour (DESIGN.md): each layer declares a semantic tone, not a
 * colour. Related layers share a tone; the glyph tells them apart. The theme
 * (src/theme/themes) maps tones to colours, so a theme recolours every layer
 * without a data rebuild. `color` is the tone in the default theme, upper-case
 * hex, kept for API clients that predate `tone`.
 */
const tones = defaultTheme().tones
const toned = (layer: Omit<Layer, "color">): Layer => ({ ...layer, color: tones[layer.tone].toUpperCase() })

/**
 * Layers people toggle. Icons are Lucide names (ISC licence) so no game art is
 * shipped; tones are this atlas's own palette.
 */
export const layers: ReadonlyArray<Layer> = [
  toned({ id: "collectibles", name: "Collectibles", description: "Cards, treasures, flamingos, magazines, scans and every other set to complete.", tone: "brass", icon: "gem", dense: false, order: 1 }),
  toned({ id: "stunts", name: "Stunts", description: "Stunt jumps, knife flights, under-the-bridge runs and base jumps.", tone: "brass", icon: "rocket", dense: false, order: 2 }),
  toned({ id: "robberies", name: "Robberies & scores", description: "Stores, banks, jewellers, safes and towable ATMs you can rob, with security and payout notes where known.", tone: "clay", icon: "banknote", dense: false, order: 3 }),
  toned({ id: "crime", name: "Criminal operations", description: "Gang operations, criminal compounds, labs and story crime sites.", tone: "clay", icon: "skull", dense: false, order: 4 }),
  toned({ id: "shops", name: "Shops & services", description: "Gun stores, clothing, salons, tattoo parlours, electronics and other stores.", tone: "sea", icon: "shopping-bag", dense: false, order: 5 }),
  toned({ id: "food", name: "Food & drink", description: "Cafes, bars, kiosks, food trucks and juice bars.", tone: "sea", icon: "utensils", dense: false, order: 6 }),
  toned({ id: "vehicle-services", name: "Vehicle services", description: "Gas stations, mod shops, Pay 'n' Spray, car washes, chargers, garages and rentals.", tone: "slate", icon: "wrench", dense: false, order: 7 }),
  toned({ id: "vehicles", name: "Vehicle spawns", description: "Where specific cars, bikes, boats and aircraft spawn, from the game files.", tone: "slate", icon: "car", dense: true, order: 8 }),
  toned({ id: "transit", name: "Transit", description: "Train stations, ferry terminals and bus stops.", tone: "slate", icon: "train-front", dense: false, order: 9 }),
  toned({ id: "activities", name: "Activities & sports", description: "Fishing, shooting ranges, golf, pool, basketball, arcades and gyms.", tone: "sage", icon: "trophy", dense: false, order: 10 }),
  toned({ id: "racing", name: "Racing", description: "Racing challenges, venues, drone courses and street races.", tone: "brass", icon: "flag", dense: false, order: 11 }),
  toned({ id: "encounters", name: "Random encounters", description: "Where random events can trigger: robberies, crashes, police stops and stranger moments.", tone: "dusk", icon: "siren", dense: false, order: 12 }),
  toned({ id: "mysteries", name: "Mysteries & easter eggs", description: "UFOs, ghost ships, the Skunk Ape and other secrets.", tone: "dusk", icon: "eye", dense: false, order: 13 }),
  toned({ id: "amenities", name: "Amenities", description: "ATMs, clubs, keypad doors (with codes) and other useful spots.", tone: "sea", icon: "map-pin", dense: false, order: 14 }),
  toned({ id: "landmarks", name: "Landmarks", description: "Named buildings and places mapped by the community, with their real Florida counterparts.", tone: "bone", icon: "landmark", dense: true, order: 15 }),
  toned({ id: "wildlife", name: "Wildlife", description: "Where each animal species spawns: hunting, fishing and photography.", tone: "sage", icon: "paw-print", dense: true, order: 16 })
]

/** GTAVIMap marker groups → our layer. Vehicle model groups go to "vehicles". */
export const gtavimapGroupLayer: Record<string, string> = {
  exploration: "collectibles",
  collectible_cards: "collectibles",
  waink_locations: "collectibles",
  stunts: "stunts",
  robberies: "robberies",
  illegal_operations: "crime",
  missions: "crime",
  locations: "shops",
  style: "shops",
  food_drink: "food",
  vehicles: "vehicle-services",
  sports: "activities",
  activities: "activities",
  racing: "racing",
  random_encounters: "encounters",
  easter_eggs: "mysteries",
  points_of_interest: "amenities"
}

/** Category keys that belong to a different layer than their group suggests. */
export const categoryLayerOverride: Record<string, string> = {
  "train-stations": "transit",
  "ferry-terminals": "transit",
  "bus-stops": "transit",
  "unique-vehicle-spawns": "vehicles",
  "standout-vehicles": "vehicles",
  "randy-vehicles": "vehicles",
  "moses-vehicles": "vehicles",
  gyms: "activities",
  "keypad-safes": "robberies"
}

/** Icon per category where a specific glyph reads better than the layer's. */
export const categoryIcon: Record<string, string> = {
  "gun-stores": "crosshair",
  "hair-beauty": "scissors",
  tattoos: "pen-tool",
  electronics: "smartphone",
  "gas-stations": "fuel",
  "fuel-pumps": "fuel",
  "electric-chargers": "plug-zap",
  "mod-shops": "wrench",
  "pay-n-spray": "spray-can",
  "car-washes": "droplets",
  garages: "warehouse",
  "purchasable-garages": "warehouse",
  "train-stations": "train-front",
  "ferry-terminals": "ship",
  "bus-stops": "bus",
  atms: "credit-card",
  "atm-towables": "credit-card",
  banks: "landmark",
  "big-banks": "landmark",
  "keypad-safes": "vault",
  "keypad-doors": "key-round",
  "fishing-hotspots": "fish",
  "shooting-ranges": "target",
  "golf-courses": "flag-triangle-right",
  "minigolf-venues": "flag-triangle-right",
  "pool-tables": "circle-dot",
  "basketball-hoops": "dribbble",
  "arcade-machines": "gamepad-2",
  gyms: "dumbbell",
  clubs: "music",
  bars: "beer",
  "juice-bars": "cup-soda",
  "stunt-jumps": "rocket",
  "base-jumps": "parachute",
  "knife-flights": "plane",
  "under-bridges": "spline",
  meteorites: "sparkles",
  doubloons: "coins",
  "luxury-watches": "watch",
  "cocaine-flamingos": "bird",
  "scoop-containers": "package",
  "underwater-discoveries": "waves",
  meditations: "flower-2",
  "book-swaps": "book-open",
  "reading-collectibles": "book-open",
  "tattoo-magazines": "book-open",
  "style-magazines": "book-open",
  "1010-murals": "paintbrush",
  "ahol-street-art": "paintbrush",
  "unique-playlists": "music",
  "top-fun-drones": "radio-tower"
}

/** Extra words people use, keyed by category id prefix or layer. */
export const keywords: Record<string, ReadonlyArray<string>> = {
  vehicles: ["car", "ride", "wheels", "vehicle", "steal", "drive", "spawn"],
  "vehicle-services": ["fuel", "repair", "fix", "customize", "upgrade", "lose wanted level", "respray"],
  robberies: ["rob", "robbery", "heist", "score", "money", "cash", "steal", "hold up", "stick up"],
  crime: ["gang", "drugs", "operation", "crime", "business"],
  shops: ["buy", "shop", "store", "clothes", "guns", "weapons", "outfit"],
  food: ["eat", "food", "drink", "health", "hungry"],
  collectibles: ["collect", "collectible", "find", "hidden", "completion", "100%"],
  stunts: ["jump", "stunt", "fly", "plane", "bike"],
  activities: ["fun", "minigame", "hobby", "sport"],
  racing: ["race", "racing", "speed", "drift"],
  encounters: ["random event", "stranger", "encounter", "side"],
  mysteries: ["secret", "easter egg", "mystery", "ufo", "ghost"],
  amenities: ["atm", "cash", "door code"],
  transit: ["train", "bus", "ferry", "travel", "fast travel"],
  wildlife: ["hunt", "hunting", "animal", "photo", "pelts"],
  landmarks: ["landmark", "building", "real life", "place"],
  "gun-stores": ["ammu-nation", "ammo", "guns", "weapons", "armor"],
  "keypad-safes": ["safe", "code", "crack"],
  "mod-shops": ["customs", "tune", "paint", "upgrade"],
  "pay-n-spray": ["wanted", "cops", "police", "respray", "lose the cops"],
  "hair-beauty": ["haircut", "barber", "salon"],
  "fishing-hotspots": ["fish", "fishing"],
  "base-jumps": ["skydive", "skydiving", "parachute", "base jump"],
  "stunt-jumps": ["ramp", "jump"],
  "under-bridges": ["bridge", "fly under"],
  "knife-flights": ["knife flight", "fly between", "plane stunt"],
  "big-banks": ["heist", "vault", "bank job"],
  "high-end-jewelry-stores": ["jewels", "diamonds", "heist"],
  "keypad-doors": ["door code", "keypad", "locked door"],
  "atm-towables": ["atm", "tow", "cash machine"]
}

export const slug = (value: string) =>
  value
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "")
    .replace(/['’]/g, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")

/** `native_region_bars` → `bars`, `native_cards_jack_of_hearts` → `cards-jack-of-hearts`. */
export const categoryIdFromGtavimap = (key: string) =>
  slug(key.replace(/^native_(region_|world_|classified_|operation_|racing_venue_)?/, "").replace(/_/g, "-"))

/** GTAVIMap vehicle groups such as `native_vehicle_cars_sport` → "Sports". */
export const vehicleGroupName: Record<string, string> = {
  native_vehicle_cars_classic: "Classic",
  native_vehicle_cars_sport_classic: "Sports classic",
  native_vehicle_cars_suv: "SUV",
  native_vehicle_cars_super: "Super",
  native_vehicle_cars_hyper: "Hyper",
  native_vehicle_cars_sport: "Sports",
  native_vehicle_cars_custom: "Custom",
  native_vehicle_cars_muscle: "Muscle",
  native_vehicle_cars_sedan: "Sedan",
  native_vehicle_cars_pickup: "Pickup",
  native_vehicle_cars_off_road: "Off-road",
  native_vehicle_cars_compact: "Compact",
  native_vehicle_cars_coupe: "Coupe",
  native_vehicle_cars_convertible: "Convertible",
  native_vehicle_cars_luxury: "Luxury",
  native_vehicle_cars_electric: "Electric",
  native_vehicle_other: "Other",
  native_vehicle_trailers: "Trailer",
  native_vehicle_trucks: "Truck",
  native_vehicle_drones: "Drone",
  native_vehicle_industrial: "Industrial",
  native_vehicle_bicycles: "Bicycle",
  native_vehicle_boats: "Boat",
  native_vehicle_helicopters: "Helicopter",
  native_vehicle_motorbikes: "Motorcycle",
  native_vehicle_vans: "Van",
  native_vehicle_utility: "Utility",
  native_vehicle_law: "Law enforcement",
  native_vehicle_unique: "Unique",
  native_vehicle_planes: "Plane",
  native_vehicle_bus: "Bus",
  native_vehicle_quadbikes: "Quad bike"
}

export const vehicleClassName = (vc: string) =>
  ({
    VC_PLANE: "Plane",
    VC_SERVICE: "Service",
    VC_BOAT: "Boat",
    VC_RAIL: "Rail",
    VC_UTILITY: "Utility",
    VC_COMPACT: "Compact",
    VC_SUV: "SUV",
    VC_MOTORCYCLE: "Motorcycle",
    VC_EMERGENCY: "Emergency",
    VC_SEDAN: "Sedan",
    VC_MILITARY: "Military",
    VC_CYCLE: "Bicycle",
    VC_OFF_ROAD: "Off-road",
    VC_SPORT: "Sports",
    VC_COMMERCIAL: "Commercial",
    VC_PICKUP: "Pickup",
    VC_INDUSTRIAL_VEHICLE: "Industrial",
    VC_INDUSTRIAL: "Industrial",
    VC_VAN: "Van",
    VC_MUSCLE: "Muscle",
    VC_HELICOPTER: "Helicopter",
    VC_SPORT_CLASSIC: "Sports classic",
    VC_COUPE: "Coupe",
    VC_SUPER: "Super"
  } as Record<string, string>)[vc] ?? vc.replace(/^VC_/, "").toLowerCase()

/** gtadb landmark tags → landmark category. First match wins. */
export const landmarkTagCategory: ReadonlyArray<readonly [string, string, string]> = [
  ["#safehouse", "safehouses", "Safehouses"],
  ["#police", "police-stations", "Police stations"],
  ["#airport", "airports", "Airports & airfields"],
  ["#marina", "marinas", "Marinas"],
  ["#racetrack", "racetracks", "Racetracks"],
  ["#sculpture", "sculptures", "Sculptures"],
  ["#curiosity", "curiosities", "Curiosities"],
  ["hotel", "hotels", "Hotels & motels"],
  ["restaurant", "restaurants", "Restaurants"],
  ["retail", "retail", "Retail"],
  ["government", "government", "Government & civic"],
  ["transportation", "transportation", "Transportation"],
  ["leisure", "leisure", "Leisure"],
  ["events", "venues", "Venues & events"],
  ["industrial", "industrial", "Industrial"],
  ["utilities", "utilities", "Utilities"],
  ["office", "offices", "Offices"],
  ["natural", "natural", "Natural features"],
  ["residential", "residential", "Residential"],
  ["landmark", "landmarks", "Landmarks"],
  ["public", "public", "Public spaces"]
]
