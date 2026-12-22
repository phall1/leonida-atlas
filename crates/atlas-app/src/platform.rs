//! The browser: storage, the address bar, timing, sharing and data fetches. Natively (tests, the
//! headless render) these are inert or read files, so the rest of the app stays pure.

/// `localStorage` keys, as the TypeScript app used them (a returning player keeps their state).
pub mod keys {
    pub const FOUND: &str = "leonida-atlas:found:v2";
    pub const ME: &str = "leonida-atlas:me";
    pub const CHAPTER: &str = "leonida-atlas:chapter";
    pub const RECENT: &str = "leonida-atlas:recent";
    pub const HIDDEN: &str = "leonida-atlas:hidden";
    /// The command palette's recent items: (title, sub, action key).
    pub const PALETTE: &str = "leonida-atlas:palette-recent";
    /// Whether the 3D world's touch hint has been seen.
    pub const TOUCH_HINT: &str = "leonida-atlas:touch-hint";
    pub use atlas_theme::THEME_KEY as THEME;
}

#[cfg(target_arch = "wasm32")]
mod web {
    use js_sys::futures::JsFuture;
    use wasm_bindgen::{JsCast, JsValue};

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    pub fn load(key: &str) -> Option<String> {
        storage()?.get_item(key).ok()?
    }

    pub fn save(key: &str, value: &str) {
        // Storage can be full or disabled; the app keeps working for this visit.
        if let Some(s) = storage() {
            let _ = s.set_item(key, value);
        }
    }

    pub fn now_ms() -> f64 {
        web_sys::window()
            .and_then(|w| w.performance())
            .map_or(0.0, |p| p.now())
    }

    pub fn log(line: &str) {
        web_sys::console::log_1(&line.into());
    }

    pub fn prefers_light() -> bool {
        web_sys::window()
            .and_then(|w| {
                w.match_media("(prefers-color-scheme: light)")
                    .ok()
                    .flatten()
            })
            .is_some_and(|m| m.matches())
    }

    pub fn href() -> String {
        web_sys::window()
            .and_then(|w| w.location().href().ok())
            .unwrap_or_default()
    }

    /// The route a prerendered page hands the app (`<div id="atlas" data-route="/vehicles/thrax">`).
    pub fn data_route() -> Option<String> {
        mount_data("route")
    }

    /// A `data-<name>` attribute of the mount, when set and not empty.
    pub fn mount_data(name: &str) -> Option<String> {
        let el = web_sys::window()?.document()?.get_element_by_id("atlas")?;
        el.get_attribute(&format!("data-{name}"))
            .filter(|r| !r.is_empty())
    }

    pub fn origin() -> String {
        web_sys::window()
            .and_then(|w| w.location().origin().ok())
            .unwrap_or_default()
    }

    /// Marks a moment on the page's timeline (`performance.mark`), read by the screenshot tool.
    pub fn mark(name: &str) {
        let Some(perf) = web_sys::window().and_then(|w| w.performance()) else {
            return;
        };
        let _ = perf.mark(name);
        log(&format!("atlas: {name} at {:.0} ms", perf.now()));
    }

    async fn response(url: &str) -> Result<web_sys::Response, String> {
        let window = web_sys::window().ok_or("no window")?;
        let value = JsFuture::from(window.fetch_with_str(url))
            .await
            .map_err(|e| format!("{url}: {e:?}"))?;
        let r: web_sys::Response = value.dyn_into().map_err(|_| "not a response".to_owned())?;
        if !r.ok() {
            return Err(format!("{url}: HTTP {}", r.status()));
        }
        Ok(r)
    }

    async fn bytes_of(r: web_sys::Response) -> Result<Vec<u8>, String> {
        let buffer = JsFuture::from(r.array_buffer().map_err(|e| format!("{e:?}"))?)
            .await
            .map_err(|e| format!("{e:?}"))?;
        Ok(js_sys::Uint8Array::new(&buffer).to_vec())
    }

    pub async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
        bytes_of(response(url).await?).await
    }

    /// Waits for the shell page's `atlasFirstFrame` promise (the app's first frame on screen);
    /// returns at once without a shell page.
    pub async fn first_frame() {
        let global = js_sys::global();
        let Ok(promise) = js_sys::Reflect::get(&global, &JsValue::from_str("atlasFirstFrame"))
        else {
            return;
        };
        if let Ok(promise) = promise.dyn_into::<js_sys::Promise>() {
            let _ = JsFuture::from(promise).await;
        }
    }

    /// Resolves in a later task: whatever input or frame is waiting runs first.
    pub async fn next_task() {
        let promise = js_sys::Promise::new(&mut |resolve, _| {
            if let Some(w) = web_sys::window() {
                let _ = w.set_timeout_with_callback(&resolve);
            }
        });
        let _ = JsFuture::from(promise).await;
    }

    /// Resolves when the browser is idle (`requestIdleCallback`, at most 2 s away), or after
    /// half a second where there is no such call (Safari).
    pub async fn idle() {
        let promise = js_sys::Promise::new(&mut |resolve, _| {
            let Some(w) = web_sys::window() else {
                return;
            };
            let ric = js_sys::Reflect::get(&w, &JsValue::from_str("requestIdleCallback"))
                .ok()
                .and_then(|f| f.dyn_into::<js_sys::Function>().ok());
            let called = ric.is_some_and(|ric| {
                let options = js_sys::Object::new();
                let _ = js_sys::Reflect::set(&options, &"timeout".into(), &2000.into());
                ric.call2(&w, &resolve, &options).is_ok()
            });
            if !called {
                let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 500);
            }
        });
        let _ = JsFuture::from(promise).await;
    }

    /// Deletes the Cache API store earlier versions kept the bundle in (12 MB per visitor); the
    /// HTTP cache holds the content-hashed bundle now.
    pub fn drop_legacy_cache() {
        let Some(caches) = web_sys::window().and_then(|w| w.caches().ok()) else {
            return;
        };
        let _ = caches.delete("leonida-atlas-data");
    }

    /// The share sheet where there is one, else the clipboard. Returns what happened.
    pub fn share(title: &str, url: &str, done: impl FnOnce(&'static str) + 'static) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let navigator = window.navigator();
        let data = web_sys::ShareData::new();
        data.set_title(&format!("{title}, Leonida Atlas"));
        data.set_url(url);
        let can_share =
            js_sys::Reflect::has(&navigator, &JsValue::from_str("share")).unwrap_or(false);
        let clipboard = navigator.clipboard();
        let url = url.to_owned();
        js_sys::futures::spawn_local(async move {
            if can_share
                && JsFuture::from(navigator.share_with_data(&data))
                    .await
                    .is_ok()
            {
                return done("Shared");
            }
            let copied = JsFuture::from(clipboard.write_text(&url)).await.is_ok();
            done(if copied {
                "Link copied"
            } else {
                "Couldn't share"
            });
        });
    }
}

#[cfg(target_arch = "wasm32")]
pub use web::*;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    pub fn load(_: &str) -> Option<String> {
        None
    }
    pub fn save(_: &str, _: &str) {}
    pub fn now_ms() -> f64 {
        0.0
    }
    pub fn log(line: &str) {
        eprintln!("{line}");
    }
    pub fn prefers_light() -> bool {
        false
    }
    pub fn href() -> String {
        std::env::var("ATLAS_URL").unwrap_or_else(|_| "/".into())
    }
    pub fn data_route() -> Option<String> {
        None
    }
    pub fn origin() -> String {
        atlas_core::catalogue::SITE.to_owned()
    }
    pub fn mark(_: &str) {}
    pub fn share(_: &str, _: &str, done: impl FnOnce(&'static str) + 'static) {
        done("Link copied");
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

/// A stored JSON value, or `fallback` when missing or unreadable.
pub fn load_json<T: serde::de::DeserializeOwned>(key: &str, fallback: T) -> T {
    load(key)
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or(fallback)
}

pub fn save_json<T: serde::Serialize>(key: &str, value: &T) {
    if let Ok(raw) = serde_json::to_string(value) {
        save(key, &raw);
    }
}
