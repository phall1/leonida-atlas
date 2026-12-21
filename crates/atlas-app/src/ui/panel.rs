//! What the panel shows: suggestions, results, place and entity cards, rankings, the planner and
//! the hunt. Each takes the state and returns elements; handlers call `State` methods.

use atlas_core::model::Point;
use atlas_core::queries::PlaceHit;
use atlas_theme::{Theme, Weight};
use rune::{El, col, el, row, text};

use super::kit::{
    self, K, button, glyph, icon_button, press_row, progress, section_head, status_dot, tag,
    trailing, two_lines,
};
use crate::format::{
    self, chapter_of, fact_lines, linked, places_of, ratings, type_name, unknown_labels,
};
use crate::icons::{self, glyph_for, layer_glyph};
use crate::model::{FLAMINGOS, Live, Panel, PlaceSheet, Ranking, SETS_SHOWN, State, distance_from};
use crate::route::Intent;

pub fn body(s: &State) -> El {
    let k = K::of(s);
    match &s.panel {
        Panel::Home => home(s, k),
        Panel::Results => s
            .live
            .as_ref()
            .map_or_else(|| home(s, k), |live| results(s, k, live)),
        Panel::Place(p) => place_card(s, k, p),
        Panel::Entity(e) => entity_card(s, k, e),
        Panel::Ranking(r) => ranking(s, k, r),
        Panel::Plan(p) => planner(s, k, p),
        Panel::Hunt => hunt(s, k),
        Panel::List(_) => el(),
        Panel::Compare(c) => super::compare::compare(s, k, c),
    }
}

fn place_xy(h: &PlaceHit) -> Point {
    Point {
        x: h.place.position.x.get(),
        y: h.place.position.y.get(),
    }
}

// ---------------------------------------------------------------- home

fn home(s: &State, k: K) -> El {
    col()
        .w_full()
        .gap(24.0)
        .child(suggestions(s, k))
        .child(browse(s, k))
        .child(collectibles(s, k))
        .child(layers(s, k))
        .child(themes(s, k))
}

fn intent_label(s: &State, intent: Intent) -> String {
    if intent != Intent::Flamingos {
        return intent.title().to_owned();
    }
    let total = s
        .category(FLAMINGOS)
        .map_or(125.0, |c| c.total.unwrap_or(c.count).get());
    format!("Flamingos ({}/{total})", s.found_in(FLAMINGOS))
}

fn intent_tone(intent: Intent) -> &'static str {
    match intent {
        Intent::Cars => "slate",
        Intent::Scores => "clay",
        Intent::Flamingos => "brass",
        Intent::Plan => "sage",
    }
}

fn intent_row(s: &State, k: K, intent: Intent) -> El {
    let label = intent_label(s, intent);
    let glyph_icon = match intent {
        Intent::Cars => &icons::CAR,
        Intent::Scores => &icons::DOLLAR,
        Intent::Flamingos => &icons::STAR,
        Intent::Plan => &icons::FLAG,
    };
    press_row(k, format!("intent/{}", intent.id()), label.clone())
        .on_press(move |s: &mut State| s.pick_intent(intent))
        .child(glyph(glyph_icon, 20.0, k.tone(intent_tone(intent))))
        .child(
            text(label)
                .font(k.body())
                .color(k.ui.text)
                .grow(1.0)
                .truncate(),
        )
        .child(glyph(&icons::CHEVRON, 14.0, k.ui.faint))
}

fn suggestions(s: &State, k: K) -> El {
    let mut c = col().w_full().gap(2.0).px(4.0);
    for q in &s.recent {
        let q2 = q.clone();
        c = c.child(
            press_row(k, format!("recent/{q}"), format!("Search again: {q}"))
                .on_press(move |s: &mut State| s.pick_recent(&q2))
                .child(glyph(&icons::CLOCK, 18.0, k.ui.subtle))
                .child(
                    text(q.clone())
                        .font(k.body())
                        .color(k.ui.text2)
                        .grow(1.0)
                        .truncate(),
                ),
        );
    }
    for intent in Intent::ALL {
        c = c.child(intent_row(s, k, intent));
    }
    col()
        .w_full()
        .child(section_head(k, "Ask the atlas", None))
        .child(c)
}

/// Every list, with how many records it holds.
fn browse(s: &State, k: K) -> El {
    let Some(atlas) = &s.atlas else {
        return el();
    };
    let mut list = col().w_full().px(4.0).gap(0.0);
    for l in crate::browse::LISTS {
        let n = if l.kind == crate::browse::CATEGORY {
            s.categories().len()
        } else {
            atlas.entities_of(Some(l.kind)).len()
        };
        if n == 0 {
            continue;
        }
        let kind = l.kind;
        let icon = match kind {
            "vehicle" => &icons::CAR,
            "weapon" => &icons::CROSSHAIR,
            "robbery" => &icons::SAFE,
            "mission" => &icons::FLAG,
            "property" => &icons::HOUSE,
            "business" => &icons::SKULL,
            "character" => &icons::PIN,
            "collectible" | "reward" => &icons::STAR,
            "species" => &icons::PAW,
            _ => &icons::LAYERS,
        };
        list = list.child(
            press_row(k, format!("browse/{kind}"), format!("{}, {n}", l.title))
                .min_h(42.0)
                .on_press(move |s: &mut State| s.open_list_kind(kind))
                .child(glyph(icon, 18.0, k.tone(l.tone)))
                .child(
                    text(l.title)
                        .font(k.body())
                        .color(k.ui.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(trailing(k, format::thousands(n as f64)))
                .child(glyph(&icons::CHEVRON, 14.0, k.ui.faint)),
        );
    }
    col()
        .w_full()
        .child(section_head(k, "Browse", Some("⌘K finds anything".into())))
        .child(list)
}

fn collectibles(s: &State, k: K) -> El {
    let mut sets: Vec<(&atlas_core::model::Category, usize)> = s
        .categories()
        .iter()
        .filter(|c| c.collectible && c.layer == "collectibles")
        .map(|c| (c, s.found_in(&c.id)))
        .collect();
    if sets.is_empty() {
        return el();
    }
    let total = |c: &atlas_core::model::Category| c.total.unwrap_or(c.count).get() as usize;
    sets.sort_by(|a, b| (b.1 > 0).cmp(&(a.1 > 0)).then(total(b.0).cmp(&total(a.0))));
    let shown = if s.all_sets {
        sets.len()
    } else {
        SETS_SHOWN.min(sets.len())
    };
    let color = k.tone(s.layer("collectibles").map_or("bone", |l| l.tone.as_str()));
    let mut list = col().w_full().px(4.0).gap(2.0);
    for (c, found) in &sets[..shown] {
        let (id, name, total) = (c.id.clone(), c.name.clone(), total(c));
        list = list.child(
            press_row(
                k,
                format!("set/{id}"),
                format!("Hunt {name}: {found} of {total} found"),
            )
            .on_press(move |s: &mut State| s.start_hunt(&id))
            .child(
                col()
                    .grow(1.0)
                    .gap(7.0)
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .child(
                                text(name)
                                    .font(k.body())
                                    .color(k.ui.text)
                                    .grow(1.0)
                                    .truncate(),
                            )
                            .child(trailing(k, format!("{found}/{total}"))),
                    )
                    .child(progress(k, *found, total, color)),
            ),
        );
    }
    let more = (sets.len() > SETS_SHOWN).then(|| {
        let label = if s.all_sets {
            "Fewer".to_owned()
        } else {
            format!("All {}", sets.len())
        };
        text_link(k, "sets/more", &label, |s: &mut State| {
            s.all_sets = !s.all_sets
        })
    });
    let (all_found, all_total) = s.completion();
    let aside = (all_total > 0).then(|| {
        format!(
            "{} of {} · {}%",
            format::thousands(all_found as f64),
            format::thousands(all_total as f64),
            (all_found * 100 / all_total.max(1))
        )
    });
    let mut head = row()
        .w_full()
        .items_center()
        .child(section_head(k, "Collectibles", aside).grow(1.0));
    if let Some(m) = more {
        head = head.child(m.mr(16.0));
    }
    col().w_full().child(head).child(list)
}

fn text_link(k: K, key: &str, label: &str, on: fn(&mut State)) -> El {
    el().key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .px(4.0)
        .py(2.0)
        .on_press(on)
        .child(
            text(label.to_owned())
                .font(k.style(0, Weight::Emphasis))
                .color(k.ui.signal_text_soft),
        )
}

fn layers(s: &State, k: K) -> El {
    let any_on = s.layers().iter().any(|l| !s.hidden.contains(&l.id));
    let toggle_all = if any_on { "Hide all" } else { "Show all" };
    let mut list = col().w_full().px(4.0).gap(0.0);
    for layer in s.layers() {
        let on = !s.hidden.contains(&layer.id);
        let count: f64 = s
            .categories()
            .iter()
            .filter(|c| c.layer == layer.id)
            .map(|c| c.count.get())
            .sum();
        let id = layer.id.clone();
        let tone = k.tone(&layer.tone);
        list = list.child(
            press_row(k, format!("layer/{id}"), layer.name.clone())
                .min_h(40.0)
                .role("switch")
                .checked(on)
                .help(layer.description.clone())
                .on_press(move |s: &mut State| s.toggle_layer(&id))
                .child(glyph(
                    layer_glyph(&layer.id),
                    18.0,
                    if on { tone } else { k.ui.faint },
                ))
                .child(
                    text(layer.name.clone())
                        .font(k.body())
                        .color(if on { k.ui.text } else { k.ui.subtle })
                        .grow(1.0)
                        .truncate(),
                )
                .child(trailing(k, format::thousands(count)))
                .child(switch(k, on, tone)),
        );
    }
    let on_all = !any_on;
    let head = row()
        .w_full()
        .items_center()
        .child(section_head(k, "On the map", None).grow(1.0))
        .child(
            el().key("layers/all")
                .role("button")
                .label(toggle_all)
                .focusable(true)
                .px(4.0)
                .py(2.0)
                .mr(16.0)
                .on_press(move |s: &mut State| s.set_all_layers(on_all))
                .child(
                    text(toggle_all)
                        .font(k.style(0, Weight::Emphasis))
                        .color(k.ui.signal_text_soft),
                ),
        );
    col().w_full().child(head).child(list)
}

fn switch(k: K, on: bool, tone: rune::Color) -> El {
    let spring = kit::spring(k.t);
    el().size(30.0, 18.0)
        .radius(9.0)
        .fill(if on { tone } else { k.ui.track })
        .motion(spring)
        .a11y_hidden()
        .child(
            el().size(14.0, 14.0)
                .radius(7.0)
                .fill(if on { k.ui.on_found } else { k.ui.control })
                .absolute(if on { 14.0 } else { 2.0 }, 2.0)
                .motion(spring),
        )
}

fn themes(s: &State, k: K) -> El {
    let mut seg = row()
        .w_full()
        .padding(3.0)
        .gap(2.0)
        .radius(k.radii().plate + 4.0)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .role("radiogroup")
        .label("Theme");
    for t in Theme::all() {
        let on = t.id() == s.theme.id();
        let id = t.id().to_owned();
        seg = seg.child(
            el().key(format!("theme/{id}"))
                .grow(1.0)
                .h(32.0)
                .center()
                .radius(k.radii().plate + 2.0)
                .fill(if on {
                    k.ui.raised_hover
                } else {
                    k.ui.raised.alpha(0.0)
                })
                .role("radio")
                .checked(on)
                .label(t.name().to_owned())
                .focusable(true)
                .on_press(move |s: &mut State| s.pick_theme(&id))
                .child(
                    text(t.name().to_owned())
                        .font(k.style(1, if on { Weight::Emphasis } else { Weight::Body }))
                        .color(if on { k.ui.text_strong } else { k.ui.muted }),
                ),
        );
    }
    col()
        .w_full()
        .child(section_head(k, "Theme", None))
        .child(el().w_full().px(16.0).child(seg))
}

// ---------------------------------------------------------------- results

fn hit_row(s: &State, k: K, hit: &PlaceHit, more: usize) -> El {
    let p = &hit.place;
    let id = p.id.clone();
    let sub = [
        Some(hit.category_name.clone()),
        if more > 0 {
            Some(format!("{} places", more + 1))
        } else {
            p.area.first().cloned()
        },
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ");
    let distance = distance_from(s.me, place_xy(hit));
    let tone = s.layer(&hit.layer).map_or("bone", |l| l.tone.as_str());
    let mut r = press_row(k, format!("hit/{id}"), format!("{}, {sub}", p.name))
        .on_press(move |s: &mut State| s.open_place(&id))
        .child(glyph(
            glyph_for(&p.category, &hit.layer),
            20.0,
            k.tone(tone),
        ))
        .child(two_lines(k, &p.name, Some(sub)));
    if let Some(d) = distance {
        r = r.child(trailing(k, format::distance(d)));
    }
    if s.is_found(&p.id) {
        r = r.child(glyph(&icons::CHECK, 16.0, k.ui.found));
    }
    r
}

/// Places that share a name and category (one car's spawn points) read as one row.
fn grouped(s: &State, k: K, hits: &[PlaceHit], limit: usize) -> El {
    let mut groups: Vec<(&PlaceHit, usize)> = Vec::new();
    for h in hits {
        let key = (h.place.category.as_str(), h.place.name.to_lowercase());
        match groups
            .iter_mut()
            .find(|(g, _)| (g.place.category.as_str(), g.place.name.to_lowercase()) == key)
        {
            Some(g) => g.1 += 1,
            None => groups.push((h, 0)),
        }
    }
    let mut c = col().w_full().px(4.0);
    for (h, more) in groups.into_iter().take(limit) {
        c = c.child(hit_row(s, k, h, more));
    }
    c
}

fn thing_row(k: K, id: &str, name: &str, kind: &str, chapter: Option<u32>) -> El {
    let id2 = id.to_owned();
    let mut r = press_row(
        k,
        format!("thing/{id}"),
        format!("{}: {name}", type_name(kind)),
    )
    .on_press(move |s: &mut State| s.open_entity(&id2))
    .child(tag(k, type_name(kind)))
    .child(
        text(name.to_owned())
            .font(k.body())
            .color(k.ui.text)
            .grow(1.0)
            .truncate(),
    );
    if let Some(c) = chapter {
        r = r.child(trailing(k, format!("Ch {c}")));
    }
    r
}

fn results(s: &State, k: K, live: &Live) -> El {
    let mut c = col().w_full().gap(20.0);
    if let Some(intent) = live.intent {
        c = c.child(col().w_full().px(4.0).child(intent_row(s, k, intent)));
    }
    for option in &live.suggest.options {
        let aside = (option.title != option.category.name).then(|| option.title.clone());
        c = c.child(
            col()
                .w_full()
                .child(section_head(k, &option.category.name, aside))
                .child(grouped(s, k, &option.places, 3)),
        );
    }
    let suggested: Vec<String> = live
        .suggest
        .vehicles
        .iter()
        .map(|v| format!("vehicle:{}", v.vehicle.id))
        .collect();
    let things: Vec<_> = live
        .things
        .items
        .iter()
        .filter(|e| e.kind != "region" && !suggested.contains(&e.id))
        .collect();
    if !things.is_empty() {
        let mut list = col().w_full().px(4.0);
        for e in things {
            list = list.child(thing_row(k, &e.id, &e.name, &e.kind, chapter_of(e).0));
        }
        c = c.child(
            col()
                .w_full()
                .child(section_head(k, "In the game", None))
                .child(list),
        );
    }
    if !live.suggest.vehicles.is_empty() {
        let mut list = col().w_full().px(4.0);
        for v in &live.suggest.vehicles {
            let id = format!("vehicle:{}", v.vehicle.id);
            list = list.child(thing_row(k, &id, &v.vehicle.name, "vehicle", None));
        }
        c = c.child(
            col()
                .w_full()
                .child(section_head(k, "Vehicles", None))
                .child(list),
        );
    }
    if !live.search.hits.is_empty() {
        let title = if live.near_me { "Closest" } else { "Places" };
        let aside = (live.search.total > live.search.hits.len() as u64)
            .then(|| format!("{} found", format::thousands(live.search.total as f64)));
        c = c.child(
            col()
                .w_full()
                .child(section_head(k, title, aside))
                .child(grouped(s, k, &live.search.hits, 30)),
        );
    }
    let nothing = live.search.hits.is_empty()
        && live.suggest.options.is_empty()
        && live.things.items.is_empty();
    if nothing {
        c = c.child(
            text(format!("Nothing for “{}”.", live.query.trim()))
                .font(k.body())
                .color(k.ui.muted)
                .px(16.0)
                .py(24.0),
        );
    }
    c
}

// ---------------------------------------------------------------- cards

fn card_head(k: K, key: &str, title: &str, sub: String, lead: Option<El>) -> El {
    let mut r = row().w_full().px(16.0).gap(12.0).items_start();
    if let Some(lead) = lead {
        r = r.child(lead);
    }
    let title_col = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(4.0)
        .child(
            text(title.to_owned())
                .font(k.title())
                .color(k.ui.text_strong)
                .wrap()
                .role("heading"),
        )
        .child(text(sub).font(k.label()).color(k.ui.muted).wrap());
    r.child(title_col).child(
        icon_button(
            k,
            &format!("{key}/close"),
            &icons::CLOSE,
            &format!("Close {title}"),
        )
        .on_press(|s: &mut State| {
            s.close_card();
        }),
    )
}

fn big_glyph(k: K, category: &str, layer: &str, tone: rune::Color) -> El {
    el().size(44.0, 44.0)
        .center()
        .radius(k.radii().panel)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .child(glyph(glyph_for(category, layer), 24.0, tone))
}

fn facts(k: K, lines: Vec<format::FactLine>) -> El {
    if lines.is_empty() {
        return el();
    }
    let mut grid = col().w_full().px(16.0).gap(0.0);
    for f in lines.into_iter().take(16) {
        // How it is known, quietly under the label: the status, then the source.
        let provenance = match &f.source {
            Some(src) => format!("{} · {src}", short_status(&f.status)),
            None => short_status(&f.status).to_owned(),
        };
        grid = grid.child(
            row()
                .key(format!("fact/{}", f.key))
                .w_full()
                .py(8.0)
                .gap(12.0)
                .items_start()
                .border_sides([0.0, 0.0, 1.0, 0.0], k.ui.rule_soft)
                .help(format!(
                    "{}. Source: {}",
                    format::status_name(&f.status),
                    f.source.clone().unwrap_or_else(|| "not recorded".into())
                ))
                .child(
                    col()
                        .w_frac(0.44)
                        .gap(2.0)
                        .child(
                            row()
                                .gap(7.0)
                                .items_center()
                                .child(status_dot(k, &f.status))
                                .child(text(f.label).font(k.label()).color(k.ui.muted).truncate()),
                        )
                        .child(
                            text(provenance)
                                .font(k.tiny())
                                .color(k.ui.faint)
                                .truncate()
                                .pl(14.0),
                        ),
                )
                .child(
                    text(f.value)
                        .font(k.label())
                        .color(k.ui.text)
                        .wrap()
                        .grow(1.0)
                        .align(rune::Align::End),
                ),
        );
    }
    grid
}

/// The status in one word for the line under a fact's label.
fn short_status(status: &str) -> &'static str {
    match status {
        "confirmed" => "Confirmed",
        "community-reported" => "Community",
        "estimated" => "Estimated",
        "speculative" => "Unconfirmed",
        _ => "Unknown",
    }
}

/// The type's facts nobody has a source for: listed as unknown, never filled.
fn unknowns(k: K, labels: Vec<String>) -> El {
    if labels.is_empty() {
        return el();
    }
    row()
        .w_full()
        .px(16.0)
        .gap(8.0)
        .items_start()
        .child(status_dot(k, "unknown").mt(5.0))
        .child(
            text(format!("Unknown: {}", labels.join(", ")))
                .font(k.small())
                .color(k.ui.subtle)
                .wrap()
                .grow(1.0),
        )
}

fn chapter_pill(k: K, chapter: Option<u32>, status: &str) -> El {
    let Some(c) = chapter else { return el() };
    row()
        .gap(6.0)
        .px(10.0)
        .py(4.0)
        .items_center()
        .radius(k.radii().panel)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .help(format::status_name(status))
        .child(
            text(format!("Chapter {c}"))
                .font(k.style(0, Weight::Emphasis))
                .color(k.ui.text2),
        )
        .child(status_dot(k, status))
}

fn place_card(s: &State, k: K, sheet: &PlaceSheet) -> El {
    let d = &sheet.detail;
    let p = &d.hit.place;
    let tone = k.tone(s.layer(&d.hit.layer).map_or("bone", |l| l.tone.as_str()));
    let away =
        distance_from(s.me, place_xy(&d.hit)).map(|m| format!("{} away", format::distance(m)));
    let sub = [Some(d.category.name.clone()), p.area.first().cloned(), away]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ");
    let mut c = col().w_full().gap(16.0).child(card_head(
        k,
        "place",
        &p.name,
        sub,
        Some(big_glyph(k, &p.category, &d.hit.layer, tone)),
    ));
    c = c.child(place_actions(s, k, sheet));
    let chapter = sheet
        .entities
        .iter()
        .map(|e| chapter_of(&e.entity))
        .find(|c| c.0.is_some());
    if let Some((chapter, status)) = chapter {
        c = c.child(row().px(16.0).child(chapter_pill(k, chapter, &status)));
    }
    if let Some(hint) = &p.hint {
        c = c.child(
            el().mx(16.0)
                .padding(12.0)
                .radius(k.radii().plate + 4.0)
                .fill(k.ui.signal_wash)
                .border(1.0, k.ui.rule)
                .child(
                    text(hint.clone())
                        .font(k.label())
                        .color(k.ui.callout)
                        .wrap(),
                ),
        );
    }
    let lines: Vec<format::FactLine> = sheet
        .entities
        .iter()
        .flat_map(|e| fact_lines(&e.entity))
        .collect();
    c = c.child(facts(k, lines));
    if let Some(desc) = &p.description {
        c = c.child(
            text(desc.clone())
                .font(k.body())
                .color(k.ui.text2)
                .wrap()
                .px(16.0),
        );
    }
    if sheet.entities.is_empty() && !p.attributes.0.is_empty() {
        let lines = p
            .attributes
            .0
            .iter()
            .filter(|(key, _)| key != "speciesId")
            .map(|(key, v)| format::FactLine {
                key: key.clone(),
                label: key.clone(),
                value: v.js_string(),
                status: p.confidence.clone(),
                source: None,
            })
            .collect();
        c = c.child(facts(k, lines));
    }
    if let Some(v) = &d.vehicle {
        let id = format!("vehicle:{}", v.id);
        c = c.child(
            col()
                .w_full()
                .px(4.0)
                .child(thing_row(k, &id, &v.name, "vehicle", None)),
        );
    }
    let mut skip = vec![];
    if let Some(v) = &d.vehicle {
        skip.push(format!("vehicle:{}", v.id));
    }
    c = c.child(linked_chips(
        k,
        sheet
            .entities
            .iter()
            .filter(|e| e.entity.kind != "collectible")
            .flat_map(|e| linked(e))
            .filter(|l| !skip.contains(&l.id))
            .map(|l| (l.id.clone(), l.name.clone(), l.kind.clone()))
            .collect(),
    ));
    if !d.nearby.is_empty() {
        let mut list = col().w_full().px(4.0);
        for h in d.nearby.iter().take(8) {
            list = list.child(hit_row(s, k, h, 0));
        }
        c = c.child(
            col()
                .w_full()
                .child(section_head(k, "Nearby", None))
                .child(list),
        );
    }
    let sources: Vec<&str> = d.sources.iter().map(|s| s.name.as_str()).collect();
    let z = p
        .position
        .z
        .map(|z| format!(", {:.0}", z.get()))
        .unwrap_or_default();
    let foot = format!(
        "{:.0}, {:.0}{z} · {}",
        p.position.x.get(),
        p.position.y.get(),
        sources.join(", ")
    );
    c.child(footer(k, foot, crate::route::local_path(&d.hit.url)))
}

fn place_actions(s: &State, k: K, sheet: &PlaceSheet) -> El {
    let d = &sheet.detail;
    let p = &d.hit.place;
    let to = place_xy(&d.hit);
    let route_label = sheet.preview.as_ref().map_or_else(
        || "Route".to_owned(),
        |r| format!("Route · {}", format::duration(r.seconds as f64)),
    );
    let mut r = row().w_full().px(16.0).gap(8.0).child(
        button(k, "place/route", &route_label, true)
            .grow(1.0)
            .on_press(move |s: &mut State| s.route_to(to)),
    );
    if d.category.collectible {
        let found = s.is_found(&p.id);
        let (id, cat) = (p.id.clone(), p.category.clone());
        r = r.child(
            button(
                k,
                "place/found",
                if found { "Found" } else { "Mark found" },
                false,
            )
            .checked(found)
            .on_press(move |s: &mut State| s.toggle_found(&id, &cat)),
        );
        if s.hunt.as_deref() != Some(&p.category) {
            let cat = p.category.clone();
            r = r.child(
                button(k, "place/hunt", "Hunt", false)
                    .on_press(move |s: &mut State| s.start_hunt(&cat)),
            );
        }
    }
    let (title, path) = (
        p.name.clone(),
        crate::route::Route::Place { id: p.id.clone() }.to_url(),
    );
    r.child(share_button(k, "place/share", title, path))
}

pub fn share_button(k: K, key: &str, title: String, path: String) -> El {
    icon_button(k, key, &icons::SHARE, &format!("Share {title}"))
        .size(44.0, 44.0)
        .radius(k.radii().plate + 4.0)
        .on_press(move |s: &mut State| s.share(&title, &path))
}

fn linked_chips(k: K, links: Vec<(String, String, String)>) -> El {
    if links.is_empty() {
        return el();
    }
    let mut wrap = row().w_full().px(16.0).gap(8.0).flex_wrap();
    let mut seen = std::collections::HashSet::new();
    for (id, name, kind) in links
        .into_iter()
        .filter(|l| seen.insert(l.0.clone()))
        .take(12)
    {
        let id2 = id.clone();
        wrap = wrap.child(
            row()
                .key(format!("link/{id}"))
                .gap(8.0)
                .px(10.0)
                .py(6.0)
                .items_center()
                .radius(k.radii().panel)
                .fill(k.ui.raised)
                .hover_fill(k.ui.raised_hover)
                .border(1.0, k.ui.rule)
                .role("link")
                .label(format!("{}: {name}", type_name(&kind)))
                .focusable(true)
                .on_press(move |s: &mut State| s.open_entity(&id2))
                .child(
                    text(type_name(&kind).to_uppercase())
                        .font(k.tiny())
                        .color(k.ui.subtle),
                )
                .child(text(name).font(k.label()).color(k.ui.text)),
        );
    }
    wrap
}

fn footer(k: K, line: String, page: String) -> El {
    row()
        .w_full()
        .px(16.0)
        .pt(4.0)
        .gap(6.0)
        .child(
            text(line)
                .font(k.small())
                .color(k.ui.subtle)
                .wrap()
                .grow(1.0),
        )
        .child(
            text("Page")
                .font(k.small())
                .color(k.ui.text3)
                .href(page)
                .role("link"),
        )
}

fn entity_card(s: &State, k: K, d: &atlas_core::queries::entities::EntityDetail) -> El {
    let e = &d.entity;
    let is_vehicle = e.kind == "vehicle";
    let kind = match e.kind.as_str() {
        "vehicle" => format::vehicle_row(e).kind,
        "robbery" => format::score_row(e).kind,
        _ => None,
    };
    let sub = [
        Some(kind.unwrap_or_else(|| type_name(&e.kind).to_owned())),
        e.area.as_ref().and_then(|a| a.first().cloned()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ");
    let mut c = col()
        .w_full()
        .gap(16.0)
        .child(card_head(k, "entity", &e.name, sub, None));
    let places = places_of(d);
    c = c.child(entity_actions(s, k, d, &places));
    let (chapter, status) = chapter_of(e);
    if chapter.is_some() {
        c = c.child(row().px(16.0).child(chapter_pill(k, chapter, &status)));
    }
    c = c.child(rating_bars(k, e));
    if !e.summary.is_empty() {
        c = c.child(
            text(e.summary.clone())
                .font(k.body())
                .color(k.ui.text2)
                .wrap()
                .px(16.0),
        );
    }
    let lines = fact_lines(e)
        .into_iter()
        .filter(|f| {
            !format::rating_keys(&e.kind)
                .iter()
                .any(|(key, _)| *key == f.key)
        })
        .collect();
    c = c
        .child(facts(k, lines))
        .child(unknowns(k, unknown_labels(d)));
    c = c.child(linked_chips(
        k,
        linked(d)
            .into_iter()
            .map(|l| (l.id.clone(), l.name.clone(), l.kind.clone()))
            .collect(),
    ));
    if !places.is_empty() {
        let mut list = col().w_full().px(4.0);
        for p in places.iter().take(8) {
            let id = p.id.clone();
            let name = if p.name == e.name {
                p.area.clone().unwrap_or_else(|| p.name.clone())
            } else {
                p.name.clone()
            };
            let mut r = press_row(k, format!("spawn/{id}"), name.clone())
                .on_press(move |s: &mut State| s.open_place(&id))
                .child(el().size(8.0, 8.0).radius(4.0).fill(k.ui.signal))
                .child(
                    text(name)
                        .font(k.body())
                        .color(k.ui.text)
                        .grow(1.0)
                        .truncate(),
                );
            if let Some(m) = distance_from(s.me, Point { x: p.x, y: p.y }) {
                r = r.child(trailing(k, format::distance(m)));
            }
            list = list.child(r);
        }
        let aside = (places.len() > 8).then(|| format!("{}", places.len()));
        c = c.child(
            col()
                .w_full()
                .child(section_head(
                    k,
                    if is_vehicle { "Spawns" } else { "On the map" },
                    aside,
                ))
                .child(list),
        );
    }
    c = c.child(similar(s, k, e));
    let cites: Vec<&str> = d.citations.iter().map(|c| c.name.as_str()).collect();
    c.child(footer(
        k,
        cites.join(", "),
        crate::route::local_path(&e.url),
    ))
}

fn entity_actions(
    s: &State,
    k: K,
    d: &atlas_core::queries::entities::EntityDetail,
    places: &[format::EntityPlace],
) -> El {
    let e = &d.entity;
    let mut r = row().w_full().px(16.0).gap(8.0);
    if let [p] = places {
        let to = Point { x: p.x, y: p.y };
        r = r.child(
            button(k, "entity/route", "Route", true)
                .grow(1.0)
                .on_press(move |s: &mut State| s.route_to(to)),
        );
    } else if places.len() > 1 {
        let label = if e.kind == "vehicle" {
            format!("See {} spawns", places.len())
        } else {
            format!("See {} on the map", places.len())
        };
        r = r.child(
            button(k, "entity/see", &label, true)
                .grow(1.0)
                .on_press(|s: &mut State| {
                    s.sheet = crate::sheet::Snap::Peek;
                    s.fit_markers();
                }),
        );
    }
    if let Some(set) = e.id.strip_prefix("collectible:")
        && s.category(set).is_some()
    {
        let set = set.to_owned();
        r = r.child(
            button(k, "entity/hunt", "Hunt", false)
                .on_press(move |s: &mut State| s.start_hunt(&set)),
        );
    }
    if super::compare::comparable(d) {
        let picked = s.is_picked(&e.id);
        let id = e.id.clone();
        r = r.child(
            button(
                k,
                "entity/compare",
                if picked { "Comparing" } else { "Compare" },
                false,
            )
            .checked(picked)
            .help("Add it to a side-by-side comparison")
            .on_press(move |s: &mut State| s.toggle_pick(&id)),
        );
    }
    r.child(share_button(
        k,
        "entity/share",
        e.name.clone(),
        crate::route::local_path(&e.url),
    ))
}

/// Records like this one: the same class, the closest on its headline rating.
fn similar(s: &State, k: K, e: &atlas_core::model::Entity) -> El {
    let (class_key, rating_key) = match e.kind.as_str() {
        "vehicle" => ("vehicleClass", "speedRating"),
        "weapon" => ("weaponClass", "damageRating"),
        "robbery" => ("targetKind", "payoutMax"),
        _ => return el(),
    };
    let Some(atlas) = &s.atlas else { return el() };
    use atlas_core::queries::facets::{fact_of, number_of};
    let class = crate::browse::value_text(e, class_key);
    let Some(class) = class else { return el() };
    let mine = fact_of(e, rating_key).and_then(|v| number_of(&v));
    let mut peers: Vec<(&atlas_core::model::Entity, Option<f64>)> = atlas
        .entities_of(Some(&e.kind))
        .into_iter()
        .filter(|o| o.id != e.id && o.name != e.name)
        .filter(|o| crate::browse::value_text(o, class_key).as_deref() == Some(class.as_str()))
        .map(|o| (o, fact_of(o, rating_key).and_then(|v| number_of(&v))))
        .collect();
    peers.sort_by(|a, b| match (a.1, b.1, mine) {
        (Some(x), Some(y), Some(m)) => (x - m).abs().total_cmp(&(y - m).abs()),
        (Some(x), Some(y), None) => y.total_cmp(&x),
        (Some(_), None, _) => std::cmp::Ordering::Less,
        (None, Some(_), _) => std::cmp::Ordering::Greater,
        _ => std::cmp::Ordering::Equal,
    });
    if peers.is_empty() {
        return el();
    }
    let mut list = col().w_full().px(4.0);
    for (o, n) in peers.into_iter().take(5) {
        let id = o.id.clone();
        let mut r = press_row(k, format!("similar/{id}"), o.name.clone())
            .on_press(move |s: &mut State| s.open_entity(&id))
            .child(
                text(o.name.clone())
                    .font(k.body())
                    .color(k.ui.text)
                    .grow(1.0)
                    .truncate(),
            );
        r = r.child(match n {
            Some(n) if rating_key == "payoutMax" => trailing(k, format::money(n)),
            Some(n) => trailing(k, format!("{n:.1}")),
            None => text("Unknown").font(k.small()).color(k.ui.faint),
        });
        list = list.child(r);
    }
    col()
        .w_full()
        .child(section_head(k, "Similar", Some(class)))
        .child(list)
}

fn rating_bars(k: K, e: &atlas_core::model::Entity) -> El {
    let list = ratings(e);
    if list.is_empty() {
        return el();
    }
    let mut c = col().w_full().px(16.0).gap(8.0);
    for r in list {
        c = c.child(
            row()
                .w_full()
                .gap(10.0)
                .items_center()
                .help(format::status_name(&r.status))
                .child(
                    row()
                        .w(118.0)
                        .gap(7.0)
                        .items_center()
                        .child(status_dot(k, &r.status))
                        .child(text(r.label).font(k.label()).color(k.ui.muted)),
                )
                .child(
                    el().grow(1.0).h(6.0).radius(3.0).fill(k.ui.track).child(
                        el().w_frac((r.value / 10.0).min(1.0) as f32)
                            .h_full()
                            .radius(3.0)
                            .fill(k.ui.signal),
                    ),
                )
                .child(
                    text(format!("{:.1}", r.value))
                        .font(k.label().features("'tnum' 1"))
                        .color(k.ui.text)
                        .w(30.0)
                        .align(rune::Align::End),
                ),
        );
    }
    c
}

// ---------------------------------------------------------------- answers

fn answer_head(k: K, intent: Intent, aside: &str, share: String) -> El {
    row()
        .w_full()
        .px(16.0)
        .gap(12.0)
        .items_center()
        .child(
            el().w(3.0)
                .h(40.0)
                .radius(1.5)
                .fill(k.tone(intent_tone(intent))),
        )
        .child(
            col()
                .grow(1.0)
                .gap(4.0)
                .child(
                    text(intent.title())
                        .font(k.title())
                        .color(k.ui.text_strong)
                        .role("heading"),
                )
                .child(
                    text(aside.to_owned())
                        .font(k.label())
                        .color(k.ui.muted)
                        .wrap(),
                ),
        )
        .child(share_button(
            k,
            "answer/share",
            intent.title().to_owned(),
            share,
        ))
}

fn ranking(s: &State, k: K, r: &Ranking) -> El {
    let (aside, noun, what) = match r.intent {
        Intent::Cars => (
            "Speed rating out of 10, and where they spawn",
            "vehicles",
            "speed rating",
        ),
        _ => ("Highest reported take first", "targets", "reported take"),
    };
    let mut c =
        col()
            .w_full()
            .gap(14.0)
            .child(answer_head(k, r.intent, aside, s.current_route().to_url()));
    let mut list = col().w_full().px(4.0);
    if r.intent == Intent::Cars {
        let rows = format::unique_by_name(
            r.page.items.iter().map(format::vehicle_row).collect(),
            |v| v.name.as_str(),
        );
        for (i, v) in rows.into_iter().enumerate() {
            let meta = [
                v.kind.clone(),
                v.spawns.map(|n| {
                    if n == 1.0 {
                        "1 spawn".to_owned()
                    } else {
                        format!("{n} spawns")
                    }
                }),
                v.chapter.map(|c| format!("Ch {c}")),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ");
            let id = v.id.clone();
            let mut row_el = press_row(k, format!("rank/{id}"), format!("{}. {}", i + 1, v.name))
                .on_press(move |s: &mut State| s.open_entity(&id))
                .child(
                    text(format!("{}", i + 1))
                        .font(k.strong().features("'tnum' 1"))
                        .color(k.ui.subtle)
                        .w(22.0),
                )
                .child(two_lines(k, &v.name, Some(meta)));
            if let Some(speed) = v.speed {
                row_el = row_el.child(
                    col()
                        .w(64.0)
                        .gap(5.0)
                        .items_end()
                        .label(format!("Speed rating {speed:.1} of 10"))
                        .child(
                            text(format!("{speed:.1}"))
                                .font(k.strong().features("'tnum' 1"))
                                .color(k.ui.text_strong),
                        )
                        .child(
                            el().w_full().h(3.0).radius(1.5).fill(k.ui.track).child(
                                el().w_frac((speed / 10.0).min(1.0) as f32)
                                    .h_full()
                                    .radius(1.5)
                                    .fill(k.ui.signal),
                            ),
                        ),
                );
            }
            list = list.child(row_el);
        }
    } else {
        for sr in r.page.items.iter().map(format::score_row) {
            let meta = [
                sr.security
                    .as_ref()
                    .map(|s| format!("{}{} security", s[..1].to_uppercase(), &s[1..])),
                sr.kind.clone(),
                sr.chapter.map(|c| format!("Ch {c}")),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ");
            let id = sr.id.clone();
            let mut row_el = press_row(k, format!("rank/{id}"), sr.name.clone())
                .on_press(move |s: &mut State| s.open_entity(&id))
                .child(two_lines(k, &sr.name, Some(meta)));
            if let Some(take) = sr.take {
                row_el = row_el.child(
                    text(take)
                        .font(k.strong().features("'tnum' 1"))
                        .color(k.ui.text_strong),
                );
            }
            list = list.child(row_el);
        }
    }
    c = c.child(list);
    if let Some(cov) = r.page.coverage.first().filter(|c| c.unknown > 0) {
        c = c.child(text(format!("Ranked by {what}. {} of {} {noun} have one on record; the rest are unknown, not zero.", cov.known, cov.known + cov.unknown)).font(k.small()).color(k.ui.subtle).wrap().px(16.0));
    }
    c
}

fn planner(s: &State, k: K, plan: &atlas_core::planner::PlannerResult) -> El {
    let mut seg = row()
        .gap(2.0)
        .padding(3.0)
        .radius(k.radii().plate + 4.0)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .role("radiogroup")
        .label("Your chapter");
    for n in 1..=5u8 {
        let on = n == s.chapter;
        seg = seg.child(
            el().key(format!("chapter/{n}"))
                .size(40.0, 32.0)
                .center()
                .radius(k.radii().plate + 2.0)
                .fill(if on {
                    k.ui.signal
                } else {
                    k.ui.raised.alpha(0.0)
                })
                .hover_fill(if on {
                    k.ui.signal_hover
                } else {
                    k.ui.raised_hover
                })
                .role("radio")
                .checked(on)
                .label(format!("Chapter {n}"))
                .focusable(true)
                .on_press(move |s: &mut State| s.pick_chapter(n))
                .child(
                    text(n.to_string())
                        .font(k.style(1, Weight::Emphasis))
                        .color(if on { k.ui.on_signal } else { k.ui.text2 }),
                ),
        );
    }
    let mut c = col()
        .w_full()
        .gap(18.0)
        .child(answer_head(
            k,
            Intent::Plan,
            "What a chapter opens up, ranked",
            s.current_route().to_url(),
        ))
        .child(
            row()
                .px(16.0)
                .gap(12.0)
                .items_center()
                .child(text("Chapter").font(k.label()).color(k.ui.muted))
                .child(seg),
        );
    for section in plan.sections.iter().filter(|s| !s.candidates.is_empty()) {
        let aside =
            (section.total > section.candidates.len() as u64).then(|| section.total.to_string());
        let mut list = col().w_full().px(4.0);
        for cand in &section.candidates {
            let id = cand.id.clone();
            let mut r = press_row(k, format!("plan/{}/{id}", section.kind), cand.name.clone())
                .on_press(move |s: &mut State| s.open_entity(&id))
                .child(
                    text(cand.name.clone())
                        .font(k.body())
                        .color(k.ui.text)
                        .grow(1.0)
                        .truncate(),
                );
            if let Some(v) = format::candidate_value(&section.kind, &cand.facts) {
                r = r.child(
                    text(v)
                        .font(k.strong().features("'tnum' 1"))
                        .color(k.ui.text_strong),
                );
            }
            list = list.child(r);
        }
        c = c.child(
            col()
                .w_full()
                .child(section_head(k, format::plan_section(&section.kind), aside))
                .child(list),
        );
    }
    for note in &plan.unknowns {
        c = c.child(
            row()
                .px(16.0)
                .gap(8.0)
                .items_start()
                .child(status_dot(k, "unknown").mt(5.0))
                .child(
                    text(note.clone())
                        .font(k.small())
                        .color(k.ui.subtle)
                        .wrap()
                        .grow(1.0),
                ),
        );
    }
    c
}

fn hunt(s: &State, k: K) -> El {
    let Some(cat) = s.hunt.as_deref().and_then(|id| s.category(id)) else {
        return el();
    };
    let tone = k.tone(s.layer(&cat.layer).map_or("bone", |l| l.tone.as_str()));
    let total = cat.total.unwrap_or(cat.count).get() as usize;
    let found = s.found_in(&cat.id);
    let collectible = cat.collectible;
    let mut open: Vec<&PlaceHit> = s
        .hunt_hits
        .iter()
        .filter(|h| !s.is_found(&h.place.id))
        .collect();
    if let Some(me) = s.me {
        open.sort_by(|a, b| {
            distance_from(Some(me), place_xy(a))
                .unwrap_or(0.0)
                .total_cmp(&distance_from(Some(me), place_xy(b)).unwrap_or(0.0))
        });
    }
    let done: Vec<&PlaceHit> = s
        .hunt_hits
        .iter()
        .filter(|h| s.is_found(&h.place.id))
        .collect();
    let head = row()
        .w_full()
        .px(16.0)
        .gap(12.0)
        .items_start()
        .child(big_glyph(k, &cat.id, &cat.layer, tone))
        .child(
            col()
                .grow(1.0)
                .gap(6.0)
                .child(
                    text(cat.name.clone())
                        .font(k.title())
                        .color(k.ui.text_strong)
                        .role("heading"),
                )
                .child(
                    text(if collectible {
                        format!("{found} of {total} found · {}%", found * 100 / total.max(1))
                    } else {
                        format!(
                            "{} on the map, nearest first",
                            format::thousands(s.hunt_hits.len() as f64)
                        )
                    })
                    .font(k.label().features("'tnum' 1"))
                    .color(k.ui.muted),
                )
                .child(if collectible {
                    progress(k, found, total, tone)
                } else {
                    el()
                }),
        )
        .child(
            icon_button(k, "hunt/close", &icons::CLOSE, "Stop hunting").on_press(
                |s: &mut State| {
                    s.home();
                },
            ),
        );
    let mut c = col().w_full().gap(16.0).child(head);
    if let Some(first) = open.first() {
        let label = match s.me {
            Some(me) => format!(
                "Nearest: {}, {}",
                first.place.name,
                format::distance(distance_from(Some(me), place_xy(first)).unwrap_or(0.0))
            ),
            None => "Route to the nearest".to_owned(),
        };
        c = c.child(
            el().w_full().px(16.0).child(
                button(k, "hunt/nearest", &label, true)
                    .w_full()
                    .on_press(|s: &mut State| s.hunt_nearest()),
            ),
        );
    }
    let mut list = col().w_full().px(4.0);
    for h in open.iter().take(80) {
        list = list.child(if collectible {
            hunt_row(s, k, h)
        } else {
            hit_row(s, k, h, 0)
        });
    }
    c = c.child(list);
    if !done.is_empty() {
        let mut list = col().w_full().px(4.0).opacity(0.6);
        for h in done {
            list = list.child(hunt_row(s, k, h));
        }
        c = c.child(
            col()
                .w_full()
                .child(section_head(k, "Found", Some(format!("{}", found))))
                .child(list),
        );
    }
    c
}

fn hunt_row(s: &State, k: K, h: &PlaceHit) -> El {
    let found = s.is_found(&h.place.id);
    let (id, cat, name) = (
        h.place.id.clone(),
        h.place.category.clone(),
        h.place.name.clone(),
    );
    let check = el()
        .key(format!("check/{id}"))
        .size(28.0, 28.0)
        .center()
        .radius(14.0)
        .fill(if found { k.ui.found } else { k.ui.raised })
        .border(1.5, if found { k.ui.found } else { k.ui.control })
        .role("checkbox")
        .checked(found)
        .label(if found {
            format!("{name}: found")
        } else {
            format!("Mark {name} found")
        })
        .focusable(true)
        .on_press(move |s: &mut State| s.toggle_found(&id, &cat))
        .child(if found {
            glyph(&icons::CHECK, 16.0, k.ui.on_found)
        } else {
            el()
        });
    row()
        .w_full()
        .items_center()
        .child(hit_row(s, k, h, 0).grow(1.0).shrink())
        .child(check.mr(10.0))
}

/// The route's summary over the panel's content.
pub fn route_panel(k: K, route: &atlas_core::queries::route::Route) -> El {
    let mut steps = col().gap(4.0).pt(8.0);
    for step in route.steps.iter().take(6) {
        steps = steps.child(text(step.clone()).font(k.small()).color(k.ui.text3).wrap());
    }
    col()
        .mx(12.0)
        .padding(14.0)
        .radius(k.radii().panel)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(10.0)
                .child(glyph(&icons::ROUTE, 18.0, k.ui.signal))
                .child(
                    text(format!(
                        "{}, ~{}",
                        format::distance(route.distance as f64),
                        format::duration(route.seconds as f64)
                    ))
                    .font(k.strong().features("'tnum' 1"))
                    .color(k.ui.signal_text)
                    .grow(1.0),
                )
                .child(
                    button(k, "route/end", "End", false)
                        .h(32.0)
                        .px(12.0)
                        .on_press(|s: &mut State| s.end_route()),
                ),
        )
        .child(steps)
}
