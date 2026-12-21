//! The command palette (⌘K): one field that finds anything (records, places, lists) and does
//! things ("Show all flamingos", "Fastest cars", "Route to the nearest ATM", "Switch to 3D at
//! night"). What it offers is ranked here, grouped, with the matched letters marked; the state
//! runs the chosen action. Pure, so it is tested.

use atlas_core::model::{Category, Entity};
use atlas_core::queries::PlaceHit;

use crate::browse::LISTS;
use crate::format::type_name;
use crate::fuzzy;
use crate::route::Intent;

/// Something the palette can do. Its key (`Action::key`) is how recent items are kept.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Entity(String),
    Place(String),
    /// A list by type.
    List(String),
    Intent(Intent),
    /// Hunt a collectible set.
    Hunt(String),
    /// Route to the nearest place of a category.
    Nearest(String),
    /// The 3D world, at an hour when given.
    World(Option<f64>),
    Map,
    Theme(String),
    SetPosition,
    Clear,
}

impl Action {
    pub fn key(&self) -> String {
        match self {
            Action::Entity(id) => format!("entity|{id}"),
            Action::Place(id) => format!("place|{id}"),
            Action::List(kind) => format!("list|{kind}"),
            Action::Intent(i) => format!("intent|{}", i.id()),
            Action::Hunt(c) => format!("hunt|{c}"),
            Action::Nearest(c) => format!("nearest|{c}"),
            Action::World(None) => "world|".into(),
            Action::World(Some(h)) => format!("world|{h}"),
            Action::Map => "map|".into(),
            Action::Theme(t) => format!("theme|{t}"),
            Action::SetPosition => "me|".into(),
            Action::Clear => "clear|".into(),
        }
    }

    pub fn from_key(key: &str) -> Option<Action> {
        let (kind, rest) = key.split_once('|')?;
        let own = || rest.to_owned();
        Some(match kind {
            "entity" => Action::Entity(own()),
            "place" => Action::Place(own()),
            "list" => Action::List(own()),
            "intent" => Action::Intent(Intent::parse(rest)?),
            "hunt" => Action::Hunt(own()),
            "nearest" => Action::Nearest(own()),
            "world" => Action::World(rest.parse().ok()),
            "map" => Action::Map,
            "theme" => Action::Theme(own()),
            "me" => Action::SetPosition,
            "clear" => Action::Clear,
            _ => return None,
        })
    }
}

/// The groups results come in, in the order they show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Recent,
    Actions,
    Records,
    Places,
    Lists,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Group::Recent => "Recent",
            Group::Actions => "Actions",
            Group::Records => "In the game",
            Group::Places => "On the map",
            Group::Lists => "Lists",
        }
    }

    /// How many a group shows for typed words.
    fn limit(self) -> usize {
        match self {
            Group::Recent => 5,
            Group::Actions => 5,
            Group::Records => 8,
            Group::Places => 6,
            Group::Lists => 3,
        }
    }
}

/// One line of the palette.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub group: Group,
    pub title: String,
    /// The quiet words at the right ("Vehicle", "Ocean Beach").
    pub sub: String,
    pub action: Action,
    pub score: i32,
    /// Where the typed words matched the title (bytes).
    pub ranges: Vec<(usize, usize)>,
}

/// An action the palette offers, and the other words it answers to.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub title: String,
    pub words: String,
    pub sub: String,
    pub action: Action,
}

fn offer(title: impl Into<String>, words: &str, sub: &str, action: Action) -> Offer {
    Offer {
        title: title.into(),
        words: words.to_owned(),
        sub: sub.to_owned(),
        action,
    }
}

/// Categories worth "Route to the nearest …": services a player drives to.
const NEAREST: &[&str] = &[
    "atms",
    "banks",
    "gun-stores",
    "pay-n-spray",
    "mod-shops",
    "gas-stations",
    "fuel-pumps",
    "electric-chargers",
    "car-washes",
    "convenience-stores",
    "liquor-stores",
    "pawn-shops",
    "garages",
    "purchasable-garages",
    "gyms",
    "tattoos",
    "hair-beauty",
    "bars",
    "clubs",
    "fast-food",
    "cafes-takeout",
    "street-food",
    "food-kiosks",
    "shooting-ranges",
    "rental-vehicles",
    "train-stations",
    "ferry-terminals",
    "bus-stops",
];

/// Every action, built from the atlas's categories and the themes.
pub fn offers(categories: &[Category], themes: &[(&str, &str)]) -> Vec<Offer> {
    let mut out = vec![
        offer(
            "Show all flamingos",
            "cocaine flamingo hunt collectibles",
            "Hunt",
            Action::Hunt("cocaine-flamingos".into()),
        ),
        offer(
            "Fastest cars",
            "quickest top speed supercars hypercars",
            "Ranking",
            Action::Intent(Intent::Cars),
        ),
        offer(
            "Robbery targets",
            "biggest scores heists jobs take",
            "Ranking",
            Action::Intent(Intent::Scores),
        ),
        offer(
            "Plan by chapter",
            "what can i do now story",
            "Planner",
            Action::Intent(Intent::Plan),
        ),
        offer(
            "Switch to 3D",
            "world fly three d",
            "View",
            Action::World(None),
        ),
        offer(
            "Switch to 3D at night",
            "world dark evening three d",
            "View",
            Action::World(Some(23.5)),
        ),
        offer(
            "Switch to 3D at golden hour",
            "world sunset three d",
            "View",
            Action::World(Some(18.7)),
        ),
        offer(
            "Switch to 3D at noon",
            "world day midday three d",
            "View",
            Action::World(Some(12.5)),
        ),
        offer("Switch to the map", "2d flat", "View", Action::Map),
        offer(
            "Set your position",
            "where am i me locate",
            "Map",
            Action::SetPosition,
        ),
        offer("Clear the map", "reset home", "Map", Action::Clear),
    ];
    for (id, name) in themes {
        out.push(offer(
            format!("{name} theme"),
            "theme colours look appearance",
            "Theme",
            Action::Theme((*id).to_owned()),
        ));
    }
    for c in categories {
        if NEAREST.contains(&c.id.as_str()) {
            out.push(offer(
                format!("Route to the nearest {}", singular(&c.name)),
                &format!("closest near me {}", c.keywords.join(" ")),
                "Route",
                Action::Nearest(c.id.clone()),
            ));
        }
        if c.collectible && c.layer == "collectibles" && c.id != "cocaine-flamingos" {
            out.push(offer(
                format!("Hunt {}", c.name),
                "collectibles find",
                "Hunt",
                Action::Hunt(c.id.clone()),
            ));
        }
    }
    out
}

/// "Gun stores" → "gun store", "ATMs" → "ATM".
pub fn singular(name: &str) -> String {
    let lower: String = if name.chars().filter(|c| c.is_uppercase()).count() > 1 {
        name.to_owned()
    } else {
        name.to_lowercase()
    };
    let words: Vec<&str> = lower.split(' ').collect();
    let mut out: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
    if let Some(last) = out.last_mut() {
        if let Some(stem) = last.strip_suffix("ies") {
            *last = format!("{stem}y");
        } else if last.ends_with("shes") || last.ends_with("ches") {
            last.truncate(last.len() - 2);
        } else if last.ends_with('s') && !last.ends_with("ss") {
            last.pop();
        }
    }
    out.join(" ")
}

/// What the palette searches, beyond its actions.
pub struct Sources<'a> {
    pub offers: &'a [Offer],
    pub records: &'a [Entity],
    /// The atlas's place search for the words (already ranked).
    pub places: &'a [PlaceHit],
    /// Recent items, newest first: (title, sub, action key).
    pub recent: &'a [(String, String, String)],
}

fn place_sub(h: &PlaceHit) -> String {
    match h.place.area.first() {
        Some(area) => format!("{}, {area}", h.category_name),
        None => h.category_name.clone(),
    }
}

/// The palette's lines for what was typed, grouped and ranked within each group. With nothing
/// typed: recent items, then the first few actions, then the lists.
pub fn rank(query: &str, src: &Sources) -> Vec<Item> {
    let q = query.trim();
    let mut items: Vec<Item> = Vec::new();
    if q.is_empty() {
        items.extend(src.recent.iter().take(Group::Recent.limit()).filter_map(
            |(title, sub, key)| {
                Some(Item {
                    group: Group::Recent,
                    title: title.clone(),
                    sub: sub.clone(),
                    action: Action::from_key(key)?,
                    score: 0,
                    ranges: Vec::new(),
                })
            },
        ));
        items.extend(src.offers.iter().take(6).map(|o| Item {
            group: Group::Actions,
            title: o.title.clone(),
            sub: o.sub.clone(),
            action: o.action.clone(),
            score: 0,
            ranges: Vec::new(),
        }));
        items.extend(LISTS.iter().map(|l| Item {
            group: Group::Lists,
            title: l.title.to_owned(),
            sub: "List".into(),
            action: Action::List(l.kind.to_owned()),
            score: 0,
            ranges: Vec::new(),
        }));
        return items;
    }
    let mut add = |group: Group, title: &str, words: Option<&str>, sub: String, action: Action| {
        let by_title = fuzzy::find(q, title);
        let by_words = || {
            words
                .and_then(|w| fuzzy::find(q, &format!("{title} {w}")))
                .map(|m| fuzzy::Match {
                    score: m.score - 25,
                    ranges: m
                        .ranges
                        .into_iter()
                        .filter(|r| r.1 <= title.len())
                        .collect(),
                })
        };
        if let Some(m) = by_title.or_else(by_words) {
            items.push(Item {
                group,
                title: title.to_owned(),
                sub,
                action,
                score: m.score,
                ranges: m.ranges,
            });
        }
    };
    for o in src.offers {
        add(
            Group::Actions,
            &o.title,
            Some(&o.words),
            o.sub.clone(),
            o.action.clone(),
        );
    }
    for e in src.records {
        add(
            Group::Records,
            &e.name,
            None,
            type_name(&e.kind).to_owned(),
            Action::Entity(e.id.clone()),
        );
    }
    for l in LISTS {
        add(
            Group::Lists,
            l.title,
            Some("browse list all every"),
            "List".into(),
            Action::List(l.kind.to_owned()),
        );
    }
    for (i, h) in src.places.iter().enumerate() {
        // The atlas ranked these already; keep its order, but mark the letters.
        let m = fuzzy::find(q, &h.place.name);
        items.push(Item {
            group: Group::Places,
            title: h.place.name.clone(),
            sub: place_sub(h),
            action: Action::Place(h.place.id.clone()),
            score: 1000 - i as i32,
            ranges: m.map(|m| m.ranges).unwrap_or_default(),
        });
    }
    items.sort_by(|a, b| a.group.cmp(&b.group).then(b.score.cmp(&a.score)));
    let mut seen = std::collections::HashSet::new();
    items.retain(|i| seen.insert((i.group, i.title.to_lowercase(), i.sub.clone())));
    let mut counts = std::collections::HashMap::new();
    items.retain(|i| {
        let n = counts.entry(i.group).or_insert(0usize);
        *n += 1;
        *n <= i.group.limit()
    });
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_core::wire::Num;

    fn category(id: &str, name: &str, collectible: bool) -> Category {
        Category {
            id: id.into(),
            layer: if collectible {
                "collectibles".into()
            } else {
                "amenities".into()
            },
            name: name.into(),
            description: String::new(),
            icon: String::new(),
            color: String::new(),
            tone: "sea".into(),
            collectible,
            total: None,
            count: Num(10.0),
            keywords: vec!["cash".into()],
        }
    }

    fn record(id: &str, name: &str) -> Entity {
        Entity {
            id: id.into(),
            kind: id.split(':').next().unwrap_or("").into(),
            name: name.into(),
            url: String::new(),
            summary: String::new(),
            facts: Vec::new(),
            relations: Vec::new(),
            verification: String::new(),
            sources: Vec::new(),
            game_version: String::new(),
            updated_at: String::new(),
            position: None,
            area: None,
            chapter: None,
        }
    }

    fn offers_() -> Vec<Offer> {
        offers(
            &[
                category("atms", "ATMs", false),
                category("gun-stores", "Gun stores", false),
                category("playing-cards", "Playing cards", true),
            ],
            &[("night", "Night"), ("day", "Day")],
        )
    }

    #[test]
    fn actions_answer_their_own_words_and_others() {
        let offers = offers_();
        let src = Sources {
            offers: &offers,
            records: &[],
            places: &[],
            recent: &[],
        };
        let first = |q: &str| rank(q, &src).first().map(|i| i.action.clone());
        assert_eq!(
            first("flamingos"),
            Some(Action::Hunt("cocaine-flamingos".into()))
        );
        assert_eq!(first("nearest atm"), Some(Action::Nearest("atms".into())));
        assert_eq!(first("3d night"), Some(Action::World(Some(23.5))));
        assert_eq!(first("fastest cars"), Some(Action::Intent(Intent::Cars)));
        assert_eq!(
            first("hunt playing"),
            Some(Action::Hunt("playing-cards".into()))
        );
        assert_eq!(first("day theme"), Some(Action::Theme("day".into())));
    }

    #[test]
    fn results_group_in_order_with_marked_letters_and_typos_forgiven() {
        let offers = offers_();
        let records = [
            record("vehicle:zentorno", "Zentorno"),
            record("weapon:x", "Zen Blade"),
        ];
        let src = Sources {
            offers: &offers,
            records: &records,
            places: &[],
            recent: &[],
        };
        let items = rank("zentrno", &src);
        assert_eq!(items[0].action, Action::Entity("vehicle:zentorno".into()));
        let items = rank("zen", &src);
        assert!(items.iter().all(|i| i.group == Group::Records));
        assert_eq!(items[0].ranges, vec![(0, 3)]);
        let groups: Vec<Group> = rank("vehicles", &src).iter().map(|i| i.group).collect();
        assert!(groups.windows(2).all(|w| w[0] <= w[1]), "grouped in order");
    }

    #[test]
    fn with_nothing_typed_recent_items_come_first() {
        let offers = offers_();
        let recent = [(
            "Zentorno".to_owned(),
            "Vehicle".to_owned(),
            "entity|vehicle:zentorno".to_owned(),
        )];
        let src = Sources {
            offers: &offers,
            records: &[],
            places: &[],
            recent: &recent,
        };
        let items = rank("", &src);
        assert_eq!(items[0].group, Group::Recent);
        assert_eq!(items[0].action, Action::Entity("vehicle:zentorno".into()));
        assert!(items.iter().any(|i| i.group == Group::Lists));
    }

    #[test]
    fn actions_round_trip_through_their_keys() {
        for a in [
            Action::Entity("vehicle:thrax".into()),
            Action::Place("gtadb:1".into()),
            Action::List("vehicle".into()),
            Action::Intent(Intent::Plan),
            Action::Hunt("x".into()),
            Action::Nearest("atms".into()),
            Action::World(None),
            Action::World(Some(23.5)),
            Action::Map,
            Action::Theme("day".into()),
            Action::SetPosition,
            Action::Clear,
        ] {
            assert_eq!(Action::from_key(&a.key()), Some(a));
        }
        assert_eq!(Action::from_key("bogus"), None);
    }

    #[test]
    fn singular_names() {
        assert_eq!(singular("Gun stores"), "gun store");
        assert_eq!(singular("ATMs"), "ATM");
        assert_eq!(singular("Pharmacies"), "pharmacy");
        assert_eq!(singular("Car washes"), "car wash");
    }
}
