//! The map on its own: fetches `basemap.bin` and `sample.bin` (every place and area name in
//! `data/atlas.json`) from beside the page and draws Leonida at night.
//!
//! Build: `bash <rune>/scripts/web-build.sh atlas-map --example map_demo --out <dir>`, then put
//! `basemap.bin` and `sample.bin` (`atlas-map-basemap --sample …`) in `<dir>`, and the theme's
//! faces in `<dir>/fonts` (`cp static/fonts/*.woff2 <dir>/fonts/`).
//!
//! Query parameters: `at=x,y,zoom,bearing,pitch` (game metres, radians) opens on that camera;
//! `results=<layer>` marks every place of that layer as a result; `sel=<id>` selects a place;
//! `bench=1` flies a loop and logs frame times to the console.

use std::sync::Arc;

use atlas_map::sample::Sample;
use atlas_map::{Camera, Hit, MapCompositor, MapEvent, MapFonts, MapModel, Marker, map_view};
use rune::{App, AppSpec, Cx, El, Tx, el};

const MARK: u32 = 1;
/// The theme's faces (`static/fonts`), registered under these names (DESIGN.md "Type").
const FONTS: [(&str, &str); 2] = [
    ("fonts/atlas-text-2.woff2", "Atlas Text"),
    ("fonts/atlas-display-2.woff2", "Atlas Display"),
];

/// A few of the atlas's line glyphs (`atlas-app/src/icons.rs`), one per layer in turn, so the
/// demo's blips carry glyphs as the app's do.
macro_rules! glyph {
    ($name:ident, $id:literal, $d:literal) => {
        static $name: rune::Icon = rune::Icon {
            name: $id,
            view: 24.0,
            body: concat!(
                r#"<path fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" d=""#,
                $d,
                r#""/>"#
            ),
        };
    };
}
glyph!(
    STAR,
    "demo-star",
    "M12 3.6l2.5 5.3 5.8.7-4.3 4 1.1 5.8L12 16.6l-5.1 2.8 1.1-5.8-4.3-4 5.8-.7z"
);
glyph!(
    DOLLAR,
    "demo-dollar",
    "M15.6 8.2c-.7-1.3-2-2-3.6-2-2 0-3.6 1.1-3.6 2.7 0 3.7 7.5 2 7.5 5.8 0 1.8-1.7 3-4 3-1.7 0-3.1-.7-3.8-2.1M12 3.8v2.4M12 17.7v2.5"
);
glyph!(
    BAG,
    "demo-bag",
    "M5.2 8h13.6l-1 12H6.2zM9 10V7a3 3 0 0 1 6 0v3"
);
glyph!(
    CUP,
    "demo-cup",
    "M5 8h11v5a4 4 0 0 1-4 4H9a4 4 0 0 1-4-4zM16 9.5h1.5a2.5 2.5 0 0 1 0 5H16M4 20.2h13"
);
glyph!(
    CAR,
    "demo-car",
    "M4 16.5v-4l2-4.5h12l2 4.5v4zM4 16.5v2.2h2.6v-2.2M17.4 16.5v2.2H20v-2.2M4 12.5h16M7.6 14.6h.01M16.4 14.6h.01"
);
glyph!(FLAG, "demo-flag", "M6 21V3.8M6 4.5h11.5L15 8.7l2.5 4.2H6");
glyph!(
    BALL,
    "demo-ball",
    "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM3.5 12h17M12 3.5c2.4 2.3 3.6 5.3 3.6 8.5s-1.2 6.2-3.6 8.5M12 3.5C9.6 5.8 8.4 8.8 8.4 12s1.2 6.2 3.6 8.5"
);
glyph!(
    ALERT,
    "demo-alert",
    "M12 4l8.8 15.4H3.2zM12 10v4.4M12 17h.01"
);
const GLYPHS: [&rune::Icon; 8] = [&STAR, &DOLLAR, &BAG, &CUP, &CAR, &FLAG, &BALL, &ALERT];

#[derive(Default)]
struct Bench {
    on: bool,
    last: Option<f64>,
    frames: Vec<f64>,
    leg: usize,
    reported: f64,
}

#[derive(Default)]
struct State {
    map: MapModel,
    /// Query options applied once the data lands.
    at: Option<Camera>,
    results_layer: Option<u8>,
    select: Option<u32>,
    bench: Bench,
}

fn lens(s: &mut State) -> &mut MapModel {
    &mut s.map
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    let bg = s.map.scene.palette.water.rune();
    el().w_full()
        .h_full()
        .fill(bg)
        .child(map_view(&s.map, MARK, lens))
}

/// Lands the fetched data in the model.
fn land(s: &mut State, basemap: &[u8], sample: &[u8]) {
    match atlas_map::Basemap::from_bytes(basemap) {
        Ok(map) => s.map.set_basemap(Arc::new(map)),
        Err(e) => log(&format!("basemap: {e}")),
    }
    let sample = Sample::from_bytes(sample).unwrap_or_else(|e| {
        log(&e);
        Sample::default()
    });
    if let Some(layer) = s.results_layer {
        s.map.scene.markers = sample
            .points
            .iter()
            .filter(|p| p.layer == layer)
            .map(|p| Marker {
                id: p.id,
                x: p.x,
                y: p.y,
                label: Some(Arc::clone(&p.label)),
                color: None,
            })
            .collect();
    }
    s.map.scene.points = sample.points.into();
    s.map.scene.glyphs = (0..32).map(|i| GLYPHS[i % GLYPHS.len()]).collect();
    s.map.scene.regions = sample.regions.into();
    s.map.scene.selected = s.select;
    s.map.scene.fonts = MapFonts::named(FONTS[0].1, FONTS[1].1);
    if let Some(at) = s.at {
        s.map.jump(at);
    }
    log(&format!(
        "map-demo: {} places, {} regions",
        s.map.scene.points.len(),
        s.map.scene.regions.len()
    ));
}

/// The bench loop: a few flights over the island, with frame times logged every two seconds.
const LEGS: [(f64, f64, f64); 4] = [
    (-1200.0, 1500.0, 15.5),
    (-6500.0, 5800.0, 13.0),
    (-2500.0, -4500.0, 16.5),
    (-3584.0, 768.0, 11.5),
];

fn bench(s: &mut State, now: f64) {
    let b = &mut s.bench;
    if let Some(last) = b.last.replace(now) {
        b.frames.push((now - last) * 1000.0);
    }
    if !s.map.is_moving() && s.map.scene.basemap.is_some() {
        let (x, y, zoom) = LEGS[b.leg % LEGS.len()];
        b.leg += 1;
        s.map.fly_to(x, y, zoom, 2.5);
    }
    if now - b.reported > 2.0 && b.frames.len() > 10 {
        let mut f = std::mem::take(&mut b.frames);
        f.sort_by(f64::total_cmp);
        let mean = f.iter().sum::<f64>() / f.len() as f64;
        log(&format!(
            "bench: {} frames, mean {mean:.2} ms ({:.0} fps), p95 {:.2} ms",
            f.len(),
            1000.0 / mean,
            f[f.len() * 95 / 100]
        ));
        b.reported = now;
    }
}

fn poll(s: &mut State, now: f64, _: &mut Tx) -> bool {
    let moving = s.map.step(now);
    // The bench starts its next flight in the frame the last one ends, so frames keep coming.
    if s.bench.on {
        bench(s, now);
    }
    let mut changed = moving || s.map.is_moving();
    for event in s.map.take_events() {
        changed = true;
        if let MapEvent::Tap { hit, .. } = event {
            s.map.scene.selected = match hit {
                Some(Hit::Point(id)) => Some(id),
                _ => None,
            };
        }
    }
    changed
}

/// `at=x,y,zoom,bearing,pitch`, `results=<layer>`, `sel=<id>`, `bench=1`.
fn options(s: &mut State, query: &str) {
    for (k, v) in query
        .trim_start_matches('?')
        .split('&')
        .filter_map(|kv| kv.split_once('='))
    {
        match k {
            "at" => {
                let n: Vec<f64> = v.split(',').filter_map(|t| t.parse().ok()).collect();
                if let [x, y, zoom, ref rest @ ..] = n[..] {
                    let bearing = rest.first().copied().unwrap_or(0.0);
                    let pitch = rest.get(1).copied().unwrap_or(0.0);
                    s.at = Some(
                        Camera::new(x, y, zoom, 1.0, 1.0)
                            .with_bearing(bearing)
                            .with_pitch(pitch),
                    );
                }
            }
            "results" => s.results_layer = v.parse().ok(),
            "sel" => s.select = v.parse().ok(),
            "bench" => s.bench.on = v == "1",
            "theme" => {
                s.map.scene.palette = if v == "day" {
                    atlas_map::MapPalette::day()
                } else {
                    atlas_map::MapPalette::night()
                }
            }
            _ => {}
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn log(message: &str) {
    web_sys::console::log_1(&message.into());
}

#[cfg(not(target_arch = "wasm32"))]
fn log(message: &str) {
    eprintln!("{message}");
}

#[cfg(target_arch = "wasm32")]
async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    use js_sys::futures::JsFuture;
    use wasm_bindgen::JsCast;
    let window = web_sys::window().ok_or("no window")?;
    let response: web_sys::Response = JsFuture::from(window.fetch_with_str(url))
        .await
        .map_err(|e| format!("{url}: {e:?}"))?
        .dyn_into()
        .map_err(|_| "not a response")?;
    if !response.ok() {
        return Err(format!("{url}: HTTP {}", response.status()));
    }
    let buffer = JsFuture::from(response.array_buffer().map_err(|e| format!("{e:?}"))?)
        .await
        .map_err(|e| format!("{e:?}"))?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen(start))]
pub fn start() {
    let app = App::new(AppSpec {
        poll: Some(poll),
        ..AppSpec::new("Leonida map", (1280.0, 800.0), State::default, view)
    })
    .compositor(MapCompositor::new(MARK, |s: &State| &s.map));
    #[cfg(target_arch = "wasm32")]
    let app = {
        let app = FONTS.iter().fold(app, |app, (url, _)| app.font_url(url));
        let handle = app.handle();
        let query = web_sys::window()
            .and_then(|w| w.location().search().ok())
            .unwrap_or_default();
        handle.update(move |s: &mut State, _| options(s, &query));
        let handle = handle.clone();
        js_sys::futures::spawn_local(async move {
            let (map, sample) = (
                fetch_bytes("basemap.bin").await,
                fetch_bytes("sample.bin").await,
            );
            match (map, sample) {
                (Ok(map), Ok(sample)) => {
                    handle.update(move |s: &mut State, _| land(s, &map, &sample))
                }
                (Err(e), _) | (_, Err(e)) => log(&e),
            }
        });
        app
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        let dir = std::env::var("ATLAS_MAP_DATA").unwrap_or_else(|_| ".".into());
        let read =
            |name: &str| std::fs::read(std::path::Path::new(&dir).join(name)).unwrap_or_default();
        let (map, sample) = (read("basemap.bin"), read("sample.bin"));
        let fonts = concat!(env!("CARGO_MANIFEST_DIR"), "/../../static");
        for (url, _) in FONTS {
            if let Ok(woff2) = std::fs::read(std::path::Path::new(fonts).join(url))
                && let Ok(sfnt) = rune::text::decode_woff2(&woff2)
            {
                rune::text::add_font(sfnt);
            }
        }
        let handle = app.handle();
        handle.update(move |s: &mut State, _| {
            options(s, &std::env::var("ATLAS_MAP_QUERY").unwrap_or_default());
            land(s, &map, &sample);
        });
    }
    app.run();
}
