//! Renders the real world natively (Rune's Metal backend, offscreen) at a list of views and
//! writes a PNG of each, with GPU and CPU frame times. For looking at the renderer without a
//! browser, and for timing it.
//!
//! ```sh
//! cargo gc run --release -p atlas-world --example world_shots -- <out dir> [width height] < views
//! ```
//!
//! Each line of `views` is `name x z distance heading pitch hours` (the 3D page's hash with a
//! name in front). Tiles come from `$ATLAS_WORLD` or `data/world/3d`.

use std::io::Read;
use std::path::Path;
use std::time::Instant;

use atlas_world::renderer::Quality;
use atlas_world::{MapView, WorldCompositor, WorldConfig, WorldControls, WorldHost, camera};
use rune::compose::{Compositor, Frame};
use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};
use rune::{Cx, El, Env, Runtime};

const MARK: u32 = 0x3D;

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

struct Shot {
    name: String,
    view: MapView,
    hours: f64,
}

fn parse(line: &str) -> Option<Shot> {
    let mut parts = line.split_whitespace();
    let name = parts.next()?.to_string();
    let n: Vec<f64> = parts.map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [x, z, distance, heading, pitch, hours] = n[..] else {
        return None;
    };
    Some(Shot {
        name,
        view: camera::limit(MapView {
            x,
            y: 0.0,
            z,
            distance,
            heading,
            pitch,
            damping: 1.0,
        }),
        hours,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--bridges") {
        return bridges();
    }
    let out = Path::new(args.first().map_or("shots", String::as_str)).to_path_buf();
    let width: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1280);
    let height: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(800);
    std::fs::create_dir_all(&out).unwrap();
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    let shots: Vec<Shot> = input
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(parse)
        .collect();
    let base = std::env::var("ATLAS_WORLD").unwrap_or_else(|_| "data/world/3d".into());
    let gpu = Gpu::try_with_features(Gpu::instance(), None, rune_gpu::Features::TIMESTAMP_QUERY)
        .or_else(|_| Gpu::try_with_features(Gpu::instance(), None, rune_gpu::Features::empty()))
        .expect("a GPU");
    let config = WorldConfig {
        base,
        mark: MARK,
        profile: true,
        ..WorldConfig::default()
    };
    // Overrides for trying settings (and WORLD_ORBIT below): WORLD_SAMPLES, WORLD_QUALITY (high, low), WORLD_BUDGET (ms
    // per frame for dynamic resolution; off by default, so timings are at a fixed scale) and
    // WORLD_DPR (device pixels to the CSS pixel; 3 and a phone's size choose the phone setup).
    fn env<T: std::str::FromStr>(name: &str) -> Option<T> {
        std::env::var(name).ok().and_then(|v| v.parse().ok())
    }
    let config = WorldConfig {
        samples: env("WORLD_SAMPLES").unwrap_or(config.samples),
        quality: match std::env::var("WORLD_QUALITY").as_deref() {
            Ok("high") => Quality::High,
            Ok("low") => Quality::Low,
            _ => Quality::Auto,
        },
        frame_budget_ms: env("WORLD_BUDGET").unwrap_or(0.0),
        ..config
    };
    let dpr: f32 = env("WORLD_DPR").unwrap_or(1.0);
    // WORLD_ORBIT: radians the camera turns each timed frame (0, still, by default).
    let orbit: f64 = env("WORLD_ORBIT").unwrap_or(0.0);
    let mut world = WorldCompositor::new(config, Default::default());
    let first = shots.first().expect("at least one view");
    let controls = WorldControls::new(first.view, first.hours, world.renderer.ground());
    let mut rt = Runtime::new(
        State { world: controls },
        view,
        (width as f32 / dpr, height as f32 / dpr),
        Env {
            system_dark: true,
            scale: dpr,
        },
    );
    let mut ui = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    ui.attach_text(&mut rt.text.atlas);
    let off = Offscreen::new(&gpu.device, width, height);
    let mut frame = |world: &mut WorldCompositor, rt: &mut Runtime<State>, read: bool| {
        rt.frame(1.0 / 60.0);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let mut f = Frame {
            device: &gpu.device,
            queue: &gpu.queue,
            encoder: &mut encoder,
            target: &off.view,
            format: OFFSCREEN_FORMAT,
            size: (off.width, off.height),
            dt: 1.0 / 60.0,
            update_ms: 0.0,
            rt,
            ui: &mut ui,
        };
        let cpu = Instant::now();
        world.render(&mut f);
        let cpu = cpu.elapsed().as_secs_f64() * 1000.0;
        if read {
            off.copy(&mut encoder);
        }
        let gpu_start = Instant::now();
        ui.submit(&gpu.queue, encoder);
        let px = if read {
            off.read(&gpu.device)
        } else {
            rune_gpu::health::poll(&gpu.device, rune_gpu::PollType::wait_indefinitely())
                .expect("poll");
            Vec::new()
        };
        (px, cpu, gpu_start.elapsed().as_secs_f64() * 1000.0)
    };
    for shot in &shots {
        {
            let w = rt.state.world();
            w.go(shot.view);
            w.rendered = shot.view;
            w.wanted = shot.view;
            w.set_hours(shot.hours);
        }
        // Stream until every wanted tile is in and meshed.
        let mut settled = 0;
        for _ in 0..4000 {
            frame(&mut world, &mut rt, false);
            let s = world.renderer.stats();
            if s.pending == 0 && s.queued == 0 && s.drawn > 0 {
                settled += 1;
                if settled > 8 {
                    break;
                }
            } else {
                settled = 0;
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
        let mut times = Vec::new();
        let mut passes: Vec<(&'static str, Vec<f64>)> = Vec::new();
        // Warm the GPU's clocks up first.
        for _ in 0..20 {
            frame(&mut world, &mut rt, false);
        }
        for i in 0..40 {
            if orbit != 0.0 {
                // Turning, as when someone drags: nothing held from the last frame stays valid.
                let w = rt.state.world();
                let mut v = shot.view;
                v.heading += orbit * f64::from(i + 1);
                w.rendered = v;
                w.wanted = v;
            }
            let (_, cpu, gpu_ms) = frame(&mut world, &mut rt, false);
            times.push((cpu, gpu_ms));
            for (label, ms) in world.renderer.pass_times(&gpu.device) {
                match passes.iter_mut().find(|(l, _)| *l == label) {
                    Some(e) => e.1.push(ms),
                    None => passes.push((label, vec![ms])),
                }
            }
        }
        times.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (cpu, gpu_ms) = times[times.len() / 4];
        // The fastest quarter's mean: what the passes cost when nothing else holds the GPU.
        let median = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            let k = v.len().div_ceil(4);
            v[..k].iter().sum::<f64>() / k as f64
        };
        let breakdown: Vec<String> = passes
            .iter_mut()
            .map(|(l, v)| format!("{l} {:.2}", median(v)))
            .collect();
        let (px, _, _) = frame(&mut world, &mut rt, true);
        if let Some(e) = world.renderer.error() {
            eprintln!("{}: error {e}", shot.name);
        }
        let s = world.renderer.stats();
        println!(
            "{:<14} {}x{}  gpu {:6.2} ms  cpu {:5.2} ms  tiles {:3}  tris {:8}  [{}]  {:?} {}x {}x{} s{}",
            shot.name,
            width,
            height,
            gpu_ms,
            cpu,
            s.drawn,
            s.triangles,
            breakdown.join(", "),
            s.quality,
            s.render_scale,
            s.render_size[0],
            s.render_size[1],
            s.samples,
        );
        write_png(&out.join(format!("{}.png", shot.name)), width, height, &px);
    }
}

/// Lists the longest elevated roads (scene x, z of their middle), to find bridges to look at.
fn bridges() {
    let base = std::env::var("ATLAS_WORLD").unwrap_or_else(|_| "data/world/3d".into());
    let mut found = Vec::new();
    for entry in [1, 2, 3]
        .iter()
        .flat_map(|l| std::fs::read_dir(Path::new(&base).join(format!("t/{l}"))).unwrap())
    {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        let raw = atlas_world::inflate::gunzip(&bytes).unwrap();
        let tile = atlas_world::format::decode_tile(&raw).unwrap();
        for r in tile.roads.iter().filter(|r| r.elevated) {
            let len: f32 = r
                .points
                .windows(2)
                .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
                .sum();
            let m = r.points[r.points.len() / 2];
            let s = atlas_world::scene::to_scene(f64::from(m[0]), f64::from(m[1]), f64::from(m[2]));
            found.push((len, s, r.cls));
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (len, s, cls) in found.iter().take(25) {
        println!(
            "{len:7.0} m  cls {cls}  scene x {:7.0} z {:7.0} y {:5.1}",
            s[0], s[2], s[1]
        );
    }
}

/// A minimal RGBA PNG.
fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) {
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
    let mut crc = !0u32;
    for &b in &out[start..] {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}
