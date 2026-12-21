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
        FactValue::Null => "?".to_owned(),
        FactValue::Bool(b) => (if *b { "Yes" } else { "No" }).to_owned(),
        FactValue::List(l) => l.join(", "),
        FactValue::Str(s) => s.clone(),
        FactValue::Num(n) => match f.unit.as_deref() {
            Some("$") => format!("${}", thousands(*n)),
            None | Some("") => thousands(*n),
            Some(unit) if unit.starts_with('/') => format!("{}{unit}", thousands(*n)),
            Some(unit) => format!("{} {unit}", thousands(*n)),
        },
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

/// The facts worth a line on a card, payout ranges as one line ("Take").
pub fn fact_lines(entity: &Entity) -> Vec<FactLine> {
    let facts: Vec<&Fact> = entity.facts.iter().filter(|f| shown(f)).collect();
    let min = facts.iter().find(|f| f.key == "payoutMin");
    let max = facts.iter().find(|f| f.key == "payoutMax");
    let mut out: Vec<FactLine> = facts
        .iter()
        .filter(|f| f.key != "payoutMin" && f.key != "payoutMax")
        .map(|f| FactLine::of(f))
        .collect();
    if let (Some(lo), Some(hi)) = (
        min.and_then(|f| f.value.as_num()),
        max.and_then(|f| f.value.as_num()),
    ) {
        let max = max.expect("max present");
        let value = if lo == hi {
            format!("${}", thousands(hi))
        } else {
            format!("${}–${}", thousands(lo), thousands(hi))
        };
        out.insert(
            0,
            FactLine {
                key: "payout".into(),
                label: "Take".into(),
                value,
                status: max.status.clone(),
                source: max.source.clone(),
            },
        );
    } else if let Some(max) = max {
        out.insert(0, FactLine::of(max));
    }
    out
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
        (Some(lo), Some(hi)) if lo == hi => Some(money(hi)),
        (Some(lo), Some(hi)) => Some(format!("{}–{}", money(lo), &money(hi)[1..])),
        (None, Some(hi)) => Some(format!("up to {}", money(hi))),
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
pub const RATINGS: [(&str, &str); 6] = [
    ("speedRating", "Speed"),
    ("accelerationRating", "Acceleration"),
    ("brakingRating", "Braking"),
    ("asphaltHandlingRating", "Handling"),
    ("tractionRating", "Traction"),
    ("offRoadHandlingRating", "Off-road"),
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
            (Some(lo), Some(hi)) if lo != hi => Some(format!("{}–{}", money(lo), &money(hi)[1..])),
            (_, Some(hi)) => Some(money(hi)),
            _ => None,
        },
        "hypercar" => n("speedRating").map(|s| format!("{s:.1} speed")),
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
            Some("$10k–50k".into())
        );
        assert_eq!(
            candidate_value("storage", &[f("vehicleCapacity", 1.0)]),
            Some("1 bay".into())
        );
        assert_eq!(candidate_value("storage", &[]), None);
    }
}
