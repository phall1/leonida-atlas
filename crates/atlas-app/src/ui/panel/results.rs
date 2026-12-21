//! Search results as they are typed.

use super::*;
use crate::command::{Action, Group, Item, missed};
use crate::ui::palette::{Fit, group_head, item_line, nothing_for};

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

/// One ranked line of the results, focusable by the arrows; distance and "found" at its end.
fn result_line(s: &State, k: K, item: &Item, row: usize, focused: bool) -> El {
    let action = item.action.clone();
    let mut r = item_line(k, item, format!("result/{row}"), focused, Fit::Stacked)
        .role("button")
        .focusable(true)
        .press_fill(k.ui.lit)
        .on_press(move |s: &mut State| s.run_action(action.clone()));
    if let Some(d) = item.spot.as_ref().and_then(|p| distance_from(s.me, p.at)) {
        r = r.child(trailing(k, format::distance(d)));
    }
    if matches!(&item.action, Action::Place(id) if s.is_found(id)) {
        r = r.child(glyph(&icons::CHECK, 16.0, k.ui.found));
    }
    r
}

/// What the words find, in the palette's groups and order: the answer they name, then records
/// (with their spawns), places and lists, each line marked where it matched. The focused row
/// is what Enter opens.
pub(super) fn results(s: &State, k: K, live: &Live) -> El {
    let mut c = col()
        .w_full()
        .px(4.0)
        .gap(2.0)
        .role("list")
        .label("Results");
    let offset = usize::from(live.intent.is_some());
    if let Some(intent) = live.intent {
        let row = intent_row(s, k, intent);
        c = c.child(if live.focus == 0 {
            row.fill(k.ui.raised_hover)
        } else {
            row
        });
    }
    let said = missed(&live.items);
    if said {
        c = c.child(nothing_for(k, &live.query));
    }
    let mut last: Option<Group> = None;
    for (i, item) in live.items.iter().enumerate() {
        if last != Some(item.group) {
            last = Some(item.group);
            c = c.child(group_head(
                k,
                &group_title(live, item.group),
                i + offset == 0,
            ));
        }
        c = c.child(result_line(
            s,
            k,
            item,
            i + offset,
            live.focus == i + offset,
        ));
    }
    c
}

/// A group's head; places say how many the atlas found when it found more than it shows.
fn group_title(live: &Live, g: Group) -> String {
    let shown = live.search.hits.len() as u64;
    match g {
        Group::Places if live.near_me => "Closest".to_owned(),
        Group::Places if live.search.total > shown => format!(
            "{}, {} found",
            g.title(),
            format::thousands(live.search.total as f64)
        ),
        _ => g.title().to_owned(),
    }
}
