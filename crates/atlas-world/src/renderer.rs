//! The world renderer: streams tiles around the camera, builds their meshes within a time budget,
//! renders the frame offscreen (HDR colour and reversed-Z depth) and paints it into an
//! `El::effect` slot inside Rune's own pass.
//!
//! Per frame: [`WorldRenderer::prepare`] (or [`WorldRenderer::update`] then
//! [`WorldRenderer::encode`]) before `f.ui.draw_with`, and [`WorldRenderer::paint`] inside it.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use rune::compose::Frame;
use rune_gpu as g;

use crate::camera::{self, MapView, Vec3};
use crate::fetch::{Fetcher, Job, Priority};
use crate::format::{Building, Manifest, Pack, Tile, TileKey, decode_pack, decode_tile, pack_of};
use crate::gpu::{
    CASCADES, Globals, Gpu, PLACE_STRIDE, PLACES, Place, SHADOW_SIZE, Scaler, Setup, TileBuffers,
    draw_indexed,
};
use crate::ground::Ground;
use crate::math::{self, Aabb, Frustum};
use crate::mesh;
use crate::palette::WorldPalette;
use crate::shadow::Cascades;
use crate::sky::{Sky, SkyState};
use crate::stream::{Quadtree, Selection, TileState};
use crate::trees;

/// How the renderer is set up.
#[derive(Clone, Debug)]
pub struct WorldConfig {
    /// Where the world's files are: a URL prefix in the browser (`/3d`), a directory natively.
    pub base: String,
    /// The `El::effect` mark of the slot the world paints into.
    pub mark: u32,
    pub palette: WorldPalette,
    /// Multisampling of the offscreen frame at [`Quality::High`]: 1 or 4.
    pub samples: u32,
    /// How the frame trades looks for speed.
    pub quality: Quality,
    /// The frame interval (ms) dynamic resolution keeps to: it renders fewer pixels while frames
    /// come slower than this, and more again once they keep up. 0 keeps the scale fixed.
    pub frame_budget_ms: f64,
    /// The least share of the slot's pixels (on each side) dynamic resolution goes down to.
    pub min_scale: f32,
    /// How eagerly tiles refine (split below `detail` tile sizes of distance).
    pub detail: f64,
    /// Milliseconds a frame may spend building and uploading tile meshes (one step of one tile
    /// always runs, so the world never stalls).
    pub budget_ms: f64,
    /// Tiles kept before the least recently drawn go.
    pub max_tiles: usize,
    /// Time each pass on the GPU (native, devices with `TIMESTAMP_QUERY`): see
    /// [`WorldRenderer::pass_times`].
    pub profile: bool,
}

impl Default for WorldConfig {
    fn default() -> WorldConfig {
        WorldConfig {
            base: "/3d".into(),
            mark: 0x3D,
            palette: WorldPalette::default(),
            samples: 4,
            quality: Quality::Auto,
            frame_budget_ms: 1000.0 / 60.0,
            min_scale: 0.5,
            detail: 1.7,
            budget_ms: 4.0,
            max_tiles: 320,
            profile: false,
        }
    }
}

/// How the frame trades looks for speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
    /// [`Quality::Low`] on phones (a small screen at two or more device pixels to the CSS
    /// pixel), [`Quality::High`] elsewhere.
    #[default]
    Auto,
    /// [`WorldConfig::samples`] multisampling, 2048-texel shadow cascades, every device pixel.
    High,
    /// No multisampling, 1024-texel shadow cascades, and at most two device pixels to the CSS
    /// pixel (a phone's three would cost more than twice the work for little to see).
    Low,
}

/// The device pixels to the CSS pixel [`Quality::Low`] renders at most.
const LOW_PIXEL_RATIO: f32 = 2.0;

/// What a renderer sets up on a device at `config.quality`, for a slot of `size` device pixels
/// at `pixel_ratio`: the quality it settled on, the GPU's setup, and the dynamic resolution.
fn choose(config: &WorldConfig, pixel_ratio: f32, size: [u32; 2]) -> (Quality, Setup, Scaler) {
    let ratio = if pixel_ratio > 0.0 { pixel_ratio } else { 1.0 };
    let css = size.map(|v| v as f32 / ratio);
    let phone = ratio >= 2.0 && css[0].min(css[1]) <= 600.0;
    let quality = match config.quality {
        Quality::Auto if phone => Quality::Low,
        Quality::Auto => Quality::High,
        q => q,
    };
    let (samples, shadow_size, max) = match quality {
        Quality::Low => (1, 1024, (LOW_PIXEL_RATIO / ratio).min(1.0)),
        _ => (config.samples, SHADOW_SIZE, 1.0),
    };
    let min = config.min_scale.min(max);
    let setup = Setup {
        samples,
        shadow_size,
        profile: config.profile,
    };
    (quality, setup, Scaler::new(max, min, max))
}

/// What the renderer did lately, for overlays and logs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldStats {
    /// Tiles whose terrain drew last frame.
    pub drawn: usize,
    /// Tiles on the GPU.
    pub resident: usize,
    /// Fetches in flight.
    pub pending: usize,
    /// Tiles decoded and waiting for their meshes.
    pub queued: usize,
    pub failed: usize,
    pub triangles: u64,
    pub gpu_bytes: u64,
    pub fetched_bytes: usize,
    /// Smoothed frame interval and CPU time in `prepare`, milliseconds.
    pub frame_ms: f64,
    pub prepare_ms: f64,
    /// The longest `prepare` so far, milliseconds.
    pub worst_prepare_ms: f64,
    /// The slot's device pixels to the CSS pixel (from `prepare`; 0 unknown, taken as 1).
    pub pixel_ratio: f32,
    /// The quality chosen, its multisampling and shadow cascades' size.
    pub quality: Quality,
    pub samples: u32,
    pub shadow_size: u32,
    /// The share of the slot's pixels (on each side) the frame renders, and its size.
    pub render_scale: f32,
    pub render_size: [u32; 2],
}

/// A building under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct BuildingPick {
    pub tile: TileKey,
    pub index: usize,
    pub building: Building,
    /// Where the ray met it, scene metres.
    pub point: Vec3,
    pub distance: f64,
}

struct Resident {
    tile: Arc<Tile>,
    buffers: Option<TileBuffers>,
    drawn: u64,
}

/// A tile's meshes part-built: one step per call, so no frame takes a whole tile at once.
struct Build {
    key: TileKey,
    step: u8,
    terrain: Vec<mesh::TerrainVertex>,
    roads: mesh::Mesh<mesh::RoadVertex>,
    buildings: mesh::Mesh<mesh::BuildingVertex>,
    forest: trees::Forest,
}

pub struct WorldRenderer {
    config: WorldConfig,
    fetcher: Fetcher,
    manifest: Option<Manifest>,
    tree: Option<Quadtree>,
    tiles: HashMap<TileKey, Resident>,
    /// Decoded tiles the walk wants meshed, most wanted first.
    queue: VecDeque<TileKey>,
    /// The tile whose meshes are being built.
    building: Option<Build>,
    /// Scratch for ordering wanted packs.
    packs: Vec<(Pack, f64)>,
    ground: Ground,
    sky: Sky,
    gpu: Option<Gpu>,
    selection: Selection,
    frame: u64,
    paints: u64,
    seconds: f64,
    stats: WorldStats,
    error: Option<String>,
    /// Which of the page marks (`world.first-frame`, `world.complete`) were set.
    marked: [bool; 2],
    /// A tile became ready since the last walk: the next may refine it.
    changed: bool,
}

/// Marks a moment on the page's timeline (`performance.mark`), for load measurements.
fn mark(name: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(perf) = web_sys::window().and_then(|w| w.performance()) {
        let _ = perf.mark(name);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = name;
}

/// Milliseconds on a monotonic clock.
pub fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::OnceLock;
        use std::time::Instant;
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
    }
}

fn smooth(old: f64, new: f64) -> f64 {
    if old == 0.0 {
        new
    } else {
        old * 0.9 + new * 0.1
    }
}

impl WorldRenderer {
    /// A renderer that starts fetching the manifest at once; `ground` is shared with the controls.
    pub fn new(config: WorldConfig, ground: Ground) -> WorldRenderer {
        WorldRenderer::with_manifest(config, ground, None)
    }

    /// A renderer that starts from `manifest` when one was fetched already (a [`Prefetch`]'s:
    /// its packs are in the cache), saving the manifest's round trip; else as [`Self::new`].
    ///
    /// [`Prefetch`]: crate::Prefetch
    pub fn with_manifest(
        config: WorldConfig,
        ground: Ground,
        manifest: Option<Manifest>,
    ) -> WorldRenderer {
        let mut fetcher = Fetcher::new(config.base.clone());
        if manifest.is_none() {
            fetcher.start_manifest();
        }
        let mut renderer = WorldRenderer {
            config,
            fetcher,
            manifest: None,
            tree: None,
            tiles: HashMap::new(),
            queue: VecDeque::new(),
            building: None,
            packs: Vec::new(),
            ground,
            sky: Sky::new(),
            gpu: None,
            selection: Selection::default(),
            frame: 0,
            paints: 0,
            seconds: 0.0,
            stats: WorldStats::default(),
            error: None,
            marked: [false; 2],
            changed: false,
        };
        if let Some(m) = manifest {
            renderer.adopt(m);
        }
        renderer
    }

    pub fn config(&self) -> &WorldConfig {
        &self.config
    }

    pub fn ground(&self) -> Ground {
        self.ground.clone()
    }

    pub fn manifest(&self) -> Option<&Manifest> {
        self.manifest.as_ref()
    }

    pub fn stats(&self) -> WorldStats {
        self.stats
    }

    /// The last thing that went wrong (a manifest that would not load, a bad sky program).
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn set_palette(&mut self, palette: WorldPalette) {
        self.config.palette = palette;
    }

    /// The lighting at `hours`.
    pub fn sky_at(&mut self, hours: f64) -> Option<SkyState> {
        self.sky.at(hours).map_err(|e| self.error = Some(e)).ok()
    }

    /// Whether frames should keep coming: files in flight or meshes to build.
    pub fn animating(&self) -> bool {
        self.fetcher.pending() > 0
            || !self.queue.is_empty()
            || self.building.is_some()
            || self.changed
            || self.tree.is_none() && self.error.is_none()
    }

    /// Drops every GPU resource (the device went away); tiles rebuild on the next device.
    pub fn release_gpu(&mut self) {
        self.gpu = None;
        self.building = None;
        for (key, r) in &mut self.tiles {
            if r.buffers.take().is_some()
                && let Some(t) = self.tree.as_mut()
            {
                t.set_state(*key, TileState::Arrived);
            }
        }
    }

    /// CPU work for a frame: take arrived files, choose tiles for `view`, ask for missing ones.
    pub fn update(&mut self, view: &MapView, aspect: f64, dt: f64) {
        self.frame += 1;
        self.seconds = (self.seconds + dt) % 3600.0;
        self.stats.frame_ms = smooth(self.stats.frame_ms, dt * 1000.0);
        for (job, result) in self.fetcher.take() {
            self.arrived(job, result);
        }
        let Some(tree) = self.tree.as_ref() else {
            return;
        };
        let vp = view_projection(view, aspect);
        let eye = camera::eye(view);
        let frustum = Frustum::new(&vp, [0.0; 3]);
        self.changed = false;
        tree.select_into(eye, Some(&frustum), &mut self.selection);
        let selection = &self.selection;
        for &key in selection.draw.iter().chain(&selection.features) {
            if let Some(r) = self.tiles.get_mut(&key) {
                r.drawn = self.frame;
            }
        }
        self.queue_wanted(eye, &frustum);
        self.evict();
        self.stats.pending = self.fetcher.pending();
        self.stats.fetched_bytes = self.fetcher.bytes;
    }

    fn arrived(&mut self, job: Job, result: Result<Vec<u8>, String>) {
        match (job, result) {
            (Job::Manifest, Ok(bytes)) => self.manifest_arrived(&bytes),
            (Job::Manifest, Err(e)) => self.error = Some(e),
            (Job::Pack(pack), Ok(bytes)) => self.pack_arrived(pack, &bytes),
            (Job::Pack(pack), Err(_)) => self.pack_failed(pack),
        }
    }

    /// Marks the first frame that draws ground, and the first at which nothing is left to load.
    fn mark_progress(&mut self) {
        let drawing = self
            .selection
            .draw
            .iter()
            .any(|k| self.tiles.get(k).is_some_and(|r| r.buffers.is_some()));
        if !self.marked[0] && drawing {
            self.marked[0] = true;
            mark("world.first-frame");
        }
        if self.marked[0] && !self.marked[1] && !self.animating() {
            self.marked[1] = true;
            mark("world.complete");
        }
    }

    /// The tiles a pack holds, by the manifest.
    fn members(&self, pack: Pack) -> Vec<TileKey> {
        let Some(tree) = self.tree.as_ref() else {
            return Vec::new();
        };
        match pack {
            Some(parent) => parent
                .children()
                .into_iter()
                .filter(|k| tree.exists(*k))
                .collect(),
            None => tree.roots().to_vec(),
        }
    }

    fn pack_failed(&mut self, pack: Pack) {
        for key in self.members(pack) {
            if self
                .tree
                .as_ref()
                .is_some_and(|t| t.state(key) == TileState::Loading)
            {
                self.fail(key);
            }
        }
    }

    fn pack_arrived(&mut self, pack: Pack, bytes: &[u8]) {
        let Ok(tiles) = decode_pack(bytes) else {
            return self.pack_failed(pack);
        };
        for raw in tiles {
            match decode_tile(raw) {
                Ok(tile) if pack_of(tile.key) == pack => self.tile_arrived(tile),
                _ => {}
            }
        }
        // Whatever the pack should have held and did not.
        self.pack_failed(pack);
    }

    fn manifest_arrived(&mut self, bytes: &[u8]) {
        let parsed = std::str::from_utf8(bytes)
            .map_err(|e| e.to_string())
            .and_then(Manifest::parse);
        match parsed {
            Ok(m) => self.adopt(m),
            Err(e) => self.error = Some(format!("world.json: {e}")),
        }
    }

    fn adopt(&mut self, m: Manifest) {
        let mut tree = Quadtree::new(&m);
        tree.detail = self.config.detail;
        self.tree = Some(tree);
        self.manifest = Some(m);
    }

    fn fail(&mut self, key: TileKey) {
        self.stats.failed += 1;
        if let Some(t) = self.tree.as_mut() {
            t.set_state(key, TileState::Failed);
        }
    }

    fn tile_arrived(&mut self, tile: Tile) {
        let key = tile.key;
        let Some(tree) = self.tree.as_mut() else {
            return;
        };
        // A pack fetched again for an evicted sibling: the others are already here.
        if !matches!(tree.state(key), TileState::Idle | TileState::Loading) {
            return;
        }
        let tile = Arc::new(tile);
        self.ground.insert(Arc::clone(&tile));
        tree.set_heights(
            key,
            f64::from(tile.min_height.min(0.0)),
            f64::from(tile.top()),
        );
        tree.set_state(key, TileState::Arrived);
        self.tiles.insert(
            key,
            Resident {
                tile,
                buffers: None,
                drawn: self.frame,
            },
        );
    }

    /// From this frame's wanted tiles: the decoded ones to mesh, most wanted first, and the
    /// packs to fetch for the rest, as slots allow. Tiles the walk no longer wants are not
    /// meshed (they wait, decoded, until wanted again or evicted). Slots left over fetch, at
    /// low priority, the packs the view will want once refined (`Quadtree::packs_for`), so the
    /// levels load side by side instead of one round trip after another.
    fn queue_wanted(&mut self, eye: Vec3, frustum: &Frustum) {
        let Some(tree) = self.tree.as_ref() else {
            return;
        };
        let wanted = &mut self.selection.wanted;
        wanted.sort_by(|a, b| a.1.total_cmp(&b.1));
        self.queue.clear();
        self.packs.clear();
        for &(key, priority) in wanted.iter() {
            match tree.state(key) {
                TileState::Arrived => self.queue.push_back(key),
                TileState::Idle => {
                    let pack = pack_of(key);
                    if !self.packs.iter().any(|(p, _)| *p == pack) {
                        self.packs.push((pack, priority));
                    }
                }
                _ => {}
            }
        }
        self.stats.queued = self.queue.len();
        let Some(manifest) = self.manifest.as_ref() else {
            return;
        };
        if self.packs.len() < self.fetcher.free() {
            for (pack, priority) in tree.packs_for(eye, Some(frustum)) {
                let idle = match pack {
                    Some(parent) => parent
                        .children()
                        .iter()
                        .any(|k| tree.exists(*k) && tree.state(*k) == TileState::Idle),
                    None => tree
                        .roots()
                        .iter()
                        .any(|k| tree.state(*k) == TileState::Idle),
                };
                if idle && !self.packs.iter().any(|(p, _)| *p == pack) {
                    self.packs.push((pack, AHEAD + priority));
                }
            }
        }
        for &(pack, priority) in &self.packs {
            if !self.fetcher.has_slot() {
                break;
            }
            let Some(url) = manifest.pack_url(self.fetcher.base(), pack) else {
                continue;
            };
            let urgency = if pack.is_none() || priority < 1.0 {
                Priority::High
            } else if priority < AHEAD {
                Priority::Auto
            } else {
                Priority::Low
            };
            self.fetcher.start(Job::Pack(pack), url, urgency);
        }
        // Mark what is now in flight, once the borrow of the manifest ends.
        let started: Vec<Pack> = self
            .packs
            .iter()
            .map(|(p, _)| *p)
            .filter(|p| self.fetcher.is_running(Job::Pack(*p)))
            .collect();
        for pack in started {
            for key in self.members(pack) {
                if let Some(t) = self.tree.as_mut()
                    && t.state(key) == TileState::Idle
                {
                    t.set_state(key, TileState::Loading);
                }
            }
        }
    }

    /// Drops the least recently drawn tiles past `max_tiles` (never the level-0 roots).
    fn evict(&mut self) {
        let over = self.tiles.len().saturating_sub(self.config.max_tiles);
        if over == 0 {
            return;
        }
        let building = self.building.as_ref().map(|b| b.key);
        let mut old: Vec<(u64, TileKey)> = self
            .tiles
            .iter()
            .filter(|(k, r)| k.level > 0 && r.drawn + 2 < self.frame && Some(**k) != building)
            .map(|(k, r)| (r.drawn, *k))
            .collect();
        old.sort();
        for (_, key) in old.into_iter().take(over) {
            self.tiles.remove(&key);
            self.ground.remove(key);
            if let Some(t) = self.tree.as_mut() {
                t.set_state(key, TileState::Idle);
            }
        }
    }

    /// GPU work for a frame: build meshes within the budget, then render the world for `view` at
    /// `hours` into the offscreen frame of `size` pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn encode(
        &mut self,
        device: &g::Device,
        queue: &g::Queue,
        key: rune::compose::DeviceKey,
        encoder: &mut g::CommandEncoder,
        view: &MapView,
        hours: f64,
        size: [u32; 2],
    ) {
        if self.gpu.as_ref().is_none_or(|gpu| gpu.key != key) {
            self.release_gpu();
            let (quality, setup, scaler) = choose(&self.config, self.stats.pixel_ratio, size);
            let mut gpu = Gpu::new(device, queue, key, setup);
            gpu.scaler = scaler;
            self.gpu = Some(gpu);
            self.stats.quality = quality;
            self.stats.samples = setup.samples;
            self.stats.shadow_size = setup.shadow_size;
        }
        self.build_meshes(device, queue);
        let aspect = f64::from(size[0].max(1)) / f64::from(size[1].max(1));
        // Dynamic resolution: the frame renders at a share of the slot's pixels, painted up.
        // Frames that stream tiles in are slow for the CPU's sake: they are not judged.
        let streaming = self.stats.queued > 0 || self.stats.pending > 0 || self.building.is_some();
        let size = {
            let gpu = self.gpu.as_mut().expect("made above");
            if streaming {
                gpu.scaler.rest();
            } else {
                gpu.scaler.frame(now_ms(), self.config.frame_budget_ms);
            }
            self.stats.render_scale = gpu.scaler.scale;
            gpu.scaler.size(size)
        };
        self.stats.render_size = size;
        let Some(sky) = self.sky_at(hours) else {
            return;
        };
        let strength = shadow_strength(view, &sky);
        let shadow_size = self.gpu.as_ref().map_or(SHADOW_SIZE, |g| g.shadow_size);
        let mut cascades = Cascades::new(view, aspect, sky.light_dir, strength, shadow_size);
        let eye = camera::eye(view);
        let tree = self.tree.as_ref();
        let tiles = &self.tiles;
        let buffers = |k: TileKey| tiles.get(&k)?.buffers.as_ref();
        let gpu = self.gpu.as_mut().expect("made above");
        let reach = |b: &Aabb| {
            (0..CASCADES).fold(0u8, |bits, c| {
                bits | (u8::from(cascades.reaches(c, b)) << c)
            })
        };
        gpu.lists.fill(
            &self.selection.draw,
            &self.selection.features,
            eye,
            &|k| tree.map(|t| t.bounds(k)),
            &reach,
        );
        let shadows = if strength > 0.0 {
            gpu.plan_shadows(&mut cascades, &|k| buffers(k).is_some())
        } else {
            0
        };
        let globals = self.globals(view, aspect, &sky, &cascades, size);
        let gpu = self.gpu.as_mut().expect("made above");
        queue.write_buffer(&gpu.globals, 0, bytemuck::bytes_of(&globals));
        gpu.write_cascades(queue, &cascades.matrices);
        gpu.target(device, size);
        gpu.begin_profile();
        gpu.record_luts(encoder, sky.hours, sky.aerosol, globals.eye[1]);
        let gpu = self.gpu.as_ref().expect("made above");
        gpu.record_shadows(encoder, &buffers, shadows);
        let (drawn, triangles) = record(gpu, encoder, &buffers);
        gpu.record_post(encoder);
        gpu.end_profile(encoder);
        self.stats.drawn = drawn;
        self.stats.triangles = triangles;
        self.stats.resident = self.tiles.values().filter(|r| r.buffers.is_some()).count();
        self.stats.gpu_bytes = self
            .tiles
            .values()
            .filter_map(|r| r.buffers.as_ref())
            .map(|b| b.bytes)
            .sum();
    }

    /// Builds and uploads meshes for the most wanted decoded tiles, one step (terrain, roads,
    /// buildings, trees, upload) at a time, until the frame's budget is spent.
    fn build_meshes(&mut self, device: &g::Device, queue: &g::Queue) {
        if self.gpu.is_none() {
            return;
        }
        let start = now_ms();
        loop {
            if self.building.is_none() {
                let Some(key) = self.next_to_build() else {
                    break;
                };
                self.building = Some(Build {
                    key,
                    step: 0,
                    terrain: Vec::new(),
                    roads: mesh::Mesh::default(),
                    buildings: mesh::Mesh::default(),
                    forest: trees::Forest::default(),
                });
            }
            self.build_step(device, queue);
            if now_ms() - start > self.config.budget_ms {
                break;
            }
        }
        self.stats.queued = self.queue.len();
    }

    /// The next wanted tile that is decoded and still here.
    fn next_to_build(&mut self) -> Option<TileKey> {
        while let Some(key) = self.queue.pop_front() {
            let arrived = self
                .tree
                .as_ref()
                .is_some_and(|t| t.state(key) == TileState::Arrived);
            if arrived && self.tiles.contains_key(&key) {
                return Some(key);
            }
        }
        None
    }

    fn build_step(&mut self, device: &g::Device, queue: &g::Queue) {
        let Some(mut b) = self.building.take() else {
            return;
        };
        let Some(tile) = self.tiles.get(&b.key).map(|r| Arc::clone(&r.tile)) else {
            return;
        };
        match b.step {
            0 => b.terrain = mesh::terrain(&tile),
            1 => b.roads = mesh::roads(&tile, &|x, y| tile.height_at(x, y)),
            2 => b.buildings = mesh::buildings(&tile.buildings),
            3 => {
                // The ancestors own the larger roads and buildings over this tile: trees keep
                // clear of them.
                let ancestors: Vec<Arc<Tile>> =
                    std::iter::successors(b.key.parent(), |k| k.parent())
                        .filter_map(|k| Some(Arc::clone(&self.tiles.get(&k)?.tile)))
                        .collect();
                let others: Vec<&Tile> = ancestors.iter().map(|t| t.as_ref()).collect();
                b.forest = trees::place(&tile, &others);
            }
            _ => {
                let Some(gpu) = self.gpu.as_ref() else { return };
                let buffers =
                    gpu.upload(device, queue, &b.terrain, &b.roads, &b.buildings, &b.forest);
                if let Some(r) = self.tiles.get_mut(&b.key) {
                    r.buffers = Some(buffers);
                }
                if let Some(t) = self.tree.as_mut() {
                    t.set_state(b.key, TileState::Ready);
                }
                self.changed = true;
                return;
            }
        }
        b.step += 1;
        self.building = Some(b);
    }

    fn globals(
        &self,
        view: &MapView,
        aspect: f64,
        sky: &SkyState,
        cascades: &Cascades,
        size: [u32; 2],
    ) -> Globals {
        let vp = view_projection(view, aspect);
        let (eye, forward, _, _) = camera::basis(view);
        let w = |v: [f32; 3], w: f32| [v[0], v[1], v[2], w];
        let [width, height] = size.map(|v| v.max(1) as f32);
        Globals {
            view_proj: vp,
            inv_view_proj: math::inverse(&math::mul(
                &math::projection(aspect as f32),
                &math::view(view, eye),
            )),
            eye: [
                eye[0] as f32,
                eye[1] as f32,
                eye[2] as f32,
                self.seconds as f32,
            ],
            light_dir: w(sky.light_dir, sky.night),
            sun_dir: w(sky.sun_dir, sky.golden),
            light: w(sky.light, sky.aerosol),
            zenith: w(sky.zenith, sky.exposure),
            horizon: w(sky.horizon, sky.windows),
            ambient: w(sky.ambient, sky.occupancy),
            cascades: cascades.matrices,
            splits: cascades.splits,
            texel: cascades.texel,
            forward: [forward[0] as f32, forward[1] as f32, forward[2] as f32, 0.0],
            screen: [width, height, 1.0 / width, 1.0 / height],
            palette: self.config.palette.slots(),
        }
    }

    /// Everything for one frame of a compositor: finds the slot tagged `config.mark`, then
    /// [`Self::update`] and [`Self::encode`]. Call before `f.ui.draw_with`. Returns false when the
    /// slot is not on screen this frame.
    pub fn prepare<S>(&mut self, f: &mut Frame<'_, S>, view: &MapView, hours: f64) -> bool {
        let start = now_ms();
        let Some(slot) = f.effect_slot(self.config.mark) else {
            return false;
        };
        let size = [
            slot.rect[2].round().max(1.0) as u32,
            slot.rect[3].round().max(1.0) as u32,
        ];
        let aspect = f64::from(size[0]) / f64::from(size[1]);
        self.stats.pixel_ratio = slot.scale;
        self.update(view, aspect, f.dt);
        let key = f.device_key();
        self.encode(f.device, f.queue, key, f.encoder, view, hours, size);
        // After the meshes: the frame that builds the last one is the last frame asked for.
        self.mark_progress();
        let took = now_ms() - start;
        self.stats.prepare_ms = smooth(self.stats.prepare_ms, took);
        self.stats.worst_prepare_ms = self.stats.worst_prepare_ms.max(took);
        true
    }

    /// Paints the frame into the slot: call from `f.ui.draw_with`'s hook for every site (it
    /// ignores sites with another mark).
    pub fn paint(
        &mut self,
        device: &g::Device,
        queue: &g::Queue,
        pass: &mut g::RenderPass<'_>,
        site: &rune::render::EffectSite<'_>,
    ) {
        if site.mark != self.config.mark {
            return;
        }
        let Some(gpu) = self.gpu.as_mut() else { return };
        let Some(target) = gpu.target.as_ref() else {
            return;
        };
        let [x, y, w, h] = site.instance.rect;
        let exposure = self.sky.last().map_or(1.0, |s| s.exposure);
        let place = Place {
            rect: [x - site.origin[0], y - site.origin[1], w, h],
            viewport: [
                site.size[0] as f32,
                site.size[1] as f32,
                if site.srgb_blend { 1.0 } else { 0.0 },
                exposure,
            ],
            grade: [BLOOM, AMBIENT_OCCLUSION, 0.0, 0.0],
        };
        let offset = (self.paints % PLACES) * PLACE_STRIDE;
        self.paints += 1;
        queue.write_buffer(&gpu.place, offset, bytemuck::bytes_of(&place));
        let group = target.paint_group.clone();
        pass.set_pipeline(gpu.paint_for(device, site.format));
        pass.set_bind_group(0, &group, &[offset as u32]);
        pass.draw(0..4, 0..1);
    }

    /// GPU milliseconds per pass of the last submitted frame, when [`WorldConfig::profile`] is on
    /// (blocks until the GPU is done; native only).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn pass_times(&self, device: &g::Device) -> Vec<(&'static str, f64)> {
        self.gpu
            .as_ref()
            .map_or_else(Vec::new, |gpu| gpu.read_profile(device))
    }

    /// The nearest recorded building along the pointer ray at `(nx, ny)` (−1 … 1, y up).
    pub fn pick(&self, view: &MapView, aspect: f64, nx: f64, ny: f64) -> Option<BuildingPick> {
        let (from, dir) = camera::screen_ray(view, aspect, nx, ny);
        let mut best: Option<BuildingPick> = None;
        for &key in &self.selection.features {
            let Some(r) = self.tiles.get(&key) else {
                continue;
            };
            for (index, b) in r.tile.buildings.iter().enumerate() {
                let Some(t) = crate::pick::ray_building(from, dir, b) else {
                    continue;
                };
                if best.as_ref().is_some_and(|p| p.distance <= t) {
                    continue;
                }
                let point = [
                    from[0] + dir[0] * t,
                    from[1] + dir[1] * t,
                    from[2] + dir[2] * t,
                ];
                best = Some(BuildingPick {
                    tile: key,
                    index,
                    building: b.clone(),
                    point,
                    distance: t,
                });
            }
        }
        best
    }
}

/// Added to the priority of packs fetched ahead of the walk (after every wanted one).
const AHEAD: f64 = 1e6;

/// How much of the frame is bloom, and how strongly ambient occlusion darkens the ambient light.
const BLOOM: f32 = 0.045;
const AMBIENT_OCCLUSION: f32 = 1.0;

/// Shadows by day and under the moon, off when the camera is so far out that buildings are a few
/// pixels.
fn shadow_strength(view: &MapView, sky: &SkyState) -> f32 {
    let far = 1.0 - ((view.distance as f32 - 9000.0) / 5000.0).clamp(0.0, 1.0);
    let moon = 1.0 - sky.night * 0.4;
    if far <= 0.0 { 0.0 } else { far * moon }
}

/// The camera's view-projection for `aspect` (scene space, reversed-Z, infinite far plane).
pub fn view_projection(view: &MapView, aspect: f64) -> math::Mat4 {
    math::mul(
        &math::projection(aspect as f32),
        &math::view(view, [0.0; 3]),
    )
}

/// A cleared colour attachment, kept single-sampled or resolved into `resolve`.
fn attachment<'a>(
    view: &'a g::TextureView,
    resolve: Option<&'a g::TextureView>,
) -> g::RenderPassColorAttachment<'a> {
    g::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: resolve,
        ops: g::Operations {
            load: g::LoadOp::Clear(g::Color::BLACK),
            store: if resolve.is_some() {
                g::StoreOp::Discard
            } else {
                g::StoreOp::Store
            },
        },
    }
}

/// Records the world pass, nearest first within each kind and the largest occluders first:
/// buildings, trees, roads, terrain, then the sky and the ocean where nothing else is.
fn record<'a>(
    gpu: &Gpu,
    encoder: &mut g::CommandEncoder,
    buffers: &dyn Fn(TileKey) -> Option<&'a TileBuffers>,
) -> (usize, u64) {
    let target = gpu.target.as_ref().expect("sized before recording");
    let mut pass = encoder.begin_render_pass(&g::RenderPassDescriptor {
        label: Some("world"),
        color_attachments: &[
            Some(attachment(&target.color, target.resolve.as_ref())),
            Some(attachment(
                &target.view_depth,
                target.view_depth_resolve.as_ref(),
            )),
        ],
        depth_stencil_attachment: Some(g::RenderPassDepthStencilAttachment {
            view: &target.depth,
            depth_ops: Some(g::Operations {
                load: g::LoadOp::Clear(0.0),
                // Ambient occlusion reads the view depth instead: storing a multisampled depth
                // buffer costs more than the rest of the pass on a tiled GPU.
                store: g::StoreOp::Discard,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: gpu.span("world"),
        ..Default::default()
    });
    pass.set_bind_group(0, &gpu.globals_group, &[]);
    let ground = || {
        gpu.lists
            .ground
            .iter()
            .filter_map(|d| Some((buffers(d.key)?, d)))
    };
    let features = || gpu.lists.features.iter().filter_map(|d| buffers(d.key));
    let mut triangles = 0u64;
    pass.set_pipeline(&gpu.building);
    for b in features() {
        triangles += draw_indexed(&mut pass, b.buildings.as_ref());
    }
    pass.set_pipeline(&gpu.tree);
    gpu.bind_trees(&mut pass);
    for (b, d) in ground() {
        triangles += gpu.draw_trees(&mut pass, b, d.near);
    }
    pass.set_pipeline(&gpu.road);
    for b in features() {
        triangles += draw_indexed(&mut pass, b.roads.as_ref());
    }
    pass.set_pipeline(&gpu.terrain);
    pass.set_index_buffer(gpu.terrain_index.slice(..), g::IndexFormat::Uint32);
    let mut drawn = 0;
    for (b, _) in ground() {
        pass.set_vertex_buffer(0, b.terrain.slice(..));
        pass.draw_indexed(0..gpu.terrain_index_count, 0, 0..1);
        triangles += u64::from(gpu.terrain_index_count / 3);
        drawn += 1;
    }
    pass.set_pipeline(&gpu.sky);
    pass.draw(0..3, 0..1);
    pass.set_pipeline(&gpu.ocean);
    pass.draw(0..4, 0..1);
    (drawn, triangles)
}
