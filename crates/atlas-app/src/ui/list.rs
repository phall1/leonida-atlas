//! A list on screen: its header (title, live count, its own filter field, sorts, the filters
//! that are on), its rows (virtualised, so thousands scroll at frame rate) and the filters'
//! editors. Rows pick out their places on the map while hovered or focused.

use std::borrow::Cow;
use std::collections::HashMap;

use atlas_core::model::Entity;
use atlas_core::queries::facets::{Facet, FacetKind};
use atlas_theme::Weight;
use rune::{
    Drag, El, GrowthSpec, Key, KeyEvent, Phase, ScrollSpec, Transition, Tx, col, el, row, text,
    text_input,
};

use super::kit::{self, K, bar, glyph, marked, trailing};
use crate::browse::{self, Cond, Metric};
use crate::format;
use crate::icons;
use crate::lists::ListView;
use crate::model::{Panel, State};

/// A row's height: two lines and room to breathe.
pub const ROW_H: f32 = 60.0;
/// Bins in a range facet's histogram.
const BINS: usize = browse::HIST_BINS;

fn view_of(s: &State) -> Option<&ListView> {
    match &s.panel {
        Panel::List(v) => Some(v),
        _ => None,
    }
}

/// The list's header and its scrolling rows, filling the panel below the search.
pub fn list_body(s: &State, k: K, v: &ListView, desktop: bool, inline_filters: bool) -> El {
    let mut c = col()
        .key("list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(header(s, k, v, desktop));
    if inline_filters {
        return c.child(
            col()
                .key("list/filters-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(filters(s, k, v).pb(120.0)),
        );
    }
    if v.out.rows.is_empty() {
        return c.child(empty(k, v));
    }
    let n = v.out.rows.len();
    let rows = col()
        .key(format!("list/rows/{}", v.query.kind))
        .w_full()
        .role("list")
        .label(format!("{n} {}", v.kind().title));
    // The frame a list opens in lays out its header and an empty viewport the rows' height;
    // the next mounts the rows into a viewport whose size Rune then knows, so it windows them
    // once instead of guessing from the panel's height and windowing again, and the open is
    // two shorter tasks.
    let rows = if v.rows_mounted {
        rows.growth(GrowthSpec::default())
            .virtual_rows_key_with(
                n,
                ROW_H,
                |s: &State, i, emit: &mut dyn FnMut(&str)| {
                    let record = view_of(s).and_then(|v| v.out.rows.get(i)).map(|r| r.i);
                    emit(RowKey::of(record.unwrap_or(u32::MAX)).as_str());
                },
                |s: &State, i| {
                    let k = K::of(s);
                    match view_of(s) {
                        Some(v) => kept_row(s, k, v, i),
                        None => el(),
                    }
                },
            )
            .virtual_row_heights(|_: &State, _| Some(ROW_H))
            .virtual_rows_version(rows_version(v))
            .virtual_row_set_pos(move |i| Some((i + 1, Some(n))))
    } else {
        rows.h(n as f32 * ROW_H)
    };
    let mut scroll = col()
        .key("list/scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(4.0)
        .scroll(ScrollSpec::default())
        .child(rows)
        .child(el().h(if desktop { 16.0 } else { 140.0 }));
    if !v.rows_mounted {
        scroll = scroll.on_layout(|s: &mut State, _: [f32; 4]| {
            if let Panel::List(v) = &mut s.panel {
                v.rows_mounted = true;
            }
        });
    }
    c = c.child(scroll);
    c
}

/// A row's key, `row/<record index>`: short enough that Rune keeps it inline, so the keys of a
/// list of hundreds cost no allocation each time the list mounts or reorders.
struct RowKey {
    buf: [u8; 14],
    len: usize,
}

impl RowKey {
    fn of(record: u32) -> RowKey {
        let mut buf = [0u8; 14];
        buf[..4].copy_from_slice(b"row/");
        let mut digits = [0u8; 10];
        let (mut n, mut d) = (record, 0);
        loop {
            digits[d] = b'0' + (n % 10) as u8;
            d += 1;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        for (j, b) in digits[..d].iter().rev().enumerate() {
            buf[4 + j] = *b;
        }
        RowKey { buf, len: 4 + d }
    }

    fn as_str(&self) -> &str {
        std::str::from_utf8(&self.buf[..self.len]).unwrap_or("row/")
    }
}

/// Changes when the rows or what they show change, so built rows are rebuilt.
fn rows_version(v: &ListView) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.query.kind.hash(&mut h);
    v.query.q.hash(&mut h);
    format!("{:?}{:?}", v.query.filters, v.query.sort).hash(&mut h);
    v.out.rows.len().hash(&mut h);
    v.query.unknown.hash(&mut h);
    h.finish()
}

fn header(s: &State, k: K, v: &ListView, desktop: bool) -> El {
    let list = v.kind();
    let total = v.records.items.len();
    let shown = v.out.rows.len();
    let count = format!(
        "{} of {}",
        format::thousands(shown as f64),
        format::thousands(total as f64)
    );
    let title = row()
        .w_full()
        .px(12.0)
        .gap(10.0)
        .items_center()
        .child(
            kit::icon_button(k, "list/back", &icons::BACK, "Back").on_press(|s: &mut State| {
                s.go_back();
            }),
        )
        .child(
            text(list.title)
                .font(k.title())
                .color(k.ui.text_strong)
                .role("heading")
                .grow(1.0)
                .truncate(),
        )
        .child(
            text(count)
                .key("list/count")
                .font(k.label().features("'tnum' 1"))
                .color(k.ui.muted)
                .role("status")
                .live_region(rune::LiveRegion::Polite),
        );
    let mut c = col()
        .w_full()
        .gap(10.0)
        .pb(10.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.ui.rule_soft)
        .child(title)
        .child(field_row(s, k, v, desktop))
        .child(sorts(k, v));
    if !v.query.filters.is_empty() {
        c = c.child(active_filters(k, v));
    }
    if v.out.unknown > 0 {
        c = c.child(unknown_line(k, v));
    }
    c
}

fn field_row(s: &State, k: K, v: &ListView, desktop: bool) -> El {
    let noun = v.kind().title.to_lowercase();
    let field = text_input(&s.list_search, k.label())
        .key("list/search")
        .label(format!("Filter {noun} by name"))
        .placeholder(format!("Filter {noun}"), k.ui.muted)
        .color(k.ui.text)
        .grow(1.0)
        .pl(36.0)
        .pr(10.0)
        .on_edit(|s: &mut State| &mut s.list_search)
        .on_input_change(|s: &mut State, _: &mut Tx| s.list_typed())
        .on_input_key(|s: &mut State, e: &KeyEvent, tx: &mut Tx| match e.key {
            Key::Down | Key::Enter => {
                if let Some(r) = view_of(s).and_then(|v| v.out.rows.first()) {
                    tx.focus(RowKey::of(r.i).as_str(), true);
                }
                true
            }
            Key::Escape if !s.list_search.text.is_empty() => {
                s.list_search = rune::TextEdit::new("");
                s.list_typed();
                true
            }
            _ => false,
        });
    let boxed = row()
        .key("list/search-box")
        .grow(1.0)
        .h(40.0)
        .items_center()
        .radius(k.radii().plate + 4.0)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .focus_within_ring(2.0, 0.0, k.ui.rule_focus)
        .child(
            el().absolute(11.0, 11.0)
                .child(glyph(&icons::SEARCH, 18.0, k.ui.muted)),
        )
        .child(field);
    let n = v.query.filters.len();
    let _ = desktop;
    let open = s.filters_open;
    let label = if n == 0 {
        "Filters".to_owned()
    } else {
        format!("Filters · {n}")
    };
    let filters = row()
        .key("list/filters")
        .h(40.0)
        .px(12.0)
        .gap(7.0)
        .items_center()
        .radius(k.radii().plate + 4.0)
        .fill(if open { k.ui.text } else { k.ui.raised })
        .hover_fill(if open {
            k.ui.text_strong
        } else {
            k.ui.raised_hover
        })
        .border(1.0, k.ui.rule)
        .press_scale(0.97)
        .role("button")
        .expanded(open)
        .label(if n == 0 {
            "Filters".to_owned()
        } else {
            format!("Filters, {n} on")
        })
        .help_keys(["F"])
        .focusable(true)
        .on_press(|s: &mut State| s.filters_open = !s.filters_open)
        .child(glyph(
            &icons::FILTER,
            16.0,
            if open { k.ui.page } else { k.ui.text2 },
        ))
        .child(
            text(label)
                .font(k.style(1, Weight::Emphasis))
                .color(if open { k.ui.page } else { k.ui.text }),
        );
    row()
        .w_full()
        .px(12.0)
        .gap(8.0)
        .items_center()
        .child(boxed)
        .child(filters)
}

fn sorts(k: K, v: &ListView) -> El {
    let mut r = row()
        .key("list/sorts")
        .w_full()
        .gap(6.0)
        .px(12.0)
        .items_center()
        .flex_wrap()
        .role("radiogroup")
        .label("Sort");
    r = r.child(text("Sort").font(k.small()).color(k.ui.subtle).mr(2.0));
    for (i, qs) in v.kind().sorts.iter().enumerate() {
        let on = v.query.sort.key.as_deref() == qs.key
            && (qs.key.is_none() || v.query.sort.desc == qs.desc);
        let qs = *qs;
        r = r.child(
            el().key(format!("sort/{i}"))
                .h(32.0)
                .px(10.0)
                .center()
                .radius(k.radii().plate)
                .fill(if on {
                    k.ui.raised_hover
                } else {
                    k.ui.raised.alpha(0.0)
                })
                .hover_fill(k.ui.raised)
                .border(1.0, if on { k.ui.rule_strong } else { k.ui.rule_soft })
                .role("radio")
                .checked(on)
                .label(format!("Sort by {}", qs.label.to_lowercase()))
                .focusable(true)
                .motion(k.snappy())
                .on_press(move |s: &mut State| {
                    s.change_list(|q| {
                        q.sort = browse::Sort {
                            key: qs.key.map(str::to_owned),
                            desc: qs.desc,
                        }
                    })
                })
                .child(
                    text(qs.label)
                        .font(k.style(0, if on { Weight::Emphasis } else { Weight::Body }))
                        .color(if on { k.ui.text_strong } else { k.ui.muted }),
                ),
        );
    }
    let custom = v
        .query
        .sort
        .key
        .as_deref()
        .filter(|key| !v.kind().sorts.iter().any(|q| q.key == Some(*key)));
    if let Some(key) = custom {
        let label = v.facet(key).map_or(key.to_owned(), |f| f.label.clone());
        r = r.child(
            text(format!(
                "{label} {}",
                if v.query.sort.desc { "↓" } else { "↑" }
            ))
            .font(k.style(0, Weight::Emphasis))
            .color(k.ui.text_strong)
            .px(8.0),
        );
    }
    r
}

fn active_filters(k: K, v: &ListView) -> El {
    let mut wrap = row().w_full().px(12.0).gap(6.0).flex_wrap().items_center();
    for f in &v.query.filters {
        let label = v.facet(&f.key).map_or(f.key.as_str(), |x| x.label.as_str());
        let words = browse::describe(label, &f.cond);
        let key = f.key.clone();
        wrap = wrap.child(
            row()
                .key(format!("active/{key}"))
                .h(28.0)
                .pl(10.0)
                .pr(6.0)
                .gap(6.0)
                .items_center()
                .radius(k.radii().tag)
                .fill(k.ui.raised)
                .border(1.0, k.ui.rule_strong)
                .hover_fill(k.ui.raised_hover)
                .role("button")
                .label(format!("Remove filter {words}"))
                .focusable(true)
                .transition(Transition::scale(0.9).combined(Transition::opacity()))
                .on_press(move |s: &mut State| s.change_list(|q| q.set(&key, None)))
                .child(
                    text(words)
                        .font(k.style(0, Weight::Emphasis))
                        .color(k.ui.text),
                )
                .child(glyph(&icons::CLOSE, 12.0, k.ui.muted)),
        );
    }
    wrap.child(
        el().key("active/clear")
            .px(6.0)
            .py(4.0)
            .role("button")
            .label("Clear all filters")
            .focusable(true)
            .on_press(|s: &mut State| s.clear_filters())
            .child(
                text("Clear all")
                    .font(k.style(0, Weight::Emphasis))
                    .color(k.ui.muted),
            ),
    )
}

/// Records a filter's key is unknown for: said plainly, and offered back.
fn unknown_line(k: K, v: &ListView) -> El {
    let n = v.out.unknown;
    let keys: Vec<String> = v
        .query
        .filters
        .iter()
        .filter_map(|f| v.facet(&f.key))
        .filter(|f| f.unknown > 0)
        .map(|f| f.label.to_lowercase())
        .collect();
    let what = if keys.is_empty() {
        "a value".to_owned()
    } else {
        keys.join(" or ")
    };
    let (said, action) = if v.query.unknown {
        (
            format!("Including {n} with no {what} on record"),
            "Hide them",
        )
    } else {
        (
            format!("{n} more with no {what} on record. Unknown, not zero."),
            "Show them",
        )
    };
    let on = !v.query.unknown;
    row()
        .w_full()
        .px(14.0)
        .gap(8.0)
        .items_center()
        .child(kit::status_dot(k, "unknown"))
        .child(
            text(said)
                .font(k.small())
                .color(k.ui.subtle)
                .wrap()
                .grow(1.0),
        )
        .child(
            el().key("list/unknown")
                .px(6.0)
                .py(3.0)
                .role("switch")
                .checked(v.query.unknown)
                .label(action)
                .focusable(true)
                .on_press(move |s: &mut State| s.change_list(|q| q.unknown = on))
                .child(
                    text(action)
                        .font(k.style(0, Weight::Emphasis))
                        .color(k.ui.text2),
                ),
        )
}

fn empty(k: K, v: &ListView) -> El {
    let what = if v.query.q.trim().is_empty() {
        "Nothing matches these filters.".to_owned()
    } else {
        format!("Nothing called “{}”.", v.query.q.trim())
    };
    col()
        .w_full()
        .grow(1.0)
        .pt(48.0)
        .gap(14.0)
        .items_center()
        .child(text(what).font(k.body()).color(k.ui.muted))
        .child(
            kit::button(k, "list/empty-clear", "Clear filters", false).on_press(|s: &mut State| {
                s.list_search = rune::TextEdit::new("");
                s.change_list(|q| {
                    q.q.clear();
                    q.filters.clear();
                });
            }),
        )
}

// ---------------------------------------------------------------- rows

fn sub_line(v: &ListView, e: &Entity) -> String {
    v.kind()
        .sub
        .iter()
        .filter_map(|key| browse::value_text(e, key))
        .filter(|t| !t.is_empty() && t.len() < 60)
        .collect::<Vec<_>>()
        .join(", ")
}

/// A row built again only when it would show something else: its letters picked out by the
/// filter, the pointer or focus on it, its pick, the found count a set's row shows, the theme.
/// Nothing in it depends on where it sits (its place in the set comes from the list, its keys
/// find it by record), so a frame that moves the map, another row, or the order of the rows
/// reuses it as it is.
fn kept_row(s: &State, k: K, v: &ListView, i: usize) -> El {
    let (Some(r), Some(e)) = (v.out.rows.get(i), v.item(i)) else {
        return el();
    };
    let progress = matches!(v.kind().metric, Metric::Progress);
    let version = (
        &r.ranges,
        s.hover.as_deref() == Some(e.id.as_str()),
        s.is_picked(&e.id),
        s.picked.is_empty(),
        s.is_desktop(),
        progress.then_some(&s.found),
        (k.t.id(), k.still, k.blur),
    );
    rune::memo(format!("row/{}", e.id), version, || list_row(s, k, v, i))
}

#[cfg(test)]
thread_local! {
    /// Rows built, for the tests that count them.
    pub static ROWS_BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn list_row(s: &State, k: K, v: &ListView, i: usize) -> El {
    #[cfg(test)]
    ROWS_BUILT.with(|c| c.set(c.get() + 1));
    let (Some(r), Some(e)) = (v.out.rows.get(i), v.item(i)) else {
        return el();
    };
    let id = e.id.clone();
    let hovered = s.hover.as_deref() == Some(id.as_str());
    let comparable = v.query.kind != browse::CATEGORY;
    let sub = sub_line(v, e);
    let (id_press, id_hover, id_focus) = (id.clone(), id.clone(), id.clone());
    let mut r_el = row()
        .key(RowKey::of(r.i).as_str())
        .w_full()
        .h(ROW_H)
        .px(10.0)
        .gap(12.0)
        .items_center()
        .radius(k.radii().plate + 4.0)
        .fill(if hovered {
            k.ui.rule_soft
        } else {
            k.ui.rule_soft.alpha(0.0)
        })
        .hover_fill(k.ui.rule_soft)
        .press_fill(k.ui.lit)
        .focus_ring(2.0, -2.0, k.ui.rule_focus)
        .role("listitem")
        .label(format!("{}, {sub}", e.name))
        .focusable(true)
        .on_press(move |s: &mut State| s.open_record(&id_press))
        .on_hover_change(move |s: &mut State, on: bool, _: &mut Tx| {
            s.set_hover(on.then(|| id_hover.clone()));
        })
        .on_focus_change(move |s: &mut State, on: bool, _: &mut Tx| {
            if on {
                s.set_hover(Some(id_focus.clone()));
            }
        })
        .on_key(row_keys(r.i));
    // The compare box shows while comparing, or on the row under the pointer or focus; its
    // slot stays on desktop so rows don't shift. Phones compare from the card.
    let comparing = !s.picked.is_empty();
    if comparable && (comparing || s.is_desktop()) {
        let shown = comparing || hovered;
        r_el = r_el.child(pick_box(s, k, e).opacity(if shown { 1.0 } else { 0.0 }));
    }
    let name = marked(k, &e.name, &r.ranges, k.body(), k.ui.text).truncate();
    let mut lines = col().grow(1.0).shrink().min_w(0.0).gap(3.0).child(name);
    if !sub.is_empty() {
        lines = lines.child(text(sub).font(k.small()).color(k.ui.muted).truncate());
    }
    r_el.child(lines).child(metric(s, k, v, e))
}

/// Up and Down move along the rows; Enter opens (the press does); C picks for comparing. The
/// row is found by its record, wherever the rows' order has put it since it was built.
fn row_keys(record: u32) -> impl Fn(&mut State, &KeyEvent, &mut Tx) -> bool + 'static {
    move |s: &mut State, e: &KeyEvent, tx: &mut Tx| {
        let Some(v) = view_of(s) else { return false };
        let Some(i) = v.out.rows.iter().position(|r| r.i == record) else {
            return false;
        };
        let to = match e.key {
            Key::Down => i + 1,
            Key::Up if i == 0 => {
                tx.focus("list/search", true);
                return true;
            }
            Key::Up => i - 1,
            Key::Home => 0,
            Key::End => v.out.rows.len().saturating_sub(1),
            Key::Text(ref t) if t.eq_ignore_ascii_case("c") => {
                if let Some(id) = v.item(i).map(|e| e.id.clone())
                    && v.query.kind != browse::CATEGORY
                {
                    s.toggle_pick(&id);
                }
                return true;
            }
            _ => return false,
        };
        let Some(r) = v.out.rows.get(to) else {
            return true;
        };
        let key = RowKey::of(r.i);
        tx.scroll_into_view(key.as_str());
        tx.focus(key.as_str(), true);
        true
    }
}

/// The box that adds a record to the comparison.
fn pick_box(s: &State, k: K, e: &Entity) -> El {
    let on = s.is_picked(&e.id);
    let id = e.id.clone();
    let b = el()
        .key(format!("pick/{}", e.id))
        .size(22.0, 22.0)
        .center()
        .radius(k.radii().tag + 1.0)
        .fill(if on {
            k.ui.text
        } else {
            k.ui.raised.alpha(0.0)
        })
        .border(1.5, if on { k.ui.text } else { k.ui.control })
        .hover_border(k.ui.rule_on)
        .motion(k.snappy())
        .role("checkbox")
        .checked(on)
        .label(format!("Compare {}", e.name))
        .help("Compare (C)")
        .focusable(true)
        .on_press(move |s: &mut State| s.toggle_pick(&id));
    // Unpicked, the box holds nothing: no empty child for every row to lay out.
    if on {
        b.child(glyph(&icons::CHECK, 14.0, k.ui.page))
    } else {
        b
    }
}

fn metric(s: &State, k: K, v: &ListView, e: &Entity) -> El {
    let num = |key: &str| {
        atlas_core::queries::facets::fact_of(e, key)
            .and_then(|v| atlas_core::queries::facets::number_of(&v))
    };
    let unknown = || {
        text("Unknown")
            .font(k.small())
            .color(k.ui.faint)
            .help("No source records it yet")
    };
    let figure = |t: String| {
        text(t)
            .font(k.strong().features("'tnum' 1"))
            .color(k.ui.text_strong)
    };
    let tone = k.tone(v.kind().tone);
    match v.kind().metric {
        Metric::None => el(),
        Metric::Rating(key) => match num(key) {
            Some(n) => col()
                .w(64.0)
                .gap(5.0)
                .items_end()
                .child(figure(format!("{n:.1}")))
                .child(bar(k, (n / 10.0) as f32, k.ui.text3, 2.0)),
            None => unknown(),
        },
        Metric::Money(lo, hi) => match (num(lo), hi.and_then(num)) {
            (Some(a), Some(b)) if a != b => figure(format::money_range(a, b)),
            (Some(a), _) => figure(format::money(a)),
            (None, Some(b)) => figure(format!("up to {}", format::money(b))),
            (None, None) => unknown(),
        },
        Metric::Count(key, word) => match num(key) {
            Some(n) => trailing(k, format!("{} {word}", format::thousands(n))),
            None => unknown(),
        },
        Metric::Chapter => match format::chapter_of(e).0 {
            Some(c) => trailing(k, format!("Ch {c}")),
            None => unknown(),
        },
        Metric::Progress => {
            let set = e.id.trim_start_matches("collectible:");
            let total = s.category(set).map_or_else(
                || num("total").unwrap_or(0.0),
                |c| c.total.unwrap_or(c.count).get(),
            ) as usize;
            let found = s.found_in(set).min(total);
            if total == 0 {
                return unknown();
            }
            col()
                .w(64.0)
                .gap(5.0)
                .items_end()
                .child(trailing(k, format!("{found}/{total}")))
                .child(bar(k, found as f32 / total as f32, tone, 2.0))
        }
    }
}

// ---------------------------------------------------------------- filters

/// Every facet's editor, the lead ones first.
pub fn filters(s: &State, k: K, v: &ListView) -> El {
    let mut c = col().key("filters").w_full().gap(4.0).pt(8.0);
    for f in v.records.facets.iter() {
        c = c.child(facet(s, k, v, f));
    }
    c.child(
        text("Counts are records with a sourced value. Unknown is never counted as zero.")
            .font(k.small())
            .color(k.ui.faint)
            .wrap()
            .px(16.0)
            .pt(8.0),
    )
}

/// The filters as their own glass panel beside the list (desktop).
pub fn filters_aside(s: &State, k: K, v: &ListView, h: f32) -> El {
    let r = k.radii().panel;
    let head = row()
        .w_full()
        .px(16.0)
        .pt(14.0)
        .pb(10.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.ui.rule_soft)
        .child(
            text("Filters")
                .font(k.heading())
                .color(k.ui.text_strong)
                .role("heading")
                .grow(1.0),
        )
        .child(
            kit::icon_button(k, "filters/close", &icons::CLOSE, "Close filters")
                .on_press(|s: &mut State| s.filters_open = false),
        );
    kit::glass(
        col()
            .key("filters/aside")
            .absolute(
                crate::model::PANEL_MARGIN * 2.0 + crate::model::PANEL_W,
                crate::model::PANEL_MARGIN,
            )
            .w(FILTERS_W)
            .h((h - 2.0 * crate::model::PANEL_MARGIN).min(860.0))
            .clip_rounded(r)
            .role("region")
            .label(format!("Filter {}", v.kind().title.to_lowercase()))
            .transition(
                Transition::offset(-24.0, 0.0)
                    .combined(Transition::opacity())
                    .combined(Transition::scale(0.98)),
            )
            .child(head)
            .child(
                col()
                    .key("filters/scroll")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(ScrollSpec::default())
                    .child(filters(s, k, v).pb(20.0)),
            ),
        k,
        r,
    )
}

/// The filters panel's width.
pub const FILTERS_W: f32 = 340.0;

fn facet(s: &State, k: K, v: &ListView, f: &Facet) -> El {
    let total = f.known + f.unknown;
    let active = v.query.filter(&f.key).is_some();
    let key = f.key.clone();
    let mut head = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            text(f.label.clone())
                .font(k.strong())
                .color(k.ui.text)
                .grow(1.0)
                .truncate(),
        )
        .child(
            text(if f.unknown == 0 {
                format!("all {total}")
            } else {
                format!("{} of {total} known", f.known)
            })
            .font(k.small().features("'tnum' 1"))
            .color(k.ui.faint)
            .help(format!(
                "{} records have a sourced value; {} are unknown",
                f.known, f.unknown
            )),
        );
    if active {
        let key = key.clone();
        head = head.child(
            el().key(format!("facet/{}/reset", f.key))
                .px(4.0)
                .role("button")
                .label(format!("Reset {}", f.label))
                .focusable(true)
                .on_press(move |s: &mut State| s.change_list(|q| q.set(&key, None)))
                .child(
                    text("Reset")
                        .font(k.style(0, Weight::Emphasis))
                        .color(k.ui.text2),
                ),
        );
    }
    let sortable = matches!(f.kind, FacetKind::Range { .. });
    if sortable {
        let on = v.query.sort.key.as_deref() == Some(f.key.as_str());
        let desc = v.query.sort.desc;
        let key = key.clone();
        head = head.child(
            el().key(format!("facet/{}/sort", f.key))
                .size(26.0, 26.0)
                .center()
                .radius(k.radii().plate)
                .fill(if on {
                    k.ui.raised_hover
                } else {
                    k.ui.raised.alpha(0.0)
                })
                .hover_fill(k.ui.raised)
                .role("button")
                .label(format!("Sort by {}", f.label.to_lowercase()))
                .help(if on && desc {
                    "Sort lowest first"
                } else {
                    "Sort highest first"
                })
                .focusable(true)
                .on_press(move |s: &mut State| {
                    let key = key.clone();
                    s.change_list(move |q| {
                        let desc = !(q.sort.key.as_deref() == Some(key.as_str()) && q.sort.desc);
                        q.sort = browse::Sort {
                            key: Some(key),
                            desc,
                        };
                    })
                })
                .child(
                    text(if on && !desc { "↑" } else { "↓" })
                        .font(k.style(1, Weight::Emphasis))
                        .color(if on { k.ui.text_strong } else { k.ui.subtle }),
                ),
        );
    }
    let editor = match &f.kind {
        FacetKind::Choice { values } => choice(s, k, v, f, values),
        FacetKind::Toggle { .. } => toggle(k, v, f),
        FacetKind::Range { .. } if browse::is_steps(&f.kind) => steps(k, v, f),
        FacetKind::Range { min, max, whole } => range(k, v, f, (*min, *max), *whole),
    };
    col()
        .key(format!("facet/{}", f.key))
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(10.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.ui.rule_soft)
        .role("group")
        .label(f.label.clone())
        .child(head)
        .child(editor)
}

fn check_row(k: K, key: String, label: String, count: usize, on: bool) -> El {
    let dim = count == 0 && !on;
    row()
        .key(key)
        .w_full()
        .h(30.0)
        .gap(10.0)
        .items_center()
        .radius(k.radii().plate)
        .hover_fill(k.ui.rule_soft)
        .role("checkbox")
        .checked(on)
        .label(format!("{label}, {count}"))
        .focusable(true)
        .opacity(if dim { 0.5 } else { 1.0 })
        .child(
            el().size(18.0, 18.0)
                .center()
                .radius(k.radii().tag)
                .fill(if on {
                    k.ui.text
                } else {
                    k.ui.raised.alpha(0.0)
                })
                .border(1.5, if on { k.ui.text } else { k.ui.control })
                .motion(k.snappy())
                .child(if on {
                    glyph(&icons::CHECK, 12.0, k.ui.page)
                } else {
                    el()
                }),
        )
        .child(
            text(label)
                .font(k.label())
                .color(if on { k.ui.text_strong } else { k.ui.text2 })
                .grow(1.0)
                .truncate(),
        )
        .child(trailing(k, format::thousands(count as f64)))
}

/// A facet's counts by lowercased value, from the list's stats (worked out once per query).
fn facet_counts<'a>(v: &'a ListView, key: &str) -> Cow<'a, HashMap<String, usize>> {
    match v.stats().counts(key) {
        Some(counts) => Cow::Borrowed(counts),
        None => Cow::Owned(browse::choice_counts(&v.records.items, &v.query, key)),
    }
}

/// Values shown before "All".
const CHOICES_SHOWN: usize = 6;

fn choice(
    s: &State,
    k: K,
    v: &ListView,
    f: &Facet,
    values: &[atlas_core::queries::facets::FacetValue],
) -> El {
    let counts = facet_counts(v, &f.key);
    let chosen: Vec<String> = match v.query.filter(&f.key) {
        Some(Cond::AnyOf(vals)) => vals.iter().map(|v| v.to_lowercase()).collect(),
        _ => Vec::new(),
    };
    let open = v.editing.as_deref() == Some(f.key.as_str());
    let mut c = col().w_full().gap(0.0);
    // What is chosen first, then what the other filters leave most of.
    let mut values: Vec<&atlas_core::queries::facets::FacetValue> = values.iter().collect();
    let rank = |v: &atlas_core::queries::facets::FacetValue| {
        let lower = v.value.to_lowercase();
        (
            !chosen.contains(&lower),
            std::cmp::Reverse(counts.get(&lower).copied().unwrap_or(0)),
        )
    };
    values.sort_by_key(|v| rank(v));
    let shown = if open {
        values.len()
    } else {
        CHOICES_SHOWN.min(values.len())
    };
    for value in &values[..shown] {
        let lower = value.value.to_lowercase();
        let on = chosen.contains(&lower);
        let n = counts.get(&lower).copied().unwrap_or(0);
        let (key, val) = (f.key.clone(), value.value.clone());
        c = c.child(
            check_row(
                k,
                format!("facet/{}/{}", f.key, value.value),
                browse::capitalise(&value.value),
                n,
                on,
            )
            .on_press(move |s: &mut State| s.change_list(|q| q.toggle_value(&key, &val))),
        );
    }
    if values.len() > CHOICES_SHOWN {
        let key = f.key.clone();
        let label = if open {
            "Fewer".to_owned()
        } else {
            format!("All {}", values.len())
        };
        c = c.child(
            el().key(format!("facet/{}/more", f.key))
                .pt(4.0)
                .role("button")
                .expanded(open)
                .label(label.clone())
                .focusable(true)
                .on_press(move |s: &mut State| s.edit_facet(Some(key.clone())))
                .child(
                    text(label)
                        .font(k.style(0, Weight::Emphasis))
                        .color(k.ui.text2),
                ),
        );
    }
    let _ = s;
    c
}

fn segment(k: K, key: String, label: String, on: bool) -> El {
    el().key(key)
        .grow(1.0)
        .h(30.0)
        .center()
        .radius(k.radii().plate + 1.0)
        .fill(if on {
            k.ui.raised_hover
        } else {
            k.ui.raised.alpha(0.0)
        })
        .hover_fill(if on {
            k.ui.raised_hover
        } else {
            k.ui.rule_soft
        })
        .role("radio")
        .checked(on)
        .label(label.clone())
        .focusable(true)
        .motion(k.snappy())
        .child(
            text(label)
                .font(k.style(0, if on { Weight::Emphasis } else { Weight::Body }))
                .color(if on { k.ui.text_strong } else { k.ui.muted }),
        )
}

fn segmented(k: K, label: &str) -> El {
    row()
        .w_full()
        .padding(3.0)
        .gap(2.0)
        .radius(k.radii().plate + 4.0)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .role("radiogroup")
        .label(label.to_owned())
}

fn toggle(k: K, v: &ListView, f: &Facet) -> El {
    let now = match v.query.filter(&f.key) {
        Some(Cond::Is(b)) => Some(*b),
        _ => None,
    };
    let counts = facet_counts(v, &f.key);
    let n = |b: bool| {
        counts
            .get(if b { "true" } else { "false" })
            .copied()
            .unwrap_or(0)
    };
    let mut seg = segmented(k, &f.label);
    for (want, label) in [
        (None, "Any".to_owned()),
        (Some(true), format!("Yes · {}", n(true))),
        (Some(false), format!("No · {}", n(false))),
    ] {
        let key = f.key.clone();
        seg = seg.child(
            segment(k, format!("facet/{}/{:?}", f.key, want), label, now == want)
                .on_press(move |s: &mut State| s.change_list(|q| q.set(&key, want.map(Cond::Is)))),
        );
    }
    seg
}

/// A few whole steps (chapters 1–5): any of them.
fn steps(k: K, v: &ListView, f: &Facet) -> El {
    let FacetKind::Range { min, max, .. } = f.kind else {
        return el();
    };
    let chosen: Vec<String> = match v.query.filter(&f.key) {
        Some(Cond::AnyOf(vals)) => vals.clone(),
        _ => Vec::new(),
    };
    let counts = facet_counts(v, &f.key);
    let mut seg = segmented(k, &f.label);
    let mut n = min;
    while n <= max + 1e-9 {
        let value = format!("{n:.0}");
        let on = chosen.contains(&value);
        let count = counts.get(&value).copied().unwrap_or(0);
        let (key, val) = (f.key.clone(), value.clone());
        seg = seg.child(
            segment(k, format!("facet/{}/{value}", f.key), value.clone(), on)
                .label(format!("{} {value}, {count}", f.label))
                .opacity(if count == 0 && !on { 0.45 } else { 1.0 })
                .on_press(move |s: &mut State| s.change_list(|q| q.toggle_value(&key, &val))),
        );
        n += 1.0;
    }
    seg
}

fn round_to(n: f64, whole: bool) -> f64 {
    if whole {
        n.round()
    } else {
        (n * 10.0).round() / 10.0
    }
}

/// A range: the known values' histogram over a two-thumb slider.
fn range(k: K, v: &ListView, f: &Facet, (lo, hi): (f64, f64), whole: bool) -> El {
    let (min, max) = match v.query.filter(&f.key) {
        Some(Cond::Range { min, max }) => (*min, *max),
        _ => (None, None),
    };
    let a = min.unwrap_or(lo).clamp(lo, hi);
    let b = max.unwrap_or(hi).clamp(lo, hi);
    let span = (hi - lo).max(1e-9);
    let bins: Cow<'_, [usize]> = match v.stats().bins(&f.key) {
        Some(bins) => Cow::Borrowed(bins),
        None => Cow::Owned(browse::histogram(
            &v.records.items,
            &v.query,
            &f.key,
            (lo, hi),
            BINS,
        )),
    };
    let tallest = bins.iter().copied().max().unwrap_or(0).max(1) as f32;
    let tone = k.tone(v.kind().tone);
    let mut hist = row().w_full().h(34.0).gap(2.0).items_end().a11y_hidden();
    for (i, n) in bins.iter().enumerate() {
        let mid = lo + span * (i as f64 + 0.5) / BINS as f64;
        let inside = mid >= a - 1e-9 && mid <= b + 1e-9;
        let h = if *n == 0 {
            2.0
        } else {
            4.0 + 30.0 * (*n as f32 / tallest)
        };
        hist = hist.child(
            el().grow(1.0)
                .h(h)
                .radius(1.5)
                .fill(if inside { tone } else { k.ui.track })
                .motion(k.snappy()),
        );
    }
    let fa = ((a - lo) / span) as f32;
    let fb = ((b - lo) / span) as f32;
    let key = f.key.clone();
    let unit = f.unit.clone().unwrap_or_default();
    let show = move |n: f64| {
        let n = round_to(n, whole);
        if unit == "$" {
            format::money(n)
        } else if whole {
            format::thousands(n)
        } else {
            format!("{n:.1}")
        }
    };
    let track = el()
        .key(format!("facet/{}/track", f.key))
        .w_full()
        .h(28.0)
        .on_drag(move |s: &mut State, d: &mut Drag, tx: &mut Tx| {
            let t = (d.x / d.w.max(1.0)).clamp(0.0, 1.0) as f64;
            let value = round_to(lo + t * span, whole);
            if d.phase == Phase::Down {
                // Grab the nearer thumb.
                d.data = if (t - fa as f64).abs() <= (t - fb as f64).abs() {
                    0.0
                } else {
                    1.0
                };
            }
            let low = d.data == 0.0;
            let key = key.clone();
            s.change_list(move |q| {
                let (mut min, mut max) = match q.filter(&key) {
                    Some(Cond::Range { min, max }) => (*min, *max),
                    _ => (None, None),
                };
                if low {
                    min = (value > lo + 1e-9).then_some(value.min(max.unwrap_or(hi)));
                } else {
                    max = (value < hi - 1e-9).then_some(value.max(min.unwrap_or(lo)));
                }
                q.set(&key, Some(Cond::Range { min, max }));
            });
            tx.instant();
        })
        .child(
            el().absolute(0.0, 12.0)
                .w_full()
                .h(4.0)
                .radius(2.0)
                .fill(k.ui.track),
        )
        .child(
            el().absolute(0.0, 12.0).w_full().h(4.0).child(
                el().absolute_frac(fa, 0.0)
                    .w_frac((fb - fa).max(0.0))
                    .h_full()
                    .radius(2.0)
                    .fill(k.ui.text2),
            ),
        )
        .child(thumb(k, f, 0, fa, a, (lo, hi), whole))
        .child(thumb(k, f, 1, fb, b, (lo, hi), whole));
    let labels = row()
        .w_full()
        .child(
            text(show(a))
                .font(k.small().features("'tnum' 1"))
                .color(if min.is_some() {
                    k.ui.text_strong
                } else {
                    k.ui.muted
                })
                .grow(1.0),
        )
        .child(
            text(show(b))
                .font(k.small().features("'tnum' 1"))
                .color(if max.is_some() {
                    k.ui.text_strong
                } else {
                    k.ui.muted
                }),
        );
    col()
        .w_full()
        .gap(4.0)
        .child(hist)
        .child(track)
        .child(labels)
}

/// One thumb of a range: focusable, arrows step it.
fn thumb(k: K, f: &Facet, which: u8, at: f32, value: f64, (lo, hi): (f64, f64), whole: bool) -> El {
    let key = f.key.clone();
    let step = if whole {
        1.0
    } else {
        ((hi - lo) / 50.0).max(0.1)
    };
    let name = if which == 0 { "Lowest" } else { "Highest" };
    el().key(format!("facet/{}/thumb/{which}", f.key))
        .absolute_frac(at, 0.0)
        .ml(-11.0)
        .mt(3.0)
        .size(22.0, 22.0)
        .radius(11.0)
        .fill(k.ui.text_strong)
        .border(2.0, k.ui.sheet)
        .shadow(2.0, 6.0, k.ui.shadow)
        .hover_scale(1.12)
        .role("slider")
        .label(format!("{name} {}", f.label.to_lowercase()))
        .range_value(value, lo, hi)
        .focusable(true)
        .focus_ring(2.0, 2.0, k.ui.rule_focus)
        .on_key(move |s: &mut State, e: &KeyEvent, _: &mut Tx| {
            let by = match e.key {
                Key::Left | Key::Down => -step,
                Key::Right | Key::Up => step,
                _ => return false,
            };
            let key = key.clone();
            s.change_list(move |q| {
                let (mut min, mut max) = match q.filter(&key) {
                    Some(Cond::Range { min, max }) => (*min, *max),
                    _ => (None, None),
                };
                if which == 0 {
                    let n = round_to((min.unwrap_or(lo) + by).clamp(lo, max.unwrap_or(hi)), whole);
                    min = (n > lo + 1e-9).then_some(n);
                } else {
                    let n = round_to((max.unwrap_or(hi) + by).clamp(min.unwrap_or(lo), hi), whole);
                    max = (n < hi - 1e-9).then_some(n);
                }
                q.set(&key, Some(Cond::Range { min, max }));
            });
            true
        })
}

// ---------------------------------------------------------------- the comparison tray

/// Over the map while records are picked: their names and "Compare".
pub fn tray(s: &State, k: K, desktop: bool, w: f32, bottom: f32) -> El {
    let names: Vec<String> = s
        .picked
        .iter()
        .map(|id| {
            s.atlas
                .as_ref()
                .and_then(|a| a.entity(id).ok())
                .map_or_else(|| id.clone(), |d| d.entity.name)
        })
        .collect();
    let mut people = row().gap(6.0).items_center().grow(1.0).shrink().min_w(0.0);
    for (id, name) in s.picked.iter().zip(&names) {
        let id = id.clone();
        people = people.child(
            row()
                .key(format!("tray/{id}"))
                .h(28.0)
                .pl(10.0)
                .pr(6.0)
                .gap(6.0)
                .items_center()
                .radius(k.radii().tag)
                .fill(k.ui.raised)
                .border(1.0, k.ui.rule)
                .role("button")
                .label(format!("Take {name} out"))
                .focusable(true)
                .transition(Transition::scale(0.85).combined(Transition::opacity()))
                .on_press(move |s: &mut State| s.toggle_pick(&id))
                .child(
                    text(name.clone())
                        .font(k.style(0, Weight::Emphasis))
                        .color(k.ui.text)
                        .truncate(),
                )
                .child(glyph(&icons::CLOSE, 11.0, k.ui.muted)),
        );
    }
    let n = s.picked.len();
    let go = kit::button(
        k,
        "tray/compare",
        &if n < 2 {
            "Pick one more".to_owned()
        } else {
            format!("Compare {n}")
        },
        n >= 2,
    )
    .h(36.0)
    .on_press(|s: &mut State| {
        if s.picked.len() >= 2 {
            s.open_compare();
        }
    });
    let clear = kit::icon_button(k, "tray/clear", &icons::CLOSE, "Clear the comparison")
        .size(32.0, 32.0)
        .on_press(|s: &mut State| s.clear_picked());
    let width = if desktop {
        560.0f32.min(w - 48.0)
    } else {
        w - 16.0
    };
    let x = if desktop {
        let left = crate::model::PANEL_W + 2.0 * crate::model::PANEL_MARGIN;
        left + (w - left - width) / 2.0
    } else {
        8.0
    };
    kit::glass_plate(
        row()
            .key("tray")
            .absolute(x, bottom)
            .w(width)
            .h(52.0)
            .pl(12.0)
            .pr(8.0)
            .gap(8.0)
            .items_center()
            .role("region")
            .label("Comparison")
            .transition(Transition::offset(0.0, 24.0).combined(Transition::opacity()))
            .child(glyph(&icons::COMPARE, 18.0, k.ui.text2))
            .child(people)
            .child(go)
            .child(clear),
        k,
        k.radii().panel,
    )
}
