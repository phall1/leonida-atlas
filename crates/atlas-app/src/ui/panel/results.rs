//! Search results as they are typed.

use super::*;

pub(super) fn hit_row(s: &State, k: K, hit: &PlaceHit, more: usize) -> El {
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
pub(super) fn grouped(s: &State, k: K, hits: &[PlaceHit], limit: usize) -> El {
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

pub(super) fn thing_row(k: K, id: &str, name: &str, kind: &str, chapter: Option<u32>) -> El {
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

pub(super) fn results(s: &State, k: K, live: &Live) -> El {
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
