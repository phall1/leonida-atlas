//! Records side by side: every key the type records, one row each, a column per record. Numbers
//! get a bar against the type's whole range and the best one is set strong; a record with no
//! source for a key says Unknown, never zero.

use atlas_core::queries::entities::EntityDetail;
use atlas_core::queries::facets::{FacetKind, fact_of, number_of};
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
const LABEL_W: f32 = 108.0;

/// Keys where less is better (a lower price wins).
const LOWER_WINS: &[&str] = &[
    "price",
    "basePrice",
    "listedStoryPrice",
    "registerCost",
    "year",
];

pub fn compare(s: &State, k: K, c: &Compare) -> El {
    let noun = crate::browse::list_kind(&c.kind).map_or_else(
        || type_name(&c.kind).to_lowercase(),
        |l| l.title.to_lowercase(),
    );
    let head = row()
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
        );
    let mut body = col().w_full().gap(18.0).child(head).child(names(k, c));
    let facets = s.records.get(&c.kind).map(|r| r.facets.clone());
    let Some(facets) = facets else {
        return body;
    };
    let mut numbers = col().w_full();
    let mut words = col().w_full();
    for f in facets.iter() {
        let known: Vec<bool> = c
            .items
            .iter()
            .map(|d| fact_of(&d.entity, &f.key).is_some())
            .collect();
        if !known.iter().any(|k| *k) {
            continue;
        }
        match f.kind {
            FacetKind::Range { max, .. } => {
                numbers = numbers.child(number_row(k, c, &f.key, &f.label, max, f.unit.as_deref()));
            }
            _ => words = words.child(word_row(k, c, &f.key, &f.label)),
        }
    }
    body = body
        .child(
            col()
                .w_full()
                .child(section_head(k, "Numbers", Some("best set strong".into())))
                .child(numbers),
        )
        .child(
            col()
                .w_full()
                .child(section_head(k, "Details", None))
                .child(words),
        )
        .child(places_row(k, c));
    body.child(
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
            ),
    )
}

fn grid_row(k: K, key: String, label: &str) -> El {
    row()
        .key(key)
        .w_full()
        .px(16.0)
        .py(9.0)
        .gap(10.0)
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

fn names(k: K, c: &Compare) -> El {
    let mut r = row()
        .w_full()
        .px(16.0)
        .gap(10.0)
        .items_start()
        .child(el().w(LABEL_W));
    for d in &c.items {
        let id = d.entity.id.clone();
        let id2 = id.clone();
        let sub = match d.entity.kind.as_str() {
            "vehicle" => browse::value_text(&d.entity, "vehicleClass"),
            "weapon" => browse::value_text(&d.entity, "weaponClass"),
            "robbery" => browse::value_text(&d.entity, "targetKind"),
            _ => None,
        }
        .unwrap_or_else(|| type_name(&d.entity.kind).to_owned());
        r = r.child(
            col()
                .key(format!("compare/col/{id}"))
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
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
                        .child(
                            el().key(format!("compare/remove/{id2}"))
                                .size(22.0, 22.0)
                                .center()
                                .radius(11.0)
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
                                .child(glyph(&icons::CLOSE, 12.0, k.ui.muted)),
                        ),
                )
                .child(text(sub).font(k.small()).color(k.ui.muted).truncate()),
        );
    }
    r
}

fn number_row(k: K, c: &Compare, key: &str, label: &str, max: f64, unit: Option<&str>) -> El {
    let values: Vec<Option<(f64, String)>> = c
        .items
        .iter()
        .map(|d| {
            let f = d.entity.fact(key);
            let n = fact_of(&d.entity, key).and_then(|v| number_of(&v))?;
            Some((n, f.map_or_else(String::new, |f| f.status.clone())))
        })
        .collect();
    let lower = LOWER_WINS.contains(&key);
    let best = values
        .iter()
        .flatten()
        .map(|v| v.0)
        .fold(None::<f64>, |b, n| {
            Some(match b {
                None => n,
                Some(b) if lower => b.min(n),
                Some(b) => b.max(n),
            })
        });
    let several = values.iter().flatten().count() > 1;
    let mut r = grid_row(k, format!("compare/n/{key}"), label);
    for v in &values {
        r = r.child(match v {
            Some((n, status)) => {
                let top = several && best == Some(*n);
                let shown = match unit {
                    Some("$") => format::money(*n),
                    _ if n.fract() != 0.0 => format!("{n:.1}"),
                    _ => browse::number_text(key, *n),
                };
                let scale = if max > 0.0 { max } else { 1.0 };
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(5.0)
                    .help(format::status_name(status))
                    .child(
                        row()
                            .gap(6.0)
                            .items_center()
                            .child(
                                text(shown)
                                    .font(
                                        k.style(
                                            1,
                                            if top { Weight::Display } else { Weight::Body },
                                        )
                                        .features("'tnum' 1"),
                                    )
                                    .color(if top { k.ui.text_strong } else { k.ui.text2 }),
                            )
                            .child(status_dot(k, status)),
                    )
                    .child(bar(
                        k,
                        (*n / scale) as f32,
                        if top {
                            k.ui.text_strong
                        } else {
                            k.ui.rule_strong
                        },
                        4.0,
                    ))
            }
            None => unknown_cell(k),
        });
    }
    r
}

fn unknown_cell(k: K) -> El {
    text("Unknown")
        .font(k.small())
        .color(k.ui.faint)
        .grow(1.0)
        .min_w(0.0)
        .help("No source records it yet")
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
            .min_w(0.0),
        );
    }
    r
}

/// A record's detail, for the compare button on its card.
pub fn comparable(d: &EntityDetail) -> bool {
    crate::browse::list_kind(&d.entity.kind).is_some()
}
