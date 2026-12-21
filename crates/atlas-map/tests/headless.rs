//! Renders the real basemap and every place offscreen through `MapCompositor` and checks the
//! pixels: land is not water. Writes the frame to `$TMPDIR/atlas-map-headless.png`.
//! Run with `--release --nocapture` for frame times.

use std::sync::Arc;

use atlas_map::build::{Sources, basemap};
use atlas_map::sample::Sample;
use atlas_map::{Basemap, MapCompositor, MapModel, map_view};
use rune::compose::{Compositor, Frame};
use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};
use rune::{Cx, El, Env, Runtime};

const MARK: u32 = 1;
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

#[derive(Default)]
struct State {
    map: MapModel,
}

fn lens(s: &mut State) -> &mut MapModel {
    &mut s.map
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    map_view(&s.map, MARK, lens)
}

fn island() -> Basemap {
    let read = |n: &str| std::fs::read_to_string(format!("{ROOT}/public/basemap/{n}")).expect("basemap GeoJSON");
    let (meta, land, landcover, roads, paths) = (read("meta.json"), read("land.geojson"), read("landcover.geojson"), read("roads.geojson"), read("paths.geojson"));
    let map = basemap(&Sources { meta: &meta, land: &land, landcover: &landcover, roads: &roads, paths: &paths }).expect("basemap builds");
    Basemap::from_bytes(&map.to_bytes().expect("encodes")).expect("decodes")
}

fn places() -> Sample {
    let text = std::fs::read_to_string(format!("{ROOT}/data/atlas.json")).expect("atlas.json");
    Sample::from_bytes(&atlas_map::sample::from_atlas_json(&text).expect("sample")).expect("decodes")
}

/// Whether a world point is on a land triangle.
fn on_land(map: &Basemap, x: f64, y: f64) -> bool {
    let (px, py) = ((x - map.origin.0) as f32, (y - map.origin.1) as f32);
    let p = &map.land.positions;
    map.land.indices.as_chunks::<3>().0.iter().any(|t| {
        let [a, b, c] = [p[t[0] as usize], p[t[1] as usize], p[t[2] as usize]];
        let side = |u: [f32; 2], v: [f32; 2]| (v[0] - u[0]) * (py - u[1]) - (v[1] - u[1]) * (px - u[0]);
        let (d1, d2, d3) = (side(a, b), side(b, c), side(c, a));
        !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
    })
}

/// Distance (m) from a world point to the nearest coast vertex.
fn to_coast(map: &Basemap, x: f64, y: f64) -> f64 {
    let (px, py) = ((x - map.origin.0) as f32, (y - map.origin.1) as f32);
    let coast = map.polylines(atlas_map::LineClass::Coast).flatten();
    coast.map(|q| f64::from((q[0] - px).hypot(q[1] - py))).fold(f64::INFINITY, f64::min)
}

struct Rig {
    gpu: Gpu,
    rt: Runtime<State>,
    ui: Renderer,
    off: Offscreen,
    map: MapCompositor<State>,
}

impl Rig {
    fn frame(&mut self, dt: f64) -> Vec<u8> {
        self.rt.frame(dt);
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        let mut f = Frame {
            device: &self.gpu.device,
            queue: &self.gpu.queue,
            encoder: &mut encoder,
            target: &self.off.view,
            format: OFFSCREEN_FORMAT,
            size: (self.off.width, self.off.height),
            dt,
            update_ms: 0.0,
            rt: &mut self.rt,
            ui: &mut self.ui,
        };
        self.map.render(&mut f);
        self.off.copy(&mut encoder);
        self.ui.submit(&self.gpu.queue, encoder);
        self.off.read(&self.gpu.device)
    }
}

#[test]
fn land_and_water_differ_and_places_draw() {
    let compositor = MapCompositor::new(MARK, |s: &State| &s.map);
    let Ok(gpu) = Gpu::try_with_features(Gpu::instance(), None, compositor.features()) else {
        eprintln!("no GPU adapter: skipped");
        return;
    };
    let (w, h) = (1280u32, 800u32);
    let mut state = State::default();
    let map = Arc::new(island());
    state.map.resize(f64::from(w), f64::from(h));
    state.map.set_basemap(Arc::clone(&map));
    let sample = places();
    let count = sample.points.len();
    state.map.scene.points = sample.points.into();
    state.map.scene.regions = sample.regions.into();
    let mut rt = Runtime::new(state, view, (w as f32, h as f32), Env { system_dark: true, scale: 1.0 });
    let ui = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    ui.attach_text(&mut rt.text.atlas);
    let off = Offscreen::new(&gpu.device, w, h);
    let mut rig = Rig { gpu, rt, ui, off, map: compositor };
    rig.frame(0.0);
    let px = rig.frame(1.0 / 60.0);

    let camera = rig.rt.state.map.camera;
    let out = std::env::temp_dir().join("atlas-map-headless.png");
    std::fs::write(&out, rune::image::encode_png_rgba8(w, h, &px).expect("png")).expect("write png");
    eprintln!("wrote {}", out.display());
    eprintln!("camera {camera:?}, origin {:?}, centre {:?}", map.origin, camera.unproject(640.0, 400.0));
    let at = |sx: f64, sy: f64| {
        let i = ((sy as u32 * w + sx as u32) * 4) as usize;
        [px[i], px[i + 1], px[i + 2]]
    };
    let mut land = None;
    let mut water = None;
    for gy in (40..h - 40).step_by(23) {
        for gx in (40..w - 40).step_by(23) {
            let (sx, sy) = (f64::from(gx), f64::from(gy));
            let [x, y] = camera.unproject(sx, sy);
            // Land is full of lakes and channels; open water is past the shallows glow.
            let coast = to_coast(&map, x, y);
            match on_land(&map, x, y) {
                true if coast > 150.0 && land.is_none() => land = Some(at(sx, sy)),
                false if coast > 800.0 && water.is_none() => water = Some(at(sx, sy)),
                _ => {}
            }
        }
    }
    let (land, water) = (land.expect("a land pixel on screen"), water.expect("a water pixel on screen"));
    let diff: i32 = land.iter().zip(water).map(|(a, b)| (i32::from(*a) - i32::from(b)).abs()).sum();
    eprintln!("land {land:?} water {water:?}");
    assert!(diff > 12, "land {land:?} and water {water:?} should differ");

    let stats = rig.map.renderer.stats;
    assert_eq!(stats.points as usize, count, "every place is uploaded");
    assert!(stats.segments > 70_000, "every road segment is uploaded: {}", stats.segments);


    // Frame cost with every place and road at the street zoom where most of them show.
    rig.rt.state.map.jump(atlas_map::Camera::new(-1200.0, 1500.0, 14.5, f64::from(w), f64::from(h)));
    rig.rt.invalidate();
    for _ in 0..30 {
        rig.frame(1.0 / 60.0);
    }
    let street = rig.frame(1.0 / 60.0);
    let out = std::env::temp_dir().join("atlas-map-headless-street.png");
    std::fs::write(&out, rune::image::encode_png_rgba8(w, h, &street).expect("png")).expect("write png");
    eprintln!("wrote {}", out.display());
    let mut times = Vec::new();
    for i in 0..30 {
        let moved = rig.rt.state.map.camera.pan_by(f64::from(i % 5) * 3.0, 2.0);
        rig.rt.state.map.jump(moved);
        rig.rt.invalidate();
        let t = std::time::Instant::now();
        rig.frame(1.0 / 60.0);
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    let stats = rig.map.renderer.stats;
    eprintln!(
        "{count} places, {} segments: frame median {:.2} ms (encode {:.2} ms, {} draws), worst {:.2} ms",
        stats.segments,
        times[times.len() / 2],
        stats.encode_ms,
        stats.draws,
        times[times.len() - 1]
    );
}
