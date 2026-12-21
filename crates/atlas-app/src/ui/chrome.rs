//! The chrome around the panel's content: the wordmark, the attribution footer, the HUD plates
//! over the map and the world (2D/3D, the drone, the hour), and the world's one-time touch hint.

use std::f32::consts::FRAC_PI_2;

use atlas_theme::{Theme, Weight};
use rune::{Drag, El, Icon, Key, KeyEvent, Phase, Tx, col, el, row, text};

use super::kit::{self, K, glyph};
use crate::icons;
use crate::model::{Mode, State};
use crate::platform::{self, keys};

/// The HUD's plates: 44 px squares (DESIGN.md, Buttons).
pub const PLATE: f32 = 44.0;
/// Hours a full plate's width of drag moves the clock.
const SCRUB_PX_PER_HOUR: f32 = 22.0;
/// Below this sun elevation (degrees) the world reads as night and the chrome follows it.
const DARK_SUN_DEG: f64 = -4.0;

/// The chrome's own state: whether the theme was chosen, the sources disclosure, and whether the
/// world's touch hint has been seen.
#[derive(Clone, Debug, Default)]
pub struct Chrome {
    /// The player (or the link) chose the theme; otherwise the 3D chrome follows the scene.
    pub theme_explicit: bool,
    pub sources_open: bool,
    pub touch_hint_seen: bool,
}

impl Chrome {
    pub fn load(theme_explicit: bool) -> Chrome {
        Chrome {
            theme_explicit,
            sources_open: false,
            touch_hint_seen: platform::load_json(keys::TOUCH_HINT, false),
        }
    }
}

impl State {
    /// The theme the panel and HUD paint in: the chosen one, except in a dark 3D scene when the
    /// player never chose a theme (a paper panel over a night city glares).
    pub fn ui_theme(&self) -> &'static Theme {
        if self.mode != Mode::World || self.chrome.theme_explicit || !is_dark(self.world.hours) {
            return self.theme;
        }
        Theme::all()
            .iter()
            .find(|t| t.scheme() == atlas_theme::Scheme::Dark)
            .unwrap_or(self.theme)
    }

    /// The world was touched: the hint has done its job.
    pub fn touch_hint_done(&mut self) {
        if !self.chrome.touch_hint_seen {
            self.chrome.touch_hint_seen = true;
            platform::save_json(keys::TOUCH_HINT, &true);
        }
    }
}

/// Whether the sun is far enough down at `hours` that the scene reads as night.
pub fn is_dark(hours: f64) -> bool {
    atlas_world::sky::sun_elevation(hours).to_degrees() < DARK_SUN_DEG
}

/// "21:00": the hour to the quarter, on a 24-hour clock.
pub fn clock(hours: f64) -> String {
    let quarters = (hours.rem_euclid(24.0) * 4.0).round() as u32 % 96;
    format!("{:02}:{:02}", quarters / 4, quarters % 4 * 15)
}

/// The hour after a scrub of `travel` points from `from`, wrapped to the day.
pub fn scrubbed(from: f64, travel: f32) -> f64 {
    let hours = from + f64::from(travel / SCRUB_PX_PER_HOUR);
    ((hours * 4.0).round() / 4.0).rem_euclid(24.0)
}

// ---------------------------------------------------------------- the wordmark

/// "Leonida Atlas" in Text 700 14 beside a 7 px salt diamond, and the quiet links beside it.
pub fn wordmark(k: K) -> El {
    let name = row()
        .gap(8.0)
        .items_center()
        .key("wordmark")
        .role("button")
        .label("Leonida Atlas, clear the map")
        .focusable(true)
        .on_press(|s: &mut State| s.home())
        .child(glyph(&DIAMOND, 7.0, k.ui.muted))
        .child(
            text("Leonida Atlas")
                .font(k.wordmark())
                .color(k.ui.text_strong),
        );
    let nav = row()
        .gap(14.0)
        .child(nav_link(k, "API", "/api/docs"))
        .child(nav_link(k, "MCP", "/llms.txt"))
        .child(nav_link(k, "About", "/about"));
    row()
        .w_full()
        .h(20.0)
        .px(4.0)
        .items_center()
        .child(name.grow(1.0))
        .child(nav)
}

/// The wordmark's diamond: a solid lozenge on the 24 grid.
pub static DIAMOND: Icon = Icon {
    name: "diamond",
    view: 24.0,
    body: r#"<path fill="currentColor" d="M12 1.5 22.5 12 12 22.5 1.5 12z"/>"#,
};

fn nav_link(k: K, label: &str, href: &str) -> El {
    text(label.to_owned())
        .font(k.small())
        .color(k.ui.muted)
        .href(href.to_owned())
        .role("link")
}

// ---------------------------------------------------------------- the footer

/// One attribution line pinned under the panel; the sources open beneath it.
pub fn footer(s: &State, k: K) -> El {
    let open = s.chrome.sources_open;
    let toggle = row()
        .key("footer/sources")
        .gap(4.0)
        .items_center()
        .role("button")
        .expanded(open)
        .label("Sources")
        .focusable(true)
        .on_press(|s: &mut State| s.chrome.sources_open = !s.chrome.sources_open)
        .child(text("Sources").font(k.small()).color(k.ui.muted))
        .child(glyph(&icons::CHEVRON, 10.0, k.ui.subtle).rotate(if open {
            -FRAC_PI_2
        } else {
            FRAC_PI_2
        }));
    let line = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            text("Fan project, not affiliated with Rockstar Games")
                .font(k.small())
                .color(k.ui.subtle)
                .grow(1.0)
                .truncate(),
        )
        .child(toggle);
    let mut c = col()
        .key("footer")
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(8.0)
        .child(line);
    if open {
        c = c.child(sources(s, k));
    }
    c
}

/// Every source the atlas was built from, each with its licence, from the data itself.
fn sources(s: &State, k: K) -> El {
    let mut list = col().w_full().gap(8.0).role("list").label("Sources");
    let Some(atlas) = &s.atlas else { return list };
    for src in &atlas.data().sources {
        list = list.child(
            col()
                .w_full()
                .gap(1.0)
                .child(
                    text(src.name.clone())
                        .font(k.small())
                        .color(k.ui.text2)
                        .href(src.url.clone())
                        .role("link"),
                )
                .child(
                    text(src.license.clone())
                        .font(k.small())
                        .color(k.ui.subtle)
                        .wrap(),
                ),
        );
    }
    list
}

// ---------------------------------------------------------------- the phone's peek row

/// Suggestions shown in the sheet's lowest state: recent searches first, then the answers.
pub fn peek_items(s: &State) -> Vec<(String, Peek)> {
    let recent = s
        .recent
        .iter()
        .take(2)
        .map(|q| (q.clone(), Peek::Recent(q.clone())));
    let answers = crate::route::Intent::ALL
        .into_iter()
        .map(|i| (crate::ui::panel::intent_label(s, i), Peek::Answer(i)));
    recent.chain(answers).take(3).collect()
}

/// What a peek item opens.
#[derive(Clone, Debug, PartialEq)]
pub enum Peek {
    Recent(String),
    Answer(crate::route::Intent),
}

/// One row of plain text under the phone's search field: what to look at next.
pub fn peek_row(s: &State, k: K) -> El {
    let mut r = row()
        .key("sheet/peek")
        .w_full()
        .h(crate::sheet::PEEK_ROW)
        .gap(20.0)
        .px(4.0)
        .items_center()
        .role("list")
        .label("Suggestions");
    for (i, (label, item)) in peek_items(s).into_iter().enumerate() {
        r = r.child(peek_item(k, i, label, item));
    }
    r
}

fn peek_item(k: K, i: usize, label: String, item: Peek) -> El {
    let recent = matches!(item, Peek::Recent(_));
    let mut r = row()
        .key(format!("peek/{i}"))
        .h(crate::sheet::PEEK_ROW)
        .shrink()
        .min_w(0.0)
        .gap(6.0)
        .items_center()
        .role("button")
        .label(label.clone())
        .focusable(true)
        .on_press(move |s: &mut State| match &item {
            Peek::Recent(q) => s.pick_recent(q),
            Peek::Answer(intent) => s.pick_intent(*intent),
        });
    if recent {
        r = r.child(glyph(&icons::CLOCK, 14.0, k.ui.subtle));
    }
    r.child(text(label).font(k.label()).color(k.ui.text2).truncate())
}

// ---------------------------------------------------------------- the HUD

/// The plates over the map: 3D. In the world, one plate: the map, the drone and the hour.
pub fn hud(s: &State, k: K) -> El {
    let c = col().key("hud").pin(None, Some(12.0), Some(12.0), None);
    match s.mode {
        Mode::Map => c.child(kit::glass_plate(
            plate(k, "hud/3d", &icons::CUBE, "Fly over it in 3D", false)
                .on_press(|s: &mut State| s.toggle_world()),
            k,
            k.radii().plate,
        )),
        Mode::World => c.child(world_plate(s, k)),
    }
}

/// The world's HUD as one plate of 44 px cells divided by rules.
fn world_plate(s: &State, k: K) -> El {
    let drone = s.world.drone();
    let cells = col()
        .w(PLATE)
        .child(
            plate(k, "hud/map", &icons::MAP, "Back to the map", false)
                .on_press(|s: &mut State| s.toggle_world()),
        )
        .child(rule(k))
        .child(
            plate(k, "hud/drone", &icons::ROCKET, "Fly the drone (V)", drone)
                .on_press(|s: &mut State| s.world.toggle_drone()),
        )
        .child(rule(k))
        .child(time_plate(s, k));
    kit::glass_plate(cells, k, k.radii().plate).clip_rounded(k.radii().plate)
}

fn rule(k: K) -> El {
    el().w_full().h(1.0).fill(k.ui.rule)
}

/// A 44 px square cell with an icon in bleach; on, it is a bleach fill with a night icon.
fn plate(k: K, key: &str, i: &'static Icon, label: &str, on: bool) -> El {
    let (fill, ink) = if on {
        (k.ui.text, k.ui.page)
    } else {
        (k.ui.sheet.alpha(0.0), k.ui.text)
    };
    el().key(key.to_owned())
        .size(PLATE, PLATE)
        .center()
        .fill(fill)
        .hover_fill(if on { k.ui.text2 } else { k.ui.raised })
        .press_scale(0.96)
        .role("button")
        .label(label.to_owned())
        .checked(on)
        .help(label.to_owned())
        .help_side(rune::Side::Left)
        .focusable(true)
        .child(glyph(i, 20.0, ink))
}

/// The hour in the world: shows the time, and a drag scrubs it (a quarter hour a step). Press
/// for the next hour; arrow keys move by a quarter.
fn time_plate(s: &State, k: K) -> El {
    let now = clock(s.world.hours);
    col()
        .key("hud/hour")
        .size(PLATE, PLATE)
        .center()
        .gap(1.0)
        .hover_fill(k.ui.raised)
        .role("slider")
        .label(format!(
            "Time of day, {now}. Drag or use the arrow keys to change it"
        ))
        .focusable(true)
        .on_press(|s: &mut State| s.world.set_hours((s.world.hours + 1.0).rem_euclid(24.0)))
        .on_drag(|s: &mut State, d: &mut Drag, tx: &mut Tx| scrub(s, d, tx))
        .on_key(hour_keys)
        .child(glyph(&icons::CLOCK, 14.0, k.ui.muted))
        .child(
            text(now)
                .font(k.style(0, Weight::Emphasis).features("'tnum' 1"))
                .color(k.ui.text),
        )
}

fn scrub(s: &mut State, d: &mut Drag, tx: &mut Tx) {
    if d.phase == Phase::Down {
        d.data = s.world.hours as f32;
        return;
    }
    s.world.set_hours(scrubbed(f64::from(d.data), d.dx - d.dy));
    tx.instant();
}

fn hour_keys(s: &mut State, e: &KeyEvent, _: &mut Tx) -> bool {
    let step = match e.key {
        Key::Right | Key::Up => 0.25,
        Key::Left | Key::Down => -0.25,
        _ => return false,
    };
    s.world.set_hours((s.world.hours + step).rem_euclid(24.0));
    true
}

// ---------------------------------------------------------------- the world's hint

/// How to move in the world: on desktop a quiet line at the corner; on a phone, a glass plate
/// shown until the first touch.
pub fn world_hint(s: &State, k: K, desktop: bool) -> El {
    if desktop {
        let hint = if s.world.drone() {
            "WASD to fly, Space and C up and down, drag to look, V for orbit"
        } else {
            "Drag to move, right-drag to turn, scroll to zoom, V for drone"
        };
        return kit::glass_plate(
            text(hint)
                .font(k.small())
                .color(k.ui.text3)
                .px(10.0)
                .py(6.0),
            k,
            k.radii().plate,
        )
        .pin(None, None, Some(16.0), Some(16.0));
    }
    if s.chrome.touch_hint_seen {
        return el();
    }
    let plate = kit::glass_plate(
        col()
            .key("world/hint")
            .px(14.0)
            .py(10.0)
            .gap(2.0)
            .role("note")
            .child(
                text("Drag to move")
                    .font(k.style(1, Weight::Emphasis))
                    .color(k.ui.text),
            )
            .child(
                text("Pinch to zoom, twist with two fingers to turn")
                    .font(k.small())
                    .color(k.ui.muted),
            ),
        k,
        k.radii().plate,
    );
    row()
        .pin(Some(0.0), None, Some(0.0), Some(crate::sheet::PEEK + 16.0))
        .justify_center()
        .child(plate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_reads_to_the_quarter() {
        assert_eq!(clock(21.0), "21:00");
        assert_eq!(clock(18.7), "18:45");
        assert_eq!(clock(23.95), "00:00");
        assert_eq!(clock(-1.0), "23:00");
    }

    #[test]
    fn a_scrub_moves_by_quarters_and_wraps() {
        assert_eq!(scrubbed(21.0, 0.0), 21.0);
        assert_eq!(scrubbed(21.0, SCRUB_PX_PER_HOUR), 22.0);
        assert_eq!(scrubbed(23.5, SCRUB_PX_PER_HOUR), 0.5);
        assert_eq!(scrubbed(0.5, -2.0 * SCRUB_PX_PER_HOUR), 22.5);
    }

    #[test]
    fn nine_at_night_is_dark_and_noon_is_not() {
        assert!(is_dark(21.0));
        assert!(is_dark(2.0));
        assert!(!is_dark(12.0));
        assert!(!is_dark(18.7));
    }
}
