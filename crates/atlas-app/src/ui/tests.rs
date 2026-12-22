//! The view, run headless over the real bundle: the memos over the panel never show a stale
//! panel, and a frame of a panning map reuses the panel instead of building it again.

use std::time::Instant;

use rune::memo::MemoVerifyMode;
use rune::{Env, Runtime};

use crate::browse::{Cond, ListQuery};
use crate::model::State;
use crate::route::{Intent, Route};

fn data(name: &str) -> Option<Vec<u8>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../dist/data")
        .join(name);
    std::fs::read(path).ok()
}

/// The app at `size`, its data landed, after a first frame.
fn runtime(size: (f32, f32)) -> Option<Runtime<State>> {
    let atlas = atlas_core::Atlas::from_bytes(&data("atlas.bin")?).ok()?;
    let mut s = State::new(atlas_theme::Theme::fallback(), Route::Map { at: None });
    if let Some(basemap) = data("basemap.bin") {
        s.land_basemap(&basemap);
    }
    s.land(atlas);
    let mut rt = Runtime::new(s, super::view, size, Env::new(false, 2.0));
    rt.frame(0.0);
    rt.frame(0.016);
    Some(rt)
}

/// Moves the map by `dx` points, as a drag does, and draws the frame.
fn pan(rt: &mut Runtime<State>, t: &mut f64, dx: f64) {
    rt.update(|s, _| {
        let mut c = s.map.camera;
        c.x += dx * 2f64.powf(-c.zoom);
        s.map.jump(c);
    });
    *t += 1.0 / 60.0;
    rt.frame(*t);
}

/// A named change to the state.
type Step = (&'static str, Box<dyn Fn(&mut State)>);

/// Each step changes what the panel shows; the map pans between them so the memos are reused.
/// A memo reused with what its build would no longer give panics (debug builds verify every
/// reuse).
#[test]
fn memos_never_go_stale() {
    for size in [(1280.0, 800.0), (390.0, 844.0)] {
        let Some(mut rt) = runtime(size) else { return };
        rt.verify_memos(MemoVerifyMode::Strict { every: 1 });
        let steps: Vec<Step> = vec![
            ("type", Box::new(|s| type_text(s, "gun"))),
            ("type more", Box::new(|s| type_text(s, "gun store"))),
            ("move focus", Box::new(|s| s.results_move(1))),
            ("open focused", Box::new(|s| s.open_focused())),
            ("disclose", Box::new(|s| s.toggle_disclosed("sources/x"))),
            ("back", Box::new(|s| _ = s.go_back())),
            ("home", Box::new(|s| s.home())),
            ("plan", Box::new(|s| s.pick_intent(Intent::Plan))),
            ("chapter", Box::new(|s| s.pick_chapter(3))),
            ("best car", Box::new(|s| s.pick_intent(Intent::BestCar))),
            ("chapter again", Box::new(|s| s.pick_chapter(5))),
            ("hunt", Box::new(|s| s.pick_intent(Intent::Flamingos))),
            (
                "me",
                Box::new(|s| {
                    s.place_me(atlas_core::model::Point {
                        x: -3000.0,
                        y: 900.0,
                    })
                }),
            ),
            ("hunt nearest", Box::new(|s| s.hunt_nearest())),
            ("list", Box::new(|s| s.open_list(ListQuery::new("vehicle")))),
            ("list text", Box::new(|s| list_text(s, "a"))),
            (
                "list sort",
                Box::new(|s| s.change_list(|q| q.sort.desc = !q.sort.desc)),
            ),
            (
                "list filter",
                Box::new(|s| {
                    s.change_list(|q| {
                        q.set(
                            "speed",
                            Some(Cond::Range {
                                min: Some(100.0),
                                max: None,
                            }),
                        );
                    })
                }),
            ),
            ("filters", Box::new(|s| s.filters_open = !s.filters_open)),
            ("hover", Box::new(hover_first)),
            ("pick", Box::new(|s| pick_first(s, 0))),
            ("pick two", Box::new(|s| pick_first(s, 1))),
            ("compare", Box::new(|s| s.open_compare())),
            (
                "sources",
                Box::new(|s| s.chrome.sources_open = !s.chrome.sources_open),
            ),
            (
                "layer",
                Box::new(|s| {
                    let id = s.layers().first().map(|l| l.id.clone());
                    if let Some(id) = id {
                        s.toggle_layer(&id);
                    }
                }),
            ),
            ("theme", Box::new(|s| s.pick_theme("day"))),
            ("palette", Box::new(|s| s.toggle_palette())),
            ("palette closed", Box::new(|s| s.toggle_palette())),
            ("world", Box::new(|s| s.toggle_world())),
            ("world hours", Box::new(|s| s.world.set_hours(22.0))),
            ("map", Box::new(|s| s.toggle_world())),
            ("home again", Box::new(|s| s.home())),
        ];
        let mut t = 0.1;
        for (what, step) in &steps {
            rt.update(|s, _| step(s));
            for _ in 0..3 {
                t += 1.0 / 60.0;
                rt.frame(t);
            }
            for _ in 0..3 {
                pan(&mut rt, &mut t, 40.0);
            }
            let stale = rt.stale_memo_reuses();
            assert!(stale.is_empty(), "{what} at {size:?}: {stale:?}");
        }
    }
}

fn type_text(s: &mut State, text: &str) {
    s.search = rune::TextEdit::new(text);
    s.typed();
}

fn list_text(s: &mut State, text: &str) {
    s.list_search = rune::TextEdit::new(text);
    s.list_typed();
}

fn hover_first(s: &mut State) {
    let id = match &s.panel {
        crate::model::Panel::List(v) => v.item(0).map(|e| e.id.clone()),
        _ => None,
    };
    s.set_hover(id);
}

fn pick_first(s: &mut State, i: usize) {
    let id = match &s.panel {
        crate::model::Panel::List(v) => v.item(i).map(|e| e.id.clone()),
        _ => None,
    };
    if let Some(id) = id {
        s.toggle_pick(&id);
    }
}

/// What a frame of a panning map costs the UI, with the home panel and with a list open:
/// `cargo test --release -p atlas-app pan_frames -- --nocapture` prints it.
#[test]
fn pan_frames_reuse_the_panel() {
    for (size, list) in [
        ((390.0, 844.0), false),
        ((390.0, 844.0), true),
        ((1280.0, 800.0), true),
    ] {
        let Some(mut rt) = runtime(size) else { return };
        if list {
            rt.update(|s, _| s.open_list(ListQuery::new("vehicle")));
        }
        let mut t = 0.1;
        for _ in 0..30 {
            t += 1.0 / 60.0;
            rt.frame(t);
        }
        let (mut ms, mut hits, mut misses) = (Vec::new(), 0, 0);
        for i in 0..40 {
            let start = Instant::now();
            pan(&mut rt, &mut t, if i % 20 < 10 { 30.0 } else { -30.0 });
            ms.push(start.elapsed().as_secs_f64() * 1000.0);
            let c = rt.frame_cache_counts();
            (hits, misses) = (hits + c.memo_hits, misses + c.memo_misses);
        }
        ms.sort_by(f64::total_cmp);
        println!(
            "pan {size:?} list={list}: frame p50 {:.2} ms, max {:.2} ms; memos {hits} reused, {misses} built",
            ms[ms.len() / 2],
            ms[ms.len() - 1]
        );
        if !cfg!(debug_assertions) {
            assert!(misses == 0, "a panning map rebuilt {misses} memos");
        }
    }
}

/// Draws `n` frames and returns how many list rows they built.
fn rows_built(rt: &mut Runtime<State>, t: &mut f64, n: usize) -> usize {
    let before = super::list::ROWS_BUILT.with(|c| c.get());
    for _ in 0..n {
        *t += 1.0 / 60.0;
        rt.frame(*t);
    }
    super::list::ROWS_BUILT.with(|c| c.get()) - before
}

/// A list of hundreds opens in two short frames: the header and an empty viewport, then the
/// rows that viewport shows (not all of them). Sorting back to an order already drawn reuses
/// rows instead of building them all again.
/// `cargo test --release -p atlas-app list_frames -- --nocapture` prints what the frames cost.
#[test]
fn list_frames() {
    for size in [(390.0, 844.0), (1280.0, 800.0)] {
        let Some(mut rt) = runtime(size) else { return };
        let mut t = 0.1;
        let start = Instant::now();
        rt.update(|s, _| s.open_list(ListQuery::new("robbery")));
        let first = rows_built(&mut rt, &mut t, 1);
        let open_ms = start.elapsed().as_secs_f64() * 1000.0;
        let start = Instant::now();
        let second = rows_built(&mut rt, &mut t, 1);
        let mount_ms = start.elapsed().as_secs_f64() * 1000.0;
        let mut total = 0;
        rt.update(|s, _| {
            if let crate::model::Panel::List(v) = &s.panel {
                total = v.out.rows.len();
            }
        });
        assert_eq!(first, 0, "{size:?}: the opening frame built rows");
        assert!(
            second > 0 && second < 40 && second < total,
            "{size:?}: the next frame built {second} of {total} rows"
        );
        rows_built(&mut rt, &mut t, 30);
        let flip = |s: &mut State| s.change_list(|q| q.sort.desc = !q.sort.desc);
        rt.update(|s, _| flip(s));
        let start = Instant::now();
        let sorted = rows_built(&mut rt, &mut t, 1);
        let sort_ms = start.elapsed().as_secs_f64() * 1000.0;
        rows_built(&mut rt, &mut t, 30);
        rt.update(|s, _| flip(s));
        let back = rows_built(&mut rt, &mut t, 3);
        println!(
            "list {size:?}: open {open_ms:.2} ms, mount {mount_ms:.2} ms ({second} rows), \
             sort {sort_ms:.2} ms ({sorted} rows), sort back built {back}"
        );
        assert!(sorted > 0, "{size:?}: the sort built no rows");
        assert!(back < sorted, "{size:?}: sorting back built {back} rows");
    }
}
