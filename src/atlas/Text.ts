/** Words → tokens, and plain-language goals → categories. Pure; no I/O. */

const STOPWORDS = new Set(
  "a an the i im i'm me my we to do get got want wanna need find where whats what's is are can could would should some any for of in on at near nearest closest around here there me please show tell about with and or how go going best good place places spot spots location locations".split(" ")
)

export const tokenize = (text: string): Array<string> =>
  text
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "")
    .replace(/['’]/g, "")
    .split(/[^a-z0-9]+/)
    .filter((t) => t.length > 0)

export const queryTokens = (text: string) => {
  const tokens = tokenize(text)
  const meaningful = tokens.filter((t) => !STOPWORDS.has(t))
  return meaningful.length > 0 ? meaningful : tokens
}

/** Naive English stemming so "stores" finds "store" and "jumps" finds "jump". */
export const stem = (t: string) => (t.length > 4 && t.endsWith("ies") ? `${t.slice(0, -3)}y` : t.length > 3 && t.endsWith("s") && !t.endsWith("ss") ? t.slice(0, -1) : t)

export const matchToken = (words: ReadonlyArray<string>, token: string) => {
  let best = 0
  for (const w of words) {
    if (w === token) return 1
    if (w.startsWith(token)) best = Math.max(best, 0.75)
    else if (token.length >= 4 && w.includes(token)) best = Math.max(best, 0.4)
  }
  return best
}

/** Letters and digits only, so a search token can never break the FTS query. */
export const plain = (text: string) => tokenize(text).join(" ")

/** Intent words → categories and layers, so "I want a car" is answerable without a model. */
export const INTENTS: ReadonlyArray<{ readonly words: ReadonlyArray<string>; readonly title: string; readonly why: string; readonly categories?: ReadonlyArray<string>; readonly layers?: ReadonlyArray<string>; readonly vehicles?: boolean }> = [
  { words: ["fast", "quick", "supercar", "exotic", "super", "hypercar", "sports"], title: "Grab something fast", why: "Super, hyper and sports car spawns from the game files.", categories: ["spawn-super", "spawn-hyper", "spawn-sports", "spawn-sports-classic", "standout-vehicles"], vehicles: true },
  { words: ["car", "vehicle", "ride", "wheels", "drive", "steal"], title: "Grab a car", why: "Car spawn points read from the game files, nearest first.", categories: ["spawn-sedan", "spawn-muscle", "spawn-suv", "spawn-coupe", "spawn-sports", "spawn-luxury", "standout-vehicles", "spawn-unique"], vehicles: true },
  { words: ["truck", "pickup", "offroad", "4x4", "mud"], title: "Go off-road", why: "Pickup, off-road and truck spawns.", categories: ["spawn-pickup", "spawn-off-road", "spawn-truck", "spawn-quad-bike"], vehicles: true },
  { words: ["bike", "motorcycle", "motorbike", "chopper"], title: "Find a motorcycle", why: "Motorcycle spawn points.", categories: ["spawn-motorcycle", "spawn-bicycle", "spawn-quad-bike"], vehicles: true },
  { words: ["boat", "jetski", "water"], title: "Find a boat", why: "Boat spawn points and marinas.", categories: ["spawn-boat", "landmark-marinas"], vehicles: true },
  { words: ["helicopter", "heli", "chopper", "plane", "fly", "aircraft", "jet"], title: "Get airborne", why: "Helicopter and plane spawns, plus airfields.", categories: ["spawn-helicopter", "spawn-plane", "landmark-airports"], vehicles: true },
  { words: ["heist", "bank", "jewel", "jewelry", "jewellery", "big", "vault"], title: "Plan a big score", why: "Banks and high-end jewellers carry the biggest payouts.", categories: ["big-banks", "banks", "high-end-jewelry-stores", "low-end-jewelry-stores"] },
  { words: ["rob", "robbery", "heist", "score", "holdup", "stickup", "steal", "loot"], title: "Pull a robbery", why: "Robbable stores, banks, jewellers and safes.", layers: ["robberies"] },
  { words: ["money", "cash", "rich", "earn", "income", "broke"], title: "Make money", why: "Scores worth the most cash, plus criminal operations and towable ATMs.", categories: ["big-banks", "banks", "high-end-jewelry-stores", "keypad-safes", "atm-towables", "convenience-stores"], layers: ["crime"] },
  { words: ["safe", "code", "crack", "vault"], title: "Open safes", why: "Safe locations with their configured codes where known.", categories: ["keypad-safes", "keypad-doors"] },
  { words: ["cops", "police", "wanted", "heat", "stars", "lose", "escape", "hide"], title: "Lose the cops", why: "Pay 'n' Spray resprays clear your wanted level; garages and safehouses get you off the street.", categories: ["pay-n-spray", "garages", "landmark-safehouses"] },
  { words: ["gun", "guns", "weapon", "weapons", "ammo", "armor", "armour", "shoot"], title: "Gear up", why: "Gun stores and shooting ranges.", categories: ["gun-stores", "shooting-ranges"] },
  { words: ["fix", "repair", "upgrade", "tune", "customize", "customise", "mod", "paint"], title: "Fix or mod your ride", why: "Mod shops, Pay 'n' Spray and car washes.", categories: ["mod-shops", "pay-n-spray", "car-washes"] },
  { words: ["fuel", "gas", "petrol", "charge", "electric"], title: "Refuel", why: "Gas stations and EV chargers.", categories: ["gas-stations", "electric-chargers"] },
  { words: ["eat", "food", "hungry", "health", "drink", "heal", "snack"], title: "Eat and heal", why: "Cafes, kiosks, food trucks and bars.", layers: ["food"] },
  { words: ["clothes", "outfit", "clothing", "dress", "style", "shoes", "fashion"], title: "Change your look", why: "Clothing, footwear and formal wear stores.", layers: ["shops"], categories: ["hair-beauty", "tattoos"] },
  { words: ["haircut", "hair", "barber", "tattoo", "ink"], title: "Get a new look", why: "Salons and tattoo parlours.", categories: ["hair-beauty", "tattoos"] },
  { words: ["collect", "collectible", "collectibles", "completion", "hunt", "hidden", "treasure", "100"], title: "Go collecting", why: "Every collectible set, nearest first.", layers: ["collectibles"] },
  { words: ["stunt", "jump", "jumps", "flip", "air"], title: "Hit some stunts", why: "Stunt jumps, knife flights and base jumps.", layers: ["stunts"] },
  { words: ["race", "racing", "speed", "drift", "drag"], title: "Go racing", why: "Racing challenges, venues and street races.", layers: ["racing"] },
  { words: ["fun", "bored", "chill", "relax", "activity", "minigame", "sport", "play"], title: "Kill some time", why: "Activities, sports and minigames.", layers: ["activities"] },
  { words: ["fish", "fishing"], title: "Go fishing", why: "Fishing hotspots and aquatic wildlife habitats.", categories: ["fishing-hotspots", "wildlife-aquatic"] },
  { words: ["hunt", "hunting", "animal", "animals", "wildlife", "pelt", "photograph", "photo"], title: "Track wildlife", why: "Wildlife habitats clustered from spawn positions.", layers: ["wildlife"] },
  { words: ["secret", "secrets", "mystery", "easter", "egg", "ufo", "ghost", "weird", "alien"], title: "Hunt mysteries", why: "Easter eggs and mysteries.", layers: ["mysteries"] },
  { words: ["event", "events", "encounter", "encounters", "random", "stranger"], title: "Find random events", why: "Where random encounters can trigger.", layers: ["encounters"] },
  { words: ["gang", "drugs", "drug", "business", "operation", "crime", "criminal"], title: "Run operations", why: "Criminal operations and compounds.", layers: ["crime"] },
  { words: ["train", "travel", "transit", "ferry", "bus"], title: "Get around", why: "Train stations, ferries and bus stops.", layers: ["transit"] },
  { words: ["atm", "withdraw", "bank"], title: "Cash machines", why: "ATMs and banks.", categories: ["atms", "banks"] },
  { words: ["home", "safehouse", "sleep", "save", "house", "property", "garage"], title: "Head home", why: "Safehouses and garages.", categories: ["landmark-safehouses", "garages", "purchasable-garages"] }
]


/** Player phrases rewritten into words the index actually contains. */
const PHRASES: ReadonlyArray<readonly [RegExp, string]> = [
  [/\bcop cars?\b/i, "law enforcement"],
  [/\bshoes\b/i, "footwear"],
  [/\bpay\s*'?n\s*'?\s*spray\b/i, "pay spray"],
  [/\bpay\s+and\s+spray\b/i, "pay spray"],
  [/\bpns\b/i, "pay spray"],
  [/\blose\s+the\s+(cops|police)\b/i, "pay spray"],
  [/\bwanted\s+levels?\b/i, "pay spray"],
  [/\bammu[\s-]*nation\b/i, "gun store"],
  [/\bammunation\b/i, "gun store"],
  [/\bammo[\s-]*nation\b/i, "gun store"],
  [/\bcash\s+machines?\b/i, "atm"],
  [/\bcash\s+points?\b|\bcashpoints?\b/i, "atm"],
  [/\bmotor\s*bikes?\b/i, "motorcycle"],
  [/\bpush\s*bikes?\b/i, "bicycle"],
  [/\bhyper\s*cars?\b/i, "hyper"],
  [/\bsuper\s*cars?\b/i, "super"],
  [/\bsafe\s*houses?\b/i, "safehouse"],
  [/\bnight\s*clubs?\b/i, "nightclub"],
  [/\bjewell?ery\b/i, "jewelry"],
  [/\bjewell?ers?\b/i, "jewelry"],
  [/\bstunt\s+jumps?\b/i, "stunt jump"],
  [/\bbase\s+jumps?\b/i, "base jump"],
  [/\bmini\s*golf\b/i, "minigolf"],
  [/\bfood\s+trucks?\b/i, "food truck"],
  [/\b(?:ev|electric)\s+chargers?\b/i, "charger"],
  [/\bcharging\s+stations?\b/i, "charger"],
  [/\b(?:gas|petrol)\s+stations?\b/i, "gas station"],
  [/\bmod\s+shops?\b/i, "mod shop"],
  [/\blos\s+santos\s+customs\b/i, "mod shop"],
  [/\blsc\b/i, "mod shop"],
  [/\bcar\s+washes?\b/i, "car wash"],
  [/\bgun\s+(?:shops?|stores?)\b/i, "gun store"],
  [/\btrain\s+stations?\b/i, "train station"],
  [/\bbus\s+stops?\b/i, "bus stop"],
  [/\bshooting\s+ranges?\b/i, "shooting range"],
  [/\bfast\s+food\b/i, "fast food"],
  [/\bconvenience\s+stores?\b/i, "convenience"],
  [/\bcorner\s+shops?\b/i, "convenience"],
  [/\bpawn\s+shops?\b/i, "pawn"],
  [/\bliquor\s+stores?\b/i, "liquor"],
  [/\bhair\s*cuts?\b/i, "barber"],
  [/\btattoo\s+(?:parlours?|parlors?|shops?)\b/i, "tattoo"],
  [/\bjet\s*skis?\b/i, "jetski"],
  [/\boff[\s-]*road\b/i, "offroad"],
  [/\bquad\s*bikes?\b/i, "quad"],
  [/\bpolice\s+stations?\b/i, "policestation"],
  [/\bcop\s+shops?\b/i, "policestation"],
  [/\bsports?\s+cars?\b/i, "sports car"],
  [/\bmuscle\s+cars?\b/i, "muscle"],
  [/\bpickup\s+trucks?\b/i, "pickup"]
]

export const rewritePhrases = (text: string) => PHRASES.reduce((out, [pattern, to]) => out.replace(pattern, to), text)

/** Ranking words that are not place names. They must not be required FTS terms. */
const MODIFIERS = new Set(["fastest", "quickest", "nearest", "closest", "biggest", "cheapest", "best"])

/** OR-alternatives for a query token. Never extra AND terms. */
const SYNONYMS: Readonly<Record<string, ReadonlyArray<string>>> = {
  bike: ["motorcycle", "motorbike"],
  motorbike: ["motorcycle"],
  motorcycle: ["motorbike"],
  ammo: ["gun"],
  ammu: ["gun"],
  gun: ["ammo"],
  heli: ["helicopter"],
  chopper: ["helicopter"],
  jetski: ["seashark", "boat"],
  hyper: ["hypercar"],
  super: ["supercar"],
  gasstation: ["gas"],
  policestation: ["police"],
  nightclub: ["club"],
  safehouse: ["safehouses"],
  carwash: ["wash"],
  modshop: ["mod"],
  fastfood: ["food"],
  trainstation: ["train"],
  busstop: ["bus"],
  offroad: ["off"],
  stuntjump: ["stunt"],
  basejump: ["base"]
}

// Ambiguous index words: prefer the category players mean over incidental name matches.
const CATEGORY_HINTS = new Map<string, ReadonlyArray<string>>([
  ["bank", ["big-banks", "banks"]], ["fleeca", ["big-banks", "banks"]],
  ["bike", ["spawn-motorcycle"]], ["motorcycle", ["spawn-motorcycle"]],
  ["tattoo", ["tattoos"]], ["gun", ["gun-stores"]],
  ["clothes", ["casual-street", "formal", "sportswear", "souvenir-swimwear"]],
  ["policestation", ["landmark-police-stations"]], ["police", ["landmark-police-stations"]],
  ["boat", ["spawn-boat"]], ["offroad", ["spawn-off-road"]], ["nightclub", ["clubs"]]
])

const unique = (tokens: ReadonlyArray<string>) => [...new Set(tokens)]

export interface SearchPlan {
  readonly text: string
  readonly groups: ReadonlyArray<ReadonlyArray<string>>
  readonly categories: ReadonlyArray<string>
  readonly modifiers: ReadonlyArray<string>
}

/** What a player query should match, before any I/O. */
export const searchPlan = (text: string): SearchPlan => {
  const rewritten = rewritePhrases(text)
  const tokens = queryTokens(rewritten)
  const modifiers = tokens.filter((t) => MODIFIERS.has(t))
  const subject = tokens.filter((t) => !MODIFIERS.has(t))
  return {
    text: rewritten,
    groups: subject.map((token) => unique([token, ...(Object.hasOwn(SYNONYMS, token) ? SYNONYMS[token]! : [])])),
    categories: unique(subject.flatMap((token) => CATEGORY_HINTS.get(token) ?? CATEGORY_HINTS.get(stem(token)) ?? [])),
    modifiers
  }
}

const KIND_RANK: Readonly<Record<string, number>> = {
  neighborhood: 0,
  district: 1,
  island: 2,
  nature: 3,
  city: 4,
  county: 5,
  state: 6
}

const nameInside = (hay: string, name: string) => {
  const needle = plain(name)
  return needle.length >= 3 && hay.includes(` ${needle} `)
}

/** Region names that appear as phrases in the query. Longest wins; a shorter name inside a longer hit is dropped. */
export const containedNames = <T extends { readonly name: string; readonly kind: string }>(text: string, items: ReadonlyArray<T>): ReadonlyArray<T> => {
  const hay = ` ${plain(text)} `
  const hits = items.filter((item) => nameInside(hay, item.name))
  const kept = hits.filter((item) => !hits.some((other) => other !== item && plain(other.name).includes(plain(item.name)) && other.name.length > item.name.length))
  return kept.sort((a, b) => (KIND_RANK[a.kind] ?? 9) - (KIND_RANK[b.kind] ?? 9) || b.name.length - a.name.length)
}

/** Forms that survive FTS5's porter stemmer. Prefix queries are not stemmed, so the stem must be a prefix of the indexed token. */
const ftsForms = (token: string) => [token, stem(token)]

const quoted = (token: string) => `"${token}"*`

const groupClause = (group: ReadonlyArray<string>) => {
  const parts = unique(group.flatMap(ftsForms)).map(quoted)
  return parts.length === 1 ? parts[0]! : `(${parts.join(" OR ")})`
}

export const ftsAnd = (groups: ReadonlyArray<ReadonlyArray<string>>) => groups.map(groupClause).join(" AND ")

export const ftsOr = (groups: ReadonlyArray<ReadonlyArray<string>>) => unique(groups.flat().flatMap(ftsForms)).map(quoted).join(" OR ")
