//! The view: the map (or the world) under everything, the panel (a side panel on desktop, a
//! bottom sheet on phones), the HUD buttons and the toast.

pub mod chrome;
pub mod compare;
pub mod kit;
pub mod list;
pub mod palette;
pub mod panel;
#[cfg(test)]
mod tests;

use atlas_map::map_view;
use atlas_theme::Weight;
use rune::{Cx, Drag, El, Phase, PointerButton, ScrollSpec, Tx, col, el, row, text, text_input};

use crate::icons;
use crate::model::{Load, Mode, PANEL_MARGIN, PANEL_W, Panel, State};
use crate::sheet::{self, Snap};
use kit::{K, glyph};

/// The effect slots' marks: the compositor paints the map into one and the world into the other.
pub const MAP_MARK: u32 = 0x2D;
pub const WORLD_MARK: u32 = 0x3D;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    kit::set_prefs(
        cx.is_reduced_motion(),
        cx.blur_allowed() && !cx.system_reduced_transparency(),
    );
    let k = K::of(s);
    let (w, h) = cx.window_size();
    let desktop = w >= crate::model::DESKTOP_MIN_WIDTH;
    let mut root = el()
        .key("atlas")
        .w_full()
        .h_full()
        .fill(k.ui.page)
        .on_layout(|s: &mut State, r: [f32; 4]| {
            if s.window != [r[2], r[3]] {
                s.set_window(r[2], r[3]);
            }
        })
        .child(stage(s, k, desktop));
    // Everything over the map is built again only when what it shows changes: a frame of a
    // panning map reuses the panel, its rows and the HUD as they are (their layout and paint
    // too), so the map is all such a frame pays for.
    let version = ui_version(s, k, w, h);
    root = root.child(if desktop {
        rune::memo("panel", version, || side_panel(s, k, h))
    } else {
        rune::memo("sheet", version, || bottom_sheet(s, k, h))
    });
    if desktop
        && s.filters_open
        && let Panel::List(v) = &s.panel
    {
        root = root.child(rune::memo("filters/aside", version, || {
            list::filters_aside(s, k, v, h)
        }));
    }
    let world = (s.mode == Mode::World).then(|| (s.world.hours.to_bits(), s.world.drone()));
    root = root.child(rune::memo("hud", (version, world), || chrome::hud(s, k)));
    if !s.picked.is_empty() && !matches!(s.panel, Panel::Compare(_)) && s.mode == Mode::Map {
        let bottom = if desktop {
            h - 52.0 - 20.0
        } else {
            let shown = sheet::visible(s.sheet, h, sheet::PEEK);
            h - shown - 52.0 - 10.0
        };
        root = root.child(rune::memo("tray", version, || {
            list::tray(s, k, desktop, w, bottom)
        }));
    }
    if s.picking_me {
        root = root.child(pill(k, "Tap where you are", desktop, w));
    }
    if let Some((toast, _)) = &s.toast {
        root = root.child(toast_el(k, toast, desktop));
    }
    if let Some(p) = &s.palette {
        root = root.child(palette::palette(s, k, p, w, h, desktop));
    }
    root
}

/// A digest of everything the panel, the filters, the HUD and the tray read, apart from the map:
/// the memos over them build again when it changes. Their handlers capture only ids and the
/// window's size. A field the panel starts to read belongs here, or the panel goes stale while
/// the map moves (`tests::memos_never_go_stale` drives the app through its panels to check).
pub fn ui_version(s: &State, k: K, w: f32, h: f32) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut d = std::collections::hash_map::DefaultHasher::new();
    let point = |p: &Option<atlas_core::model::Point>| p.map(|p| (p.x.to_bits(), p.y.to_bits()));
    (
        k.t.id(),
        k.still,
        k.blur,
        w.to_bits(),
        h.to_bits(),
        s.theme.id(),
    )
        .hash(&mut d);
    (s.window[0].to_bits(), s.window[1].to_bits()).hash(&mut d);
    (&s.load, s.mode, &s.search, &s.list_search, s.filters_open).hash(&mut d);
    if let Some(l) = &s.live {
        (&l.query, l.focus, l.near_me, l.items.len(), l.search.total).hash(&mut d);
    }
    panel_digest(&s.panel, &mut d);
    (s.back.len(), s.sheet, s.sheet_drag.map(f32::to_bits)).hash(&mut d);
    (&s.found, point(&s.me), s.picking_me, &s.hidden, s.chapter).hash(&mut d);
    (&s.recent, s.all_sets, &s.picked, &s.hover, &s.disclosed).hash(&mut d);
    if let Some(r) = &s.route {
        (r.distance, r.seconds, r.path.len(), &r.steps).hash(&mut d);
    }
    (&s.hunt, &s.hunt_target, s.hunt_hits.len()).hash(&mut d);
    s.hunt_hits.first().map(|h| &h.place.id).hash(&mut d);
    let c = &s.chrome;
    (c.theme_explicit, c.sources_open, c.touch_hint_seen).hash(&mut d);
    (s.after_me.is_some(), s.next_after_me.is_some()).hash(&mut d);
    (s.palette.is_some(), s.palette_recent.len()).hash(&mut d);
    d.finish()
}

/// The open panel: which it is, and what changes in it while it stays open (a list's query, a
/// chapter's plan). What a panel holds otherwise follows from these and the state hashed beside.
fn panel_digest(p: &Panel, d: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    panel_key(p).hash(d);
    match p {
        Panel::Place(p) => {
            p.entities.len().hash(d);
            p.preview
                .as_ref()
                .map(|r| (r.distance, r.seconds, r.path.len()))
                .hash(d);
        }
        Panel::Ranking(r) => (r.page.total, r.leaders.len()).hash(d),
        Panel::Plan(p) => (&p.goal, p.sections.len()).hash(d),
        Panel::List(v) => {
            let q = &v.query;
            (&q.q, q.unknown, format!("{:?}{:?}", q.filters, q.sort)).hash(d);
            (&v.editing, v.out.rows.len(), v.out.unknown, v.rows_mounted).hash(d);
        }
        Panel::Compare(c) => {
            c.kind.hash(d);
            c.items.iter().for_each(|i| i.entity.id.hash(d));
        }
        Panel::Home | Panel::Results | Panel::Entity(_) | Panel::Hunt => {}
    }
}

/// The map or the world, filling the window.
fn stage(s: &State, k: K, desktop: bool) -> El {
    let inner = match s.mode {
        Mode::Map => map_view(&s.map, MAP_MARK, |s: &mut State| &mut s.map),
        Mode::World => world_slot(s, k, desktop),
    };
    el().key("stage")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(s.map.scene.palette.water.rune())
        .child(inner)
}

fn world_slot(s: &State, k: K, desktop: bool) -> El {
    el().w_full()
        .h_full()
        .child(
            rune::effect(WORLD_MARK)
                .key("world")
                .w_full()
                .h_full()
                .label("The 3D world")
                .pointer_buttons([PointerButton::Secondary])
                .on_drag(|s: &mut State, d: &mut Drag, tx: &mut Tx| {
                    s.touch_hint_done();
                    s.world.on_drag(d, tx.button() == PointerButton::Secondary)
                })
                .on_wheel(|s: &mut State, e, _| s.world.on_wheel(&e))
                .on_magnify(|s: &mut State, e, _| {
                    s.touch_hint_done();
                    s.world.on_magnify(&e)
                })
                .on_rotate(|s: &mut State, e, _| s.world.on_rotate(&e)),
        )
        .child(chrome::world_hint(s, k, desktop))
}

/// The search field and the button beside it: where the player says where they are.
fn search_row(s: &State, k: K, desktop: bool) -> El {
    let hgt = if desktop { 44.0 } else { 48.0 };
    let field = text_input(
        &s.search,
        if desktop {
            k.label()
        } else {
            k.style(2, Weight::Body)
        },
    )
    .key("search")
    .label("Search Leonida")
    .placeholder("Search Leonida", k.ui.muted)
    .color(k.ui.text)
    .grow(1.0)
    .pl(42.0)
    .pr(36.0)
    .on_edit(|s: &mut State| &mut s.search)
    .on_input_change(|s: &mut State, _: &mut Tx| s.typed())
    .on_input_key(|s: &mut State, e: &rune::KeyEvent, tx: &mut Tx| {
        let by = match e.key {
            rune::Key::Escape => {
                tx.blur();
                s.go_back();
                return true;
            }
            // Shift+Enter frames every result; Enter opens the focused one.
            rune::Key::Enter if e.mods.shift => {
                s.submit();
                return true;
            }
            rune::Key::Enter => {
                s.open_focused();
                return true;
            }
            rune::Key::Down => 1,
            rune::Key::Up => -1,
            _ => return false,
        };
        s.results_move(by);
        if let Some(key) = s.focused_row_key() {
            tx.scroll_into_view(key);
        }
        true
    })
    .on_submit(|s: &mut State, _| s.open_focused());
    let clear = if s.search.text.is_empty() {
        let hint = if desktop {
            text("/")
                .font(k.small())
                .color(k.ui.subtle)
                .px(6.0)
                .py(1.0)
                .radius(k.radii().tag)
                .border(1.0, k.ui.rule)
        } else {
            el()
        };
        el().pin(None, Some((hgt - 20.0) / 2.0), Some(10.0), None)
            .child(hint)
            .a11y_hidden()
    } else {
        el().key("search/clear")
            .pin(None, Some((hgt - 28.0) / 2.0), Some(6.0), None)
            .size(28.0, 28.0)
            .center()
            .radius(14.0)
            .hover_fill(k.ui.rule_soft)
            .role("button")
            .label("Clear")
            .focusable(true)
            .on_press(|s: &mut State| s.home())
            .child(glyph(&icons::CLOSE, 14.0, k.ui.muted))
    };
    let field_box = row()
        .key("search/box")
        .grow(1.0)
        .h(hgt)
        .items_center()
        .radius(k.radii().plate)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .focus_within_ring(2.0, 0.0, k.ui.rule_focus)
        .child(el().absolute(13.0, (hgt - 18.0) / 2.0).child(glyph(
            &icons::SEARCH,
            18.0,
            k.ui.muted,
        )))
        .child(field)
        .child(clear);
    let me_label = if s.me.is_some() {
        "Move your position"
    } else {
        "Set your position"
    };
    let me_on = s.picking_me;
    let me = el()
        .key("me")
        .size(hgt, hgt)
        .center()
        .radius(k.radii().plate)
        .fill(if me_on { k.ui.signal } else { k.ui.raised })
        .hover_fill(if me_on {
            k.ui.signal_hover
        } else {
            k.ui.raised_hover
        })
        .border(1.0, k.ui.rule)
        .role("button")
        .checked(me_on)
        .label(me_label)
        .focusable(true)
        .on_press(|s: &mut State| s.toggle_pick_me())
        .child(glyph(
            &icons::LOCATE,
            20.0,
            if me_on {
                k.ui.on_signal
            } else if s.me.is_some() {
                k.ui.signal
            } else {
                k.ui.text2
            },
        ));
    row().w_full().gap(8.0).child(field_box).child(me)
}

fn status_line(s: &State) -> String {
    match (&s.load, &s.panel) {
        (Load::Loading(what), _) => format!("{what}…"),
        (Load::Failed(why), _) => format!("The atlas didn't load: {why}"),
        (_, Panel::Place(p)) => format!("{} open", p.detail.hit.place.name),
        (_, Panel::Entity(e)) => format!("{} open", e.entity.name),
        (_, Panel::Results) => s
            .live
            .as_ref()
            .map_or_else(String::new, |l| format!("{} places found", l.search.total)),
        _ => String::new(),
    }
}

/// The panel's scrolling content: the route, the body and the footer.
fn content(s: &State, k: K) -> El {
    let mut c = col().w_full().gap(18.0).pt(4.0).pb(28.0);
    if let Load::Loading(what) = &s.load {
        c = c.child(
            row()
                .px(16.0)
                .gap(10.0)
                .items_center()
                .child(
                    el().size(8.0, 8.0)
                        .radius(4.0)
                        .fill(k.ui.signal)
                        .looping(rune::LoopSpec::opacity(1.2, 0.0, 0.35, 1.0)),
                )
                .child(text(format!("{what}…")).font(k.label()).color(k.ui.muted)),
        );
        return c.child(kit::skeleton(k, 5));
    }
    if let Load::Failed(why) = &s.load {
        return c.child(
            text(format!(
                "The atlas didn't load ({why}). Reload to try again."
            ))
            .font(k.label())
            .color(k.ui.danger)
            .wrap()
            .px(16.0)
            .role("alert"),
        );
    }
    if let Some(route) = &s.route {
        c = c.child(panel::route_panel(k, route));
    }
    let body = el()
        .key(panel_key(&s.panel))
        .w_full()
        .child(panel::body(s))
        .transition(panel_transition(k));
    c.child(body)
}

fn panel_key(p: &Panel) -> String {
    match p {
        Panel::Home => "panel/home".into(),
        Panel::Results => "panel/results".into(),
        Panel::Place(p) => format!("panel/place/{}", p.detail.hit.place.id),
        Panel::Entity(e) => format!("panel/entity/{}", e.entity.id),
        Panel::Ranking(r) => format!("panel/ranking/{}", r.intent.id()),
        Panel::Plan(_) => "panel/plan".into(),
        Panel::Hunt => "panel/hunt".into(),
        Panel::List(l) => format!("panel/list/{}", l.query.kind),
        Panel::Compare(_) => "panel/compare".into(),
    }
}

/// The panel's body below the search: a list fills it with its own header and rows; anything
/// else scrolls.
fn body_region(s: &State, k: K, desktop: bool, bottom_pad: f32) -> El {
    if let (Panel::List(v), Load::Ready) = (&s.panel, &s.load) {
        let inline = !desktop && s.filters_open;
        return el()
            .key(panel_key(&s.panel))
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .transition(panel_transition(k))
            .child(list::list_body(s, k, v, desktop, inline).pb(bottom_pad));
    }
    col()
        .key(if desktop {
            "panel/scroll"
        } else {
            "sheet/scroll"
        })
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .pb(bottom_pad)
        .child(content(s, k))
}

/// How a panel's body arrives: a short rise and fade (a fade alone when movement is off).
fn panel_transition(k: K) -> rune::Transition {
    if k.still {
        rune::Transition::opacity()
    } else {
        rune::Transition::asymmetric(
            rune::Transition::offset(0.0, 12.0).combined(rune::Transition::opacity()),
            rune::Transition::opacity(),
        )
    }
}

fn side_panel(s: &State, k: K, h: f32) -> El {
    let r = k.radii().panel;
    let panel = col()
        .key("panel")
        .absolute(PANEL_MARGIN, PANEL_MARGIN)
        .w(s.panel_width())
        .h(h - 2.0 * PANEL_MARGIN)
        .motion(k.spring())
        .clip_rounded(r)
        .role("complementary")
        .label("Search and places")
        .child(
            col()
                .w_full()
                .padding(12.0)
                .gap(14.0)
                .child(chrome::wordmark(k))
                .child(search_row(s, k, true)),
        )
        .child(el().w_full().h(1.0).fill(k.ui.rule_soft))
        .child(body_region(s, k, true, 0.0))
        .child(el().w_full().h(1.0).fill(k.ui.rule_soft))
        .child(chrome::footer(s, k))
        .child(live_status(s));
    kit::glass(panel, k, r)
}

fn live_status(s: &State) -> El {
    text(status_line(s))
        .role("status")
        .live_region(rune::LiveRegion::Polite)
        .size(1.0, 1.0)
        .opacity(0.0)
}

/// The phone's sheet: the handle and search row always show; drag the top to move it.
fn bottom_sheet(s: &State, k: K, h: f32) -> El {
    let full = sheet::sheet_height(h);
    let rest = sheet::offset(s.sheet, h, sheet::PEEK);
    let y = match s.sheet_drag {
        Some(dy) => sheet::rubber(rest + dy, 0.0, sheet::offset(Snap::Peek, h, sheet::PEEK), h),
        None => rest,
    };
    let r = k.radii().sheet;
    let handle = el()
        .key("sheet/handle")
        .w_full()
        .h(26.0)
        .center()
        .role("button")
        .label(if s.sheet == Snap::Peek {
            "Show the list"
        } else {
            "Show the map"
        })
        .expanded(s.sheet != Snap::Peek)
        .focusable(true)
        .on_press(|s: &mut State| s.sheet = sheet::toggle(s.sheet))
        .on_drag(move |s: &mut State, d: &mut Drag, tx: &mut Tx| drag_sheet(s, d, tx, h))
        .child(el().size(36.0, 5.0).radius(2.5).fill(k.ui.rule_strong));
    let top = col()
        .key("sheet/top")
        .w_full()
        .pb(12.0)
        .px(12.0)
        .child(handle)
        .child(search_row(s, k, false))
        .child(if s.sheet == Snap::Peek && matches!(s.panel, Panel::Home) {
            chrome::peek_row(s, k)
        } else {
            el()
        })
        .on_drag(move |s: &mut State, d: &mut Drag, tx: &mut Tx| drag_sheet(s, d, tx, h));
    let mut sheet_el = col()
        .key("sheet")
        .absolute(0.0, sheet::TOP_GAP + y)
        .w_full()
        .h(full)
        .corners([r, r, 0.0, 0.0])
        .role("complementary")
        .label("Search and places")
        .child(top)
        .child(body_region(
            s,
            k,
            false,
            sheet::offset(s.sheet, h, sheet::PEEK),
        ))
        .child(live_status(s));
    sheet_el = if k.blur {
        sheet_el
            .backdrop_blur(rune::BackdropBlur::new(26.0).saturate(1.35))
            .fill(k.ui.sheet.alpha(0.86))
    } else {
        sheet_el.fill(k.ui.sheet)
    }
    .border_gradient(1.0, k.ui.rule_strong, k.ui.rule_soft)
    .shadow(-6.0, 30.0, k.ui.shadow_strong);
    if s.sheet_drag.is_none() {
        // A thrown sheet keeps its speed into the spring that settles it.
        sheet_el = sheet_el.motion(if k.still {
            rune::Spring::NONE
        } else {
            rune::Spring::new(0.42, 0.06)
        });
    }
    sheet_el
}

fn drag_sheet(s: &mut State, d: &Drag, tx: &mut Tx, h: f32) {
    match d.phase {
        Phase::Down => {}
        Phase::Move => {
            s.sheet_drag = Some(d.dy);
            tx.instant();
        }
        Phase::Up => {
            let at = sheet::offset(s.sheet, h, sheet::PEEK) + s.sheet_drag.take().unwrap_or(0.0);
            if d.dy.abs() > 4.0 {
                s.sheet = sheet::settle(at, d.velocity[1], h, sheet::PEEK);
            }
        }
    }
}

fn pill(k: K, label: &str, desktop: bool, w: f32) -> El {
    let x = if desktop {
        PANEL_W + 2.0 * PANEL_MARGIN + (w - PANEL_W - 2.0 * PANEL_MARGIN) / 2.0 - 90.0
    } else {
        w / 2.0 - 90.0
    };
    row()
        .key("picking")
        .absolute(x, 14.0)
        .w(180.0)
        .h(38.0)
        .center()
        .gap(8.0)
        .radius(19.0)
        .fill(k.ui.sheet)
        .border(1.0, k.ui.signal)
        .shadow(6.0, 18.0, k.ui.shadow)
        .role("status")
        .child(
            el().size(8.0, 8.0)
                .radius(4.0)
                .fill(k.ui.signal)
                .looping(rune::LoopSpec::opacity(1.2, 0.0, 0.35, 1.0)),
        )
        .child(
            text(label.to_owned())
                .font(k.style(1, Weight::Emphasis))
                .color(k.ui.text),
        )
}

fn toast_el(k: K, label: &str, desktop: bool) -> El {
    let el_ = row()
        .key("toast")
        .px(16.0)
        .h(40.0)
        .items_center()
        .radius(20.0)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .shadow(8.0, 24.0, k.ui.shadow)
        .role("status")
        .child(
            text(label.to_owned())
                .font(k.style(1, Weight::Emphasis))
                .color(k.ui.text),
        );
    if desktop {
        el_.pin(None, None, Some(24.0), Some(24.0))
    } else {
        row()
            .pin(Some(0.0), Some(16.0), Some(0.0), None)
            .justify_center()
            .child(el_)
    }
}
