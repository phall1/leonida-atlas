//! Fetching world files: the manifest and gzipped tile packs, a few at a time, most wanted first.
//! In the browser with `fetch`, inflated by the browser's own `DecompressionStream` off the main
//! thread as the bytes arrive; natively from a directory (the base is a path), on threads.
//! Results wait in a shared inbox the renderer drains each frame.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use crate::format::Pack;

/// What a fetch is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Job {
    Manifest,
    Pack(Pack),
}

/// A finished fetch: the job and its (inflated, when it was gzipped) bytes.
pub type Done = (Job, Result<Vec<u8>, String>);

/// How urgent a fetch is, for the browser's scheduler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    High,
    Auto,
    Low,
}

/// Fetches files under one base, `concurrency` at a time.
pub struct Fetcher {
    base: String,
    running: HashSet<Job>,
    inbox: Arc<Mutex<Vec<Done>>>,
    concurrency: usize,
    /// Bytes (inflated) and files fetched so far.
    pub bytes: usize,
    pub loaded: usize,
}

impl Fetcher {
    /// `base` is a URL prefix in the browser (`/3d`) and a directory natively.
    pub fn new(base: impl Into<String>) -> Fetcher {
        Fetcher {
            base: base.into().trim_end_matches('/').to_string(),
            running: HashSet::new(),
            inbox: Arc::default(),
            concurrency: 6,
            bytes: 0,
            loaded: 0,
        }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// At most this many files in flight.
    pub fn set_concurrency(&mut self, n: usize) {
        self.concurrency = n.max(1);
    }

    /// Files in flight.
    pub fn pending(&self) -> usize {
        self.running.len()
    }

    /// How many more fetches could start now.
    pub fn free(&self) -> usize {
        self.concurrency.saturating_sub(self.running.len())
    }

    /// Whether another fetch could start now.
    pub fn has_slot(&self) -> bool {
        self.running.len() < self.concurrency
    }

    pub fn is_running(&self, job: Job) -> bool {
        self.running.contains(&job)
    }

    /// Starts the manifest (`{base}/world.json`).
    pub fn start_manifest(&mut self) {
        let url = format!("{}/world.json", self.base);
        self.start(Job::Manifest, url, Priority::High);
    }

    /// Starts `job` from `url` if a slot is free; whether it started (or was already running).
    pub fn start(&mut self, job: Job, url: String, priority: Priority) -> bool {
        if self.running.contains(&job) {
            return true;
        }
        if !self.has_slot() {
            return false;
        }
        self.running.insert(job);
        spawn(url, job, priority, Arc::clone(&self.inbox));
        true
    }

    /// What finished since the last call.
    pub fn take(&mut self) -> Vec<Done> {
        let done = std::mem::take(&mut *self.inbox.lock().expect("fetch inbox"));
        for (job, result) in &done {
            self.running.remove(job);
            if let Ok(bytes) = result {
                self.bytes += bytes.len();
                self.loaded += 1;
            }
        }
        done
    }

    /// Blocks until everything in flight finished (native tests and tools).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn wait(&mut self) -> Vec<Done> {
        let mut all = Vec::new();
        while !self.running.is_empty() {
            all.extend(self.take());
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        all
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn(path: String, job: Job, _: Priority, inbox: Arc<Mutex<Vec<Done>>>) {
    std::thread::spawn(move || {
        let result = std::fs::read(&path)
            .map_err(|e| format!("{path}: {e}"))
            .and_then(|bytes| crate::inflate::gunzip(&bytes));
        inbox.lock().expect("fetch inbox").push((job, result));
    });
}

#[cfg(target_arch = "wasm32")]
fn spawn(url: String, job: Job, priority: Priority, inbox: Arc<Mutex<Vec<Done>>>) {
    js_sys::futures::spawn_local(async move {
        let result = web::fetch(&url, priority, job != Job::Manifest).await;
        inbox.lock().expect("fetch inbox").push((job, result));
    });
}

/// Fetches `url` at low priority without inflating it (prefetching warms the browser's cache).
#[cfg(target_arch = "wasm32")]
pub(crate) async fn warm(url: &str) -> Result<Vec<u8>, String> {
    web::fetch(url, Priority::Low, false).await
}

#[cfg(target_arch = "wasm32")]
mod web {
    use js_sys::futures::JsFuture;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::*;

    // `web_sys` gates DecompressionStream behind its unstable APIs; every browser has it.
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = DecompressionStream)]
        type Decompression;
        #[wasm_bindgen(constructor, js_class = "DecompressionStream", catch)]
        fn new(format: &str) -> Result<Decompression, JsValue>;
        #[wasm_bindgen(method, getter)]
        fn readable(this: &Decompression) -> web_sys::ReadableStream;
        #[wasm_bindgen(method, getter)]
        fn writable(this: &Decompression) -> web_sys::WritableStream;
    }

    use super::Priority;

    /// The body of `url`; when `gunzip`, inflated by a `DecompressionStream` as it streams in
    /// (or by miniz when the browser has none).
    pub async fn fetch(url: &str, priority: Priority, gunzip: bool) -> Result<Vec<u8>, String> {
        let window = web_sys::window().ok_or("no window")?;
        let init = web_sys::RequestInit::new();
        let level = match priority {
            Priority::High => "high",
            Priority::Auto => "auto",
            Priority::Low => "low",
        };
        let _ = js_sys::Reflect::set(&init, &"priority".into(), &level.into());
        let response: web_sys::Response =
            JsFuture::from(window.fetch_with_str_and_init(url, &init))
                .await
                .map_err(|e| format!("{url}: {e:?}"))?
                .dyn_into()
                .map_err(|_| format!("{url}: not a response"))?;
        if !response.ok() {
            return Err(format!("{url}: HTTP {}", response.status()));
        }
        let inflated = if gunzip { inflating(&response) } else { None };
        let source = inflated.as_ref().unwrap_or(&response);
        let buffer = JsFuture::from(source.array_buffer().map_err(|e| format!("{url}: {e:?}"))?)
            .await
            .map_err(|e| format!("{url}: {e:?}"))?;
        let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
        if !gunzip {
            return Ok(bytes);
        }
        // Bytes the stream did not inflate (no DecompressionStream) still start with gzip's
        // magic; inflated bytes pass through.
        crate::inflate::gunzip(&bytes)
    }

    /// The response's body piped through a gzip `DecompressionStream`, as a new response.
    fn inflating(response: &web_sys::Response) -> Option<web_sys::Response> {
        let body = response.body()?;
        let stream = Decompression::new("gzip").ok()?;
        let pair = web_sys::ReadableWritablePair::new(&stream.readable(), &stream.writable());
        let piped = body.pipe_through(&pair);
        web_sys::Response::new_with_opt_readable_stream(Some(&piped)).ok()
    }
}
