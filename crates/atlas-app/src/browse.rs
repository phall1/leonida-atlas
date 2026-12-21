//! Browsing a whole type: the lists the panel offers, their filters, sort and text, and how a
//! list's state reads in a URL. Filters work on the same reading of a record as atlas-core's
//! facets (`fact_of`): a record without a sourced value is unknown, never zero. A filter on a
//! key leaves unknown records out and counts them, so the view can say how many it hid and
//! offer them back. Pure, so it is tested.

use std::cmp::Ordering;
use std::collections::HashMap;

use atlas_core::collate::locale_compare;
use atlas_core::model::{Category, Entity, Fact};
use atlas_core::queries::facets::{FacetKind, fact_of, number_of};
use atlas_core::wire::FactValue;

use crate::fuzzy;

/// The pseudo type for the map's categories, browsed like records.
pub const CATEGORY: &str = "category";

/// A quick sort a list offers as a chip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuickSort {
    pub label: &'static str,
    /// `None` sorts by name.
    pub key: Option<&'static str>,
    pub desc: bool,
}

const BY_NAME: QuickSort = QuickSort {
    label: "Name",
    key: None,
    desc: false,
};

const fn by(label: &'static str, key: &'static str, desc: bool) -> QuickSort {
    QuickSort {
        label,
        key: Some(key),
        desc,
    }
}

/// How a row reads its one value at the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Metric {
    None,
    /// A 0–10 rating with a bar.
    Rating(&'static str),
    /// Money, or a money range from a min and a max key.
    Money(&'static str, Option<&'static str>),
    /// A plain number with a word after it ("3 bays").
    Count(&'static str, &'static str),
    /// The story chapter.
    Chapter,
    /// A collectible set's progress.
    Progress,
}

/// A list the panel offers: a type, its words, what its rows show and how it sorts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListKind {
    pub kind: &'static str,
    /// The URL's word (`/?list=vehicles`).
    pub path: &'static str,
    pub title: &'static str,
    /// The quiet line under a row's name: these keys' values, joined.
    pub sub: &'static [&'static str],
    pub metric: Metric,
    /// The sort plates; the first is the list's headline and its default.
    pub sorts: &'static [QuickSort],
    /// Facets offered first, in this order; the rest follow in the catalogue's order.
    pub lead: &'static [&'static str],
    /// The map glyph's layer for the list.
    pub tone: &'static str,
}

pub const LISTS: &[ListKind] = &[
    ListKind {
        kind: "vehicle",
        path: "vehicles",
        title: "Vehicles",
        sub: &["vehicleClass", "make"],
        metric: Metric::Rating("speedRating"),
        sorts: &[
            by("Fastest", "speedRating", true),
            BY_NAME,
            by("Acceleration", "accelerationRating", true),
            by("Most spawns", "spawnCount", true),
            by("Sell value", "sellValue", true),
        ],
        lead: &[
            "vehicleClass",
            "speedRating",
            "registrable",
            "seats",
            "tracker",
        ],
        tone: "slate",
    },
    ListKind {
        kind: "weapon",
        path: "weapons",
        title: "Weapons",
        sub: &["weaponClass", "manufacturer"],
        metric: Metric::Rating("damageRating"),
        sorts: &[
            by("Damage", "damageRating", true),
            BY_NAME,
            by("Accuracy", "accuracyRating", true),
            by("Range", "rangeRating", true),
            by("Price", "price", false),
        ],
        lead: &["weaponClass", "damageRating", "slot", "price", "unique"],
        tone: "clay",
    },
    ListKind {
        kind: "robbery",
        path: "robberies",
        title: "Robberies",
        sub: &["targetKind", "securityLevel"],
        metric: Metric::Money("payoutMin", Some("payoutMax")),
        sorts: &[
            by("Biggest take", "payoutMax", true),
            BY_NAME,
            by("Safes", "safes", true),
            by("Chapter", "availableFromChapter", false),
        ],
        lead: &[
            "targetKind",
            "securityLevel",
            "payoutMax",
            "availableFromChapter",
        ],
        tone: "clay",
    },
    ListKind {
        kind: "mission",
        path: "missions",
        title: "Missions",
        sub: &["giver"],
        metric: Metric::Chapter,
        sorts: &[
            by("Story order", "order", false),
            BY_NAME,
            by("Cash reward", "cashReward", true),
        ],
        lead: &["chapter", "giver", "cashReward"],
        tone: "sage",
    },
    ListKind {
        kind: "property",
        path: "properties",
        title: "Properties",
        sub: &["propertyType"],
        metric: Metric::Money("price", None),
        sorts: &[
            by("Cheapest", "price", false),
            BY_NAME,
            by("Most bays", "vehicleCapacity", true),
        ],
        lead: &["propertyType", "price", "vehicleCapacity"],
        tone: "bone",
    },
    ListKind {
        kind: "business",
        path: "businesses",
        title: "Operations",
        sub: &["kind"],
        metric: Metric::Count("sites", "sites"),
        sorts: &[BY_NAME, by("Most sites", "sites", true)],
        lead: &["kind", "sites"],
        tone: "clay",
    },
    ListKind {
        kind: "character",
        path: "characters",
        title: "Characters",
        sub: &["role", "homeRegion"],
        metric: Metric::None,
        sorts: &[BY_NAME],
        lead: &["role", "homeRegion", "affiliations"],
        tone: "dusk",
    },
    ListKind {
        kind: "collectible",
        path: "collectibles",
        title: "Collectibles",
        sub: &["access"],
        metric: Metric::Progress,
        sorts: &[BY_NAME, by("Biggest sets", "total", true)],
        lead: &["total", "mapped"],
        tone: "brass",
    },
    ListKind {
        kind: "species",
        path: "wildlife",
        title: "Wildlife",
        sub: &["group"],
        metric: Metric::Count("habitats", "places"),
        sorts: &[BY_NAME, by("Most seen", "habitats", true)],
        lead: &["group", "habitats"],
        tone: "sage",
    },
    ListKind {
        kind: "reward",
        path: "rewards",
        title: "Valuables",
        sub: &["kind"],
        metric: Metric::Count("foundIn", "places"),
        sorts: &[BY_NAME, by("Most places", "foundIn", true)],
        lead: &["kind", "foundIn"],
        tone: "brass",
    },
    ListKind {
        kind: CATEGORY,
        path: "categories",
        title: "Map categories",
        sub: &["layer"],
        metric: Metric::Count("count", "places"),
        sorts: &[BY_NAME, by("Most places", "count", true)],
        lead: &["layer", "collectible", "count"],
        tone: "bone",
    },
];

pub fn list_kind(kind: &str) -> Option<&'static ListKind> {
    LISTS.iter().find(|l| l.kind == kind)
}

pub fn list_by_path(path: &str) -> Option<&'static ListKind> {
    LISTS.iter().find(|l| l.path == path || l.kind == path)
}

/// What a filter asks of a key.
#[derive(Clone, Debug, PartialEq)]
pub enum Cond {
    /// A number within the bounds (either may be open).
    Range { min: Option<f64>, max: Option<f64> },
    /// Yes or no.
    Is(bool),
    /// Any of these values (case ignored; a list matches when any item does).
    AnyOf(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub key: String,
    pub cond: Cond,
}

/// How a list is sorted: by a key (unknown values always last), or by name when `key` is `None`
/// (by match when there is text).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Sort {
    pub key: Option<String>,
    pub desc: bool,
}

/// A list's whole state: the type, the text, the filters and the sort.
#[derive(Clone, Debug, PartialEq)]
pub struct ListQuery {
    pub kind: String,
    pub q: String,
    pub filters: Vec<Filter>,
    pub sort: Sort,
    /// Keep records a filter's key is unknown for.
    pub unknown: bool,
}

impl ListQuery {
    /// A list as it opens: no text, no filters, its first quick sort (its headline: Fastest,
    /// Biggest take), unknown values last.
    pub fn new(kind: &str) -> ListQuery {
        let sort = list_kind(kind)
            .and_then(|l| l.sorts.first())
            .map_or_else(Sort::default, |s| Sort {
                key: s.key.map(str::to_owned),
                desc: s.desc,
            });
        ListQuery {
            kind: kind.to_owned(),
            q: String::new(),
            filters: Vec::new(),
            sort,
            unknown: false,
        }
    }

    pub fn filter(&self, key: &str) -> Option<&Cond> {
        self.filters.iter().find(|f| f.key == key).map(|f| &f.cond)
    }

    /// Sets a key's filter, or clears it with `None`.
    pub fn set(&mut self, key: &str, cond: Option<Cond>) {
        let cond = cond.filter(|c| match c {
            Cond::Range { min, max } => min.is_some() || max.is_some(),
            Cond::AnyOf(v) => !v.is_empty(),
            Cond::Is(_) => true,
        });
        match (self.filters.iter().position(|f| f.key == key), cond) {
            (Some(i), Some(cond)) => self.filters[i].cond = cond,
            (Some(i), None) => {
                self.filters.remove(i);
            }
            (None, Some(cond)) => self.filters.push(Filter {
                key: key.to_owned(),
                cond,
            }),
            (None, None) => {}
        }
    }

    /// Adds or removes one value of a choice filter.
    pub fn toggle_value(&mut self, key: &str, value: &str) {
        let mut values = match self.filter(key) {
            Some(Cond::AnyOf(v)) => v.clone(),
            _ => Vec::new(),
        };
        if let Some(i) = values.iter().position(|v| v.eq_ignore_ascii_case(value)) {
            values.remove(i);
        } else {
            values.push(value.to_owned());
        }
        self.set(key, Some(Cond::AnyOf(values)));
    }

    pub fn is_default(&self) -> bool {
        *self == ListQuery::new(&self.kind)
    }
}

/// What a filter says of one record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Pass,
    Fail,
    /// The record has no sourced value for the key.
    Unknown,
}

fn verdict(e: &Entity, f: &Filter) -> Verdict {
    let Some(v) = fact_of(e, &f.key) else {
        return Verdict::Unknown;
    };
    let pass = match &f.cond {
        Cond::Range { min, max } => number_of(&v).is_some_and(|n| {
            min.is_none_or(|m| n >= m - 1e-9) && max.is_none_or(|m| n <= m + 1e-9)
        }),
        Cond::Is(want) => matches!(*v, FactValue::Bool(b) if b == *want),
        Cond::AnyOf(values) => {
            let has = |s: &str| values.iter().any(|w| w.eq_ignore_ascii_case(s));
            match &*v {
                FactValue::List(items) => items.iter().any(|i| has(i)),
                FactValue::Str(s) => has(s),
                other => has(&other.js_string()),
            }
        }
    };
    if pass { Verdict::Pass } else { Verdict::Fail }
}

/// One record a list shows: its position in the list's records, and where its name matched.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub i: u32,
    pub score: i32,
    pub ranges: Vec<(usize, usize)>,
}

/// A list's answer.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Outcome {
    pub rows: Vec<Row>,
    /// Records the text and the filters would keep but a filter's key is unknown for (left out
    /// unless `ListQuery::unknown`).
    pub unknown: usize,
    /// Shown rows with no value for the sort key (sorted last).
    pub unsorted: usize,
}

/// Every record that passes `filters`, except the filter on `skip`: (pass, unknown only).
fn passes(e: &Entity, q: &ListQuery, skip: Option<&str>) -> (bool, bool) {
    let mut unknown = false;
    for f in q.filters.iter().filter(|f| Some(f.key.as_str()) != skip) {
        match verdict(e, f) {
            Verdict::Fail => return (false, false),
            Verdict::Unknown => unknown = true,
            Verdict::Pass => {}
        }
    }
    (true, unknown)
}

/// Each record's name and other name (`displayName`), folded once, so a list answers every
/// keystroke without folding its names again. Built with a list's records.
#[derive(Clone, Debug, Default)]
pub struct Names {
    name: Vec<fuzzy::Name>,
    alias: Vec<Option<fuzzy::Name>>,
}

impl Names {
    pub fn of(items: &[Entity]) -> Names {
        Names {
            name: items.iter().map(|e| fuzzy::Name::new(&e.name)).collect(),
            alias: items
                .iter()
                .map(|e| fact_of(e, "displayName").map(|v| fuzzy::Name::new(&v.js_string())))
                .collect(),
        }
    }
}

/// The list's text, ready to match each record: its words folded once, and the records' names
/// (folded here when the caller has none).
struct Text<'a> {
    typed: Option<fuzzy::Typed>,
    names: std::borrow::Cow<'a, Names>,
}

impl<'a> Text<'a> {
    fn new(items: &[Entity], names: Option<&'a Names>, q: &str) -> Text<'a> {
        if q.trim().is_empty() {
            return Text {
                typed: None,
                names: std::borrow::Cow::Owned(Names::default()),
            };
        }
        let names = match names {
            Some(n) if n.name.len() == items.len() => std::borrow::Cow::Borrowed(n),
            _ => std::borrow::Cow::Owned(Names::of(items)),
        };
        Text {
            typed: Some(fuzzy::Typed::new(q)),
            names,
        }
    }

    /// The text's match on record `i`: its name, else (for words) its other names.
    fn matches(&self, i: usize) -> Option<fuzzy::Match> {
        let Some(typed) = &self.typed else {
            return Some(fuzzy::Match {
                score: 0,
                ranges: Vec::new(),
            });
        };
        fuzzy::find_in(typed, &self.names.name[i]).or_else(|| {
            let alias = self.names.alias[i].as_ref()?;
            fuzzy::find_in(typed, alias).map(|m| fuzzy::Match {
                score: m.score - 30,
                ranges: Vec::new(),
            })
        })
    }
}

/// Runs a list's text, filters and sort over its records (in name order).
pub fn run(items: &[Entity], q: &ListQuery) -> Outcome {
    run_in(items, None, q)
}

/// [`run`] with the records' names folded beforehand ([`Names::of`] the same records).
pub fn run_in(items: &[Entity], names: Option<&Names>, q: &ListQuery) -> Outcome {
    let text = Text::new(items, names, &q.q);
    let mut out = Outcome::default();
    for (i, e) in items.iter().enumerate() {
        let Some(m) = text.matches(i) else {
            continue;
        };
        let (pass, unknown) = passes(e, q, None);
        if !pass {
            continue;
        }
        if unknown {
            out.unknown += 1;
            if !q.unknown {
                continue;
            }
        }
        out.rows.push(Row {
            i: i as u32,
            score: m.score,
            ranges: m.ranges,
        });
    }
    sort(items, q, &mut out);
    out
}

/// A sort key's value read once per row: its number, else its text.
struct SortValue {
    num: Option<f64>,
    text: String,
}

fn compare_values(a: &SortValue, b: &SortValue) -> Ordering {
    match (a.num, b.num) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        _ => locale_compare(&a.text, &b.text),
    }
}

fn sort(items: &[Entity], q: &ListQuery, out: &mut Outcome) {
    let Some(key) = q.sort.key.as_deref() else {
        if !q.q.trim().is_empty() {
            // Stable: equal scores keep name order.
            out.rows.sort_by_key(|r| std::cmp::Reverse(r.score));
        }
        return;
    };
    let mut keyed: Vec<(Option<SortValue>, Row)> = std::mem::take(&mut out.rows)
        .into_iter()
        .map(|r| {
            let v = fact_of(&items[r.i as usize], key).map(|v| SortValue {
                num: number_of(&v),
                text: v.js_string(),
            });
            (v, r)
        })
        .collect();
    out.unsorted = keyed.iter().filter(|(v, _)| v.is_none()).count();
    keyed.sort_by(|(a, _), (b, _)| match (a, b) {
        (Some(x), Some(y)) => {
            let o = compare_values(x, y);
            if q.sort.desc { o.reverse() } else { o }
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    });
    out.rows = keyed.into_iter().map(|(_, r)| r).collect();
}

/// How many records each value of a choice key would keep, with every other filter applied
/// (and the text): the counts beside a facet's values.
pub fn choice_counts(items: &[Entity], q: &ListQuery, key: &str) -> HashMap<String, usize> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let text = Text::new(items, None, &q.q);
    for (i, e) in items.iter().enumerate() {
        if text.matches(i).is_none() {
            continue;
        }
        let (pass, unknown) = passes(e, q, Some(key));
        if !pass || (unknown && !q.unknown) {
            continue;
        }
        let Some(v) = fact_of(e, key) else { continue };
        let mut add = |s: &str| *counts.entry(s.to_lowercase()).or_default() += 1;
        match &*v {
            FactValue::List(items) => items.iter().for_each(|i| add(i)),
            FactValue::Str(s) => add(s),
            other => add(&other.js_string()),
        }
    }
    counts
}

/// A range key's known values, with every other filter applied, in `bins` equal bins between
/// `min` and `max`: the histogram over a range facet.
pub fn histogram(
    items: &[Entity],
    q: &ListQuery,
    key: &str,
    (min, max): (f64, f64),
    bins: usize,
) -> Vec<usize> {
    let mut out = vec![0; bins.max(1)];
    let text = Text::new(items, None, &q.q);
    for (i, e) in items.iter().enumerate() {
        if text.matches(i).is_none() {
            continue;
        }
        let (pass, unknown) = passes(e, q, Some(key));
        if !pass || (unknown && !q.unknown) {
            continue;
        }
        let Some(n) = fact_of(e, key).and_then(|v| number_of(&v)) else {
            continue;
        };
        let bins = out.len();
        out[bin_of(n, (min, max), bins)] += 1;
    }
    out
}

/// Bins in a range facet's histogram.
pub const HIST_BINS: usize = 24;

/// What the filters panel shows beside every facet, for one query: each choice's count and each
/// range's histogram, with every other filter (and the text) applied. Worked out in one pass
/// over the records when the query changes, not per facet on every frame the panel draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FacetStats {
    counts: HashMap<String, HashMap<String, usize>>,
    bins: HashMap<String, Vec<usize>>,
}

impl FacetStats {
    /// The stats of `records`' facets under `q`: the same numbers [`choice_counts`] and
    /// [`histogram`] give for each facet.
    pub fn of(records: &crate::lists::Records, q: &ListQuery) -> FacetStats {
        let facets = &records.facets;
        let mut out = FacetStats::default();
        // Which filter (if any) each facet skips, and where its numbers go.
        let skip: Vec<Option<usize>> = facets
            .iter()
            .map(|f| q.filters.iter().position(|x| x.key == f.key))
            .collect();
        let range_of = |kind: &FacetKind| match kind {
            FacetKind::Range { min, max, .. } if !is_steps(kind) => Some((*min, *max)),
            _ => None,
        };
        for f in facets.iter() {
            if range_of(&f.kind).is_some() {
                out.bins.insert(f.key.clone(), vec![0; HIST_BINS]);
            } else {
                out.counts.insert(f.key.clone(), HashMap::new());
            }
        }
        let mut verdicts = Vec::with_capacity(q.filters.len());
        let text = Text::new(&records.items, Some(&records.names), &q.q);
        for (i, e) in records.items.iter().enumerate() {
            if text.matches(i).is_none() {
                continue;
            }
            verdicts.clear();
            verdicts.extend(q.filters.iter().map(|f| verdict(e, f)));
            let fails = verdicts.iter().filter(|v| **v == Verdict::Fail).count();
            let unknowns = verdicts.iter().filter(|v| **v == Verdict::Unknown).count();
            for (f, skip) in facets.iter().zip(&skip) {
                let own = skip.map(|j| verdicts[j]);
                let fails = fails - usize::from(own == Some(Verdict::Fail));
                let unknown = unknowns - usize::from(own == Some(Verdict::Unknown)) > 0;
                if fails > 0 || (unknown && !q.unknown) {
                    continue;
                }
                let Some(v) = fact_of(e, &f.key) else {
                    continue;
                };
                if let Some((min, max)) = range_of(&f.kind) {
                    let Some(n) = number_of(&v) else { continue };
                    let bins = out.bins.get_mut(&f.key).expect("made above");
                    let bin = bin_of(n, (min, max), bins.len());
                    bins[bin] += 1;
                    continue;
                }
                let counts = out.counts.get_mut(&f.key).expect("made above");
                let mut add = |s: &str| *counts.entry(s.to_lowercase()).or_default() += 1;
                match &*v {
                    FactValue::List(items) => items.iter().for_each(|i| add(i)),
                    FactValue::Str(s) => add(s),
                    other => add(&other.js_string()),
                }
            }
        }
        out
    }

    /// A choice, toggle or steps facet's counts by lowercased value.
    pub fn counts(&self, key: &str) -> Option<&HashMap<String, usize>> {
        self.counts.get(key)
    }

    /// A range facet's histogram ([`HIST_BINS`] bins over the facet's range).
    pub fn bins(&self, key: &str) -> Option<&[usize]> {
        self.bins.get(key).map(Vec::as_slice)
    }
}

/// The bin `n` falls in, of `bins` equal bins from `min` to `max`.
fn bin_of(n: f64, (min, max): (f64, f64), bins: usize) -> usize {
    let span = (max - min).max(1e-9);
    let bin = (((n - min) / span) * bins as f64).floor() as usize;
    bin.min(bins - 1)
}

/// A record's value for a key as a row shows it.
pub fn value_text(e: &Entity, key: &str) -> Option<String> {
    let v = fact_of(e, key)?;
    Some(match &*v {
        FactValue::Bool(b) => (if *b { "Yes" } else { "No" }).to_owned(),
        FactValue::List(l) => l.join(", "),
        FactValue::Str(s) => capitalise(s),
        FactValue::Num(n) => number_text(key, *n),
        FactValue::Null => return None,
    })
}

/// Keys whose numbers are labels, not quantities: no thousands separator ("2019", not "2,019").
pub const PLAIN_NUMBERS: &[&str] = &["year", "order", "number", "chapter", "code"];

/// A number as a row or a comparison shows it.
pub fn number_text(key: &str, n: f64) -> String {
    if PLAIN_NUMBERS.contains(&key) {
        format!("{n}")
    } else {
        crate::format::thousands(n)
    }
}

/// First letter up ("low" → "Low"), as the data keeps some values lower case.
pub fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// A short description of a filter for its chip ("Speed rating 7–9.2", "Class: Super, Sports").
pub fn describe(label: &str, cond: &Cond) -> String {
    let n = |v: f64| crate::format::thousands((v * 10.0).round() / 10.0);
    match cond {
        Cond::Range {
            min: Some(a),
            max: Some(b),
        } => format!("{label} {}–{}", n(*a), n(*b)),
        Cond::Range { min: Some(a), .. } => format!("{label} ≥ {}", n(*a)),
        Cond::Range { max: Some(b), .. } => format!("{label} ≤ {}", n(*b)),
        Cond::Range { .. } => label.to_owned(),
        Cond::Is(true) => label.to_owned(),
        Cond::Is(false) => format!("Not {}", label.to_lowercase()),
        Cond::AnyOf(v) => format!(
            "{label}: {}",
            v.iter()
                .map(|s| capitalise(s))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Whether a range facet is a few whole steps (chapters 1–5), shown as step chips.
pub fn is_steps(kind: &FacetKind) -> bool {
    matches!(kind, FacetKind::Range { min, max, whole: true } if max - min <= 9.0)
}

// ------------------------------------------------------------ the map's categories as records

fn fact(key: &str, label: &str, value: FactValue) -> Fact {
    Fact {
        key: key.into(),
        label: label.into(),
        value,
        unit: None,
        status: "confirmed".into(),
        source: Some("atlas".into()),
        note: None,
        corroborated_by: None,
        alternatives: None,
    }
}

/// The map's categories as records of the pseudo type [`CATEGORY`], so they browse like the
/// rest: their layer (by name), whether they are collectible, and how many places they have.
pub fn category_records(
    categories: &[Category],
    layer_name: impl Fn(&str) -> String,
) -> Vec<Entity> {
    let mut out: Vec<Entity> = categories
        .iter()
        .map(|c| Entity {
            id: format!("category:{}", c.id),
            kind: CATEGORY.into(),
            name: c.name.clone(),
            url: "/?list=categories".to_owned(),
            summary: c.description.clone(),
            facts: vec![
                fact("layer", "Layer", FactValue::Str(layer_name(&c.layer))),
                fact("collectible", "Collectible", FactValue::Bool(c.collectible)),
                fact("count", "Places", FactValue::Num(c.count.get())),
            ],
            relations: Vec::new(),
            verification: "confirmed".into(),
            sources: Vec::new(),
            game_version: String::new(),
            updated_at: String::new(),
            position: None,
            area: None,
            chapter: None,
        })
        .collect();
    out.sort_by(|a, b| locale_compare(&a.name, &b.name));
    out
}

/// The facets of the pseudo category type, from its records.
pub fn category_facets(items: &[Entity]) -> Vec<atlas_core::queries::facets::Facet> {
    use atlas_core::queries::facets::{Facet, FacetValue};
    let mut layers: Vec<FacetValue> = Vec::new();
    let (mut yes, mut no, mut max) = (0, 0, 0.0f64);
    for e in items {
        if let Some(FactValue::Str(l)) = e.fact("layer").map(|f| &f.value) {
            match layers.iter_mut().find(|v| &v.value == l) {
                Some(v) => v.count += 1,
                None => layers.push(FacetValue {
                    value: l.clone(),
                    count: 1,
                }),
            }
        }
        match e.fact("collectible").map(|f| &f.value) {
            Some(FactValue::Bool(true)) => yes += 1,
            _ => no += 1,
        }
        max = max.max(
            e.fact("count")
                .and_then(|f| f.value.as_num())
                .unwrap_or(0.0),
        );
    }
    layers.sort_by_key(|l| std::cmp::Reverse(l.count));
    let n = items.len() as u64;
    vec![
        Facet {
            key: "layer".into(),
            label: "Layer".into(),
            unit: None,
            kind: FacetKind::Choice { values: layers },
            known: n,
            unknown: 0,
        },
        Facet {
            key: "collectible".into(),
            label: "Collectible".into(),
            unit: None,
            kind: FacetKind::Toggle { yes, no },
            known: n,
            unknown: 0,
        },
        Facet {
            key: "count".into(),
            label: "Places".into(),
            unit: None,
            kind: FacetKind::Range {
                min: 0.0,
                max,
                whole: true,
            },
            known: n,
            unknown: 0,
        },
    ]
}

/// A list's facets with its lead keys first.
pub fn order_facets(
    kind: &ListKind,
    mut facets: Vec<atlas_core::queries::facets::Facet>,
) -> Vec<atlas_core::queries::facets::Facet> {
    let rank = |key: &str| {
        kind.lead
            .iter()
            .position(|k| *k == key)
            .unwrap_or(kind.lead.len())
    };
    facets.sort_by_key(|f| rank(&f.key));
    facets
}

// ------------------------------------------------------------ in a URL

/// Characters a filter's own text escapes, so `;`, `|`, `:` and `~` stay separators.
fn escape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for c in v.chars() {
        match c {
            '%' | ';' | '|' | ':' | '~' => out.push_str(&format!("%{:02X}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn unescape(v: &str) -> String {
    atlas_core::catalogue::decode_component(v)
}

fn num_text(n: f64) -> String {
    let r = (n * 1000.0).round() / 1000.0;
    if r.fract() == 0.0 {
        format!("{r:.0}")
    } else {
        format!("{r}")
    }
}

/// Filters as one parameter: `key:min~max`, `key:yes|no`, `key:a|b`, joined by `;`.
pub fn encode_filters(filters: &[Filter]) -> String {
    filters
        .iter()
        .map(|f| {
            let v = match &f.cond {
                Cond::Range { min, max } => format!(
                    "{}~{}",
                    min.map(num_text).unwrap_or_default(),
                    max.map(num_text).unwrap_or_default()
                ),
                Cond::Is(b) => (if *b { "yes" } else { "no" }).to_owned(),
                Cond::AnyOf(v) => v.iter().map(|s| escape(s)).collect::<Vec<_>>().join("|"),
            };
            format!("{}:{v}", escape(&f.key))
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// Reads [`encode_filters`]; anything unreadable is dropped.
pub fn decode_filters(raw: &str) -> Vec<Filter> {
    raw.split(';')
        .filter_map(|part| {
            let (key, v) = part.split_once(':')?;
            let key = unescape(key);
            if key.is_empty() {
                return None;
            }
            let cond = if let Some((lo, hi)) = v.split_once('~') {
                let read = |s: &str| (!s.is_empty()).then(|| s.parse::<f64>().ok()).flatten();
                let (min, max) = (read(lo), read(hi));
                if min.is_none() && max.is_none() {
                    return None;
                }
                Cond::Range { min, max }
            } else if v == "yes" || v == "no" {
                Cond::Is(v == "yes")
            } else {
                let values: Vec<String> = v
                    .split('|')
                    .map(unescape)
                    .filter(|s| !s.is_empty())
                    .collect();
                if values.is_empty() {
                    return None;
                }
                Cond::AnyOf(values)
            };
            Some(Filter { key, cond })
        })
        .collect()
}

/// The sort as a parameter: `key` ascending, `-key` descending, `name` by name.
pub fn encode_sort(sort: &Sort) -> String {
    match &sort.key {
        None => "name".into(),
        Some(k) if sort.desc => format!("-{}", escape(k)),
        Some(k) => escape(k),
    }
}

pub fn decode_sort(raw: &str) -> Sort {
    let raw = raw.trim();
    if raw.is_empty() || raw == "name" {
        return Sort::default();
    }
    match raw.strip_prefix('-') {
        Some(k) => Sort {
            key: Some(unescape(k)),
            desc: true,
        },
        None => Sort {
            key: Some(unescape(raw)),
            desc: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_core::wire::Num;

    fn f(key: &str, value: FactValue) -> Fact {
        Fact {
            status: if value.is_null() {
                "unknown".into()
            } else {
                "confirmed".into()
            },
            ..fact(key, key, value)
        }
    }

    fn car(name: &str, class: &str, speed: Option<f64>, registrable: Option<bool>) -> Entity {
        Entity {
            id: format!("vehicle:{}", name.to_lowercase()),
            kind: "vehicle".into(),
            name: name.into(),
            url: String::new(),
            summary: String::new(),
            facts: vec![
                f("vehicleClass", FactValue::Str(class.into())),
                f("speedRating", speed.map_or(FactValue::Null, FactValue::Num)),
                f(
                    "registrable",
                    registrable.map_or(FactValue::Null, FactValue::Bool),
                ),
            ],
            relations: Vec::new(),
            verification: "confirmed".into(),
            sources: Vec::new(),
            game_version: String::new(),
            updated_at: String::new(),
            position: None,
            area: None,
            chapter: None,
        }
    }

    fn garage() -> Vec<Entity> {
        vec![
            car("Banshee", "Sports", Some(8.1), Some(true)),
            car("Faggio", "Motorcycle", Some(3.0), None),
            car("Thrax", "Super", Some(9.2), Some(false)),
            car("Tractor", "Utility", None, Some(true)),
            car("Zentorno", "Super", None, None),
        ]
    }

    fn names(items: &[Entity], out: &Outcome) -> Vec<String> {
        out.rows
            .iter()
            .map(|r| items[r.i as usize].name.clone())
            .collect()
    }

    fn query() -> ListQuery {
        ListQuery {
            sort: Sort::default(),
            ..ListQuery::new("vehicle")
        }
    }

    #[test]
    fn a_range_keeps_known_values_and_counts_the_unknown_apart() {
        let items = garage();
        let mut q = query();
        q.set(
            "speedRating",
            Some(Cond::Range {
                min: Some(5.0),
                max: None,
            }),
        );
        let out = run(&items, &q);
        assert_eq!(names(&items, &out), ["Banshee", "Thrax"]);
        assert_eq!(out.unknown, 2, "Tractor and Zentorno have no rating");
        q.unknown = true;
        let out = run(&items, &q);
        assert_eq!(
            names(&items, &out),
            ["Banshee", "Thrax", "Tractor", "Zentorno"]
        );
    }

    #[test]
    fn choices_toggles_and_text_combine() {
        let items = garage();
        let mut q = query();
        q.toggle_value("vehicleClass", "super");
        q.toggle_value("vehicleClass", "Sports");
        assert_eq!(
            names(&items, &run(&items, &q)),
            ["Banshee", "Thrax", "Zentorno"]
        );
        q.set("registrable", Some(Cond::Is(true)));
        let out = run(&items, &q);
        assert_eq!(names(&items, &out), ["Banshee"]);
        assert_eq!(out.unknown, 1, "Zentorno: registrable unknown");
        q.set("registrable", None);
        q.q = "zentrno".into();
        assert_eq!(names(&items, &run(&items, &q)), ["Zentorno"], "a typo");
        q.toggle_value("vehicleClass", "super");
        q.toggle_value("vehicleClass", "sports");
        assert!(
            q.filters.is_empty(),
            "removing every value drops the filter"
        );
    }

    #[test]
    fn sorting_puts_unknown_last_never_as_zero() {
        let items = garage();
        let mut q = query();
        q.sort = Sort {
            key: Some("speedRating".into()),
            desc: false,
        };
        let out = run(&items, &q);
        assert_eq!(
            names(&items, &out),
            ["Faggio", "Banshee", "Thrax", "Tractor", "Zentorno"]
        );
        assert_eq!(out.unsorted, 2);
        q.sort.desc = true;
        assert_eq!(
            names(&items, &run(&items, &q))[..3],
            ["Thrax", "Banshee", "Faggio"]
        );
    }

    #[test]
    fn a_list_opens_on_its_headline_sort_with_unknown_last() {
        let items = garage();
        let q = ListQuery::new("vehicle");
        assert_eq!(q.sort.key.as_deref(), Some("speedRating"));
        assert!(q.sort.desc, "Fastest first");
        assert_eq!(
            names(&items, &run(&items, &q)),
            ["Thrax", "Banshee", "Faggio", "Tractor", "Zentorno"]
        );
        let take = ListQuery::new("robbery").sort;
        assert_eq!((take.key.as_deref(), take.desc), (Some("payoutMax"), true));
        for list in LISTS {
            assert_eq!(
                ListQuery::new(list.kind).sort.key.as_deref(),
                list.sorts[0].key,
                "{} opens on its first sort plate",
                list.path
            );
        }
    }

    #[test]
    fn text_ranks_by_match_when_sorted_by_name() {
        let items = garage();
        let mut q = query();
        q.q = "t".into();
        let out = run(&items, &q);
        assert_eq!(names(&items, &out)[..2], ["Thrax", "Tractor"]);
        assert!(out.rows[0].ranges == vec![(0, 1)]);
    }

    #[test]
    fn facet_counts_apply_every_other_filter() {
        let items = garage();
        let mut q = query();
        q.toggle_value("vehicleClass", "Super");
        q.set(
            "speedRating",
            Some(Cond::Range {
                min: Some(5.0),
                max: None,
            }),
        );
        let counts = choice_counts(&items, &q, "vehicleClass");
        assert_eq!(counts.get("super"), Some(&1));
        assert_eq!(counts.get("sports"), Some(&1));
        assert_eq!(counts.get("utility"), None, "Tractor's rating is unknown");
        let bins = histogram(&items, &q, "speedRating", (0.0, 10.0), 5);
        assert_eq!(bins, vec![0, 0, 0, 0, 1], "only Thrax is super");
    }

    #[test]
    fn filters_and_sort_round_trip_through_text() {
        let filters = vec![
            Filter {
                key: "speedRating".into(),
                cond: Cond::Range {
                    min: Some(7.5),
                    max: None,
                },
            },
            Filter {
                key: "vehicleClass".into(),
                cond: Cond::AnyOf(vec!["Super".into(), "Odd; value|x:y~z".into()]),
            },
            Filter {
                key: "registrable".into(),
                cond: Cond::Is(false),
            },
        ];
        let text = encode_filters(&filters);
        assert_eq!(
            text,
            "speedRating:7.5~;vehicleClass:Super|Odd%3B value%7Cx%3Ay%7Ez;registrable:no"
        );
        assert_eq!(decode_filters(&text), filters);
        assert!(decode_filters("x:~;:a;bad").is_empty());
        for sort in [
            Sort::default(),
            Sort {
                key: Some("payoutMax".into()),
                desc: true,
            },
            Sort {
                key: Some("price".into()),
                desc: false,
            },
        ] {
            assert_eq!(decode_sort(&encode_sort(&sort)), sort);
        }
    }

    #[test]
    fn categories_browse_as_records() {
        let cat = |id: &str, collectible: bool, count: f64| Category {
            id: id.into(),
            layer: "collectibles".into(),
            name: id.into(),
            description: String::new(),
            icon: String::new(),
            color: String::new(),
            tone: "brass".into(),
            collectible,
            total: None,
            count: Num(count),
            keywords: Vec::new(),
        };
        let items = category_records(&[cat("b", true, 3.0), cat("a", false, 9.0)], |_| {
            "Collectibles".into()
        });
        assert_eq!(items[0].name, "a");
        let facets = category_facets(&items);
        assert_eq!(facets.len(), 3);
        let mut q = ListQuery::new(CATEGORY);
        q.set("collectible", Some(Cond::Is(true)));
        assert_eq!(names(&items, &run(&items, &q)), ["b"]);
    }
}
