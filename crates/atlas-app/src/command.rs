//! The command palette (⌘K): one field that finds anything (records, places, lists) and does
//! things ("Show all flamingos", "Fastest cars", "Route to the nearest ATM", "Switch to 3D at
//! night"). What it offers is ranked here, grouped, with the matched letters marked; the state
//! runs the chosen action. Pure, so it is tested.

use atlas_core::Atlas;
use atlas_core::model::{Category, Entity, Point};
use atlas_core::queries::PlaceHit;
use atlas_core::queries::entities::EntityQuery;
use atlas_core::queries::search::SearchResult;
use atlas_core::queries::suggest::SuggestResult;

use crate::browse::LISTS;
use crate::format::{chapter_of, type_name};
use crate::fuzzy;
use crate::model::State;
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

/// The groups results come in. Recent items lead; the others follow their best match, so an
/// action never sits above a record that matched better. Ties keep this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Recent,
    Actions,
    Records,
    Places,
    Lists,
    /// Names a few letters off what was typed, when nothing matched.
    Closest,
    /// Every type's list, when nothing matched.
    Types,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Group::Recent => "Recent",
            Group::Actions => "Actions",
            Group::Records => "In the game",
            Group::Places => "On the map",
            Group::Lists => "Lists",
            Group::Closest => "Closest names",
            Group::Types => "Browse a type",
        }
    }

    /// How many a group shows for typed words; the sidebar (`wide`) shows more places.
    fn limit(self, wide: bool) -> usize {
        match self {
            Group::Recent | Group::Actions | Group::Closest => 5,
            Group::Records => 8,
            Group::Places if wide => 30,
            Group::Places => 6,
            Group::Lists => 3,
            Group::Types => LISTS.len(),
        }
    }
}

/// Where a result is on the map: a place, or the spawns merged into a record's row.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub category: String,
    pub layer: String,
    pub at: Point,
    /// How many places the row stands for (one car's spawn points).
    pub count: usize,
}

/// One line of the palette or of the sidebar's results.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub group: Group,
    pub title: String,
    /// The quiet words with it ("Vehicle · 4 spawns", "ATM, Ocean Beach").
    pub sub: String,
    pub action: Action,
    pub score: i32,
    /// Where the typed words matched the title (bytes).
    pub ranges: Vec<(usize, usize)>,
    pub spot: Option<Spot>,
    pub chapter: Option<u32>,
}

impl Item {
    fn new(group: Group, title: impl Into<String>, sub: impl Into<String>, action: Action) -> Item {
        Item {
            group,
            title: title.into(),
            sub: sub.into(),
            action,
            score: 0,
            ranges: Vec::new(),
            spot: None,
            chapter: None,
        }
    }

    fn scored(mut self, m: fuzzy::Match) -> Item {
        self.score = m.score;
        self.ranges = m.ranges;
        self
    }
}

/// Nothing matched: the lines are only the closest names and the type lists.
pub fn missed(items: &[Item]) -> bool {
    items
        .iter()
        .all(|i| matches!(i.group, Group::Closest | Group::Types))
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
            "Best car for your chapter",
            "best car now chapter buy steal get",
            "Answer",
            Action::Intent(Intent::BestCar),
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
            Action::World(Some(atlas_world::sky::golden_hour())),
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

/// What the palette and the sidebar search.
pub struct Sources<'a> {
    /// The actions (none in the sidebar).
    pub offers: &'a [Offer],
    /// Every record, matched by name.
    pub records: &'a [Entity],
    /// The records' names folded beforehand (`records`' order), when the caller keeps them.
    pub names: Option<&'a [fuzzy::Name]>,
    /// The atlas's record search for the words: records that matched by something other than
    /// their name, which a line then explains ("Mission with the Truffade Thrax").
    pub hidden: &'a [Entity],
    /// The atlas's place search for the words (already ranked).
    pub places: &'a [PlaceHit],
    /// Recent items, newest first: (title, sub, action key).
    pub recent: &'a [(String, String, String)],
    /// The sidebar: more places.
    pub wide: bool,
}

/// A place's quiet line: its category and area, without words that repeat its name.
fn place_sub(title: &str, h: &PlaceHit, count: usize) -> String {
    let category = (!same(&h.category_name, title)).then_some(h.category_name.as_str());
    let where_ = if count > 1 {
        Some(format!("{count} places"))
    } else {
        h.place.area.first().cloned()
    };
    [category.map(str::to_owned), where_]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// A digest that two names `same` calls equal share.
fn folded(name: &str) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    name.trim()
        .bytes()
        .for_each(|b| h.write_u8(b.to_ascii_lowercase()));
    h.finish()
}

/// The palette's lines for what was typed, grouped and ranked. With nothing typed: recent
/// items, then the first few actions, then the lists. When nothing matches: the closest names
/// and every type's list.
pub fn rank(query: &str, src: &Sources) -> Vec<Item> {
    let q = query.trim();
    if q.is_empty() {
        return first_view(src);
    }
    let mut items: Vec<Item> = Vec::new();
    items.extend(src.offers.iter().filter_map(|o| offer_item(q, o)));
    let mut records = record_matches(q, src.records, src.names, src.hidden);
    let mut places = place_items(q, src.places);
    merge_spawns(&mut records, &mut places);
    items.extend(record_lines(records, Group::Records.limit(src.wide)));
    items.extend(places);
    items.extend(LISTS.iter().filter_map(|l| {
        let item = Item::new(
            Group::Lists,
            l.title,
            "List",
            Action::List(l.kind.to_owned()),
        );
        matched(q, l.title, Some("browse list all every")).map(|m| item.scored(m))
    }));
    if items.is_empty() {
        return closest(q, src);
    }
    order(items, src.wide)
}

/// Groups in order of their best line (recent first), each ranked within, deduplicated and cut
/// to its limit.
fn order(mut items: Vec<Item>, wide: bool) -> Vec<Item> {
    let mut best: std::collections::HashMap<Group, i32> = std::collections::HashMap::new();
    for i in &items {
        let b = best.entry(i.group).or_insert(i32::MIN);
        *b = (*b).max(i.score);
    }
    let lead = |g: Group| {
        if g == Group::Recent {
            i32::MAX
        } else {
            best[&g]
        }
    };
    items.sort_by(|a, b| {
        lead(b.group)
            .cmp(&lead(a.group))
            .then(a.group.cmp(&b.group))
            .then(b.score.cmp(&a.score))
    });
    // An action or list found only by its hidden words gives way when its group has one that
    // says the words ("robbery": "Robbery targets", not "Route to the nearest pawn shop").
    let named = |g: Group| items.iter().any(|i| i.group == g && i.score >= HIDDEN);
    let (actions, lists) = (named(Group::Actions), named(Group::Lists));
    items.retain(|i| match i.group {
        Group::Actions => !actions || i.score >= HIDDEN,
        Group::Lists => !lists || i.score >= HIDDEN,
        _ => true,
    });
    let mut seen = std::collections::HashSet::new();
    items.retain(|i| seen.insert((i.group, i.title.to_lowercase(), i.sub.clone())));
    let mut counts = std::collections::HashMap::new();
    items.retain(|i| {
        let n = counts.entry(i.group).or_insert(0usize);
        *n += 1;
        *n <= i.group.limit(wide)
    });
    items
}

fn first_view(src: &Sources) -> Vec<Item> {
    let recent = src.recent.iter().take(5).filter_map(|(title, sub, key)| {
        Some(Item::new(Group::Recent, title, sub, Action::from_key(key)?))
    });
    let actions = src
        .offers
        .iter()
        .take(6)
        .map(|o| Item::new(Group::Actions, &o.title, &o.sub, o.action.clone()));
    recent.chain(actions).chain(lists(Group::Lists)).collect()
}

/// Every type's list; under "Browse a type" the head already says they are lists.
fn lists(group: Group) -> impl Iterator<Item = Item> {
    let sub = if group == Group::Types { "" } else { "List" };
    LISTS
        .iter()
        .map(move |l| Item::new(group, l.title, sub, Action::List(l.kind.to_owned())))
}

/// A title matched, else its other words, a good deal lower: a hidden word must not beat a
/// name that says what was typed. Only marks inside the title count.
fn matched(q: &str, title: &str, words: Option<&str>) -> Option<fuzzy::Match> {
    fuzzy::find(q, title).or_else(|| {
        let m = fuzzy::find(q, &format!("{title} {}", words?))?;
        Some(fuzzy::Match {
            score: m.score.min(HIDDEN) - 40,
            ranges: m
                .ranges
                .into_iter()
                .filter(|r| r.1 <= title.len())
                .collect(),
        })
    })
}

fn offer_item(q: &str, o: &Offer) -> Option<Item> {
    let m = matched(q, &o.title, Some(&o.words))?;
    Some(Item::new(Group::Actions, &o.title, &o.sub, o.action.clone()).scored(m))
}

/// The score of a record found by something other than its name: under any name match but a
/// scattered one.
const HIDDEN: i32 = 25;

/// A record the words found, before it is a line: by its name (scored, with the marks), or by
/// the atlas's own search (`sub` says why), and the spawns it took from the places.
struct Found<'a> {
    e: &'a Entity,
    score: i32,
    ranges: Vec<(usize, usize)>,
    sub: Option<String>,
    spot: Option<Spot>,
}

impl Found<'_> {
    /// Its quiet line: the type, why it matched, and its spawns.
    fn sub(&self) -> String {
        let sub = self
            .sub
            .clone()
            .unwrap_or_else(|| type_name(&self.e.kind).to_owned());
        let Some(spot) = &self.spot else { return sub };
        let noun = if self.e.kind == "vehicle" {
            "spawn"
        } else {
            "place"
        };
        let plural = if spot.count == 1 { "" } else { "s" };
        format!("{sub} · {} {noun}{plural}", spot.count)
    }
}

/// Every record whose name matched, in `all`'s order, then those the atlas found by other words.
/// A one-letter query matches thousands, so nothing is made for a match but its score and marks.
fn record_matches<'a>(
    q: &str,
    all: &'a [Entity],
    names: Option<&[fuzzy::Name]>,
    hidden: &'a [Entity],
) -> Vec<Found<'a>> {
    let typed = fuzzy::Typed::new(q);
    let found = |i: usize, e: &Entity| match names.filter(|n| n.len() == all.len()) {
        Some(names) => fuzzy::find_in(&typed, &names[i]),
        None => fuzzy::find_in(&typed, &fuzzy::Name::new(&e.name)),
    };
    let mut out: Vec<Found> = all
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let m = found(i, e)?;
            Some(Found {
                e,
                score: m.score,
                ranges: m.ranges,
                sub: None,
                spot: None,
            })
        })
        .collect();
    let named = out.len();
    for (i, e) in hidden.iter().enumerate() {
        if out[..named].iter().any(|f| f.e.id == e.id) {
            continue;
        }
        let sub = match why(q, e) {
            Some(why) => format!("{} {why}", type_name(&e.kind)),
            None => type_name(&e.kind).to_owned(),
        };
        out.push(Found {
            e,
            score: HIDDEN - i as i32,
            ranges: Vec::new(),
            sub: Some(sub),
            spot: None,
        });
    }
    out
}

/// The record lines `order` keeps: the best `limit` that differ in name or line, best first
/// (ties in `found`'s order, as `order`'s stable sort leaves them). The rest it would drop, so
/// they are never made.
fn record_lines(found: Vec<Found>, limit: usize) -> Vec<Item> {
    let mut by_score: Vec<usize> = (0..found.len()).collect();
    by_score.sort_by_key(|&i| std::cmp::Reverse(found[i].score));
    let mut seen = std::collections::HashSet::new();
    let mut lines = Vec::new();
    for i in by_score {
        if lines.len() == limit {
            break;
        }
        let f = &found[i];
        let sub = f.sub();
        if !seen.insert((f.e.name.to_lowercase(), sub.clone())) {
            continue;
        }
        let mut item = Item::new(
            Group::Records,
            &f.e.name,
            sub,
            Action::Entity(f.e.id.clone()),
        );
        item.chapter = chapter_of(f.e).0;
        item.score = f.score;
        item.ranges = f.ranges.clone();
        item.spot = f.spot.clone();
        lines.push(item);
    }
    lines
}

/// Why a record matched words that are not in its name: the record it is linked to, or the
/// word of its summary.
pub fn why(q: &str, e: &Entity) -> Option<String> {
    if let Some(r) = e
        .relations
        .iter()
        .find(|r| fuzzy::find(q, &r.target_name).is_some_and(|m| m.score >= HIDDEN))
    {
        return Some(linked_as(&r.rel, &r.target_name));
    }
    let m = fuzzy::find(q, &e.summary).filter(|m| m.score >= HIDDEN)?;
    let words: Vec<&str> = m.ranges.iter().map(|&(a, b)| &e.summary[a..b]).collect();
    (!words.is_empty()).then(|| format!("mentions {}", whole_words(&e.summary, &m.ranges)))
}

/// The words of `text` the ranges fall in ("Thr" in "a Truffade Thrax." → "Thrax").
fn whole_words(text: &str, ranges: &[(usize, usize)]) -> String {
    let is_word = |c: char| c.is_alphanumeric() || c == '\'' || c == '-';
    let mut words: Vec<&str> = Vec::new();
    for &(a, b) in ranges {
        let start = text[..a].rfind(|c: char| !is_word(c)).map_or(0, |i| i + 1);
        let end = text[b..]
            .find(|c: char| !is_word(c))
            .map_or(text.len(), |i| b + i);
        let w = &text[start..end];
        if !words.contains(&w) {
            words.push(w);
        }
    }
    words.join(" ")
}

/// A relation in words: "with the Truffade Thrax", "after Mansion Thrax".
fn linked_as(rel: &str, name: &str) -> String {
    let lead = match rel {
        "involves-vehicle" | "is-vehicle" | "has-variant" => "with the",
        "requires-mission" | "follows" => "after",
        "precedes" => "before",
        "part-of" | "found-in" | "valuable-in" | "acquired-in" => "in",
        "named-in-mission" => "named in",
        "spawns-at" | "located-at" | "lives-at" | "sold-at" => "at",
        "given-by" | "offered-by" | "operated-by" => "from",
        "variant-of" => "a variant of the",
        "available-from" => "from",
        "unlocks" => "unlocks",
        "rewards" => "rewards",
        "has-target" => "targets",
        "includes" => "includes",
        "offers" => "offers",
        "has-valuable" | "loot-equipment" => "holds",
        _ => "linked to",
    };
    format!("{lead} {name}")
}

/// Places that share a name and category (one car's spawn points) read as one line. The
/// atlas ranked them; a name match lifts a place, and the atlas's order breaks ties.
fn place_items(q: &str, hits: &[PlaceHit]) -> Vec<Item> {
    let mut groups: Vec<(&PlaceHit, usize, usize)> = Vec::new();
    for (i, h) in hits.iter().enumerate() {
        let key = |p: &PlaceHit| (p.place.category.clone(), p.place.name.to_lowercase());
        match groups.iter_mut().find(|(g, _, _)| key(g) == key(h)) {
            Some(g) => g.1 += 1,
            None => groups.push((h, 1, i)),
        }
    }
    groups
        .into_iter()
        .map(|(h, count, i)| {
            let p = &h.place;
            let mut item = Item::new(
                Group::Places,
                &p.name,
                place_sub(&p.name, h, count),
                Action::Place(p.id.clone()),
            );
            item.spot = Some(Spot {
                category: p.category.clone(),
                layer: h.layer.clone(),
                at: p.position.xy(),
                count,
            });
            match fuzzy::find(q, &p.name) {
                Some(m) => item.scored(m),
                None => {
                    item.score = HIDDEN - 1 - (i as i32).min(HIDDEN);
                    item
                }
            }
        })
        .collect()
}

/// A record and its places read as one line ("Truffade Thrax · 4 spawns"): the place group
/// leaves the places when one of its places is the record's, or it has the record's name.
fn merge_spawns(records: &mut [Found], places: &mut Vec<Item>) {
    if places.is_empty() {
        return;
    }
    // Only a record named like a place, or linked to one, can take it: most of a one-letter
    // query's thousands are passed over without looking at each place.
    let titles: std::collections::HashSet<u64> = places.iter().map(|p| folded(&p.title)).collect();
    let ids: std::collections::HashSet<&str> = places
        .iter()
        .filter_map(|p| match &p.action {
            Action::Place(id) => Some(id.as_str()),
            _ => None,
        })
        .collect();
    let ids: std::collections::HashSet<String> = ids.into_iter().map(str::to_owned).collect();
    for r in records.iter_mut() {
        let e = r.e;
        let linked = e.relations.iter().any(|rel| {
            rel.target
                .strip_prefix("place:")
                .is_some_and(|id| ids.contains(id))
        });
        if !linked && !titles.contains(&folded(&e.name)) {
            continue;
        }
        let own = |p: &Item| match &p.action {
            Action::Place(pid) => {
                same(&p.title, &e.name)
                    || e.relations
                        .iter()
                        .any(|rel| rel.target.strip_prefix("place:") == Some(pid))
            }
            _ => false,
        };
        let Some(at) = places.iter().position(own) else {
            continue;
        };
        let place = places.remove(at);
        let Some(spot) = place.spot else { continue };
        r.score = r.score.max(place.score);
        r.spot = Some(spot);
    }
}

/// Nothing matched: the names a few letters off, then every type's list.
fn closest(q: &str, src: &Sources) -> Vec<Item> {
    let mut near: Vec<(usize, Item)> = Vec::new();
    for e in src.records {
        if let Some(d) = fuzzy::distance(q, &e.name) {
            let item = Item::new(
                Group::Closest,
                &e.name,
                type_name(&e.kind),
                Action::Entity(e.id.clone()),
            );
            near.push((d, item));
        }
    }
    for o in src.offers {
        if let Some(d) = fuzzy::distance(q, &o.title) {
            near.push((
                d,
                Item::new(Group::Closest, &o.title, &o.sub, o.action.clone()),
            ));
        }
    }
    near.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.title.len().cmp(&b.1.title.len())));
    let mut seen = std::collections::HashSet::new();
    near.into_iter()
        .map(|(_, i)| i)
        .filter(|i| seen.insert(i.title.to_lowercase()))
        .take(Group::Closest.limit(src.wide))
        .chain(lists(Group::Types))
        .collect()
}

/// The records the atlas's own search finds for the words (names, summaries, links), for the
/// lines that explain a hidden match.
pub fn hidden_records(atlas: &Atlas, q: &str) -> Vec<Entity> {
    if q.trim().chars().count() < 2 {
        return Vec::new();
    }
    atlas
        .entities(&EntityQuery {
            q: Some(q.trim().to_owned()),
            limit: Some(8.0),
            ..EntityQuery::default()
        })
        .items
}

/// The sidebar's lines for typed words: the palette's ranking without its actions, over the
/// atlas's places for the words and the places its suggestions name. "… near me" with no other
/// words keeps the places in distance order.
pub fn live_items(
    atlas: &Atlas,
    names: Option<&[fuzzy::Name]>,
    q: &str,
    search: &SearchResult,
    suggest: &SuggestResult,
) -> Vec<Item> {
    let mut places = search.hits.clone();
    places.extend(
        suggest
            .options
            .iter()
            .flat_map(|o| o.places.iter().take(3).cloned()),
    );
    if q.trim().is_empty() {
        return place_items("", &places);
    }
    let hidden = hidden_records(atlas, q);
    rank(
        q,
        &Sources {
            offers: &[],
            records: &atlas.data().entities,
            names,
            hidden: &hidden,
            places: &places,
            recent: &[],
            wide: true,
        },
    )
}

// ---------------------------------------------------------------- the sidebar's focused row

impl State {
    /// How many rows the sidebar's results can focus: the answer the words name, then the lines.
    fn result_rows(&self) -> usize {
        self.live
            .as_ref()
            .map_or(0, |l| usize::from(l.intent.is_some()) + l.items.len())
    }

    /// Up and Down move the focused row of the results, wrapping.
    pub fn results_move(&mut self, by: i32) {
        let n = self.result_rows() as i32;
        if let Some(l) = &mut self.live
            && n > 0
        {
            l.focus = (l.focus as i32 + by).rem_euclid(n) as usize;
        }
    }

    /// The key of the focused row, to scroll it into view.
    pub fn focused_row_key(&self) -> Option<String> {
        self.live.as_ref().map(|l| format!("result/{}", l.focus))
    }

    /// Enter: opens the focused row. Without one (nothing found, or "near me" before the player
    /// set a position) it does what Shift+Enter does.
    pub fn open_focused(&mut self) {
        let Some(live) = &self.live else {
            return self.submit();
        };
        let offset = usize::from(live.intent.is_some());
        let action = match (live.intent, live.focus) {
            (Some(i), 0) => Some(Action::Intent(i)),
            _ => live
                .items
                .get(live.focus - offset)
                .map(|i| i.action.clone()),
        };
        match action {
            Some(a) if !(live.near_me && self.me.is_none()) => self.run_action(a),
            _ => self.submit(),
        }
    }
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
            names: None,
            hidden: &[],
            places: &[],
            recent: &[],
            wide: false,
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
            names: None,
            hidden: &[],
            places: &[],
            recent: &[],
            wide: false,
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
            names: None,
            hidden: &[],
            places: &[],
            recent: &recent,
            wide: false,
        };
        let items = rank("", &src);
        assert_eq!(items[0].group, Group::Recent);
        assert_eq!(items[0].action, Action::Entity("vehicle:zentorno".into()));
        assert!(items.iter().any(|i| i.group == Group::Lists));
    }

    fn place(id: &str, name: &str, category: &str) -> PlaceHit {
        let place = serde_json::from_value(serde_json::json!({
            "id": id, "name": name, "category": category,
            "position": {"x": 0.0, "y": 0.0}, "area": ["Vice Beach"], "tags": [],
            "attributes": {}, "confidence": "confirmed", "sources": []
        }))
        .expect("a place");
        PlaceHit {
            place,
            url: String::new(),
            category_name: "Hyper spawns".into(),
            layer: "vehicles".into(),
            distance: None,
            direction: None,
            score: None,
        }
    }

    fn related(mut e: Entity, rel: &str, target: &str, name: &str) -> Entity {
        e.relations.push(atlas_core::model::Relation {
            rel: rel.into(),
            target: target.into(),
            target_name: name.into(),
            target_url: String::new(),
            status: "confirmed".into(),
            source: None,
            note: None,
        });
        e
    }

    fn src<'a>(offers: &'a [Offer], records: &'a [Entity], places: &'a [PlaceHit]) -> Sources<'a> {
        Sources {
            offers,
            records,
            names: None,
            hidden: &[],
            places,
            recent: &[],
            wide: false,
        }
    }

    fn titles(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.title.as_str()).collect()
    }

    #[test]
    fn a_word_start_ranks_above_a_linking_word() {
        let records = [
            record("collectible:bridges", "Under the Bridges"),
            record("vehicle:thrax", "Truffade Thrax"),
        ];
        let items = rank("th", &src(&[], &records, &[]));
        assert_eq!(titles(&items)[..2], ["Truffade Thrax", "Under the Bridges"]);
    }

    #[test]
    fn a_typo_of_a_name_beats_scattered_letters_in_an_action() {
        let offers = offers(
            &[category("vice-city-club", "Vice City Club de Fútbol", true)],
            &[],
        );
        let records = [record("vehicle:vitello", "Pegassi Vitello")];
        let items = rank("vitelo", &src(&offers, &records, &[]));
        assert_eq!(items[0].action, Action::Entity("vehicle:vitello".into()));
        assert_eq!(items[0].ranges, vec![(8, 15)], "the whole word is marked");
        assert!(
            items.iter().all(|i| i.group != Group::Actions),
            "no scattered action"
        );
    }

    #[test]
    fn a_one_word_typo_finds_the_record() {
        let records = [record("vehicle:zentorno", "Pegassi Zentorno")];
        let items = rank("zentrno", &src(&[], &records, &[]));
        assert_eq!(items[0].action, Action::Entity("vehicle:zentorno".into()));
    }

    #[test]
    fn an_action_never_outranks_a_better_record() {
        let offers = offers_();
        let records = [record("collectible:playing-cards", "Playing Cards")];
        let items = rank("playing", &src(&offers, &records, &[]));
        assert_eq!(items[0].group, Group::Records, "{:?}", titles(&items));
        assert!(
            items
                .iter()
                .any(|i| i.action == Action::Hunt("playing-cards".into()))
        );
        // A hidden word of an action ("cash" for ATMs) sits under a record named so.
        let records = [record("robbery:cash", "Cash Run")];
        let items = rank("cash", &src(&offers, &records, &[]));
        assert_eq!(items[0].group, Group::Records);
    }

    #[test]
    fn hidden_words_give_way_to_a_named_action() {
        let mut pawn = category("pawn-shops", "Pawn shops", false);
        pawn.keywords = vec!["robbery".into()];
        let offers = offers(&[pawn, category("atms", "ATMs", false)], &[]);
        let items = rank("robbery", &src(&offers, &[], &[]));
        assert_eq!(items[0].action, Action::Intent(Intent::Scores));
        assert!(
            !items
                .iter()
                .any(|i| i.action == Action::Nearest("pawn-shops".into()))
        );
        let items = rank("cash", &src(&offers, &[], &[]));
        assert_eq!(
            items[0].action,
            Action::Nearest("atms".into()),
            "alone, they still show"
        );
    }

    #[test]
    fn a_record_and_its_spawns_read_as_one_line() {
        let thrax = related(
            record("vehicle:thrax", "Truffade Thrax"),
            "spawns-at",
            "place:p1",
            "Truffade Thrax",
        );
        let places: Vec<PlaceHit> = (1..=4)
            .map(|i| place(&format!("p{i}"), "Truffade Thrax", "hyper-spawns"))
            .chain([place("p9", "Thrax Lane", "streets")])
            .collect();
        let records = [thrax];
        let items = rank("thrax", &src(&[], &records, &places));
        let thraxes: Vec<&Item> = items
            .iter()
            .filter(|i| i.title == "Truffade Thrax")
            .collect();
        assert_eq!(thraxes.len(), 1, "{:?}", titles(&items));
        assert_eq!(thraxes[0].sub, "Vehicle · 4 spawns");
        assert_eq!(thraxes[0].spot.as_ref().map(|s| s.count), Some(4));
        assert!(
            items.iter().any(|i| i.title == "Thrax Lane"),
            "other places stay"
        );
    }

    #[test]
    fn a_place_line_drops_words_that_repeat_its_name() {
        let mut hit = place("p1", "Van Cargo Robbery", "van-cargo");
        hit.category_name = "Van Cargo Robbery".into();
        let items = rank("robbery", &src(&[], &[], &[hit]));
        assert_eq!(items[0].sub, "Vice Beach");
    }

    #[test]
    fn a_hidden_match_says_why() {
        let delivery = related(
            record("mission:delivery-day", "Delivery Day"),
            "requires-mission",
            "mission:mansion-thrax",
            "Mansion Thrax",
        );
        let errand = related(
            record("mission:errand", "Errand"),
            "involves-vehicle",
            "vehicle:thrax",
            "Truffade Thrax",
        );
        let mut note = record("mission:note", "Note");
        note.summary = "Deliver a Truffade Thrax to Randy.".into();
        let hidden = [delivery, errand, note];
        let s = Sources {
            hidden: &hidden,
            ..src(&[], &[], &[])
        };
        let items = rank("thrax", &s);
        let sub = |id: &str| {
            items
                .iter()
                .find(|i| i.action == Action::Entity(id.into()))
                .map(|i| i.sub.clone())
        };
        assert_eq!(
            sub("mission:delivery-day").as_deref(),
            Some("Mission after Mansion Thrax")
        );
        assert_eq!(
            sub("mission:errand").as_deref(),
            Some("Mission with the Truffade Thrax")
        );
        assert_eq!(
            sub("mission:note").as_deref(),
            Some("Mission mentions Thrax")
        );
    }

    #[test]
    fn nothing_found_offers_the_closest_names_and_the_types() {
        let records = [record("vehicle:zentorno", "Pegassi Zentorno")];
        let items = rank("zentornoo zz", &src(&[], &records, &[]));
        assert!(missed(&items));
        assert_eq!(items[0].group, Group::Closest);
        assert_eq!(items[0].title, "Pegassi Zentorno");
        assert!(items.iter().any(|i| i.group == Group::Types));
        assert!(!missed(&rank("zentorno", &src(&[], &records, &[]))));
    }

    fn loaded() -> Option<State> {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/data/atlas.bin");
        let atlas = atlas_core::Atlas::from_bytes(&std::fs::read(path).ok()?).ok()?;
        let mut s = State::new(
            atlas_theme::Theme::fallback(),
            crate::route::Route::Map { at: None },
        );
        s.land(atlas);
        Some(s)
    }

    fn type_in(s: &mut State, q: &str) {
        s.search = rune::TextEdit::new(q);
        s.typed();
    }

    #[test]
    fn the_sidebar_ranks_merges_and_opens_the_focused_row() {
        let Some(mut s) = loaded() else { return };
        type_in(&mut s, "thrax");
        let items = &s.live.as_ref().unwrap().items;
        assert_eq!(items[0].group, Group::Records, "{:?}", titles(items));
        let thrax = items.iter().filter(|i| i.title == "Truffade Thrax").count();
        assert_eq!(thrax, 1, "the record and its spawns are one line");
        let delivery = items.iter().find(|i| i.title == "Delivery Day");
        assert!(
            delivery.is_none_or(|d| d.sub.contains("after")),
            "{delivery:?}"
        );
        s.results_move(1);
        let second = s.live.as_ref().unwrap().items[1].action.clone();
        s.open_focused();
        match (second, &s.panel) {
            (Action::Entity(id), crate::model::Panel::Entity(e)) => assert_eq!(e.entity.id, id),
            (Action::Place(id), crate::model::Panel::Place(p)) => {
                assert_eq!(p.detail.hit.place.id, id)
            }
            (a, _) => panic!("{a:?} did not open"),
        }
    }

    #[test]
    fn the_sidebar_forgives_a_typo_in_one_word() {
        let Some(mut s) = loaded() else { return };
        // The bundle has no Zentorno; the same mistake on names it has.
        type_in(&mut s, "trufade");
        let items = &s.live.as_ref().unwrap().items;
        assert!(items[0].title.contains("Truffade"), "{:?}", titles(items));
        type_in(&mut s, "vitelo");
        let items = &s.live.as_ref().unwrap().items;
        assert!(items[0].title.contains("Vitello"), "{:?}", titles(items));
    }

    #[test]
    fn the_sidebar_th_puts_names_starting_th_above_under_the_bridges() {
        let Some(mut s) = loaded() else { return };
        type_in(&mut s, "th");
        let items = &s.live.as_ref().unwrap().items;
        assert!(items[0].title.starts_with("Th"), "{:?}", titles(items));
        let bridges = items
            .iter()
            .position(|i| i.sub.contains("Under the Bridges"));
        let last_th = items
            .iter()
            .rposition(|i| i.title.starts_with("Th"))
            .unwrap();
        assert!(bridges.is_none_or(|b| b > last_th), "{:?}", titles(items));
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
