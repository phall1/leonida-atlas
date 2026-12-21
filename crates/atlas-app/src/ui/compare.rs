//! Records side by side: every key the type records, one row each, a column per record, grouped
//! as a player weighs them (performance, money, capacity, availability, then the details).
//! Ratings and money get bars (ratings out of 10, money against the largest sum in the row) in
//! the column's tone, the one its pins wear on the map; the best is set strong. A record with no
//! source for a key says Unknown, never zero.

use atlas_core::queries::entities::EntityDetail;
use atlas_core::queries::facets::{Facet, FacetKind, fact_of, number_of};
use atlas_theme::Weight;
use rune::{El, Transition, col, el, row, text};

use super::kit::{self, K, bar, glyph, section_head, status_dot};
use super::panel::share_button;
use crate::browse;
use crate::format::{self, places_of, type_name};
use crate::icons;
use crate::lists::Compare;
use crate::model::State;

/// The label column's width.
const LABEL_W: f32 = 116.0;

/// Keys where less is better (a lower price wins).
const LOWER_WINS: &[&str] = &["price", "basePrice", "listedStoryPrice", "registerCost"];

/// Names the column heads already show.
const SKIPPED: &[&str] = &["displayName", "displayMake"];

/// How a comparison's rows are grouped, in the order they read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Performance,
    Money,
    Capacity,
    Availability,
    Details,
}

impl Group {
    pub const ALL: [Group; 5] = [
        Group::Performance,
        Group::Money,
        Group::Capacity,
        Group::Availability,
        Group::Details,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Group::Performance => "Performance",
            Group::Money => "Money",
            Group::Capacity => "Capacity",
            Group::Availability => "Availability",
            Group::Details => "Details",
        }
    }
}

const CAPACITY: &[&str] = &[
    "seats",
    "cargoCapacity",
    "vehicleCapacity",
    "magazineSize",
    "safes",
    "cashRegisters",
    "cashDrawers",
    "vaults",
    "depositBoxes",
    "crewSize",
];

const AVAILABILITY: &[&str] = &[
    "availableFromChapter",
    "chapter",
    "spawnCount",
    "howToObtain",
    "registrable",
    "registerCost",
    "registrationRequirement",
    "tracker",
    "theftSecurity",
    "storable",
    "prerequisites",
    "unlockRequirement",
    "mapGroups",
    "storyDependent",
];

/// The group a key's row sits in.
pub fn group_of(key: &str, unit: Option<&str>) -> Group {
    if is_rating(key, unit) || key == "topSpeed" {
        return Group::Performance;
    }
    if AVAILABILITY.contains(&key) {
        return Group::Availability;
    }
    if unit == Some("$") || key.starts_with("payout") {
        return Group::Money;
    }
    if CAPACITY.contains(&key) {
        return Group::Capacity;
    }
    Group::Details
}

/// A 0–10 rating.
pub fn is_rating(key: &str, unit: Option<&str>) -> bool {
    unit == Some("/10") || key.ends_with("Rating")
}

/// How a row draws its numbers: a bar against a scale, or the figure alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scale {
    /// Out of 10.
    Rating,
    /// Against the row's largest sum.
    Money(f64),
    None,
}

/// The bar a row of numbers gets: ratings out of 10, money against the largest value shown;
/// counts, years and the rest get none (a bar would read as "more is better").
pub fn scale_of(key: &str, unit: Option<&str>, values: &[f64]) -> Scale {
    if is_rating(key, unit) {
        return Scale::Rating;
    }
    let top = values.iter().copied().fold(0.0, f64::max);
    if unit == Some("$") && top > 0.0 {
        return Scale::Money(top);
    }
    Scale::None
}

/// Whether a row picks a best value: ratings, money and capacities; not years or counts.
fn ranks(key: &str, unit: Option<&str>) -> bool {
    !format::is_plain_number(key)
        && matches!(
            group_of(key, unit),
            Group::Performance | Group::Money | Group::Capacity
        )
}

pub fn compare(s: &State, k: K, c: &Compare) -> El {
    let mut body = col()
        .w_full()
        .gap(18.0)
        .child(head(s, k, c))
        .child(names(k, c));
    let facets = s.records.get(&c.kind).map(|r| r.facets.clone());
    let Some(facets) = facets else {
        return body;
    };
    let mut groups: Vec<(Group, Vec<El>)> = Group::ALL.iter().map(|g| (*g, Vec::new())).collect();
    for f in facets.iter().filter(|f| !SKIPPED.contains(&f.key.as_str())) {
        let known = c.items.iter().any(|d| fact_of(&d.entity, &f.key).is_some());
        if !known {
            continue;
        }
        let group = group_of(&f.key, f.unit.as_deref());
        let el = match f.kind {
            FacetKind::Range { .. } => number_row(k, c, f),
            _ => word_row(k, c, &f.key, &f.label),
        };
        push(&mut groups, group, el);
    }
    push(&mut groups, Group::Availability, places_row(k, c));
    for (g, rows) in groups.into_iter().filter(|(_, r)| !r.is_empty()) {
        let mut section = col().w_full().child(section_head(k, g.title(), None));
        for r in rows {
            section = section.child(r);
        }
        body = body.child(section);
    }
    body.child(unknown_note(k))
}

fn push(groups: &mut [(Group, Vec<El>)], group: Group, el: El) {
    if let Some((_, rows)) = groups.iter_mut().find(|(g, _)| *g == group) {
        rows.push(el);
    }
}

fn head(s: &State, k: K, c: &Compare) -> El {
    let noun = crate::browse::list_kind(&c.kind).map_or_else(
        || type_name(&c.kind).to_lowercase(),
        |l| l.title.to_lowercase(),
    );
    row()
        .w_full()
        .px(16.0)
        .gap(12.0)
        .items_center()
        .child(
            col()
                .grow(1.0)
                .gap(4.0)
                .child(
                    text("Compare")
                        .font(k.title())
                        .color(k.ui.text_strong)
                        .role("heading"),
                )
                .child(
                    text(format!("{} {noun} side by side", c.items.len()))
                        .font(k.label())
                        .color(k.ui.muted),
                ),
        )
        .child(share_button(
            k,
            "compare/share",
            "Comparison".to_owned(),
            s.current_route().to_url(),
        ))
        .child(
            kit::icon_button(k, "compare/close", &icons::CLOSE, "Close the comparison").on_press(
                |s: &mut State| {
                    s.go_back();
                },
            ),
        )
}

fn unknown_note(k: K) -> El {
    row()
        .w_full()
        .px(16.0)
        .gap(8.0)
        .items_center()
        .child(status_dot(k, "unknown"))
        .child(
            text("Unknown means no source records it yet. It is never counted as zero.")
                .font(k.small())
                .color(k.ui.subtle)
                .wrap()
                .grow(1.0),
        )
}

fn grid_row(k: K, key: String, label: &str) -> El {
    row()
        .key(key)
        .w_full()
        .px(16.0)
        .py(9.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.ui.rule_soft)
        .child(
            text(label.to_owned())
                .font(k.label())
                .color(k.ui.muted)
                .w(LABEL_W)
                .wrap(),
        )
}

/// A column's tone: the one its pins wear on the map.
fn column_tone(k: K, i: usize) -> rune::Color {
    k.tone(Compare::tone(i))
}

fn names(k: K, c: &Compare) -> El {
    let mut r = row()
        .w_full()
        .px(16.0)
        .gap(12.0)
        .items_start()
        .child(el().w(LABEL_W));
    for (i, d) in c.items.iter().enumerate() {
        r = r.child(name_cell(k, d, column_tone(k, i)));
    }
    r
}

fn name_cell(k: K, d: &EntityDetail, tone: rune::Color) -> El {
    let id = d.entity.id.clone();
    let id2 = id.clone();
    let sub = match d.entity.kind.as_str() {
        "vehicle" => browse::value_text(&d.entity, "vehicleClass"),
        "weapon" => browse::value_text(&d.entity, "weaponClass"),
        "robbery" => browse::value_text(&d.entity, "targetKind"),
        _ => None,
    }
    .unwrap_or_else(|| type_name(&d.entity.kind).to_owned());
    let remove = el()
        .key(format!("compare/remove/{id2}"))
        .size(28.0, 28.0)
        .center()
        .radius(k.radii().plate)
        .hover_fill(k.ui.rule_soft)
        .role("button")
        .label(format!("Take {} out", d.entity.name))
        .focusable(true)
        .on_press(move |s: &mut State| {
            s.toggle_pick(&id2);
            if s.picked.len() >= 2 {
                s.open_compare_in_place();
            } else {
                s.go_back();
            }
        })
        .child(glyph(&icons::CLOSE, 12.0, k.ui.muted));
    col()
        .key(format!("compare/col/{id}"))
        .grow(1.0)
        .flex_basis(0.0)
        .min_w(0.0)
        .gap(6.0)
        .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
        .child(el().w(24.0).h(2.0).radius(1.0).fill(tone))
        .child(
            row()
                .w_full()
                .gap(4.0)
                .items_start()
                .child(
                    text(d.entity.name.clone())
                        .font(k.display(2))
                        .color(k.ui.text_strong)
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0)
                        .role("link")
                        .focusable(true)
                        .on_press(move |s: &mut State| s.open_entity(&id)),
                )
                .child(remove),
        )
        .child(text(sub).font(k.small()).color(k.ui.muted).truncate())
}

/// The best of a row's values: the highest, or the lowest where less wins; none when they tie.
fn best_of(values: &[f64], lower: bool) -> Option<f64> {
    let best = values
        .iter()
        .copied()
        .reduce(|b, n| if lower { b.min(n) } else { b.max(n) })?;
    values.iter().any(|v| *v != best).then_some(best)
}

fn number_text(key: &str, unit: Option<&str>, n: f64) -> String {
    match unit {
        Some("$") => format::money(n),
        _ if is_rating(key, unit) => format::rating(n),
        _ if n.fract() != 0.0 => format!("{n:.1}"),
        _ => browse::number_text(key, n),
    }
}

fn number_row(k: K, c: &Compare, f: &Facet) -> El {
    let (key, unit) = (f.key.as_str(), f.unit.as_deref());
    let values: Vec<Option<(f64, String)>> = c
        .items
        .iter()
        .map(|d| {
            let n = fact_of(&d.entity, key).and_then(|v| number_of(&v))?;
            let status = d
                .entity
                .fact(key)
                .map_or_else(String::new, |f| f.status.clone());
            Some((n, status))
        })
        .collect();
    let known: Vec<f64> = values.iter().flatten().map(|v| v.0).collect();
    let best = (known.len() > 1 && ranks(key, unit))
        .then(|| best_of(&known, LOWER_WINS.contains(&key)))
        .flatten();
    let scale = scale_of(key, unit, &known);
    let mut r = grid_row(k, format!("compare/n/{key}"), &f.label);
    for (i, v) in values.iter().enumerate() {
        r = r.child(match v {
            Some((n, status)) => number_cell(
                k,
                number_text(key, unit, *n),
                status,
                best == Some(*n),
                share_of(scale, *n),
                column_tone(k, i),
            ),
            None => unknown_cell(k),
        });
    }
    r
}

fn share_of(scale: Scale, n: f64) -> Option<f32> {
    match scale {
        Scale::Rating => Some((n / 10.0) as f32),
        Scale::Money(top) => Some((n / top) as f32),
        Scale::None => None,
    }
}

fn number_cell(
    k: K,
    shown: String,
    status: &str,
    top: bool,
    share: Option<f32>,
    tone: rune::Color,
) -> El {
    let weight = if top { Weight::Display } else { Weight::Body };
    let mut figure = row().gap(6.0).items_center().child(
        text(shown)
            .font(k.style(1, weight).features("'tnum' 1"))
            .color(if top { k.ui.text_strong } else { k.ui.text2 }),
    );
    if status != "confirmed" {
        figure = figure.child(status_dot(k, status));
    }
    let mut cell = col()
        .grow(1.0)
        .flex_basis(0.0)
        .min_w(0.0)
        .gap(6.0)
        .child(figure);
    if let Some(share) = share {
        cell = cell.child(bar(k, share, tone, 3.0));
    }
    cell
}

fn unknown_cell(k: K) -> El {
    text("Unknown")
        .font(k.small())
        .color(k.ui.faint)
        .grow(1.0)
        .flex_basis(0.0)
        .min_w(0.0)
}

fn word_row(k: K, c: &Compare, key: &str, label: &str) -> El {
    let mut r = grid_row(k, format!("compare/w/{key}"), label);
    for d in &c.items {
        r = r.child(match browse::value_text(&d.entity, key) {
            Some(v) => text(v)
                .font(k.label())
                .color(k.ui.text)
                .wrap()
                .grow(1.0)
                .flex_basis(0.0)
                .min_w(0.0),
            None => unknown_cell(k),
        });
    }
    r
}

fn places_row(k: K, c: &Compare) -> El {
    let mut r = grid_row(k, "compare/places".into(), "On the map");
    for d in &c.items {
        let n = places_of(d).len();
        r = r.child(
            text(match n {
                0 => "Not mapped".to_owned(),
                1 => "1 place".to_owned(),
                n => format!("{} places", format::thousands(n as f64)),
            })
            .font(k.label())
            .color(if n == 0 { k.ui.faint } else { k.ui.text })
            .grow(1.0)
            .flex_basis(0.0)
            .min_w(0.0),
        );
    }
    r
}

/// A record's detail, for the compare button on its card.
pub fn comparable(d: &EntityDetail) -> bool {
    crate::browse::list_kind(&d.entity.kind).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_group_as_a_player_weighs_them() {
        assert_eq!(group_of("speedRating", Some("/10")), Group::Performance);
        assert_eq!(group_of("damageRating", None), Group::Performance);
        assert_eq!(group_of("sellValue", Some("$")), Group::Money);
        assert_eq!(group_of("payoutMax", Some("$")), Group::Money);
        assert_eq!(group_of("seats", None), Group::Capacity);
        assert_eq!(group_of("cargoCapacity", None), Group::Capacity);
        assert_eq!(group_of("availableFromChapter", None), Group::Availability);
        assert_eq!(group_of("spawnCount", None), Group::Availability);
        assert_eq!(group_of("registerCost", Some("$")), Group::Availability);
        assert_eq!(group_of("year", None), Group::Details);
        assert_eq!(group_of("swankness", None), Group::Details);
    }

    #[test]
    fn bars_only_for_ratings_and_money() {
        assert_eq!(scale_of("speedRating", Some("/10"), &[8.7]), Scale::Rating);
        assert_eq!(
            scale_of("sellValue", Some("$"), &[23_000.0, 19_000.0]),
            Scale::Money(23_000.0)
        );
        assert_eq!(scale_of("year", None, &[2019.0, 2017.0]), Scale::None);
        assert_eq!(scale_of("seats", None, &[2.0, 4.0]), Scale::None);
        assert_eq!(scale_of("availableFromChapter", None, &[3.0]), Scale::None);
    }

    #[test]
    fn a_best_only_where_more_or_less_is_better() {
        assert!(ranks("speedRating", Some("/10")));
        assert!(ranks("listedStoryPrice", Some("$")));
        assert!(ranks("seats", None));
        assert!(!ranks("year", None));
        assert!(!ranks("spawnCount", None));
        assert_eq!(best_of(&[100.0, 44.0, 60.0], true), Some(44.0));
        assert_eq!(best_of(&[8.7, 8.3], false), Some(8.7));
        assert_eq!(best_of(&[3.0, 3.0, 3.0], false), None);
        assert_eq!(number_text("year", None, 2019.0), "2019");
        assert_eq!(number_text("strengthRating", Some("/10"), 3.0), "3.0");
    }
}
