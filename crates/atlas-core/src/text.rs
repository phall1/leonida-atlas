//! Words to tokens, and plain-language goals to categories. Pure; no I/O.
//! A port of `src/atlas/Text.ts`.

use crate::fold::ascii_form;
use regex_lite::Regex;
use std::sync::OnceLock;

const STOPWORDS: &str = "a an the i im i'm me my we to do get got want wanna need find where whats what's is are can could would should some any for of in on at near nearest closest around here there me please show tell about with and or how go going best good place places spot spots location locations";

fn is_stopword(token: &str) -> bool {
    STOPWORDS.split(' ').any(|w| w == token)
}

/// Lower-case ASCII words and numbers; accents folded, apostrophes dropped.
pub fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        push_folded(c, &mut current, &mut tokens);
    }
    flush(&mut current, &mut tokens);
    tokens
}

fn push_folded(c: char, current: &mut String, tokens: &mut Vec<String>) {
    if c.is_ascii_lowercase() || c.is_ascii_digit() {
        current.push(c);
        return;
    }
    if c == '\'' || c == '\u{2019}' || is_combining(c) {
        return;
    }
    match ascii_form(c) {
        Some(form) => current.push_str(form),
        None => flush(current, tokens),
    }
}

fn is_combining(c: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&c)
}

fn flush(current: &mut String, tokens: &mut Vec<String>) {
    if !current.is_empty() {
        tokens.push(std::mem::take(current));
    }
}

/// Tokens without stopwords, unless only stopwords were given.
pub fn query_tokens(text: &str) -> Vec<String> {
    let tokens = tokenize(text);
    let meaningful: Vec<String> = tokens.iter().filter(|t| !is_stopword(t)).cloned().collect();
    if meaningful.is_empty() {
        tokens
    } else {
        meaningful
    }
}

/// Naive English stemming so "stores" finds "store" and "jumps" finds "jump".
pub fn stem(t: &str) -> String {
    if t.len() > 4 && t.ends_with("ies") {
        return format!("{}y", &t[..t.len() - 3]);
    }
    if t.len() > 3 && t.ends_with('s') && !t.ends_with("ss") {
        return t[..t.len() - 1].to_owned();
    }
    t.to_owned()
}

/// Stemmed query tokens.
pub fn stemmed_tokens(text: &str) -> Vec<String> {
    query_tokens(text).iter().map(|t| stem(t)).collect()
}

/// How well one token matches a word list: 1 exact, 0.75 prefix, 0.4 inside.
pub fn match_token(words: &[String], token: &str) -> f64 {
    let mut best: f64 = 0.0;
    for w in words {
        if w == token {
            return 1.0;
        }
        if w.starts_with(token) {
            best = best.max(0.75);
        } else if token.len() >= 4 && w.contains(token) {
            best = best.max(0.4);
        }
    }
    best
}

/// Letters and digits only.
pub fn plain(text: &str) -> String {
    tokenize(text).join(" ")
}

/// Intent words to categories and layers, so "I want a car" is answerable without a model.
pub struct Intent {
    pub words: &'static [&'static str],
    pub title: &'static str,
    pub why: &'static str,
    pub categories: &'static [&'static str],
    pub layers: &'static [&'static str],
    pub vehicles: bool,
}

const fn intent(
    words: &'static [&'static str],
    title: &'static str,
    why: &'static str,
    categories: &'static [&'static str],
    layers: &'static [&'static str],
    vehicles: bool,
) -> Intent {
    Intent {
        words,
        title,
        why,
        categories,
        layers,
        vehicles,
    }
}

pub const INTENTS: &[Intent] = &[
    intent(
        &[
            "fast", "quick", "supercar", "exotic", "super", "hypercar", "sports",
        ],
        "Grab something fast",
        "Super, hyper and sports car spawns from the game files.",
        &[
            "spawn-super",
            "spawn-hyper",
            "spawn-sports",
            "spawn-sports-classic",
            "standout-vehicles",
        ],
        &[],
        true,
    ),
    intent(
        &["car", "vehicle", "ride", "wheels", "drive", "steal"],
        "Grab a car",
        "Car spawn points read from the game files, nearest first.",
        &[
            "spawn-sedan",
            "spawn-muscle",
            "spawn-suv",
            "spawn-coupe",
            "spawn-sports",
            "spawn-luxury",
            "standout-vehicles",
            "spawn-unique",
        ],
        &[],
        true,
    ),
    intent(
        &["truck", "pickup", "offroad", "4x4", "mud"],
        "Go off-road",
        "Pickup, off-road and truck spawns.",
        &[
            "spawn-pickup",
            "spawn-off-road",
            "spawn-truck",
            "spawn-quad-bike",
        ],
        &[],
        true,
    ),
    intent(
        &["bike", "motorcycle", "motorbike", "chopper"],
        "Find a motorcycle",
        "Motorcycle spawn points.",
        &["spawn-motorcycle", "spawn-bicycle", "spawn-quad-bike"],
        &[],
        true,
    ),
    intent(
        &["boat", "jetski", "water"],
        "Find a boat",
        "Boat spawn points and marinas.",
        &["spawn-boat", "landmark-marinas"],
        &[],
        true,
    ),
    intent(
        &[
            "helicopter",
            "heli",
            "chopper",
            "plane",
            "fly",
            "aircraft",
            "jet",
        ],
        "Get airborne",
        "Helicopter and plane spawns, plus airfields.",
        &["spawn-helicopter", "spawn-plane", "landmark-airports"],
        &[],
        true,
    ),
    intent(
        &[
            "heist",
            "bank",
            "jewel",
            "jewelry",
            "jewellery",
            "big",
            "vault",
        ],
        "Plan a big score",
        "Banks and high-end jewellers carry the biggest payouts.",
        &[
            "big-banks",
            "banks",
            "high-end-jewelry-stores",
            "low-end-jewelry-stores",
        ],
        &[],
        false,
    ),
    intent(
        &[
            "rob", "robbery", "heist", "score", "holdup", "stickup", "steal", "loot",
        ],
        "Pull a robbery",
        "Robbable stores, banks, jewellers and safes.",
        &[],
        &["robberies"],
        false,
    ),
    intent(
        &["money", "cash", "rich", "earn", "income", "broke"],
        "Make money",
        "Scores worth the most cash, plus criminal operations and towable ATMs.",
        &[
            "big-banks",
            "banks",
            "high-end-jewelry-stores",
            "keypad-safes",
            "atm-towables",
            "convenience-stores",
        ],
        &["crime"],
        false,
    ),
    intent(
        &["safe", "code", "crack", "vault"],
        "Open safes",
        "Safe locations with their configured codes where known.",
        &["keypad-safes", "keypad-doors"],
        &[],
        false,
    ),
    intent(
        &[
            "cops", "police", "wanted", "heat", "stars", "lose", "escape", "hide",
        ],
        "Lose the cops",
        "Pay 'n' Spray resprays clear your wanted level; garages and safehouses get you off the street.",
        &["pay-n-spray", "garages", "landmark-safehouses"],
        &[],
        false,
    ),
    intent(
        &[
            "gun", "guns", "weapon", "weapons", "ammo", "armor", "armour", "shoot",
        ],
        "Gear up",
        "Gun stores and shooting ranges.",
        &["gun-stores", "shooting-ranges"],
        &[],
        false,
    ),
    intent(
        &[
            "fix",
            "repair",
            "upgrade",
            "tune",
            "customize",
            "customise",
            "mod",
            "paint",
        ],
        "Fix or mod your ride",
        "Mod shops, Pay 'n' Spray and car washes.",
        &["mod-shops", "pay-n-spray", "car-washes"],
        &[],
        false,
    ),
    intent(
        &["fuel", "gas", "petrol", "charge", "electric"],
        "Refuel",
        "Gas stations and EV chargers.",
        &["gas-stations", "electric-chargers"],
        &[],
        false,
    ),
    intent(
        &["eat", "food", "hungry", "health", "drink", "heal", "snack"],
        "Eat and heal",
        "Cafes, kiosks, food trucks and bars.",
        &[],
        &["food"],
        false,
    ),
    intent(
        &[
            "clothes", "outfit", "clothing", "dress", "style", "shoes", "fashion",
        ],
        "Change your look",
        "Clothing, footwear and formal wear stores.",
        &["hair-beauty", "tattoos"],
        &["shops"],
        false,
    ),
    intent(
        &["haircut", "hair", "barber", "tattoo", "ink"],
        "Get a new look",
        "Salons and tattoo parlours.",
        &["hair-beauty", "tattoos"],
        &[],
        false,
    ),
    intent(
        &[
            "collect",
            "collectible",
            "collectibles",
            "completion",
            "hunt",
            "hidden",
            "treasure",
            "100",
        ],
        "Go collecting",
        "Every collectible set, nearest first.",
        &[],
        &["collectibles"],
        false,
    ),
    intent(
        &["stunt", "jump", "jumps", "flip", "air"],
        "Hit some stunts",
        "Stunt jumps, knife flights and base jumps.",
        &[],
        &["stunts"],
        false,
    ),
    intent(
        &["race", "racing", "speed", "drift", "drag"],
        "Go racing",
        "Racing challenges, venues and street races.",
        &[],
        &["racing"],
        false,
    ),
    intent(
        &[
            "fun", "bored", "chill", "relax", "activity", "minigame", "sport", "play",
        ],
        "Kill some time",
        "Activities, sports and minigames.",
        &[],
        &["activities"],
        false,
    ),
    intent(
        &["fish", "fishing"],
        "Go fishing",
        "Fishing hotspots and aquatic wildlife habitats.",
        &["fishing-hotspots", "wildlife-aquatic"],
        &[],
        false,
    ),
    intent(
        &[
            "hunt",
            "hunting",
            "animal",
            "animals",
            "wildlife",
            "pelt",
            "photograph",
            "photo",
        ],
        "Track wildlife",
        "Wildlife habitats clustered from spawn positions.",
        &[],
        &["wildlife"],
        false,
    ),
    intent(
        &[
            "secret", "secrets", "mystery", "easter", "egg", "ufo", "ghost", "weird", "alien",
        ],
        "Hunt mysteries",
        "Easter eggs and mysteries.",
        &[],
        &["mysteries"],
        false,
    ),
    intent(
        &[
            "event",
            "events",
            "encounter",
            "encounters",
            "random",
            "stranger",
        ],
        "Find random events",
        "Where random encounters can trigger.",
        &[],
        &["encounters"],
        false,
    ),
    intent(
        &[
            "gang",
            "drugs",
            "drug",
            "business",
            "operation",
            "crime",
            "criminal",
        ],
        "Run operations",
        "Criminal operations and compounds.",
        &[],
        &["crime"],
        false,
    ),
    intent(
        &["train", "travel", "transit", "ferry", "bus"],
        "Get around",
        "Train stations, ferries and bus stops.",
        &[],
        &["transit"],
        false,
    ),
    intent(
        &["atm", "withdraw", "bank"],
        "Cash machines",
        "ATMs and banks.",
        &["atms", "banks"],
        &[],
        false,
    ),
    intent(
        &[
            "home",
            "safehouse",
            "sleep",
            "save",
            "house",
            "property",
            "garage",
        ],
        "Head home",
        "Safehouses and garages.",
        &["landmark-safehouses", "garages", "purchasable-garages"],
        &[],
        false,
    ),
];

/// Player phrases rewritten into words the index contains. Each pattern
/// replaces its first match only, as a non-global JavaScript regex does.
const PHRASES: &[(&str, &str)] = &[
    (r"\bcop cars?\b", "law enforcement"),
    (r"\bshoes\b", "footwear"),
    (r"\bpay\s*'?n\s*'?\s*spray\b", "pay spray"),
    (r"\bpay\s+and\s+spray\b", "pay spray"),
    (r"\bpns\b", "pay spray"),
    (r"\blose\s+the\s+(cops|police)\b", "pay spray"),
    (r"\bwanted\s+levels?\b", "pay spray"),
    (r"\bammu[\s-]*nation\b", "gun store"),
    (r"\bammunation\b", "gun store"),
    (r"\bammo[\s-]*nation\b", "gun store"),
    (r"\bcash\s+machines?\b", "atm"),
    (r"\bcash\s+points?\b|\bcashpoints?\b", "atm"),
    (r"\bmotor\s*bikes?\b", "motorcycle"),
    (r"\bpush\s*bikes?\b", "bicycle"),
    (r"\bhyper\s*cars?\b", "hyper"),
    (r"\bsuper\s*cars?\b", "super"),
    (r"\bsafe\s*houses?\b", "safehouse"),
    (r"\bnight\s*clubs?\b", "nightclub"),
    (r"\bjewell?ery\b", "jewelry"),
    (r"\bjewell?ers?\b", "jewelry"),
    (r"\bstunt\s+jumps?\b", "stunt jump"),
    (r"\bbase\s+jumps?\b", "base jump"),
    (r"\bmini\s*golf\b", "minigolf"),
    (r"\bfood\s+trucks?\b", "food truck"),
    (r"\b(?:ev|electric)\s+chargers?\b", "charger"),
    (r"\bcharging\s+stations?\b", "charger"),
    (r"\b(?:gas|petrol)\s+stations?\b", "gas station"),
    (r"\bmod\s+shops?\b", "mod shop"),
    (r"\blos\s+santos\s+customs\b", "mod shop"),
    (r"\blsc\b", "mod shop"),
    (r"\bcar\s+washes?\b", "car wash"),
    (r"\bgun\s+(?:shops?|stores?)\b", "gun store"),
    (r"\btrain\s+stations?\b", "train station"),
    (r"\bbus\s+stops?\b", "bus stop"),
    (r"\bshooting\s+ranges?\b", "shooting range"),
    (r"\bfast\s+food\b", "fast food"),
    (r"\bconvenience\s+stores?\b", "convenience"),
    (r"\bcorner\s+shops?\b", "convenience"),
    (r"\bpawn\s+shops?\b", "pawn"),
    (r"\bliquor\s+stores?\b", "liquor"),
    (r"\bhair\s*cuts?\b", "barber"),
    (r"\btattoo\s+(?:parlours?|parlors?|shops?)\b", "tattoo"),
    (r"\bjet\s*skis?\b", "jetski"),
    (r"\boff[\s-]*road\b", "offroad"),
    (r"\bquad\s*bikes?\b", "quad"),
    (r"\bpolice\s+stations?\b", "policestation"),
    (r"\bcop\s+shops?\b", "policestation"),
    (r"\bsports?\s+cars?\b", "sports car"),
    (r"\bmuscle\s+cars?\b", "muscle"),
    (r"\bpickup\s+trucks?\b", "pickup"),
];

fn phrase_patterns() -> &'static [(Regex, &'static str)] {
    static PATTERNS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        PHRASES
            .iter()
            .map(|(pattern, to)| {
                (
                    Regex::new(&format!("(?i){pattern}")).expect("phrase pattern"),
                    *to,
                )
            })
            .collect()
    })
}

pub fn rewrite_phrases(text: &str) -> String {
    phrase_patterns()
        .iter()
        .fold(text.to_owned(), |out, (pattern, to)| {
            pattern.replacen(&out, 1, *to).into_owned()
        })
}

/// Ranking words that are not place names. They must not be required FTS terms.
const MODIFIERS: &[&str] = &[
    "fastest", "quickest", "nearest", "closest", "biggest", "cheapest", "best",
];

/// OR-alternatives for a query token. Never extra AND terms.
const SYNONYMS: &[(&str, &[&str])] = &[
    ("bike", &["motorcycle", "motorbike"]),
    ("motorbike", &["motorcycle"]),
    ("motorcycle", &["motorbike"]),
    ("ammo", &["gun"]),
    ("ammu", &["gun"]),
    ("gun", &["ammo"]),
    ("heli", &["helicopter"]),
    ("chopper", &["helicopter"]),
    ("jetski", &["seashark", "boat"]),
    ("hyper", &["hypercar"]),
    ("super", &["supercar"]),
    ("gasstation", &["gas"]),
    ("policestation", &["police"]),
    ("nightclub", &["club"]),
    ("safehouse", &["safehouses"]),
    ("carwash", &["wash"]),
    ("modshop", &["mod"]),
    ("fastfood", &["food"]),
    ("trainstation", &["train"]),
    ("busstop", &["bus"]),
    ("offroad", &["off"]),
    ("stuntjump", &["stunt"]),
    ("basejump", &["base"]),
];

/// Ambiguous index words: prefer the category players mean over incidental name matches.
const CATEGORY_HINTS: &[(&str, &[&str])] = &[
    ("bank", &["big-banks", "banks"]),
    ("fleeca", &["big-banks", "banks"]),
    ("bike", &["spawn-motorcycle"]),
    ("motorcycle", &["spawn-motorcycle"]),
    ("tattoo", &["tattoos"]),
    ("gun", &["gun-stores"]),
    (
        "clothes",
        &["casual-street", "formal", "sportswear", "souvenir-swimwear"],
    ),
    ("policestation", &["landmark-police-stations"]),
    ("police", &["landmark-police-stations"]),
    ("boat", &["spawn-boat"]),
    ("offroad", &["spawn-off-road"]),
    ("nightclub", &["clubs"]),
];

fn lookup(
    table: &'static [(&str, &'static [&'static str])],
    key: &str,
) -> Option<&'static [&'static str]> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// Keeps the first of each repeated item.
pub fn unique<T: PartialEq + Clone>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    for item in items {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

/// What a player query should match, before any lookup.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchPlan {
    pub text: String,
    pub groups: Vec<Vec<String>>,
    pub categories: Vec<String>,
    pub modifiers: Vec<String>,
}

pub fn search_plan(text: &str) -> SearchPlan {
    let rewritten = rewrite_phrases(text);
    let tokens = query_tokens(&rewritten);
    let (modifiers, subject): (Vec<String>, Vec<String>) = tokens
        .into_iter()
        .partition(|t| MODIFIERS.contains(&t.as_str()));
    let groups = subject
        .iter()
        .map(|token| {
            let synonyms = lookup(SYNONYMS, token).unwrap_or(&[]);
            unique(std::iter::once(token.clone()).chain(synonyms.iter().map(|s| (*s).to_owned())))
        })
        .collect();
    let categories = unique(subject.iter().flat_map(|token| {
        lookup(CATEGORY_HINTS, token)
            .or_else(|| lookup(CATEGORY_HINTS, &stem(token)))
            .unwrap_or(&[])
            .iter()
            .map(|s| (*s).to_owned())
    }));
    SearchPlan {
        text: rewritten,
        groups,
        categories,
        modifiers,
    }
}

fn kind_rank(kind: &str) -> u8 {
    match kind {
        "neighborhood" => 0,
        "district" => 1,
        "island" => 2,
        "nature" => 3,
        "city" => 4,
        "county" => 5,
        "state" => 6,
        _ => 9,
    }
}

/// Something with a name and a kind, such as a region.
pub trait Named {
    fn name(&self) -> &str;
    fn kind(&self) -> &str;
}

impl Named for crate::model::Region {
    fn name(&self) -> &str {
        &self.name
    }
    fn kind(&self) -> &str {
        &self.kind
    }
}

/// Region names that appear as phrases in the query. Longest wins; a shorter
/// name inside a longer hit is dropped. Most specific kind first.
pub fn contained_names<'a, T: Named>(text: &str, items: &'a [T]) -> Vec<&'a T> {
    let hay = format!(" {} ", plain(text));
    let names: Vec<String> = items.iter().map(|item| plain(item.name())).collect();
    let hits: Vec<usize> = (0..items.len())
        .filter(|&i| names[i].len() >= 3 && hay.contains(&format!(" {} ", names[i])))
        .collect();
    let mut kept: Vec<usize> = hits
        .iter()
        .copied()
        .filter(|&i| {
            !hits.iter().any(|&o| {
                o != i
                    && names[o].contains(&names[i])
                    && items[o].name().len() > items[i].name().len()
            })
        })
        .collect();
    kept.sort_by(|&a, &b| {
        kind_rank(items[a].kind())
            .cmp(&kind_rank(items[b].kind()))
            .then(items[b].name().len().cmp(&items[a].name().len()))
    });
    kept.into_iter().map(|i| &items[i]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct R(&'static str, &'static str);
    impl Named for R {
        fn name(&self) -> &str {
            self.0
        }
        fn kind(&self) -> &str {
            self.1
        }
    }

    const REGIONS: &[R] = &[
        R("Leonida", "state"),
        R("Vice City", "city"),
        R("Vice Beach", "city"),
        R("Ocean Beach", "neighborhood"),
        R("Downtown", "neighborhood"),
        R("Port Gellhorn", "city"),
        R("Gellhorn", "district"),
        R("Starfish Island", "island"),
    ];

    #[test]
    fn tokenizes_like_the_typescript_tokenizer() {
        assert_eq!(
            tokenize("Café Généralités, don't"),
            vec!["cafe", "generalites", "dont"]
        );
        assert_eq!(tokenize("  "), Vec::<String>::new());
        assert_eq!(query_tokens("where is the bank"), vec!["bank"]);
        assert_eq!(query_tokens("the"), vec!["the"]);
        assert_eq!(stem("stores"), "store");
        assert_eq!(stem("cities"), "city");
        assert_eq!(stem("glass"), "glass");
    }

    #[test]
    fn rewrites_player_phrases_into_index_words() {
        assert_eq!(rewrite_phrases("ammu-nation"), "gun store");
        assert_eq!(rewrite_phrases("Pay 'n' Spray"), "pay spray");
        assert_eq!(rewrite_phrases("lose the cops"), "pay spray");
        assert_eq!(rewrite_phrases("police station"), "policestation");
    }

    #[test]
    fn a_gun_shop_query_hints_gun_stores_and_cannot_inject() {
        let plan = search_plan("ammu-nation\"; DROP TABLE places");
        assert!(plan.categories.contains(&"gun-stores".to_owned()));
        assert!(plan.groups.iter().flatten().all(|t| {
            t.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        }));
    }

    #[test]
    fn fastest_bike_is_a_motorcycle_not_a_supercar() {
        let plan = search_plan("fastest bike");
        assert!(plan.modifiers.contains(&"fastest".to_owned()));
        assert!(plan.categories.contains(&"spawn-motorcycle".to_owned()));
        assert!(!plan.categories.contains(&"spawn-super".to_owned()));
        assert!(plan.groups.iter().flatten().any(|t| t == "motorcycle"));
    }

    #[test]
    fn the_most_specific_place_name_in_the_query_wins() {
        let beach = contained_names("flamingo near ocean beach", REGIONS);
        assert_eq!(beach[0].0, "Ocean Beach");
        let port: Vec<&str> = contained_names("airfield in port gellhorn", REGIONS)
            .iter()
            .map(|r| r.0)
            .collect();
        assert_eq!(port, vec!["Port Gellhorn"]);
        let both = contained_names("bank downtown vice city", REGIONS);
        assert_eq!(both[0].0, "Downtown");
        assert!(both.iter().any(|r| r.0 == "Vice City"));
    }
}
