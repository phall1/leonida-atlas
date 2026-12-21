//! Fetching world files: the manifest and gzipped tiles, at most a few at a time, nearest first.
//! In the browser with `fetch`; natively from a directory (the base is a path), on threads.
//! Results wait in a shared inbox the renderer drains each frame.

use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, Mutex};

use crate::format::TileKey;

/// What a fetch is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Job {
    Manifest,
    Tile(TileKey),
}

pub type Done = (Job, Result<Vec<u8>, String>);

/// Fetches files under one base, `concurrency` at a time.
pub struct Fetcher {
    base: String,
    running: HashSet<Job>,
    inbox: Arc<Mutex<Vec<Done>>>,
    concurrency: usize,
    /// Bytes and files fetched so far.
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

    fn url(&self, job: Job) -> String {
        match job {
            Job::Manifest => format!("{}/world.json", self.base),
            Job::Tile(key) => key.url(&self.base),
        }
    }

    /// Files in flight.
    pub fn pending(&self) -> usize {
        self.running.len()
    }

    pub fn is_running(&self, job: Job) -> bool {
        self.running.contains(&job)
    }

    /// Starts `job` if a slot is free; whether it started (or was already running).
    pub fn start(&mut self, job: Job) -> bool {
        if self.running.contains(&job) {
            return true;
        }
        if self.running.len() >= self.concurrency {
            return false;
        }
        self.running.insert(job);
        spawn(self.url(job), job, Arc::clone(&self.inbox));
        true
    }

    /// Starts the wanted tiles, lowest priority value first, as slots allow.
    pub fn start_wanted(&mut self, wanted: &[(TileKey, f64)]) {
        let mut order: Vec<&(TileKey, f64)> = wanted.iter().collect();
        order.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut seen = BTreeSet::new();
        for &&(key, _) in &order {
            if !seen.insert(key) {
                continue;
            }
            if !self.start(Job::Tile(key)) {
                break;
            }
        }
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
fn spawn(path: String, job: Job, inbox: Arc<Mutex<Vec<Done>>>) {
    std::thread::spawn(move || {
        let result = std::fs::read(&path).map_err(|e| format!("{path}: {e}"));
        inbox.lock().expect("fetch inbox").push((job, result));
    });
}

#[cfg(target_arch = "wasm32")]
fn spawn(url: String, job: Job, inbox: Arc<Mutex<Vec<Done>>>) {
    js_sys::futures::spawn_local(async move {
        let result = fetch_bytes(&url).await;
        inbox.lock().expect("fetch inbox").push((job, result));
    });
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
        .map_err(|_| format!("{url}: not a response"))?;
    if !response.ok() {
        return Err(format!("{url}: HTTP {}", response.status()));
    }
    let buffer = JsFuture::from(
        response
            .array_buffer()
            .map_err(|e| format!("{url}: {e:?}"))?,
    )
    .await
    .map_err(|e| format!("{url}: {e:?}"))?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}
