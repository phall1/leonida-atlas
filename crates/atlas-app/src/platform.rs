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
        let el = web_sys::window()?.document()?.get_element_by_id("atlas")?;
        el.get_attribute("data-route").filter(|r| !r.is_empty())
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

    pub async fn fetch_text(url: &str) -> Result<String, String> {
        let r = response(url).await?;
        let text = JsFuture::from(r.text().map_err(|e| format!("{e:?}"))?)
            .await
            .map_err(|e| format!("{e:?}"))?;
        text.as_string().ok_or_else(|| "not text".to_owned())
    }

    pub async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
        bytes_of(response(url).await?).await
    }

    /// The Cache API's store for the app's data (absent on insecure origins and old browsers).
    async fn cache() -> Option<web_sys::Cache> {
        let caches = web_sys::window()?.caches().ok()?;
        let open = JsFuture::from(caches.open("leonida-atlas-data"))
            .await
            .ok()?;
        open.dyn_into().ok()
    }

    /// `url` from the Cache API when it holds it under `key` (the bundle's sha256), else fetched
    /// and stored there, with older versions dropped. Repeat visits read no network at all.
    pub async fn cached_bytes(url: &str, key: &str) -> Result<(Vec<u8>, bool), String> {
        let cached_url = format!("{url}?v={key}");
        let Some(cache) = cache().await else {
            return Ok((fetch_bytes(&cached_url).await?, false));
        };
        if let Ok(hit) = JsFuture::from(cache.match_with_str(&cached_url)).await
            && let Ok(r) = hit.dyn_into::<web_sys::Response>()
        {
            return Ok((bytes_of(r).await?, true));
        }
        let r = response(&cached_url).await?;
        let copy = r.clone().map_err(|e| format!("{e:?}"))?;
        let bytes = bytes_of(r).await?;
        drop_stale(&cache, url).await;
        let _ = JsFuture::from(cache.put_with_str(&cached_url, &copy)).await;
        Ok((bytes, false))
    }

    async fn drop_stale(cache: &web_sys::Cache, url: &str) {
        let Ok(list) = JsFuture::from(cache.keys()).await else {
            return;
        };
        let list: js_sys::Array = list.unchecked_into();
        for request in list.iter() {
            let Ok(request) = request.dyn_into::<web_sys::Request>() else {
                continue;
            };
            if request
                .url()
                .split('?')
                .next()
                .is_some_and(|u| u.ends_with(url.trim_start_matches('.')))
            {
                let _ = JsFuture::from(cache.delete_with_request(&request)).await;
            }
        }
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
