//! Leonida Atlas, the app: Rune on WebGPU, every query answered locally from `atlas.bin`.
//!
//! - [`route`]: the URLs the app opens and writes (`/`, `/?at=…`, `/3d/#…`, `/places/<id>`,
//!   `/<type>/<key>`, `?q=`, `?intent=`).
//! - [`model`]: the state and everything that changes it; [`ui`]: the view;
//!   [`compositor`]: the map and the world painted under the UI.
//! - Mounting: a page with `<div id="atlas" data-route="/vehicles/thrax">` and
//!   `<script type="module" src="/app/app.js">` opens the app at that route (see README).

pub mod browse;
pub mod command;
pub mod compositor;
pub mod format;
pub mod fuzzy;
pub mod icons;
pub mod lists;
pub mod model;
pub mod palette;
pub mod platform;
pub mod route;
pub mod scene;
pub mod sheet;
pub mod ui;

use atlas_theme::Theme;
use rune::{App, AppSpec, Key, KeyEvent, Tx};

use model::{Mode, State};
use route::Route;

/// Where the bundle and its version live, relative to the site's root.
pub const VERSION_URL: &str = "/data/atlas-version.json";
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
    State::new(pick_theme(&url), first_route(&url))
}

/// Every frame: the map's motion and taps, the toast's clock, and the address bar.
fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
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

/// Fetching the data: the bundle (from the Cache API when its version is unchanged) and the
/// basemap, each landing in the state when it arrives.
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
        js_sys::futures::spawn_local(async move {
            match platform::fetch_bytes(crate::BASEMAP_URL).await {
                Ok(bytes) => {
                    platform::mark("basemap-fetched");
                    map.update(move |s: &mut State, _| s.land_basemap(&bytes));
                }
                Err(e) => platform::log(&format!("basemap: {e}")),
            }
        });
        js_sys::futures::spawn_local(async move {
            match bundle().await {
                Ok(atlas) => handle.update(move |s: &mut State, _| {
                    s.land(atlas);
                    platform::mark("atlas-interactive");
                }),
                Err(e) => handle.update(move |s: &mut State, _| s.fail(e)),
            }
        });
    }

    #[cfg(target_arch = "wasm32")]
    async fn bundle() -> Result<atlas_core::Atlas, String> {
        use crate::platform;
        let version = platform::fetch_text(crate::VERSION_URL).await?;
        let key = serde_json::from_str::<serde_json::Value>(&version)
            .ok()
            .and_then(|v| v.get("sha256").and_then(|s| s.as_str()).map(str::to_owned))
            .unwrap_or_default();
        let (bytes, cached) = platform::cached_bytes(crate::BUNDLE_URL, &key).await?;
        platform::mark(if cached {
            "atlas-from-cache"
        } else {
            "atlas-fetched"
        });
        let atlas = atlas_core::Atlas::from_bytes(&bytes).map_err(|e| e.to_string())?;
        platform::mark("atlas-decoded");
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
