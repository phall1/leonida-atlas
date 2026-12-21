//! Entity types, the facts each can carry, and canonical URLs.
//! A port of `src/domain/Catalogue.ts`.

/// The canonical origin. Entity and place URLs are absolute.
pub const SITE: &str = "https://gta.phall.io";

pub struct AttributeSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: Option<&'static str>,
    pub description: &'static str,
}

pub struct TypeSpec {
    pub kind: &'static str,
    pub name: &'static str,
    pub plural: &'static str,
    /// URL segment: `/vehicles/<key>`.
    pub path: &'static str,
    pub description: &'static str,
    pub attributes: &'static [AttributeSpec],
    pub relations: &'static [&'static str],
    pub gap: Option<&'static str>,
}

const fn a(key: &'static str, label: &'static str, description: &'static str) -> AttributeSpec {
    AttributeSpec {
        key,
        label,
        unit: None,
        description,
    }
}

const fn u(
    key: &'static str,
    label: &'static str,
    description: &'static str,
    unit: &'static str,
) -> AttributeSpec {
    AttributeSpec {
        key,
        label,
        unit: Some(unit),
        description,
    }
}

const CHAPTER: AttributeSpec = a(
    "availableFromChapter",
    "Available from chapter",
    "Earliest story chapter in which it is available.",
);

pub const TYPES: &[TypeSpec] = &[
    TypeSpec {
        kind: "vehicle",
        name: "Vehicle",
        plural: "Vehicles",
        path: "vehicles",
        description: "Every vehicle model in the game files, with its class, the GTAVIMap spawn groups it appears in, published ratings and how to get it.",
        attributes: &[
            a("make", "Make", "Manufacturer."),
            a(
                "displayName",
                "Game display name",
                "English vehicle name read from the released game's labels, joined by model hash.",
            ),
            a(
                "displayMake",
                "Game display make",
                "Vehicle make from the released game's labels, joined by model hash.",
            ),
            a(
                "vehicleClass",
                "Game class",
                "Class from the game files (Super, Sports, Commercial...).",
            ),
            a(
                "mapGroups",
                "Map groups",
                "GTAVIMap spawn groups the model appears in, e.g. Hyper or Truck.",
            ),
            a("type", "Type", "car, bike, boat, heli, plane..."),
            a("year", "Model year", "Model year from the game files."),
            a(
                "swankness",
                "Swankness",
                "Game-file desirability rating, 1 (beater) to 5 (exotic). Not a speed measure.",
            ),
            a(
                "spawnCount",
                "Mapped spawn points",
                "Spawn points mapped on this atlas.",
            ),
            a(
                "storyDependent",
                "Story-dependent spawns",
                "Some spawns only appear at certain story stages.",
            ),
            u("topSpeed", "Top speed", "Measured top speed.", "km/h"),
            u(
                "speedRating",
                "Speed rating",
                "In-game 0-10 speed rating as published by GTABase, directly or via GTA Atlas. Not a measured top speed.",
                "/10",
            ),
            u(
                "accelerationRating",
                "Acceleration rating",
                "GTABase 0-10 acceleration rating.",
                "/10",
            ),
            u(
                "brakingRating",
                "Braking rating",
                "GTABase 0-10 braking rating.",
                "/10",
            ),
            u(
                "tractionRating",
                "Traction rating",
                "GTABase 0-10 traction rating.",
                "/10",
            ),
            u(
                "asphaltHandlingRating",
                "Asphalt handling rating",
                "Published 0-10 handling rating for asphalt.",
                "/10",
            ),
            u(
                "offRoadHandlingRating",
                "Off-road handling rating",
                "Published off-road handling rating.",
                "/10",
            ),
            u(
                "strengthRating",
                "Strength rating",
                "GTABase 0-10 strength rating.",
                "/10",
            ),
            a("seats", "Seats", "Number of seats."),
            a(
                "cargoCapacity",
                "Cargo capacity",
                "How much a vehicle can carry (loot, goods), as published; the fact's note gives the source's unit. Not passenger seats.",
            ),
            a(
                "storable",
                "Storable",
                "Whether a source explicitly says it can be stored in a garage.",
            ),
            a(
                "registrable",
                "Registrable",
                "Whether a source explicitly says the model can be registered; registration can have story gates.",
            ),
            a(
                "theftSecurity",
                "Theft security",
                "Published lock security when stealing it, e.g. Advanced (Key Cloner).",
            ),
            a(
                "tracker",
                "Tracker",
                "Published tracker fitted when stolen: None, Standard or Advanced.",
            ),
            u(
                "price",
                "Purchase price",
                "Price to buy it in story mode.",
                "$",
            ),
            u(
                "listedStoryPrice",
                "Listed story-mode price",
                "Published story-mode price when the source does not specify the transaction.",
                "$",
            ),
            u(
                "registerCost",
                "Registration cost",
                "Cost to register it to a garage.",
                "$",
            ),
            a(
                "registrationRequirement",
                "Registration requirement",
                "Sourced conditions to register the vehicle after obtaining it.",
            ),
            u("sellValue", "Sell value", "What a dealer pays for it.", "$"),
            a(
                "howToObtain",
                "How to obtain",
                "Sourced acquisition methods and locations; a spawn does not guarantee ownership.",
            ),
            a(
                "missionUse",
                "Mission use",
                "How the model is used or obtained in a named mission, separate from free-roam ownership.",
            ),
            CHAPTER,
        ],
        relations: &[
            "spawns-at",
            "offered-by",
            "valuable-in",
            "available-from",
            "variant-of",
            "has-variant",
            "registration-unlocked-by",
        ],
        gap: None,
    },
    TypeSpec {
        kind: "weapon",
        name: "Weapon",
        plural: "Weapons",
        path: "weapons",
        description: "Weapons by manufacturer and class, with how to get them and published prices.",
        attributes: &[
            a("manufacturer", "Manufacturer", "Manufacturer."),
            a("weaponClass", "Class", "Pistols, Rifles, Shotguns..."),
            a("slot", "Inventory slot", "Inventory slot."),
            a("unique", "Unique", "A one-off weapon."),
            u(
                "price",
                "Price",
                "Ammu-Nation price in story mode, read from the acquisition text.",
                "$",
            ),
            a(
                "howToObtain",
                "How to obtain",
                "Purchase, mission, reward or pickup, as published.",
            ),
            a("damage", "Damage", "Damage stat."),
            u(
                "damageRating",
                "Damage rating",
                "Published damage rating, separate from raw hit damage.",
                "/10",
            ),
            u(
                "accuracyRating",
                "Accuracy rating",
                "Published accuracy rating.",
                "/10",
            ),
            u(
                "rangeRating",
                "Range rating",
                "Published range rating, not distance.",
                "/10",
            ),
            u(
                "handlingRating",
                "Handling rating",
                "Published handling rating.",
                "/10",
            ),
            u(
                "overallRating",
                "Overall rating",
                "Published overall weapon rating.",
                "/10",
            ),
            u(
                "magazineSize",
                "Magazine size",
                "Published standard magazine capacity.",
                "rounds",
            ),
            CHAPTER,
        ],
        relations: &["sold-at"],
        gap: None,
    },
    TypeSpec {
        kind: "species",
        name: "Species",
        plural: "Wildlife",
        path: "wildlife",
        description: "Animal species with their recorded spawn habitats.",
        attributes: &[
            a(
                "group",
                "Group",
                "Land & air, Aquatic, Rare, Legendary, Pets.",
            ),
            a("habitats", "Habitats", "Number of mapped habitats."),
        ],
        relations: &["lives-at"],
        gap: None,
    },
    TypeSpec {
        kind: "character",
        name: "Character",
        plural: "Characters",
        path: "characters",
        description: "The cast: protagonists, supporting characters and contacts, with affiliations and the places and vehicles linked to them.",
        attributes: &[
            a("role", "Role", "protagonist, supporting, contact or cast."),
            a(
                "affiliations",
                "Affiliations",
                "Crews, businesses and organisations.",
            ),
            a(
                "homeRegion",
                "Home region",
                "Region they are associated with.",
            ),
            a(
                "voiceActor",
                "Voice actor",
                "Credited performer, where published.",
            ),
            CHAPTER,
        ],
        relations: &["located-at", "offers", "gives-mission"],
        gap: None,
    },
    TypeSpec {
        kind: "robbery",
        name: "Robbery target",
        plural: "Robbery targets",
        path: "robberies",
        description: "Places that can be robbed: banks, jewellers, stores, compounds and safes, with GTAVIMap's security level, take value and valuables where it records them.",
        attributes: &[
            a(
                "targetKind",
                "Kind",
                "Bank, big bank, jewelry store, convenience store, compound...",
            ),
            a(
                "securityLevel",
                "Security level",
                "low, medium, high or extreme (GTAVIMap).",
            ),
            u(
                "payoutMin",
                "Take value (min)",
                "Lower end of the total take (GTAVIMap).",
                "$",
            ),
            u(
                "payoutMax",
                "Take value (max)",
                "Upper end of the total take (GTAVIMap).",
                "$",
            ),
            a(
                "cashRegisters",
                "Cash registers",
                "Number of cash registers.",
            ),
            a("cashDrawers", "Cash drawers", "Number of cash drawers."),
            a("safes", "Safes", "Number of safes."),
            a("vaults", "Vaults", "Number of vaults."),
            a(
                "depositBoxes",
                "Safe deposit boxes",
                "Number of safe deposit boxes.",
            ),
            a(
                "valuables",
                "Valuables",
                "Named valuables inside, such as vehicles, custom weapons or office safes.",
            ),
            a("code", "Code", "Door or safe code, where published."),
            a(
                "requiredEquipment",
                "Required equipment",
                "Gear needed to do it.",
            ),
            a(
                "lootEquipment",
                "Loot equipment",
                "Gear needed to handle or sell loot from this robbery rather than to enter.",
            ),
            a(
                "prerequisites",
                "Prerequisites",
                "Missions or conditions that unlock it.",
            ),
            a("crewSize", "Crew size", "People needed."),
            a(
                "countsForCompletion",
                "Counts for 100% completion",
                "Whether the underlying gang operation counts toward story completion.",
            ),
            CHAPTER,
        ],
        relations: &["located-at", "has-valuable", "part-of"],
        gap: None,
    },
    TypeSpec {
        kind: "property",
        name: "Property",
        plural: "Properties",
        path: "properties",
        description: "Garages and safehouses, with price, vehicle capacity and income where published.",
        attributes: &[
            a("propertyType", "Type", "garage or safehouse."),
            u("price", "Price", "Purchase price.", "$"),
            u(
                "basePrice",
                "Price before discounts",
                "Reported purchase price before any player discounts.",
                "$",
            ),
            a(
                "vehicleCapacity",
                "Vehicle capacity",
                "Vehicles it can store.",
            ),
            a("income", "Income", "Passive income."),
            a("features", "Features", "Published features."),
            a(
                "unlockRequirement",
                "Unlock requirement",
                "What must happen before it can be bought.",
            ),
            CHAPTER,
        ],
        relations: &["located-at"],
        gap: None,
    },
    TypeSpec {
        kind: "business",
        name: "Criminal operation",
        plural: "Criminal operations",
        path: "businesses",
        description: "Gangs, illegal operations and businesses that buy stolen goods.",
        attributes: &[
            a("sites", "Sites", "Number of mapped sites."),
            a("kind", "Kind", "Gang, lab, compound or fence."),
            a(
                "acceptedGoods",
                "Accepted goods",
                "Types of loot or vehicles the business buys and any reported relative prices.",
            ),
            a(
                "prerequisites",
                "Prerequisites",
                "Conditions that unlock the service.",
            ),
            CHAPTER,
        ],
        relations: &[
            "located-at",
            "has-target",
            "operated-by",
            "requires-mission",
            "available-from",
        ],
        gap: None,
    },
    TypeSpec {
        kind: "collectible",
        name: "Collectible set",
        plural: "Collectible sets",
        path: "collectibles",
        description: "Sets to complete (cards, flamingos, doubloons...) with totals, mapped locations and rewards.",
        attributes: &[
            a("total", "Set size", "Items in the set."),
            a("mapped", "Mapped", "Items with a position on this atlas."),
            a(
                "access",
                "Access",
                "How the items are picked up, as published.",
            ),
            a("reward", "Reward", "What completing it gives."),
            CHAPTER,
        ],
        relations: &["located-at"],
        gap: None,
    },
    TypeSpec {
        kind: "chapter",
        name: "Story chapter",
        plural: "Story chapters",
        path: "chapters",
        description: "The story's chapters, their missions in order, and what sources say becomes available in each.",
        attributes: &[
            a("number", "Number", "Chapter number."),
            a("title", "Title", "Chapter title."),
            a(
                "missionCount",
                "Missions",
                "Missions listed in the chapter.",
            ),
        ],
        relations: &["includes", "unlocks"],
        gap: None,
    },
    TypeSpec {
        kind: "mission",
        name: "Mission",
        plural: "Missions",
        path: "missions",
        description: "Story missions with chapter and published order. Prerequisites, rewards and equipment are listed where a source has them.",
        attributes: &[
            a("chapter", "Chapter", "Story chapter."),
            a(
                "order",
                "Story order",
                "Position in the published story order.",
            ),
            a("giver", "Mission giver", "Character who gives it."),
            a("prerequisites", "Prerequisites", "What must be done first."),
            a("rewards", "Rewards", "Cash or unlocks."),
            u(
                "cashReward",
                "Base cash reward",
                "Published base cash reward, excluding conditional bonuses.",
                "$",
            ),
            a(
                "crew",
                "Named crew",
                "Named participants in the mission crew.",
            ),
            a(
                "requiredEquipment",
                "Required equipment",
                "Gear used for a required objective; may be supplied by the mission.",
            ),
            a(
                "recommendedLoadout",
                "Recommended loadout",
                "Equipment to bring.",
            ),
            a("objectives", "Objectives", "Published objectives."),
        ],
        relations: &[
            "part-of",
            "follows",
            "precedes",
            "given-by",
            "requires-mission",
            "unlocks",
            "rewards",
        ],
        gap: None,
    },
    TypeSpec {
        kind: "equipment",
        name: "Equipment",
        plural: "Equipment",
        path: "equipment",
        description: "Heist and mission gear other than weapons.",
        attributes: &[
            u("price", "Price", "Price.", "$"),
            a("howToObtain", "How to obtain", "Where to get it."),
            CHAPTER,
        ],
        relations: &[
            "sold-at",
            "required-by",
            "requires-mission",
            "available-from",
        ],
        gap: None,
    },
    TypeSpec {
        kind: "mechanic",
        name: "Mechanic",
        plural: "Mechanics",
        path: "mechanics",
        description: "Game systems such as wanted levels, heat or laundering.",
        attributes: &[],
        relations: &[],
        gap: Some(
            "No machine-readable source with reuse permission documents GTA VI's mechanics yet.",
        ),
    },
    TypeSpec {
        kind: "reward",
        name: "Reward",
        plural: "Rewards",
        path: "rewards",
        description: "Named valuables found in robbery targets (unique vehicles, custom weapons, safes), linked to where they are.",
        attributes: &[
            a("kind", "Kind", "vehicle, weapon, safe or cash."),
            a(
                "foundIn",
                "Found in",
                "Number of robbery targets holding it.",
            ),
        ],
        relations: &["found-in", "is-vehicle"],
        gap: None,
    },
    TypeSpec {
        kind: "region",
        name: "Region",
        plural: "Regions",
        path: "regions",
        description: "Counties, cities, districts and neighbourhoods of Leonida.",
        attributes: &[a(
            "kind",
            "Kind",
            "state, county, city, district, neighborhood, island, nature.",
        )],
        relations: &["part-of"],
        gap: None,
    },
];

/// Every entity type id, in catalogue order.
pub const ENTITY_TYPES: [&str; 14] = [
    "vehicle",
    "weapon",
    "species",
    "character",
    "robbery",
    "property",
    "business",
    "collectible",
    "chapter",
    "mission",
    "equipment",
    "mechanic",
    "reward",
    "region",
];

pub fn type_spec(kind: &str) -> Option<&'static TypeSpec> {
    TYPES.iter().find(|t| t.kind == kind)
}

pub fn type_by_path(path: &str) -> Option<&'static TypeSpec> {
    TYPES.iter().find(|t| t.path == path)
}

/// Keeps ids readable in URLs (`gtadb:L12` stays as is) and escapes anything
/// else as `encodeURIComponent` would.
pub fn path_segment(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for c in key.chars() {
        if c.is_ascii_alphanumeric() || ":._~-!*'()".contains(c) {
            out.push(c);
            continue;
        }
        let mut buf = [0u8; 4];
        for b in c.encode_utf8(&mut buf).bytes() {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `decodeURIComponent`, keeping malformed escapes as they are.
pub fn decode_component(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| text.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

pub fn entity_url(kind: &str, key: &str) -> String {
    let path = type_spec(kind).map_or(kind, |t| t.path);
    format!("{SITE}/{path}/{}", path_segment(key))
}

pub fn place_url(place_id: &str) -> String {
    format!("{SITE}/places/{}", path_segment(place_id))
}

/// Splits `vehicle:t20` into its type and key.
pub fn parse_entity_id(id: &str) -> Option<(&str, &str)> {
    let i = id.find(':')?;
    (i > 0).then(|| (&id[..i], &id[i + 1..]))
}

pub const STATUS_MEANINGS: [(&str, &str); 5] = [
    (
        "confirmed",
        "Read from the game files, or marked confirmed by the publishing source after checking the game.",
    ),
    (
        "community-reported",
        "Mapped or written by a community source and not independently checked.",
    ),
    ("estimated", "Computed or positioned approximately."),
    ("speculative", "The source itself says it is unconfirmed."),
    (
        "unknown",
        "No source this atlas uses records it. The value is null. This is not a negative answer.",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_keep_readable_ids() {
        assert_eq!(
            place_url("gtadb:L12"),
            "https://gta.phall.io/places/gtadb:L12"
        );
        assert_eq!(
            place_url("a b/é"),
            "https://gta.phall.io/places/a%20b%2F%C3%A9"
        );
        assert_eq!(
            entity_url("vehicle", "thrax"),
            "https://gta.phall.io/vehicles/thrax"
        );
        assert_eq!(decode_component("a%20b%2F%C3%A9"), "a b/é");
        assert_eq!(parse_entity_id("vehicle:t20"), Some(("vehicle", "t20")));
        assert_eq!(parse_entity_id(":x"), None);
    }
}
