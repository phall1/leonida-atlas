//! Leonida Atlas, the app: Rune on WebGPU, every query answered locally from `atlas.bin`.
//!
//! - [`route`]: the URLs the app opens and writes (`/`, `/?at=…`, `/3d/#…`, `/places/<id>`,
//!   `/<type>/<key>`, `?q=`, `?intent=`).
//! - [`model`]: the state and everything that changes it; [`ui`]: the view;
//!   [`compositor`]: the map and the world painted under the UI.
//! - Mounting: a page with `<div id="atlas" data-route="/vehicles/thrax">` and
//!   `<script type="module" src="/app/app.js">` opens the app at that route (see README).

pub mod best;
pub mod browse;
pub mod command;
pub mod compositor;
pub mod format;
pub mod fuzzy;
pub mod hunt;
pub mod icons;
pub mod lists;
pub mod model;
pub mod palette;
pub mod platform;
pub mod route;
pub mod scene;
pub mod sheet;
pub mod ui;
pub mod unlocks;

use atlas_theme::Theme;
use rune::{App, AppSpec, Key, KeyEvent, Tx};

use model::{Mode, State};
use route::Route;

/// Where the bundle and the basemap live, relative to the site's root. The shell page names
/// their immutable, content-hashed copies on the mount (`data-atlas`, `data-basemap`); these
/// stable URLs are the fallback for a mount without them.
pub const BUNDLE_URL: &str = "/data/atlas.bin";
pub const BASEMAP_URL: &str = "/data/basemap.bin";
pub const WORLD_BASE: &str = "/3d";
/// The theme's faces, text then display. The family inside each file is the theme's own
/// (`Typography::text_face`, `display_face`), so Rune and the shell page's `@font-face` register
/// them under the names the theme asks for (`pipeline/fonts/name.py`).
pub const FONTS: [&str; 2] = ["/fonts/atlas-text-2.woff2", "/fonts/atlas-display-2.woff2"];

/// The theme the page asked for (`?theme=`), else the saved one, else the system's preference.
fn pick_theme(url: &str) -> &'static Theme {
    let query = url
        .split_once('?')
        .map_or("", |(_, q)| q.split('#').next().unwrap_or(""));
    let requested = route::param(query, atlas_theme::THEME_PARAM);
    let saved = platform::load(platform::keys::THEME);
    Theme::pick(
        requested.as_deref(),
        saved.as_deref(),
        platform::prefers_light(),
    )
}

/// The route to open: the mount's `data-route` when a prerendered page set one, else the URL.
fn first_route(url: &str) -> Route {
    platform::data_route().map_or_else(|| Route::parse(url), |r| Route::parse(&r))
}

fn init() -> State {
    let url = platform::href();
    let mut s = State::new(pick_theme(&url), first_route(&url));
    s.chrome = ui::chrome::Chrome::load(theme_is_explicit(&url));
    s
}

/// Whether the page or the player chose the theme (else the 3D chrome follows the scene).
fn theme_is_explicit(url: &str) -> bool {
    url.contains(&format!("{}=", atlas_theme::THEME_PARAM))
        || platform::load(platform::keys::THEME).is_some()
}

/// Every frame: the map's motion and taps, the toast's clock, and the address bar.
fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    s.map.reduce_motion = ui::kit::reduced_motion();
    let mut changed = s.map.step(now) || s.map.is_moving();
    changed |= s.frame();
    let events = s.map.take_events();
    changed |= s.map_events(events);
    if s.toast
        .as_ref()
        .is_some_and(|(_, until)| platform::now_ms() > *until)
    {
        s.toast = None;
        changed = true;
    }
    if let Some((url, push)) = s.url.take() {
        let _ = if push {
            tx.push_url(&url)
        } else {
            tx.replace_url(&url)
        };
    }
    changed
}

/// Keys nothing focused took: `/` searches, Escape goes back, V flies the drone, and in 3D the
/// world's movement keys.
fn on_key(s: &mut State, e: &KeyEvent, tx: &mut Tx) -> bool {
    if s.mode == Mode::World && s.world.on_key(e) {
        return true;
    }
    match &e.key {
        Key::Text(t) if t == "/" => {
            if matches!(s.panel, model::Panel::List(_)) {
                tx.focus("list/search", true);
            } else {
                tx.focus("search", true);
            }
            true
        }
        Key::Text(t) if t.eq_ignore_ascii_case("f") && matches!(s.panel, model::Panel::List(_)) => {
            s.filters_open = !s.filters_open;
            true
        }
        Key::Escape if s.mode == Mode::World => {
            s.toggle_world();
            true
        }
        Key::Escape => s.go_back(),
        Key::Text(t) if t.eq_ignore_ascii_case("v") && s.mode == Mode::Map => {
            s.toggle_world();
            s.world.toggle_drone();
            true
        }
        _ => false,
    }
}

/// Keys heard before anything focused: ⌘K (Ctrl K) opens and closes the command palette.
fn on_key_capture(s: &mut State, e: &KeyEvent, tx: &mut Tx) -> bool {
    if e.is_command('k') {
        s.toggle_palette();
        if s.palette.is_some() {
            tx.focus("palette/q", false);
        }
        return true;
    }
    false
}

/// The browser's back and forward buttons.
fn on_url_change(s: &mut State, url: &str, _: &mut Tx) {
    s.back.clear();
    s.open_route(Route::parse(url));
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen(start))]
pub fn start() {
    platform::mark("atlas-start");
    let spec = AppSpec {
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("Leonida Atlas", (1280.0, 800.0), init, ui::view)
    };
    let mut app = App::new(spec)
        .compositor(compositor::Atlas::new(WORLD_BASE.into()))
        .on_key_capture(on_key_capture)
        .on_url_change(on_url_change);
    for font in FONTS {
        app = app.font_url(font);
    }
    load::start(&app);
    app.run();
}

/// Fetching the data: the bundle and the basemap, each landing in the state when it arrives.
/// The shell page has already started them (the basemap with the wasm, the bundle once the wasm
/// is in), and their URLs are content-hashed, so a repeat visit reads them from the HTTP cache.
mod load {
    use rune::App;

    use crate::model::State;

    #[cfg(target_arch = "wasm32")]
    pub fn start(app: &App<State>) {
        use crate::platform;
        let handle = app.handle();
        let own = handle.clone();
        handle.update(move |s: &mut State, _| s.handle = Some(own));
        let map = handle.clone();
        let basemap_url =
            platform::mount_data("basemap").unwrap_or_else(|| crate::BASEMAP_URL.into());
        let bundle_url = platform::mount_data("atlas").unwrap_or_else(|| crate::BUNDLE_URL.into());
        let world = matches!(
            crate::first_route(&platform::href()),
            crate::route::Route::World { .. }
        );
        let basemap = async move {
            match platform::fetch_bytes(&basemap_url).await {
                Ok(bytes) => {
                    platform::mark("basemap-fetched");
                    // Landing the basemap (shores, roofs, upload) takes a few hundred
                    // milliseconds on a phone; the panel's first frame comes first, over the
                    // shell's island, and the map follows it.
                    platform::first_frame().await;
                    map.update(move |s: &mut State, _| {
                        s.land_basemap(&bytes);
                        // The shell page lifts its island once the map has drawn this.
                        platform::mark("atlas-map");
                    });
                }
                Err(e) => platform::log(&format!("basemap: {e}")),
            }
        };
        // The 3D world's first view draws no map: its tiles and the places go first, and the
        // basemap (for the way back to the map) follows them.
        let later = if world {
            Some(basemap)
        } else {
            js_sys::futures::spawn_local(basemap);
            None
        };
        js_sys::futures::spawn_local(async move {
            match bundle(&bundle_url).await {
                Ok(atlas) => {
                    handle.update(move |s: &mut State, _| {
                        s.land(atlas);
                        platform::mark("atlas-interactive");
                    });
                    // What the first view does not read (the road index for routes and tours)
                    // is built once the page is idle, before anyone asks for a route.
                    platform::idle().await;
                    handle.update_if(|s: &mut State, _| {
                        if let Some(atlas) = &s.atlas {
                            atlas.warm();
                        }
                        false
                    });
                }
                Err(e) => handle.update(move |s: &mut State, _| s.fail(e)),
            }
            if let Some(basemap) = later {
                basemap.await;
            }
            platform::drop_legacy_cache();
        });
    }

    /// Fetches and decodes the bundle in steps, each its own task, so input that arrives
    /// meanwhile is answered between them rather than after one long one.
    #[cfg(target_arch = "wasm32")]
    async fn bundle(url: &str) -> Result<atlas_core::Atlas, String> {
        use crate::platform;
        let bytes = platform::fetch_bytes(url).await?;
        platform::mark("atlas-fetched");
        // The bundle can arrive before the first frame is up; decoding it then would hold that
        // frame back. The places land a moment after the island instead.
        platform::first_frame().await;
        let bundle = atlas_core::Bundle::decode(&bytes).map_err(|e| e.to_string())?;
        drop(bytes);
        platform::next_task().await;
        let atlas = atlas_core::Atlas::from_bundle_deferred(bundle);
        platform::mark("atlas-decoded");
        platform::next_task().await;
        Ok(atlas)
    }

    /// Natively the data is read from `$ATLAS_DATA` (default `dist/data`).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn start(app: &App<State>) {
        let dir = std::env::var("ATLAS_DATA").unwrap_or_else(|_| "dist/data".into());
        let read = |name: &str| std::fs::read(std::path::Path::new(&dir).join(name));
        let handle = app.handle();
        if let Ok(bytes) = read("basemap.bin") {
            handle.update(move |s: &mut State, _| s.land_basemap(&bytes));
        }
        match read("atlas.bin")
            .map_err(|e| e.to_string())
            .and_then(|b| atlas_core::Atlas::from_bytes(&b).map_err(|e| e.to_string()))
        {
            Ok(atlas) => handle.update(move |s: &mut State, _| s.land(atlas)),
            Err(e) => handle.update(move |s: &mut State, _| s.fail(e)),
        }
    }
}
