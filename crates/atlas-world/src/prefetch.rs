//! Prefetching the 3D world from the 2D map, so switching to 3D draws at once.
//!
//! While the 2D map is at rest the app calls [`Prefetch::idle`] with its camera. After a short
//! pause, one file at a time and at the browser's low priority, it warms the HTTP cache with the
//! manifest, the whole-island pack, then the packs a 3D view over the same ground needs, most
//! wanted first, up to a byte budget. Packs are named by their hash and cached for good, so the
//! 3D view later reads them from disk. It does nothing when the browser asks to save data, and
//! natively.

use crate::camera::{self, MapView};
use crate::format::Manifest;
use crate::handoff::{self, MapCamera2D};

/// Bytes a prefetch may fetch for one view (the whole-island pack and manifest come first).
pub const BUDGET: usize = 1_500_000;
/// Milliseconds the map must stay at rest before a prefetch starts.
pub const PAUSE_MS: i32 = 1200;

/// Prefetches the world near the 2D map's camera; one per app.
pub struct Prefetch {
    base: String,
    /// The view last prefetched (scene x, z, distance), so a map at rest asks once.
    last: Option<[f64; 3]>,
    #[cfg(target_arch = "wasm32")]
    state: std::rc::Rc<std::cell::RefCell<web::State>>,
}

impl Prefetch {
    /// `base` is the world's URL prefix (`/3d`).
    pub fn new(base: impl Into<String>) -> Prefetch {
        Prefetch {
            base: base.into().trim_end_matches('/').to_string(),
            last: None,
            #[cfg(target_arch = "wasm32")]
            state: Default::default(),
        }
    }

    /// The 2D map is at rest showing `map` in a window `height` CSS pixels tall: prefetch the 3D
    /// view over the same ground, unless that view (or one close to it) was prefetched already.
    pub fn idle(&mut self, map: &MapCamera2D, height: f64) {
        let pose = handoff::world_view_of(map, height);
        let view = camera::limit(MapView {
            x: pose.x,
            y: 0.0,
            z: pose.z,
            distance: pose.distance,
            heading: pose.heading,
            pitch: pose.pitch,
            damping: 1.0,
        });
        let key = [view.x, view.z, view.distance];
        let near = self.last.is_some_and(|l| {
            (l[0] - key[0]).hypot(l[1] - key[1]) < key[2] * 0.25
                && (l[2] / key[2] - 1.0).abs() < 0.3
        });
        if near {
            return;
        }
        if self.start(view) {
            self.last = Some(key);
        }
    }

    /// The manifest a prefetch fetched, for the renderer to start from
    /// ([`crate::WorldRenderer::with_manifest`]).
    pub fn manifest(&self) -> Option<Manifest> {
        #[cfg(target_arch = "wasm32")]
        {
            self.state.borrow().manifest.clone()
        }
        #[cfg(not(target_arch = "wasm32"))]
        None
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn start(&mut self, _: MapView) -> bool {
        let _ = &self.base;
        true
    }

    #[cfg(target_arch = "wasm32")]
    fn start(&mut self, view: MapView) -> bool {
        web::start(&self.base, view, &self.state)
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;
    use std::rc::Rc;

    use js_sys::futures::JsFuture;
    use wasm_bindgen::JsValue;

    use super::{BUDGET, PAUSE_MS};
    use crate::camera::{self, MapView};
    use crate::fetch::warm;
    use crate::format::Manifest;
    use crate::math::Frustum;
    use crate::renderer::view_projection;
    use crate::stream::Quadtree;

    #[derive(Default)]
    pub struct State {
        busy: bool,
        pub manifest: Option<Manifest>,
        /// Packs already warmed.
        done: std::collections::HashSet<String>,
    }

    /// Starts a prefetch for `view`; false when one is running (the caller asks again later).
    pub fn start(base: &str, view: MapView, state: &Rc<RefCell<State>>) -> bool {
        if state.borrow().busy || save_data() {
            return false;
        }
        state.borrow_mut().busy = true;
        let (base, state) = (base.to_string(), Rc::clone(state));
        js_sys::futures::spawn_local(async move {
            sleep(PAUSE_MS).await;
            run(&base, view, &state).await;
            state.borrow_mut().busy = false;
        });
        true
    }

    async fn run(base: &str, view: MapView, state: &Rc<RefCell<State>>) {
        if state.borrow().manifest.is_none() {
            let Ok(bytes) = warm(&format!("{base}/world.json")).await else {
                return;
            };
            let Ok(m) = std::str::from_utf8(&bytes)
                .map_err(|e| e.to_string())
                .and_then(Manifest::parse)
            else {
                return;
            };
            state.borrow_mut().manifest = Some(m);
        }
        let urls: Vec<String> = {
            let s = state.borrow();
            let Some(manifest) = s.manifest.as_ref() else {
                return;
            };
            let tree = Quadtree::new(manifest);
            let vp = view_projection(&view, 1.6);
            let frustum = Frustum::new(&vp, [0.0; 3]);
            tree.packs_for(camera::eye(&view), Some(&frustum))
                .into_iter()
                .filter_map(|(pack, _)| manifest.pack_url(base, pack))
                .filter(|url| !s.done.contains(url))
                .collect()
        };
        let mut bytes = 0;
        for url in urls {
            if bytes > BUDGET {
                break;
            }
            // Wait for a quiet moment between files.
            sleep(50).await;
            if let Ok(b) = warm(&url).await {
                bytes += b.len();
                state.borrow_mut().done.insert(url);
            }
        }
    }

    /// Whether the browser asks pages to save data (`navigator.connection.saveData`).
    fn save_data() -> bool {
        let Some(window) = web_sys::window() else {
            return true;
        };
        let connection = js_sys::Reflect::get(&window.navigator(), &"connection".into())
            .unwrap_or(JsValue::UNDEFINED);
        if connection.is_undefined() {
            return false;
        }
        let save = js_sys::Reflect::get(&connection, &"saveData".into()).unwrap_or(JsValue::FALSE);
        let kind = js_sys::Reflect::get(&connection, &"effectiveType".into())
            .ok()
            .and_then(|v| v.as_string())
            .unwrap_or_default();
        save.is_truthy() || kind.contains("2g")
    }

    async fn sleep(ms: i32) {
        let promise = js_sys::Promise::new(&mut |resolve, _| {
            if let Some(w) = web_sys::window() {
                let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
            }
        });
        let _ = JsFuture::from(promise).await;
    }
}
