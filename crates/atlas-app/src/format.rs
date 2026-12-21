//! How the atlas reads to a player: distances, times, money, facts and their status, ranked rows
//! (ports of `src/web/Entities.ts` and `Intents.ts`). Pure, so it is tested.

use atlas_core::knowledge::RelatedEntity;
use atlas_core::model::{Entity, Fact};
use atlas_core::queries::entities::EntityDetail;
use atlas_core::wire::FactValue;
use atlas_theme::Tone;

use crate::route::Intent;

pub fn distance(m: f64) -> String {
    if m < 1000.0 {
        format!("{} m", m.round())
    } else {
        format!("{:.1} km", (m / 100.0).round() / 10.0)
    }
}

pub fn duration(s: f64) -> String {
    if s < 90.0 {
        format!("{} s", s.round())
    } else {
        format!("{} min", (s / 60.0).round())
    }
}

/// 1234567 → "1,234,567".
pub fn thousands(n: f64) -> String {
    let neg = n < 0.0;
    let whole = n.abs().trunc() as u64;
    let frac = n.abs() - whole as f64;
    let digits = whole.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 4);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if frac > 1e-9 {
        let tail = format!("{frac:.3}");
        out.push_str(tail.trim_start_matches('0').trim_end_matches('0'));
    }
    if neg { format!("-{out}") } else { out }
}

/// $1,250 → "$1,250"; $135,000 → "$135k"; $1,200,000 → "$1.2M".
pub fn money(n: f64) -> String {
    if n >= 1_000_000.0 {
        let m = n / 1_000_000.0;
        return if n % 1_000_000.0 == 0.0 {
            format!("${m:.0}M")
        } else {
            format!("${m:.1}M")
        };
    }
    if n >= 10_000.0 {
        return format!("${}k", (n / 1000.0).round());
    }
    format!("${}", thousands(n))
}

/// A money range, both ends on one scale: "$4.5k–$12k", "$500–$2,000", "$1.2M–$2M". Equal ends
/// read as one sum.
pub fn money_range(lo: f64, hi: f64) -> String {
    if lo == hi {
        return money(hi);
    }
    let one = |n: f64| -> String {
        if hi >= 1_000_000.0 {
            format!("${}M", one_decimal(n / 1_000_000.0))
        } else if hi >= 10_000.0 {
            format!("${}k", one_decimal(n / 1000.0))
        } else {
            format!("${}", thousands(n))
        }
    };
    format!("{}–{}", one(lo), one(hi))
}

/// 4.5 → "4.5", 12.0 → "12".
fn one_decimal(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map_or(s.clone(), str::to_owned)
}

/// A 0–10 rating, the one way the app writes it: one decimal ("8.7", "3.0").
pub fn rating(n: f64) -> String {
    format!("{n:.1}")
}

/// Whether a key's numbers are labels, not quantities ("2019", never "2,019").
pub fn is_plain_number(key: &str) -> bool {
    crate::browse::PLAIN_NUMBERS.contains(&key)
}

/// A value as a sentence starts: first letter up ("low" → "Low").
pub fn capitalise(s: &str) -> String {
    crate::browse::capitalise(s)
}

/// Verification statuses, strongest first.
pub const STATUSES: [&str; 5] = [
    "confirmed",
    "community-reported",
    "estimated",
    "speculative",
    "unknown",
];

pub fn status_name(status: &str) -> &'static str {
    match status {
        "confirmed" => "Confirmed from game files",
        "community-reported" => "Community reported",
        "estimated" => "Estimated",
        "speculative" => "Unconfirmed",
        _ => "Unknown",
    }
}

/// A status's colour: a tone, or None for unknown (the theme's `unknown` token).
pub fn status_tone(status: &str) -> Option<Tone> {
    match status {
        "confirmed" => Some(Tone::Sage),
        "community-reported" => Some(Tone::Brass),
        "estimated" => Some(Tone::Slate),
        "speculative" => Some(Tone::Dusk),
        _ => None,
    }
}

pub fn type_name(kind: &str) -> &str {
    match kind {
        "vehicle" => "Vehicle",
        "weapon" => "Weapon",
        "species" => "Wildlife",
        "character" => "Character",
        "robbery" => "Robbery",
        "property" => "Property",
        "business" => "Operation",
        "collectible" => "Collectible set",
        "chapter" => "Chapter",
        "mission" => "Mission",
        "equipment" => "Equipment",
        "mechanic" => "Mechanic",
        "reward" => "Valuable",
        "region" => "Region",
        "place" => "Place",
        other => other,
    }
}

/// Bookkeeping keys a card leaves out.
const HIDDEN: [&str; 10] = [
    "mapped",
    "targetKind",
    "sites",
    "kind",
    "type",
    "availableFromChapter",
    "chapter",
    "habitats",
    "storyDependent",
    "order",
];

fn shown(f: &Fact) -> bool {
    let empty_list = matches!(&f.value, FactValue::List(l) if l.is_empty());
    !f.value.is_null() && !HIDDEN.contains(&f.key.as_str()) && !empty_list
}

pub fn fact_value(f: &Fact) -> String {
    match &f.value {
        FactValue::Null => "Unknown".to_owned(),
        FactValue::Bool(b) => (if *b { "Yes" } else { "No" }).to_owned(),
        FactValue::List(l) => l
            .iter()
            .map(|v| capitalise(v))
            .collect::<Vec<_>>()
            .join(", "),
        FactValue::Str(s) => capitalise(s),
        FactValue::Num(n) => number_value(&f.key, *n, f.unit.as_deref()),
    }
}

/// A number with its unit: money, a rating, a label-like number or a quantity.
fn number_value(key: &str, n: f64, unit: Option<&str>) -> String {
    match unit {
        Some("$") => format!("${}", thousands(n)),
        Some("/10") => rating(n),
        _ if is_plain_number(key) => format!("{n}"),
        None | Some("") => thousands(n),
        Some(unit) if unit.starts_with('/') => format!("{}{unit}", thousands(n)),
        Some(unit) => format!("{} {unit}", thousands(n)),
    }
}

/// One line of a card's facts: what it is, its value, and how it is known.
#[derive(Clone, Debug, PartialEq)]
pub struct FactLine {
    pub key: String,
    pub label: String,
    pub value: String,
    pub status: String,
    pub source: Option<String>,
}

impl FactLine {
    fn of(f: &Fact) -> FactLine {
        FactLine {
            key: f.key.clone(),
            label: f.label.clone(),
            value: fact_value(f),
            status: f.status.clone(),
            source: f.source.clone(),
        }
    }
}

/// The facts worth a line on a card, in the type's order (what a player asks first), payout ranges
/// as one line ("Take"), and names the title already says left out.
pub fn fact_lines(entity: &Entity) -> Vec<FactLine> {
    let facts: Vec<&Fact> = entity
        .facts
        .iter()
        .filter(|f| shown(f) && !repeats_title(entity, f))
        .collect();
    let mut out: Vec<FactLine> = facts
        .iter()
        .filter(|f| f.key != "payoutMin" && f.key != "payoutMax")
        .map(|f| FactLine::of(f))
        .collect();
    if let Some(take) = take_line(&facts) {
        out.push(take);
    }
    let order = fact_order(&entity.kind);
    let rank = |key: &str| order.iter().position(|k| *k == key).unwrap_or(order.len());
    out.sort_by_key(|l| rank(&l.key));
    out
}

/// The take as one line: "$4.5k–$12k", from the payout range (or its top alone).
fn take_line(facts: &[&Fact]) -> Option<FactLine> {
    let min = facts.iter().find(|f| f.key == "payoutMin");
    let max = facts.iter().find(|f| f.key == "payoutMax")?;
    let hi = max.value.as_num()?;
    let value = match min.and_then(|f| f.value.as_num()) {
        Some(lo) => money_range(lo, hi),
        None => format!("Up to {}", money(hi)),
    };
    Some(FactLine {
        key: "payout".into(),
        label: "Take".into(),
        value,
        status: max.status.clone(),
        source: max.source.clone(),
    })
}

/// Name facts the card's title already says ("Game display name: Thrax" on "Truffade Thrax").
const TITLE_KEYS: [&str; 3] = ["displayName", "displayMake", "make"];

fn repeats_title(entity: &Entity, f: &Fact) -> bool {
    let FactValue::Str(v) = &f.value else {
        return false;
    };
    TITLE_KEYS.contains(&f.key.as_str()) && entity.name.to_lowercase().contains(&v.to_lowercase())
}

/// The order a type's facts read in: what a player asks first. Keys not named follow, as recorded.
pub fn fact_order(kind: &str) -> &'static [&'static str] {
    match kind {
        "vehicle" => &[
            "price",
            "listedStoryPrice",
            "sellValue",
            "howToObtain",
            "spawnCount",
            "tracker",
            "theftSecurity",
            "registrable",
            "registerCost",
            "registrationRequirement",
            "missionUse",
            "seats",
            "cargoCapacity",
            "vehicleClass",
            "make",
            "year",
            "swankness",
            "mapGroups",
        ],
        "weapon" => &[
            "price",
            "howToObtain",
            "magazineSize",
            "weaponClass",
            "slot",
            "manufacturer",
            "unique",
        ],
        "robbery" => &[
            "payout",
            "securityLevel",
            "prerequisites",
            "requiredEquipment",
            "crewSize",
            "safes",
            "cashRegisters",
            "cashDrawers",
            "vaults",
            "depositBoxes",
            "valuables",
            "lootEquipment",
            "code",
            "countsForCompletion",
        ],
        "property" => &[
            "price",
            "basePrice",
            "vehicleCapacity",
            "unlockRequirement",
            "propertyType",
            "features",
        ],
        "mission" => &[
            "cashReward",
            "rewards",
            "giver",
            "prerequisites",
            "requiredEquipment",
            "objectives",
            "crew",
        ],
        "business" => &["acceptedGoods", "prerequisites"],
        "character" => &["role", "affiliations", "homeRegion", "voiceActor"],
        "collectible" => &["total", "reward", "access"],
        _ => &[],
    }
}

/// Words a templated summary uses that no fact needs to say.
const SUMMARY_GLUE: &[&str] = &[
    "a",
    "an",
    "the",
    "in",
    "of",
    "for",
    "with",
    "and",
    "by",
    "to",
    "at",
    "on",
    "its",
    "is",
    "target",
    "targets",
    "take",
    "security",
    "mapped",
    "spawn",
    "spawns",
    "point",
    "points",
    "group",
    "groups",
    "holds",
    "vehicle",
    "vehicles",
    "car",
    "set",
    "story",
    "mission",
    "number",
    "published",
    "order",
    "chapter",
    "missions",
    "species",
    "habitat",
    "habitats",
    "site",
    "sites",
    "character",
    "collectible",
    "valuable",
    "found",
    "robbery",
    "leonida",
];

/// The summary as a sentence, or None when the card's facts already say all of it (most summaries
/// are written from the facts: "super car, in the Hyper spawn group; 4 mapped spawn points").
pub fn summary_for(entity: &Entity, summary: &str) -> Option<String> {
    let summary = summary.trim();
    if summary.is_empty() {
        return None;
    }
    let known = known_words(entity);
    let adds = summary_words(summary)
        .iter()
        .any(|w| !SUMMARY_GLUE.contains(&w.as_str()) && !known.contains(w));
    adds.then(|| sentence(summary))
}

/// Capitalised and closed with a full stop.
pub fn sentence(s: &str) -> String {
    let s = capitalise(s.trim());
    if s.ends_with(['.', '!', '?']) {
        s
    } else {
        format!("{s}.")
    }
}

/// A text's words, lower case, numbers without their separators ("$4,500" → "4500").
fn summary_words(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let separator = |i: usize| {
        chars[i] == ','
            && i > 0
            && chars[i - 1].is_ascii_digit()
            && chars.get(i + 1).is_some_and(char::is_ascii_digit)
    };
    let clean: String = (0..chars.len())
        .filter(|&i| !separator(i))
        .map(|i| chars[i])
        .collect();
    clean
        .to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '.'))
        .map(|w| w.trim_matches('.').to_owned())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Every word the record's own name, areas, type and facts say.
fn known_words(e: &Entity) -> std::collections::HashSet<String> {
    let mut text = vec![e.name.clone(), type_name(&e.kind).to_owned()];
    text.extend(e.area.iter().flatten().cloned());
    for f in &e.facts {
        text.push(f.label.clone());
        text.push(match &f.value {
            FactValue::Num(n) => format!("{n}"),
            FactValue::Null => String::new(),
            _ => f.value.js_string(),
        });
    }
    text.iter().flat_map(|t| summary_words(t)).collect()
}

/// The facts the type records that nobody has a source for yet: shown as unknown, never guessed.
pub fn unknown_labels(detail: &EntityDetail) -> Vec<String> {
    detail
        .entity
        .facts
        .iter()
        .filter(|f| detail.unknown.contains(&f.key) && !HIDDEN.contains(&f.key.as_str()))
        .map(|f| f.label.clone())
        .collect()
}

/// The story chapter it opens up in, and how that is known.
pub fn chapter_of(entity: &Entity) -> (Option<u32>, String) {
    let fact = entity
        .facts
        .iter()
        .find(|f| f.key == "availableFromChapter" || f.key == "chapter");
    if let Some(n) = fact.and_then(|f| f.value.as_num()) {
        return (
            Some(n as u32),
            fact.map(|f| f.status.clone()).unwrap_or_default(),
        );
    }
    if let Some(c) = entity.chapter {
        return (
            Some(c.get() as u32),
            fact.map_or_else(|| "estimated".to_owned(), |f| f.status.clone()),
        );
    }
    (None, "unknown".to_owned())
}

fn fact<'a>(entity: &'a Entity, key: &str) -> Option<&'a Fact> {
    entity
        .facts
        .iter()
        .find(|f| f.key == key && !f.value.is_null())
}

fn num(entity: &Entity, key: &str) -> Option<f64> {
    fact(entity, key).and_then(|f| f.value.as_num())
}

fn text(entity: &Entity, key: &str) -> Option<String> {
    match &fact(entity, key)?.value {
        FactValue::Str(s) => Some(s.clone()),
        _ => None,
    }
}

/// A vehicle as one row of the ranking.
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleRow {
    pub id: String,
    pub name: String,
    pub kind: Option<String>,
    pub speed: Option<f64>,
    pub spawns: Option<f64>,
    pub chapter: Option<u32>,
}

pub fn vehicle_row(e: &Entity) -> VehicleRow {
    VehicleRow {
        id: e.id.clone(),
        name: e.name.clone(),
        kind: text(e, "vehicleClass"),
        speed: num(e, "speedRating"),
        spawns: num(e, "spawnCount"),
        chapter: chapter_of(e).0,
    }
}

/// A robbery target as one row of the ranking.
#[derive(Clone, Debug, PartialEq)]
pub struct ScoreRow {
    pub id: String,
    pub name: String,
    pub kind: Option<String>,
    pub security: Option<String>,
    pub take: Option<String>,
    pub chapter: Option<u32>,
}

pub fn take_of(e: &Entity) -> Option<String> {
    match (num(e, "payoutMin"), num(e, "payoutMax")) {
        (Some(lo), Some(hi)) => Some(money_range(lo, hi)),
        (None, Some(hi)) => Some(format!("Up to {}", money(hi))),
        _ => None,
    }
}

pub fn score_row(e: &Entity) -> ScoreRow {
    let security = text(e, "securityLevel")
        .map(|s| s.to_lowercase())
        .filter(|s| ["high", "medium", "low"].contains(&s.as_str()));
    ScoreRow {
        id: e.id.clone(),
        name: e.name.clone(),
        kind: text(e, "targetKind"),
        security,
        take: take_of(e),
        chapter: chapter_of(e).0,
    }
}

/// One row per name, in rank order (two records of one model keep the first).
pub fn unique_by_name<T>(rows: Vec<T>, name: impl Fn(&T) -> &str) -> Vec<T> {
    let mut seen = std::collections::HashSet::new();
    rows.into_iter()
        .filter(|r| seen.insert(name(r).to_lowercase()))
        .collect()
}

/// 0–10 ratings worth a bar on a vehicle card.
pub const RATINGS: [(&str, &str); 7] = [
    ("speedRating", "Speed"),
    ("accelerationRating", "Acceleration"),
    ("brakingRating", "Braking"),
    ("asphaltHandlingRating", "Handling"),
    ("tractionRating", "Traction"),
    ("offRoadHandlingRating", "Off-road"),
    ("strengthRating", "Strength"),
];

/// 0–10 ratings worth a bar on a weapon card.
pub const WEAPON_RATINGS: [(&str, &str); 5] = [
    ("damageRating", "Damage"),
    ("accuracyRating", "Accuracy"),
    ("rangeRating", "Range"),
    ("handlingRating", "Handling"),
    ("overallRating", "Overall"),
];

/// The rating keys a type draws as bars.
pub fn rating_keys(kind: &str) -> &'static [(&'static str, &'static str)] {
    match kind {
        "vehicle" => &RATINGS,
        "weapon" => &WEAPON_RATINGS,
        _ => &[],
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rating {
    pub key: &'static str,
    pub label: &'static str,
    pub value: f64,
    pub status: String,
}

pub fn ratings(e: &Entity) -> Vec<Rating> {
    rating_keys(&e.kind)
        .iter()
        .filter_map(|&(key, label)| {
            let f = fact(e, key)?;
            Some(Rating {
                key,
                label,
                value: f.value.as_num()?,
                status: f.status.clone(),
            })
        })
        .collect()
}

pub fn plan_section(kind: &str) -> &str {
    match kind {
        "missions" => "Missions that pay",
        "gross-takes" => "Scores open to you",
        "hypercar" => "Hypercars",
        "truck" => "Trucks",
        "storage" => "Garages",
        other => other,
    }
}

/// The one number that matters for a planner candidate, by section.
pub fn candidate_value(kind: &str, facts: &[Fact]) -> Option<String> {
    let n = |key: &str| {
        facts
            .iter()
            .find(|f| f.key == key)
            .and_then(|f| f.value.as_num())
    };
    match kind {
        "missions" => n("cashReward").map(money),
        "gross-takes" => match (n("payoutMin"), n("payoutMax")) {
            (Some(lo), Some(hi)) => Some(money_range(lo, hi)),
            (None, Some(hi)) => Some(money(hi)),
            _ => None,
        },
        "hypercar" => n("speedRating").map(|s| format!("{} speed", rating(s))),
        "truck" => n("seats").map(|s| format!("{s} seats")),
        "storage" => {
            let bays = n("vehicleCapacity").map(|b| {
                if b == 1.0 {
                    "1 bay".to_owned()
                } else {
                    format!("{b} bays")
                }
            });
            let price = n("price").map(money);
            let parts: Vec<String> = [bays, price].into_iter().flatten().collect();
            (!parts.is_empty()).then(|| parts.join(", "))
        }
        _ => None,
    }
}

/// A place an entity points at on the map.
#[derive(Clone, Debug, PartialEq)]
pub struct EntityPlace {
    pub id: String,
    pub name: String,
    pub area: Option<String>,
    pub x: f64,
    pub y: f64,
}

pub fn places_of(detail: &EntityDetail) -> Vec<EntityPlace> {
    detail
        .related
        .iter()
        .filter(|r| r.kind == "place")
        .filter_map(|r| {
            let p = r.position.as_ref()?;
            let area = r.area.as_ref().and_then(|a| a.first().cloned());
            Some(EntityPlace {
                id: r.id.trim_start_matches("place:").to_owned(),
                name: r.name.clone(),
                area,
                x: p.x.get(),
                y: p.y.get(),
            })
        })
        .collect()
}

/// Other entities it is linked to, either way round, without duplicates or places.
pub fn linked(detail: &EntityDetail) -> Vec<&RelatedEntity> {
    let mut seen = std::collections::HashSet::from([detail.entity.id.as_str()]);
    let forward = detail.related.iter();
    let back = detail.referenced_by.iter().map(|b| &b.from);
    forward
        .chain(back)
        .filter(|r| r.kind != "place" && r.kind != "category" && seen.insert(r.id.as_str()))
        .collect()
}

/// Typed words that name an answer, so "fast car" ranks cars instead of matching every place with
/// "car" in it.
pub fn intent_for(query: &str) -> Option<Intent> {
    let q: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let words: Vec<&str> = q.iter().map(String::as_str).collect();
    let words = words.strip_prefix(&["the"]).unwrap_or(&words);
    if is_cars(words) {
        return Some(Intent::Cars);
    }
    if is_scores(words) {
        return Some(Intent::Scores);
    }
    if matches!(
        words,
        ["flamingo" | "flamingos"] | ["cocaine", "flamingo" | "flamingos"]
    ) {
        return Some(Intent::Flamingos);
    }
    let plan = matches!(words, ["plan"] | ["plan", "by", "chapter"]);
    let what = matches!(words, ["what", "can" | "should", "i", ..]) && {
        let tail: Vec<String> = words[3..]
            .iter()
            .map(|w| w.trim_end_matches('?').to_owned())
            .filter(|w| !w.is_empty())
            .collect();
        matches!(
            tail.iter().map(String::as_str).collect::<Vec<_>>()[..],
            ["do"] | ["do", "now"]
        )
    };
    (plan || what).then_some(Intent::Plan)
}

fn is_cars(words: &[&str]) -> bool {
    const CAR: [&str; 4] = ["car", "cars", "ride", "rides"];
    match words {
        [w] => ["hypercar", "hypercars", "supercar", "supercars"].contains(w),
        ["hyper" | "super", c] => ["car", "cars"].contains(c),
        [a, c] => ["fast", "fastest", "quickest", "best", "top"].contains(a) && CAR.contains(c),
        [a, b, c] => {
            ["fast", "fastest", "quickest", "best", "top"].contains(a)
                && ["sport", "sports", "super", "hyper"].contains(b)
                && CAR.contains(c)
        }
        _ => false,
    }
}

fn is_scores(words: &[&str]) -> bool {
    const WHAT: [&str; 10] = [
        "score",
        "scores",
        "heist",
        "heists",
        "robbery",
        "robberies",
        "job",
        "jobs",
        "take",
        "takes",
    ];
    match words {
        [a, w] => {
            (["biggest", "best", "top"].contains(a) && WHAT.contains(w))
                || (*a == "rob" && *w == "something")
                || (*a == "robbery" && ["target", "targets"].contains(w))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_as_people_write_them() {
        assert_eq!(distance(420.4), "420 m");
        assert_eq!(distance(1250.0), "1.3 km");
        assert_eq!(duration(45.0), "45 s");
        assert_eq!(duration(600.0), "10 min");
        assert_eq!(thousands(1234567.0), "1,234,567");
        assert_eq!(thousands(12.5), "12.5");
        assert_eq!(money(1250.0), "$1,250");
        assert_eq!(money(135_000.0), "$135k");
        assert_eq!(money(1_200_000.0), "$1.2M");
        assert_eq!(money(2_000_000.0), "$2M");
    }

    #[test]
    fn intents_from_words() {
        assert_eq!(intent_for("fast car"), Some(Intent::Cars));
        assert_eq!(intent_for("The fastest sports cars"), Some(Intent::Cars));
        assert_eq!(intent_for("supercars"), Some(Intent::Cars));
        assert_eq!(intent_for("biggest scores"), Some(Intent::Scores));
        assert_eq!(intent_for("rob something"), Some(Intent::Scores));
        assert_eq!(intent_for("cocaine flamingos"), Some(Intent::Flamingos));
        assert_eq!(intent_for("what can I do now?"), Some(Intent::Plan));
        assert_eq!(intent_for("plan by chapter"), Some(Intent::Plan));
        assert_eq!(intent_for("car wash"), None);
        assert_eq!(intent_for("fast"), None);
    }

    #[test]
    fn statuses_are_named_and_unknown_stays_grey() {
        assert_eq!(status_name("confirmed"), "Confirmed from game files");
        assert_eq!(status_name("whatever"), "Unknown");
        assert_eq!(status_tone("unknown"), None);
        assert_eq!(status_tone("confirmed"), Some(Tone::Sage));
    }

    #[test]
    fn planner_values() {
        let f = |key: &str, v: f64| Fact {
            key: key.into(),
            label: key.into(),
            value: FactValue::Num(v),
            unit: None,
            status: "confirmed".into(),
            source: None,
            note: None,
            corroborated_by: None,
            alternatives: None,
        };
        assert_eq!(
            candidate_value("missions", &[f("cashReward", 25000.0)]),
            Some("$25k".into())
        );
        assert_eq!(
            candidate_value(
                "gross-takes",
                &[f("payoutMin", 10000.0), f("payoutMax", 50000.0)]
            ),
            Some("$10k–$50k".into())
        );
        assert_eq!(
            candidate_value("storage", &[f("vehicleCapacity", 1.0)]),
            Some("1 bay".into())
        );
        assert_eq!(candidate_value("storage", &[]), None);
    }

    fn fact(key: &str, label: &str, value: FactValue, unit: Option<&str>) -> Fact {
        Fact {
            key: key.into(),
            label: label.into(),
            value,
            unit: unit.map(Into::into),
            status: "confirmed".into(),
            source: Some("test".into()),
            note: None,
            corroborated_by: None,
            alternatives: None,
        }
    }

    fn entity(kind: &str, name: &str, facts: Vec<Fact>) -> Entity {
        serde_json::from_value(serde_json::json!({
            "id": format!("{kind}:x"),
            "type": kind,
            "name": name,
            "url": "https://gta.phall.io/x",
            "summary": "",
            "facts": [],
            "relations": [],
            "verification": "confirmed",
            "sources": [],
            "gameVersion": "unknown",
            "updatedAt": "2026-12-01T00:00:00Z"
        }))
        .map(|mut e: Entity| {
            e.facts = facts;
            e
        })
        .expect("an entity")
    }

    #[test]
    fn years_are_labels_and_ratings_read_one_way() {
        let year = fact("year", "Model year", FactValue::Num(2019.0), None);
        assert_eq!(fact_value(&year), "2019");
        let strength = fact(
            "strengthRating",
            "Strength",
            FactValue::Num(3.0),
            Some("/10"),
        );
        assert_eq!(fact_value(&strength), "3.0");
        assert_eq!(rating(8.7), "8.7");
        assert_eq!(rating(3.0), "3.0");
        let seats = fact(
            "sellValue",
            "Sell value",
            FactValue::Num(23375.0),
            Some("$"),
        );
        assert_eq!(fact_value(&seats), "$23,375");
    }

    #[test]
    fn money_ranges_read_one_way() {
        assert_eq!(money_range(4500.0, 12_000.0), "$4.5k–$12k");
        assert_eq!(money_range(500.0, 2000.0), "$500–$2,000");
        assert_eq!(money_range(500_000.0, 1_200_000.0), "$0.5M–$1.2M");
        assert_eq!(money_range(5000.0, 5000.0), "$5,000");
        let e = entity(
            "robbery",
            "Dorado Pawn Shop",
            vec![
                fact(
                    "payoutMin",
                    "Take value (min)",
                    FactValue::Num(4500.0),
                    Some("$"),
                ),
                fact(
                    "payoutMax",
                    "Take value (max)",
                    FactValue::Num(12_000.0),
                    Some("$"),
                ),
            ],
        );
        assert_eq!(take_of(&e).as_deref(), Some("$4.5k–$12k"));
        assert_eq!(fact_lines(&e)[0].value, "$4.5k–$12k");
    }

    #[test]
    fn values_are_capitalised() {
        let low = fact(
            "securityLevel",
            "Security level",
            FactValue::Str("low".into()),
            None,
        );
        assert_eq!(fact_value(&low), "Low");
        let list = fact(
            "rewards",
            "Rewards",
            FactValue::List(vec!["snap gun".into(), "garage".into()]),
            None,
        );
        assert_eq!(fact_value(&list), "Snap gun, Garage");
        assert_eq!(
            sentence("super car; 4 mapped spawn points"),
            "Super car; 4 mapped spawn points."
        );
    }

    #[test]
    fn facts_read_in_the_types_order_without_repeating_the_title() {
        let s = |v: &str| FactValue::Str(v.into());
        let e = entity(
            "vehicle",
            "Truffade Thrax",
            vec![
                fact("make", "Make", s("Truffade"), None),
                fact("displayName", "Game display name", s("Thrax"), None),
                fact("displayMake", "Game display make", s("Truffade"), None),
                fact("year", "Model year", FactValue::Num(2019.0), None),
                fact("tracker", "Tracker", s("Advanced"), None),
                fact(
                    "sellValue",
                    "Sell value",
                    FactValue::Num(23375.0),
                    Some("$"),
                ),
                fact(
                    "listedStoryPrice",
                    "Listed price",
                    FactValue::Num(100_000.0),
                    Some("$"),
                ),
            ],
        );
        let keys: Vec<String> = fact_lines(&e).into_iter().map(|l| l.key).collect();
        assert_eq!(keys, ["listedStoryPrice", "sellValue", "tracker", "year"]);
        let r = entity(
            "robbery",
            "Shop",
            vec![
                fact("safes", "Safes", FactValue::Num(1.0), None),
                fact("securityLevel", "Security level", s("low"), None),
                fact("payoutMax", "Take", FactValue::Num(9000.0), Some("$")),
            ],
        );
        let keys: Vec<String> = fact_lines(&r).into_iter().map(|l| l.key).collect();
        assert_eq!(keys, ["payout", "securityLevel", "safes"]);
    }

    #[test]
    fn a_summary_the_facts_already_say_is_dropped() {
        let s = |v: &str| FactValue::Str(v.into());
        let mut e = entity(
            "robbery",
            "Dorado Pawn Shop",
            vec![
                fact("targetKind", "Kind", s("Pawn shops"), None),
                fact("securityLevel", "Security level", s("low"), None),
                fact(
                    "payoutMin",
                    "Take value (min)",
                    FactValue::Num(4500.0),
                    Some("$"),
                ),
                fact(
                    "payoutMax",
                    "Take value (max)",
                    FactValue::Num(12_000.0),
                    Some("$"),
                ),
            ],
        );
        e.area = Some(vec!["Rockridge".into(), "Vice City".into()]);
        let said = "Pawn shops target in Rockridge, Vice City, low security, take $4,500-$12,000.";
        assert_eq!(summary_for(&e, said), None);
        assert_eq!(
            summary_for(&e, "story-mode lock tool awarded by Yasmani"),
            Some("Story-mode lock tool awarded by Yasmani.".into())
        );
    }
}
