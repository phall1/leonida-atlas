//! Place and entity cards.

use super::*;

pub(super) fn card_head(k: K, key: &str, title: &str, sub: String, lead: Option<El>) -> El {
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

pub(super) fn big_glyph(k: K, category: &str, layer: &str, tone: rune::Color) -> El {
    el().size(44.0, 44.0)
        .center()
        .radius(k.radii().panel)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .child(glyph(glyph_for(category, layer), 24.0, tone))
}

pub(super) fn facts(k: K, lines: Vec<format::FactLine>) -> El {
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
pub(super) fn short_status(status: &str) -> &'static str {
    match status {
        "confirmed" => "Confirmed",
        "community-reported" => "Community",
        "estimated" => "Estimated",
        "speculative" => "Unconfirmed",
        _ => "Unknown",
    }
}

/// The type's facts nobody has a source for: listed as unknown, never filled.
pub(super) fn unknowns(k: K, labels: Vec<String>) -> El {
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

pub(super) fn chapter_pill(k: K, chapter: Option<u32>, status: &str) -> El {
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

pub(super) fn place_card(s: &State, k: K, sheet: &PlaceSheet) -> El {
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

pub(super) fn place_actions(s: &State, k: K, sheet: &PlaceSheet) -> El {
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

pub(super) fn linked_chips(k: K, links: Vec<(String, String, String)>) -> El {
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

pub(super) fn footer(k: K, line: String, page: String) -> El {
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

pub(super) fn entity_card(s: &State, k: K, d: &atlas_core::queries::entities::EntityDetail) -> El {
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

pub(super) fn entity_actions(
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
    if crate::ui::compare::comparable(d) {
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
pub(super) fn similar(s: &State, k: K, e: &atlas_core::model::Entity) -> El {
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

pub(super) fn rating_bars(k: K, e: &atlas_core::model::Entity) -> El {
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
