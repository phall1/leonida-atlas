//! The command palette (⌘K, or Ctrl K): a frosted dialog over a dimmed, blurred map. One field;
//! results grouped (recent, actions, records, places, lists) with the typed letters set strong;
//! arrows move, Enter runs, Escape closes. Focus stays in the dialog while it is open.

use atlas_theme::Weight;
use rune::{
    BackdropBlur, El, Key, KeyEvent, ScrollSpec, Transition, Tx, col, el, row, text, text_input,
};

use super::kit::{self, K, glyph, marked, trailing};
use crate::command::{Action, Group, Item, missed};
use crate::icons;
use crate::lists::Palette;
use crate::model::State;
use crate::route::Intent;

fn action_glyph(a: &Action) -> &'static rune::Icon {
    match a {
        Action::Entity(id) => match id.split(':').next().unwrap_or("") {
            "vehicle" => &icons::CAR,
            "weapon" => &icons::CROSSHAIR,
            "robbery" => &icons::SAFE,
            "mission" | "chapter" => &icons::FLAG,
            "species" => &icons::PAW,
            "collectible" | "reward" => &icons::STAR,
            "property" => &icons::HOUSE,
            "business" => &icons::SKULL,
            "region" => &icons::MAP,
            _ => &icons::PIN,
        },
        Action::Place(_) => &icons::PIN,
        Action::List(_) => &icons::LIST,
        Action::Intent(Intent::Cars) => &icons::CAR,
        Action::Intent(Intent::Scores) => &icons::DOLLAR,
        Action::Intent(Intent::Flamingos) | Action::Hunt(_) => &icons::STAR,
        Action::Intent(Intent::Plan) => &icons::FLAG,
        Action::Nearest(_) => &icons::ROUTE,
        Action::World(_) => &icons::CUBE,
        Action::Map => &icons::MAP,
        Action::Theme(_) => &icons::LAYERS,
        Action::SetPosition => &icons::LOCATE,
        Action::Clear => &icons::CLOSE,
    }
}

/// A line's glyph: a place's own, else its action's.
pub(crate) fn item_glyph(item: &Item) -> &'static rune::Icon {
    match &item.spot {
        Some(spot) if matches!(item.action, Action::Place(_)) => {
            icons::glyph_for(&spot.category, &spot.layer)
        }
        _ => action_glyph(&item.action),
    }
}

/// How a result line sits: one line with the quiet words at the right, or stacked (phones and
/// the sidebar) so a long title keeps its room.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Fit {
    Inline,
    Stacked,
}

/// One result line, shared by the palette and the sidebar: glyph, the title with the typed
/// letters set strong, its quiet words, and a value at the end. The focused line is washed.
pub(crate) fn item_line(k: K, item: &Item, key: String, active: bool, fit: Fit) -> El {
    let (title_color, glyph_color) = if active {
        (k.ui.text_strong, k.ui.text_strong)
    } else {
        (k.ui.text, k.ui.muted)
    };
    let title = marked(k, &item.title, &item.ranges, k.body(), title_color).truncate();
    let sub = (!item.sub.is_empty()).then(|| {
        text(item.sub.clone())
            .font(k.small())
            .color(k.ui.muted)
            .truncate()
    });
    let mut r = row()
        .key(key)
        .w_full()
        .min_h(if fit == Fit::Stacked { 52.0 } else { 44.0 })
        .px(12.0)
        .py(if fit == Fit::Stacked { 8.0 } else { 0.0 })
        .gap(12.0)
        .items_center()
        .radius(k.radii().plate + 4.0)
        .fill(if active {
            k.ui.raised_hover
        } else {
            k.ui.raised.alpha(0.0)
        })
        .hover_fill(if active {
            k.ui.raised_hover
        } else {
            k.ui.rule_soft
        })
        .motion(k.snappy())
        .label(match item.sub.as_str() {
            "" => item.title.clone(),
            sub => format!("{}, {sub}", item.title),
        })
        .child(glyph(item_glyph(item), 18.0, glyph_color));
    r = match (fit, sub) {
        (Fit::Stacked, Some(sub)) => r.child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(title)
                .child(sub),
        ),
        (Fit::Inline, Some(sub)) => r
            .child(title.grow(1.0).shrink().min_w(0.0))
            .child(sub.max_w(220.0)),
        (_, None) => r.child(title.grow(1.0).shrink().min_w(0.0)),
    };
    if let Some(c) = item.chapter {
        r = r.child(trailing(k, format!("Ch {c}")));
    }
    r
}

fn line(k: K, item: &Item, i: usize, active: bool, fit: Fit) -> El {
    item_line(k, item, format!("palette/item/{i}"), active, fit)
        .role("option")
        .a11y_selected(active)
        .on_press(move |s: &mut State| s.palette_run(Some(i)))
        .on_hover(move |s: &mut State| {
            if let Some(p) = &mut s.palette {
                p.active = i;
            }
        })
}

/// A group's quiet head inside the palette.
pub(crate) fn group_head(k: K, title: &str, first: bool) -> El {
    text(title.to_owned())
        .font(k.eyebrow())
        .color(k.ui.text3)
        .px(12.0)
        .pt(if first { 4.0 } else { 12.0 })
        .pb(4.0)
        .role("heading")
}

/// "Nothing for “zzq”": said once, quietly, above the closest names.
pub(crate) fn nothing_for(k: K, q: &str) -> El {
    text(format!("Nothing for “{}”.", q.trim()))
        .font(k.body())
        .color(k.ui.muted)
        .px(12.0)
        .pt(8.0)
        .pb(4.0)
        .wrap()
}

fn results(k: K, p: &Palette, q: &str, fit: Fit) -> El {
    let mut c = col()
        .key("palette/results")
        .w_full()
        .gap(2.0)
        .padding(8.0)
        .role("listbox")
        .label("Results");
    if p.items.is_empty() {
        return c.child(
            text("Loading the atlas…")
                .font(k.body())
                .color(k.ui.muted)
                .py(28.0)
                .w_full()
                .align(rune::Align::Center),
        );
    }
    let said = !q.trim().is_empty() && missed(&p.items);
    if said {
        c = c.child(nothing_for(k, q));
    }
    let mut last: Option<Group> = None;
    for (i, item) in p.items.iter().enumerate() {
        if last != Some(item.group) {
            last = Some(item.group);
            c = c.child(group_head(k, item.group.title(), i == 0 && !said));
        }
        c = c.child(line(k, item, i, i == p.active, fit));
    }
    c
}

fn key_cap(k: K, label: &str) -> El {
    text(label.to_owned())
        .font(k.small())
        .color(k.ui.text3)
        .px(6.0)
        .py(1.0)
        .radius(k.radii().tag)
        .border(1.0, k.ui.rule)
}

/// A key and what it does, as the footer says it.
fn key_hint(k: K, key: &str, does: &str) -> El {
    row()
        .gap(6.0)
        .items_center()
        .child(key_cap(k, key))
        .child(text(does.to_owned()).font(k.small()).color(k.ui.muted))
}

/// The keys: the palette's own on the left, the map's on the right.
fn keys_hint(k: K) -> El {
    row()
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(14.0)
        .items_center()
        .border_sides([1.0, 0.0, 0.0, 0.0], k.ui.rule_soft)
        .a11y_hidden()
        .child(key_hint(k, "↑↓", "move"))
        .child(key_hint(k, "↵", "open"))
        .child(key_hint(k, "esc", "close"))
        .child(el().grow(1.0))
        .child(key_hint(k, "/", "search the map"))
        .child(key_hint(k, "V", "drone"))
}

/// The palette over everything, with its scrim.
pub fn palette(s: &State, k: K, p: &Palette, w: f32, h: f32, desktop: bool) -> El {
    let width = if desktop {
        640.0f32.min(w - 48.0)
    } else {
        w - 16.0
    };
    let fit = if desktop { Fit::Inline } else { Fit::Stacked };
    let field = text_input(&s.palette_edit, k.style(2, Weight::Body))
        .key("palette/q")
        .label("Search everything, or type an action")
        .placeholder("Search everything, or type an action", k.ui.muted)
        .color(k.ui.text_strong)
        .grow(1.0)
        .autofocus()
        .on_edit(|s: &mut State| &mut s.palette_edit)
        .on_input_change(|s: &mut State, _: &mut Tx| s.palette_typed())
        .on_input_key(|s: &mut State, e: &KeyEvent, tx: &mut Tx| {
            let by = match e.key {
                Key::Down => 1,
                Key::Up => -1,
                Key::Tab if e.mods.shift => -1,
                Key::Tab => 1,
                Key::Enter => {
                    s.palette_run(None);
                    tx.blur();
                    return true;
                }
                Key::Escape => {
                    s.palette = None;
                    tx.blur();
                    return true;
                }
                _ => return false,
            };
            s.palette_move(by);
            if let Some(p) = &s.palette {
                tx.scroll_into_view(format!("palette/item/{}", p.active));
            }
            true
        });
    let head = row()
        .w_full()
        .h(56.0)
        .px(16.0)
        .gap(12.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.ui.rule_soft)
        .child(glyph(&icons::SEARCH, 20.0, k.ui.muted))
        .child(field)
        .child(
            text("esc")
                .font(k.small())
                .color(k.ui.subtle)
                .px(6.0)
                .py(1.0)
                .radius(k.radii().tag)
                .border(1.0, k.ui.rule)
                .a11y_hidden(),
        );
    let body = col()
        .key("palette/scroll")
        .w_full()
        .max_h(h * if desktop { 0.62 } else { 0.7 })
        .scroll(ScrollSpec::default())
        .child(results(k, p, &s.palette_edit.text, fit));
    let r = k.radii().panel + 4.0;
    // On a phone the palette sits at the bottom, in thumb reach, and rises from there.
    let placed = col().key("palette");
    let placed = if desktop {
        placed.absolute((w - width) / 2.0, (h * 0.12).max(24.0))
    } else {
        placed.pin(Some(8.0), None, Some(8.0), Some(8.0))
    };
    let dialog = kit::glass(
        placed
            .w(width)
            .clip_rounded(r)
            .role("dialog")
            .label("Command palette")
            .modal(true, |s: &mut State| s.palette = None)
            .transition(
                Transition::scale(0.97)
                    .combined(Transition::offset(0.0, if desktop { -10.0 } else { 16.0 }))
                    .combined(Transition::opacity()),
            )
            .child(head)
            .child(body)
            .child(if desktop { keys_hint(k) } else { el() }),
        k,
        r,
    )
    .shadow(30.0, 80.0, k.ui.shadow_strong);
    let mut scrim = el()
        .key("palette/scrim")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(k.ui.page.alpha(0.38))
        .transition(Transition::opacity())
        .on_press(|s: &mut State| s.palette = None);
    if k.blur {
        scrim = scrim.backdrop_blur(BackdropBlur::new(6.0));
    }
    el().key("palette/layer")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(scrim)
        .child(dialog)
}
