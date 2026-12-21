//! Renders the world offscreen through Rune's own pass, natively, and checks the pixels: sky
//! above the horizon, lit ground below it, a dark sky at night. A PNG of each frame is written to
//! the system temp directory (outside the repo) for eyes.

use std::path::{Path, PathBuf};

use atlas_world::format::{
    FIELD, FIELDS, HEIGHTS, Manifest, Tile, TileKey, encode_pack, encode_tile, pack_url,
};
use atlas_world::{MapView, WorldCompositor, WorldConfig, WorldControls, WorldHost, camera};
use rune::compose::{Compositor, Frame};
use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};
use rune::{Cx, El, Env, Runtime};

const MARK: u32 = 0x3D;
const SIZE: (u32, u32) = (320, 200);

struct State {
    world: WorldControls,
}

impl WorldHost for State {
    fn world(&mut self) -> &mut WorldControls {
        &mut self.world
    }
}

fn view(_: &State, _: &mut Cx<State>) -> El {
    rune::effect(MARK).key("world").w_full().h_full()
}

/// A flat land tile at the centre of the map, written with its manifest under `dir`.
fn write_world(dir: &Path) -> TileKey {
    let key = TileKey::new(0, 2, 2);
    let mut fields = vec![0i8; FIELD * FIELD * FIELDS];
    for cell in fields.chunks_mut(FIELDS) {
        // Land everywhere, scrub (no sand, forest, city or marsh).
        cell.copy_from_slice(&[100, -100, -100, -100, -100]);
    }
    let tile = Tile {
        key,
        heights: vec![3.0; HEIGHTS * HEIGHTS],
        min_height: 3.0,
        max_height: 3.0,
        fields,
        roads: vec![],
        buildings: vec![],
    };
    std::fs::create_dir_all(dir.join("k")).unwrap();
    let pack = encode_pack(&[encode_tile(&tile)]);
    std::fs::write(pack_url(&dir.to_string_lossy(), None, "test"), pack).unwrap();
    let manifest = format!(
        r#"{{"version":"test","maxLevel":3,"tiles":[["{}"],[],[],[]],"packs":{{"root":"test"}},"regions":[],"heights":{{"min":0,"max":3}}}}"#,
        key.name()
    );
    Manifest::parse(&manifest).unwrap();
    std::fs::write(dir.join("world.json"), manifest).unwrap();
    key
}

fn frame(
    world: &mut WorldCompositor,
    rt: &mut Runtime<State>,
    gpu: &Gpu,
    ui: &mut Renderer,
    off: &Offscreen,
    dt: f64,
) -> Vec<u8> {
    rt.frame(dt);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let mut f = Frame {
        device: &gpu.device,
        queue: &gpu.queue,
        encoder: &mut encoder,
        target: &off.view,
        format: OFFSCREEN_FORMAT,
        size: (off.width, off.height),
        dt,
        update_ms: 0.0,
        rt,
        ui,
    };
    world.render(&mut f);
    off.copy(&mut encoder);
    ui.submit(&gpu.queue, encoder);
    off.read(&gpu.device)
}

fn pixel(px: &[u8], x: u32, y: u32) -> [f32; 3] {
    let i = ((y * SIZE.0 + x) * 4) as usize;
    [px[i], px[i + 1], px[i + 2]].map(f32::from)
}

fn brightness(p: [f32; 3]) -> f32 {
    (p[0] + p[1] + p[2]) / 3.0
}

/// Renders frames until the tile is drawn; the last frame's pixels.
fn render_world(dir: &Path, key: TileKey, hours: f64, png: &str) -> Vec<u8> {
    let gpu =
        Gpu::try_with_features(Gpu::instance(), None, rune_gpu::Features::empty()).expect("a GPU");
    let config = WorldConfig {
        base: dir.to_string_lossy().into_owned(),
        mark: MARK,
        ..WorldConfig::default()
    };
    let mut world = WorldCompositor::new(config, Default::default());
    // Looking across the tile's centre, the horizon in the upper middle of the frame.
    let [ox, oy] = key.origin();
    let c = atlas_world::scene::to_scene(ox + key.size() / 2.0, oy + key.size() / 2.0, 0.0);
    let look = MapView {
        x: c[0],
        y: 3.0,
        z: c[2],
        distance: 900.0,
        heading: 0.3,
        pitch: 1.3,
        damping: 1.0,
    };
    let controls = WorldControls::new(camera::limit(look), hours, world.renderer.ground());
    let mut rt = Runtime::new(
        State { world: controls },
        view,
        (SIZE.0 as f32, SIZE.1 as f32),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    let mut ui = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    ui.attach_text(&mut rt.text.atlas);
    let off = Offscreen::new(&gpu.device, SIZE.0, SIZE.1);
    let mut px = frame(&mut world, &mut rt, &gpu, &mut ui, &off, 0.016);
    for _ in 0..200 {
        if world.renderer.stats().drawn > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        px = frame(&mut world, &mut rt, &gpu, &mut ui, &off, 0.016);
    }
    assert_eq!(world.renderer.error(), None);
    assert_eq!(
        world.renderer.stats().drawn,
        1,
        "the tile drew: {:?}",
        world.renderer.stats()
    );
    write_png(&std::env::temp_dir().join(png), &px);
    px
}

#[test]
fn a_frame_shows_sky_over_ground_by_day_and_a_dark_sky_by_night() {
    if Gpu::try_with_features(Gpu::instance(), None, rune_gpu::Features::empty()).is_err() {
        eprintln!("no GPU: skipped");
        return;
    }
    let dir = scratch("world");
    let key = write_world(&dir);
    let day = render_world(&dir, key, 13.0, "atlas-world-headless-day.png");
    let (sky, ground) = (
        pixel(&day, SIZE.0 / 2, 6),
        pixel(&day, SIZE.0 / 2, SIZE.1 - 6),
    );
    assert!(sky[2] > sky[0] + 10.0, "the day sky is blue: {sky:?}");
    assert!(brightness(sky) > 120.0, "and bright: {sky:?}");
    assert!(
        ground[1] >= ground[2],
        "the ground is land, not sky: {ground:?}"
    );
    let difference: f32 = sky.iter().zip(&ground).map(|(a, b)| (a - b).abs()).sum();
    assert!(
        difference > 60.0,
        "sky {sky:?} and ground {ground:?} differ"
    );
    let night = render_world(&dir, key, 1.0, "atlas-world-headless-night.png");
    let night_sky = pixel(&night, SIZE.0 / 2, 6);
    assert!(
        brightness(night_sky) < brightness(sky) * 0.4,
        "the night sky {night_sky:?} is dark against the day's {sky:?}"
    );
    std::fs::remove_dir_all(dir).ok();
}

fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("atlas-world-{name}-{}", std::process::id()))
}

/// A minimal RGBA PNG.
fn write_png(path: &Path, rgba: &[u8]) {
    let (w, h) = SIZE;
    let mut raw = Vec::with_capacity((w * 4 + 1) as usize * h as usize);
    for row in rgba.chunks((w * 4) as usize) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend_from_slice(&w.to_be_bytes());
    header.extend_from_slice(&h.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut png, b"IHDR", &header);
    chunk(
        &mut png,
        b"IDAT",
        &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6),
    );
    chunk(&mut png, b"IEND", &[]);
    std::fs::write(path, png).unwrap();
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
