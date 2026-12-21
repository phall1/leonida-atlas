//! Place and entity cards: a header that stays as one line while the card scrolls, the actions,
//! the facts in the order a player asks them, what is still unknown, the places on the map, and
//! the sources behind it all.

use atlas_core::queries::entities::EntityDetail;

use super::*;

/// The sticky bar's height: the close plate and, once the title has scrolled away, the title.
const BAR_H: f32 = 44.0;

/// The card's top: a bar that sticks to the top of the panel (the close plate, and the title in
/// one line once the big one has scrolled under it), then the big title, its line and a lead.
pub(super) fn card_head(k: K, key: &str, title: &str, sub: String, lead: Option<El>) -> [El; 2] {
    let bar = row()
        .key(format!("{key}/bar"))
        .w_full()
        .h(BAR_H)
        .px(16.0)
        .gap(12.0)
        .items_center()
        .sticky_top(0.0)
        .stuck_shadow(rune::Shadow {
            y: 1.0,
            color: k.ui.rule,
            ..Default::default()
        })
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h(BAR_H)
                .fill(k.ui.sheet)
                .stuck_reveal(8.0),
        )
        .child(
            text(title.to_owned())
                .font(k.strong())
                .color(k.ui.text_strong)
                .truncate()
                .grow(1.0)
                .min_w(0.0)
                .stuck_reveal(BAR_H)
                .a11y_hidden(),
        )
        .child(
            icon_button(
                k,
                &format!("{key}/close"),
                &icons::CLOSE,
                &format!("Close {title}"),
            )
            .on_press(|s: &mut State| {
                s.close_card();
            }),
        );
    // The head sits under the bar at rest, clear of its close plate.
    let mut head = row()
        .w_full()
        .mt(-BAR_H)
        .pt(4.0)
        .pl(16.0)
        .pr(64.0)
        .gap(12.0)
        .items_start();
    if let Some(lead) = lead {
        head = head.child(lead);
    }
    let head = head.child(
        col()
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
            .child(text(sub).font(k.label()).color(k.ui.muted).wrap()),
    );
    [bar, head]
}

/// A card: its bar and head, then its sections 16 apart.
fn card(head: [El; 2], sections: Vec<Option<El>>) -> El {
    let [bar, head] = head;
    let mut body = col().w_full().gap(16.0).pt(16.0);
    for s in sections.into_iter().flatten() {
        body = body.child(s);
    }
    col().w_full().mt(-4.0).child(bar).child(head).child(body)
}

pub(super) fn big_glyph(k: K, category: &str, layer: &str, tone: rune::Color) -> El {
    el().size(44.0, 44.0)
        .center()
        .radius(k.radii().plate)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .child(glyph(glyph_for(category, layer), 24.0, tone))
}

/// How a fact is known, quietly under its label: the status, then the source.
fn provenance(status: &str, source: Option<&str>) -> String {
    match source {
        Some(src) => format!("{} · {src}", short_status(status)),
        None => short_status(status).to_owned(),
    }
}

pub(super) fn facts(k: K, lines: Vec<format::FactLine>) -> El {
    if lines.is_empty() {
        return el();
    }
    let mut grid = col().w_full().px(16.0);
    for f in lines {
        grid = grid.child(fact_row(k, f));
    }
    grid
}

fn fact_row(k: K, f: format::FactLine) -> El {
    let label = col()
        .w_frac(0.44)
        .gap(2.0)
        .child(
            row()
                .gap(7.0)
                .items_center()
                .child(status_dot(k, &f.status))
                .child(text(f.label).font(k.label()).color(k.ui.muted).wrap()),
        )
        .child(
            text(provenance(&f.status, f.source.as_deref()))
                .font(k.small())
                .color(k.ui.faint)
                .truncate()
                .pl(14.0),
        );
    row()
        .key(format!("fact/{}", f.key))
        .w_full()
        .py(8.0)
        .gap(12.0)
        .items_start()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.ui.rule_soft)
        .child(label)
        .child(
            text(f.value)
                .font(k.label())
                .color(k.ui.text)
                .wrap()
                .grow(1.0)
                .align(rune::Align::End),
        )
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

/// A line that opens and shuts what follows it: "9 facts unknown", "Sources".
fn disclosure(s: &State, k: K, key: String, label: String, lead: Option<El>, body: El) -> El {
    let open = s.is_disclosed(&key);
    let toggle = key.clone();
    let mut line = row()
        .key(format!("disclose/{key}"))
        .w_full()
        .min_h(36.0)
        .px(16.0)
        .gap(8.0)
        .items_center()
        .role("button")
        .label(label.clone())
        .focusable(true)
        .on_press(move |s: &mut State| s.toggle_disclosed(&toggle));
    if let Some(lead) = lead {
        line = line.child(lead);
    }
    line = line
        .child(
            text(label)
                .font(k.small())
                .color(k.ui.subtle)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            text(if open { "Hide" } else { "Show" })
                .font(k.small())
                .color(k.ui.text3),
        );
    let mut c = col().w_full().child(line);
    if open {
        c = c.child(body.transition(rune::Transition::opacity()));
    }
    c
}

/// The type's facts nobody has a source for: counted, and listed on request; never filled.
fn unknowns(s: &State, k: K, id: &str, labels: Vec<String>) -> El {
    if labels.is_empty() {
        return el();
    }
    let label = match labels.len() {
        1 => "1 fact unknown".to_owned(),
        n => format!("{n} facts unknown"),
    };
    let body = text(format!(
        "No source records {} yet.",
        labels.join(", ").to_lowercase()
    ))
    .font(k.small())
    .color(k.ui.subtle)
    .wrap()
    .px(16.0)
    .pl(31.0);
    disclosure(
        s,
        k,
        format!("unknown/{id}"),
        label,
        Some(status_dot(k, "unknown")),
        body,
    )
}

/// When the story opens it up: a small tag, with how that is known.
pub(super) fn chapter_tag(k: K, chapter: Option<u32>, status: &str) -> Option<El> {
    let c = chapter?;
    Some(
        row().px(16.0).child(
            row()
                .gap(6.0)
                .px(8.0)
                .py(3.0)
                .items_center()
                .radius(k.radii().tag)
                .border(1.0, k.ui.rule)
                .label(format!("Chapter {c}, {}", format::status_name(status)))
                .child(
                    text(format!("Chapter {c}"))
                        .font(k.style(1, Weight::Emphasis))
                        .color(k.ui.text2),
                )
                .child(status_dot(k, status)),
        ),
    )
}

/// The card's actions: the one primary and Share on the first line, the quiet ones under it.
/// Without a primary, the quiet ones and Share share one line.
fn actions(primary: Option<El>, share: El, secondary: Vec<El>) -> El {
    let line = || row().w_full().px(16.0).gap(8.0);
    let Some(primary) = primary else {
        let mut only = line();
        if secondary.is_empty() {
            only = only.child(el().grow(1.0));
        }
        for b in secondary {
            only = only.child(b.grow(1.0));
        }
        return only.child(share);
    };
    let first = line().child(primary.grow(1.0)).child(share);
    if secondary.is_empty() {
        return first;
    }
    let mut second = line();
    for b in secondary {
        second = second.child(b.grow(1.0));
    }
    col().w_full().gap(8.0).child(first).child(second)
}

fn see_in_3d(k: K, key: &str, at: Point) -> El {
    button(k, &format!("{key}/3d"), "See in 3D", false)
        .on_press(move |s: &mut State| s.see_in_3d(at))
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
    let head = card_head(
        k,
        "place",
        &p.name,
        sub,
        Some(big_glyph(k, &p.category, &d.hit.layer, tone)),
    );
    let mut parts = vec![Some(place_actions(s, k, sheet))];
    let chapter = sheet
        .entities
        .iter()
        .map(|e| chapter_of(&e.entity))
        .find(|c| c.0.is_some());
    if let Some((chapter, status)) = chapter {
        parts.push(chapter_tag(k, chapter, &status));
    }
    if let Some(hint) = &p.hint {
        parts.push(Some(hint_note(k, hint)));
    }
    parts.push(place_summary(k, sheet));
    parts.push(Some(place_facts(s, k, sheet)));
    if let Some(v) = &d.vehicle {
        let id = format!("vehicle:{}", v.id);
        parts.push(Some(
            col()
                .w_full()
                .px(4.0)
                .child(thing_row(k, &id, &v.name, "vehicle", None)),
        ));
    }
    let skip: Vec<String> = d
        .vehicle
        .iter()
        .map(|v| format!("vehicle:{}", v.id))
        .collect();
    parts.push(related(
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
        parts.push(Some(
            col()
                .w_full()
                .child(section_head(k, "Nearby", None))
                .child(list),
        ));
    }
    let sources: Vec<(String, String, String)> = d
        .sources
        .iter()
        .map(|s| (s.name.clone(), s.license.clone(), s.url.clone()))
        .collect();
    let z = p
        .position
        .z
        .map(|z| format!(", {:.0}", z.get()))
        .unwrap_or_default();
    let at = format!(
        "Position {:.0}, {:.0}{z}",
        p.position.x.get(),
        p.position.y.get()
    );
    parts.push(Some(sources_line(
        s,
        k,
        &format!("place/{}", p.id),
        sources,
        Some(at),
    )));
    card(head, parts)
}

fn hint_note(k: K, hint: &str) -> El {
    el().mx(16.0)
        .padding(12.0)
        .radius(k.radii().plate)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .child(
            text(hint.to_owned())
                .font(k.label())
                .color(k.ui.text2)
                .wrap(),
        )
}

/// What a place's own words add to its records' facts: the description, unless the facts
/// already say all of it.
fn place_summary(k: K, sheet: &PlaceSheet) -> Option<El> {
    let desc = sheet.detail.hit.place.description.as_ref()?;
    let said = match sheet.entities.first() {
        Some(e) => format::summary_for(&e.entity, desc),
        None => Some(format::sentence(desc)),
    };
    said.map(|t| summary_text(k, t))
}

fn summary_text(k: K, t: String) -> El {
    text(t).font(k.body()).color(k.ui.text2).wrap().px(16.0)
}

/// A place's facts: its records' facts and what they still lack, or, for a place no record
/// describes, its own attributes.
fn place_facts(s: &State, k: K, sheet: &PlaceSheet) -> El {
    let p = &sheet.detail.hit.place;
    if sheet.entities.is_empty() {
        let lines = p
            .attributes
            .0
            .iter()
            .filter(|(key, _)| key != "speciesId")
            .map(|(key, v)| format::FactLine {
                key: key.clone(),
                label: format::capitalise(key),
                value: format::capitalise(&v.js_string()),
                status: p.confidence.clone(),
                source: None,
            })
            .collect();
        return facts(k, lines);
    }
    let lines: Vec<format::FactLine> = sheet
        .entities
        .iter()
        .flat_map(|e| fact_lines(&e.entity))
        .collect();
    let missing: Vec<String> = sheet.entities.iter().flat_map(unknown_labels).collect();
    col()
        .w_full()
        .gap(8.0)
        .child(facts(k, lines))
        .child(unknowns(s, k, &p.id, missing))
}

pub(super) fn place_actions(s: &State, k: K, sheet: &PlaceSheet) -> El {
    let d = &sheet.detail;
    let p = &d.hit.place;
    let to = place_xy(&d.hit);
    let route_label = sheet.preview.as_ref().map_or_else(
        || "Route".to_owned(),
        |r| format!("Route · {}", format::duration(r.seconds as f64)),
    );
    let route =
        button(k, "place/route", &route_label, true).on_press(move |s: &mut State| s.route_to(to));
    let mut quiet = Vec::new();
    if d.category.collectible {
        let found = s.is_found(&p.id);
        let (id, cat) = (p.id.clone(), p.category.clone());
        quiet.push(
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
            quiet.push(
                button(k, "place/hunt", "Hunt", false)
                    .on_press(move |s: &mut State| s.start_hunt(&cat)),
            );
        }
    }
    quiet.push(see_in_3d(k, "place", to));
    let (title, path) = (
        p.name.clone(),
        crate::route::Route::Place { id: p.id.clone() }.to_url(),
    );
    actions(
        Some(route),
        share_button(k, "place/share", title, path),
        quiet,
    )
}

pub fn share_button(k: K, key: &str, title: String, path: String) -> El {
    icon_button(k, key, &icons::SHARE, &format!("Share {title}"))
        .size(44.0, 44.0)
        .radius(k.radii().plate)
        .on_press(move |s: &mut State| s.share(&title, &path))
}

/// Records this one is linked to, as rows: the name, and its kind quietly at the end.
pub(super) fn related(k: K, links: Vec<(String, String, String)>) -> Option<El> {
    if links.is_empty() {
        return None;
    }
    let mut list = col().w_full().px(4.0);
    let mut seen = std::collections::HashSet::new();
    for (id, name, kind) in links
        .into_iter()
        .filter(|l| seen.insert(l.0.clone()))
        .take(12)
    {
        let id2 = id.clone();
        list = list.child(
            press_row(
                k,
                format!("link/{id}"),
                format!("{}: {name}", type_name(&kind)),
            )
            .role("link")
            .on_press(move |s: &mut State| s.open_entity(&id2))
            .child(
                text(name)
                    .font(k.body())
                    .color(k.ui.text)
                    .grow(1.0)
                    .truncate(),
            )
            .child(tag(k, type_name(&kind))),
        );
    }
    Some(
        col()
            .w_full()
            .child(section_head(k, "Related", None))
            .child(list),
    )
}

/// The sources behind the card as one line ("From GTAVIMap and 2 more"), the list (and a
/// place's position) behind it.
fn sources_line(
    s: &State,
    k: K,
    key: &str,
    sources: Vec<(String, String, String)>,
    extra: Option<String>,
) -> El {
    if sources.is_empty() && extra.is_none() {
        return el();
    }
    let label = match sources.as_slice() {
        [] => "Where it is".to_owned(),
        [(one, ..)] => format!("From {one}"),
        [(first, ..), rest @ ..] if rest.len() == 1 => format!("From {first} and 1 more"),
        [(first, ..), rest @ ..] => format!("From {first} and {} more", rest.len()),
    };
    let mut list = col().w_full().px(16.0).gap(6.0).pt(2.0);
    for (name, license, url) in sources {
        let line = if license.is_empty() {
            name.clone()
        } else {
            format!("{name} ({license})")
        };
        let mut t = text(line).font(k.small()).color(k.ui.muted).wrap();
        if !url.is_empty() {
            t = t.href(url).role("link");
        }
        list = list.child(t);
    }
    if let Some(extra) = extra {
        list = list.child(text(extra).font(k.small()).color(k.ui.subtle));
    }
    disclosure(s, k, format!("sources/{key}"), label, None, list)
}

/// A place group on an entity's card: one area's spawns, or one named place.
struct PlaceGroup {
    label: String,
    places: Vec<format::EntityPlace>,
}

/// An entity's places as a player reads them: its spawns gathered by area ("Tequesta · 4
/// spawns"), and the places with their own name (a standout car in a garage) apart.
fn place_groups(
    name: &str,
    places: &[format::EntityPlace],
) -> (Vec<PlaceGroup>, Vec<format::EntityPlace>) {
    let mut groups: Vec<PlaceGroup> = Vec::new();
    let mut named = Vec::new();
    for p in places {
        if p.name != name {
            named.push(p.clone());
            continue;
        }
        let label = p.area.clone().unwrap_or_else(|| "Leonida".to_owned());
        match groups.iter_mut().find(|g| g.label == label) {
            Some(g) => g.places.push(p.clone()),
            None => groups.push(PlaceGroup {
                label,
                places: vec![p.clone()],
            }),
        }
    }
    (groups, named)
}

fn group_row(s: &State, k: K, g: &PlaceGroup, noun: (&str, &str)) -> El {
    let count = match g.places.len() {
        1 => format!("1 {}", noun.0),
        n => format!("{n} {}", noun.1),
    };
    let points: Vec<Point> = g.places.iter().map(|p| Point { x: p.x, y: p.y }).collect();
    let near = points
        .iter()
        .filter_map(|p| distance_from(s.me, *p))
        .min_by(f64::total_cmp);
    let line = match near {
        Some(m) => format!("{count} · nearest {}", format::distance(m)),
        None => count,
    };
    let only = (g.places.len() == 1).then(|| g.places[0].id.clone());
    press_row(
        k,
        format!("spawns/{}", g.label),
        format!("{}, {line}", g.label),
    )
    .on_press(move |s: &mut State| match &only {
        Some(id) => s.open_place(id),
        None => s.frame_points(&points),
    })
    .child(
        text(g.label.clone())
            .font(k.body())
            .color(k.ui.text)
            .grow(1.0)
            .truncate(),
    )
    .child(trailing(k, line))
}

fn named_row(s: &State, k: K, p: &format::EntityPlace) -> El {
    let id = p.id.clone();
    let mut r = press_row(k, format!("place/{id}"), p.name.clone())
        .on_press(move |s: &mut State| s.open_place(&id))
        .child(two_lines(k, &p.name, p.area.clone()));
    if let Some(m) = distance_from(s.me, Point { x: p.x, y: p.y }) {
        r = r.child(trailing(k, format::distance(m)));
    }
    r
}

/// Where an entity is on the map: its spawns by area, then its named places under their own head.
fn entity_places(
    s: &State,
    k: K,
    e: &atlas_core::model::Entity,
    places: &[format::EntityPlace],
) -> Option<El> {
    if places.is_empty() {
        return None;
    }
    let (groups, named) = place_groups(&e.name, places);
    let vehicle = e.kind == "vehicle";
    let mut c = col().w_full().gap(16.0);
    if !groups.is_empty() {
        let noun = if vehicle {
            ("spawn", "spawns")
        } else {
            ("place", "places")
        };
        let mut list = col().w_full().px(4.0);
        for g in groups.iter().take(12) {
            list = list.child(group_row(s, k, g, noun));
        }
        let head = if vehicle { "Spawns" } else { "On the map" };
        c = c.child(
            col()
                .w_full()
                .child(section_head(k, head, None))
                .child(list),
        );
    }
    if !named.is_empty() {
        let mut list = col().w_full().px(4.0);
        for p in named.iter().take(8) {
            list = list.child(named_row(s, k, p));
        }
        let head = if groups.is_empty() {
            "On the map"
        } else {
            "Also on the map"
        };
        c = c.child(
            col()
                .w_full()
                .child(section_head(k, head, None))
                .child(list),
        );
    }
    Some(c)
}

pub(super) fn entity_card(s: &State, k: K, d: &EntityDetail) -> El {
    let e = &d.entity;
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
    let head = card_head(k, "entity", &e.name, sub, None);
    let places = places_of(d);
    let (chapter, status) = chapter_of(e);
    let lines: Vec<format::FactLine> = fact_lines(e)
        .into_iter()
        .filter(|f| {
            !format::rating_keys(&e.kind)
                .iter()
                .any(|(key, _)| *key == f.key)
        })
        .collect();
    let summary = format::summary_for(e, &e.summary).map(|t| summary_text(k, t));
    let cites = d
        .citations
        .iter()
        .map(|c| (c.name.clone(), c.license.clone(), c.url.clone()))
        .collect();
    let parts = vec![
        Some(entity_actions(s, k, d, &places)),
        chapter_tag(k, chapter, &status),
        rating_bars(k, e),
        summary,
        Some(
            col()
                .w_full()
                .gap(8.0)
                .child(facts(k, lines))
                .child(unknowns(s, k, &e.id, unknown_labels(d))),
        ),
        entity_places(s, k, e, &places),
        related(
            k,
            linked(d)
                .into_iter()
                // A record already listed as one of its places ("Andrew Node's Thrax") once.
                .filter(|l| !places.iter().any(|p| p.name == l.name && p.name != e.name))
                .map(|l| (l.id.clone(), l.name.clone(), l.kind.clone()))
                .collect(),
        ),
        similar(s, k, e),
        Some(sources_line(s, k, &e.id, cites, None)),
    ];
    card(head, parts)
}

/// Where "See in 3D" frames an entity: the middle of its biggest area of spawns (so it opens
/// among buildings, not over the sea between two areas), else of its places.
fn see_in_3d_at(name: &str, places: &[format::EntityPlace]) -> Option<Point> {
    let (groups, _) = place_groups(name, places);
    let biggest = groups.into_iter().max_by_key(|g| g.places.len());
    match biggest {
        Some(g) => centre_of(&g.places),
        None => centre_of(places),
    }
}

/// The middle of some places.
fn centre_of(places: &[format::EntityPlace]) -> Option<Point> {
    if places.is_empty() {
        return None;
    }
    let n = places.len() as f64;
    Some(Point {
        x: places.iter().map(|p| p.x).sum::<f64>() / n,
        y: places.iter().map(|p| p.y).sum::<f64>() / n,
    })
}

/// The primary action of an entity's card: a route to its one place, or its places on the map.
fn entity_primary(
    k: K,
    e: &atlas_core::model::Entity,
    places: &[format::EntityPlace],
) -> Option<El> {
    if let [p] = places {
        let to = Point { x: p.x, y: p.y };
        return Some(
            button(k, "entity/route", "Route", true).on_press(move |s: &mut State| s.route_to(to)),
        );
    }
    if places.is_empty() {
        return None;
    }
    let spawns = places.iter().filter(|p| p.name == e.name).count();
    let label = if e.kind == "vehicle" && spawns == places.len() {
        format!("See {spawns} spawns")
    } else {
        format!("See {} on the map", places.len())
    };
    Some(
        button(k, "entity/see", &label, true).on_press(|s: &mut State| {
            s.sheet = crate::sheet::Snap::Peek;
            s.fit_markers();
        }),
    )
}

pub(super) fn entity_actions(
    s: &State,
    k: K,
    d: &EntityDetail,
    places: &[format::EntityPlace],
) -> El {
    let e = &d.entity;
    let mut quiet = Vec::new();
    if let Some(set) = e.id.strip_prefix("collectible:")
        && s.category(set).is_some()
    {
        let set = set.to_owned();
        quiet.push(
            button(k, "entity/hunt", "Hunt", false)
                .on_press(move |s: &mut State| s.start_hunt(&set)),
        );
    }
    if crate::ui::compare::comparable(d) {
        let picked = s.is_picked(&e.id);
        let id = e.id.clone();
        quiet.push(
            button(
                k,
                "entity/compare",
                if picked { "Comparing" } else { "Compare" },
                false,
            )
            .checked(picked)
            .on_press(move |s: &mut State| s.toggle_pick(&id)),
        );
    }
    if let Some(at) = see_in_3d_at(&e.name, places) {
        quiet.push(see_in_3d(k, "entity", at));
    }
    actions(
        entity_primary(k, e, places),
        share_button(
            k,
            "entity/share",
            e.name.clone(),
            crate::route::local_path(&e.url),
        ),
        quiet,
    )
}

/// Records like this one: the same class, the closest on its headline rating.
pub(super) fn similar(s: &State, k: K, e: &atlas_core::model::Entity) -> Option<El> {
    let (class_key, rating_key) = match e.kind.as_str() {
        "vehicle" => ("vehicleClass", "speedRating"),
        "weapon" => ("weaponClass", "damageRating"),
        "robbery" => ("targetKind", "payoutMax"),
        _ => return None,
    };
    let atlas = s.atlas.as_ref()?;
    use atlas_core::queries::facets::{fact_of, number_of};
    let class = crate::browse::value_text(e, class_key);
    let class = class?;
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
        return None;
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
            Some(n) => trailing(k, format::rating(n)),
            None => text("Unknown").font(k.small()).color(k.ui.faint),
        });
        list = list.child(r);
    }
    Some(
        col()
            .w_full()
            .child(section_head(k, "Similar", Some(class)))
            .child(list),
    )
}

/// 0–10 ratings as bars in the text colour (the signal is for the player's own things), with how
/// they are known: once under the bars when they share a source, else beside each.
pub(super) fn rating_bars(k: K, e: &atlas_core::model::Entity) -> Option<El> {
    let list = ratings(e);
    if list.is_empty() {
        return None;
    }
    let sources: Vec<(String, Option<String>)> = list
        .iter()
        .map(|r| {
            let f = e.fact(r.key);
            (r.status.clone(), f.and_then(|f| f.source.clone()))
        })
        .collect();
    let shared = sources.windows(2).all(|w| w[0] == w[1]);
    let mut c = col().w_full().px(16.0).gap(10.0);
    for (r, (status, source)) in list.into_iter().zip(&sources) {
        c = c.child(rating_row(
            k,
            r,
            (!shared).then(|| provenance(status, source.as_deref())),
        ));
    }
    if shared && let Some((status, source)) = sources.first() {
        c = c.child(
            text(format!(
                "Ratings · {}",
                provenance(status, source.as_deref())
            ))
            .font(k.small())
            .color(k.ui.faint)
            .pl(14.0),
        );
    }
    Some(c)
}

fn rating_row(k: K, r: format::Rating, how: Option<String>) -> El {
    let mut label = row()
        .w(118.0)
        .gap(7.0)
        .items_center()
        .child(status_dot(k, &r.status))
        .child(text(r.label).font(k.label()).color(k.ui.muted));
    if let Some(how) = how {
        label = label.label(how);
    }
    row()
        .key(format!("rating/{}", r.key))
        .w_full()
        .gap(10.0)
        .items_center()
        .child(label)
        .child(
            el().grow(1.0)
                .child(kit::bar(k, (r.value / 10.0) as f32, k.ui.text2, 4.0)),
        )
        .child(
            text(format::rating(r.value))
                .font(k.label().features("'tnum' 1"))
                .color(k.ui.text)
                .w(30.0)
                .align(rune::Align::End),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(id: &str, name: &str, area: &str) -> format::EntityPlace {
        format::EntityPlace {
            id: id.into(),
            name: name.into(),
            area: Some(area.into()),
            x: 0.0,
            y: 0.0,
        }
    }

    #[test]
    fn spawns_gather_by_area_and_named_places_stand_apart() {
        let places = [
            place("a", "Truffade Thrax", "Tequesta"),
            place("b", "Truffade Thrax", "Tequesta"),
            place("c", "Truffade Thrax", "Tequesta"),
            place("d", "Truffade Thrax", "Tequesta"),
            place("e", "Andrew Node's Thrax", "Starfish Island"),
        ];
        let (groups, named) = place_groups("Truffade Thrax", &places);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].label, "Tequesta");
        assert_eq!(groups[0].places.len(), 4);
        assert_eq!(named.len(), 1);
        assert_eq!(named[0].name, "Andrew Node's Thrax");
    }

    #[test]
    fn see_in_3d_frames_the_middle_of_the_places() {
        assert_eq!(centre_of(&[]), None);
        let mut a = place("a", "x", "y");
        a.x = 10.0;
        let c = centre_of(&[a, place("b", "x", "y")]).expect("a centre");
        assert_eq!((c.x, c.y), (5.0, 0.0));
    }
}
