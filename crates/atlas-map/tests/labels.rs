//! Label layout over every place and area name in `data/atlas.json`, panning and zooming across
//! the dense middle of Vice City as a player would: no two labels overlap in any frame, and the
//! layout's cost per frame stays small. Run with `--release --nocapture` for the timings.

use std::sync::Arc;
use std::time::Instant;

use atlas_map::sample::{Sample, from_atlas_json};
use atlas_map::{Camera, MapFonts, MapModel};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn model() -> MapModel {
    let text = std::fs::read_to_string(format!("{ROOT}/data/atlas.json")).expect("atlas.json");
    let sample = Sample::from_bytes(&from_atlas_json(&text).expect("sample")).expect("decodes");
    for file in ["atlas-text-2.woff2", "atlas-display-2.woff2"] {
        let woff2 = std::fs::read(format!("{ROOT}/static/fonts/{file}")).expect("font file");
        rune::text::add_font(rune::text::decode_woff2(&woff2).expect("decodes"));
    }
    let mut m = MapModel::default();
    m.scene.points = Arc::from(sample.points);
    m.scene.regions = Arc::from(sample.regions);
    m.scene.fonts = MapFonts::named("Atlas Text", "Atlas Display");
    m
}

#[test]
fn labels_stay_apart_and_cheap_over_a_pan_and_zoom() {
    let mut m = model();
    let (mut times, mut marks) = (Vec::new(), Vec::new());
    let mut counts = Vec::new();
    let mut t = 0.0;
    // Four passes at district, neighbourhood, street and close zoom, 120 frames each.
    for zoom in [12.5, 14.0, 16.0, 17.5] {
        for frame in 0..120 {
            let f = f64::from(frame);
            m.camera = Camera::new(
                -1200.0 + f * 6.0,
                1500.0 + f * 2.0,
                zoom + f * 0.004,
                1280.0,
                800.0,
            );
            m.step(t);
            t += 1.0 / 120.0;
            let start = Instant::now();
            let layout = m.layout();
            let mid = Instant::now();
            let labels = m.labels(&layout);
            times.push(mid.elapsed().as_secs_f64() * 1000.0);
            marks.push((mid - start).as_secs_f64() * 1000.0);
            counts.push(labels.len());
            let opaque: Vec<_> = labels.iter().filter(|l| l.alpha > 0.99).collect();
            for (i, a) in opaque.iter().enumerate() {
                for b in &opaque[i + 1..] {
                    let pad = 2.0;
                    let apart = a.x + a.w - pad <= b.x + pad
                        || b.x + b.w - pad <= a.x + pad
                        || a.y + a.h - pad <= b.y + pad
                        || b.y + b.h - pad <= a.y + pad;
                    assert!(
                        apart || a.style == atlas_map::labels::LabelStyle::Count,
                        "zoom {zoom} frame {frame}: {:?} overlaps {:?}",
                        a.text,
                        b.text
                    );
                }
            }
        }
    }
    // The first frame measures every name for the first time; the rest hit Rune's cache.
    let stats = |v: &[f64]| {
        let mut warm = v[1..].to_vec();
        warm.sort_by(f64::total_cmp);
        let mean = warm.iter().sum::<f64>() / warm.len() as f64;
        (
            v[0],
            mean,
            warm[warm.len() * 95 / 100],
            warm[warm.len() - 1],
        )
    };
    let (first, mean, p95, max) = stats(&times);
    println!(
        "labels: first {first:.2} ms, mean {mean:.3} ms, p95 {p95:.3} ms, max {max:.3} ms, \
         {}..{} labels",
        counts.iter().min().unwrap(),
        counts.iter().max().unwrap()
    );
    let (mf, mm, mp, mx) = stats(&marks);
    println!(
        "marks (MapModel::layout): first {mf:.2} ms, mean {mm:.3} ms, p95 {mp:.3} ms, max {mx:.3} ms"
    );
    assert!(counts.iter().any(|&n| n > 20), "the city is labelled");
    if !cfg!(debug_assertions) {
        assert!(
            mean < 0.5 && p95 < 1.0,
            "label layout is cheap: mean {mean} p95 {p95}"
        );
        // Placing every place (blips and dots, a grid of taken circles) was 5.6 ms mean and
        // 20 ms p95 here with a hashed grid; the dense grid keeps it well inside a frame.
        assert!(
            mm < 2.0 && mp < 5.0,
            "place layout is cheap: mean {mm} p95 {mp}"
        );
    }
}

/// A phone (390 × 844 CSS px) as the app shows it: a list opens (its results arrive and the map
/// places again), then the map pans at district, neighbourhood and street zoom, flat and tilted.
/// Each frame places the marks and the labels, as the view does. Run with `--release
/// --nocapture` for the timings.
#[test]
fn a_phone_places_cheaply_when_a_list_opens_and_while_it_pans() {
    use atlas_map::Marker;
    let mut m = model();
    let results: Vec<Marker> = m
        .scene
        .points
        .iter()
        .step_by(997)
        .take(24)
        .map(|p| Marker {
            id: p.id,
            x: p.x,
            y: p.y,
            label: Some(p.label.clone()),
            color: None,
        })
        .collect();
    m.camera = Camera::new(-1200.0, 1500.0, 11.6, 390.0, 844.0);
    let mut t = 0.0;
    let mut frame = |m: &mut MapModel| {
        m.step(t);
        t += 1.0 / 60.0;
        let start = Instant::now();
        let layout = m.layout();
        let labels = m.labels(&layout);
        (start.elapsed().as_secs_f64() * 1000.0, labels.len())
    };
    frame(&mut m);
    m.scene.markers = results.into();
    m.scene.dim = true;
    let (open, _) = frame(&mut m);
    m.scene.markers = Arc::from([]);
    m.scene.dim = false;
    let mut report = Vec::new();
    for (zoom, pitch) in [
        (11.6, 0.0),
        (13.0, 0.0),
        (16.0, 0.0),
        (13.0, 0.9),
        (16.0, 0.9),
    ] {
        m.camera = Camera::new(-1200.0, 1500.0, zoom, 390.0, 844.0).with_pitch(pitch);
        frame(&mut m);
        let mut times = Vec::new();
        let mut labelled = 0;
        for _ in 0..90 {
            // Four pixels a frame, as a steady drag.
            m.camera = m.camera.pan_by(4.0, 1.5);
            let (ms, n) = frame(&mut m);
            times.push(ms);
            labelled = labelled.max(n);
        }
        times.sort_by(f64::total_cmp);
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        let p95 = times[times.len() * 95 / 100];
        println!(
            "phone pan zoom {zoom} pitch {pitch}: mean {mean:.3} ms, p95 {p95:.3} ms, \
             {labelled} labels"
        );
        report.push((mean, p95));
    }
    println!("phone list opens: {open:.3} ms (marks and labels)");
    if !cfg!(debug_assertions) {
        assert!(open < 3.0, "a list opening places in {open} ms");
        for (mean, p95) in report {
            assert!(
                mean < 0.6 && p95 < 1.5,
                "a pan frame: mean {mean} p95 {p95}"
            );
        }
    }
}

/// Placing through the point grid (and, zoomed out, through the results' ids) decides exactly
/// what visiting every place decides, flat, tilted and turned, with a selection and results.
#[test]
fn placing_through_the_grid_matches_visiting_every_place() {
    use atlas_map::Marker;
    use atlas_map::layout::markers;
    use atlas_map::places::{self, PlaceScratch};
    use atlas_map::scene::PointIndex;
    let mut m = model();
    let index = PointIndex::new(&m.scene.points);
    let mut scratch = PlaceScratch::default();
    let n = m.scene.points.len();
    for (k, zoom) in [10.5, 11.6, 12.5, 13.0, 14.0, 16.0, 17.0, 18.5]
        .into_iter()
        .enumerate()
    {
        for (pitch, bearing) in [(0.0, 0.0), (0.0, 0.7), (0.5, 0.0), (1.1, 0.4)] {
            let mut last = Vec::new();
            for f in 0..12 {
                let f64f = f64::from(f);
                let mut cam = Camera::new(
                    -1200.0 + f64f * 37.0,
                    1500.0 + f64f * 11.0 + k as f64 * 300.0,
                    zoom + f64f * 0.01,
                    390.0,
                    844.0,
                )
                .with_pitch(pitch)
                .with_bearing(bearing);
                if f % 4 == 3 {
                    cam = cam.sized(1280.0, 800.0);
                }
                if f % 3 == 1 {
                    m.scene.selected = Some(m.scene.points[(f as usize * 997) % n].id);
                    m.scene.markers = (0..24)
                        .map(|j| {
                            let p = &m.scene.points[(j * 1231 + f as usize) % n];
                            Marker {
                                id: p.id,
                                x: p.x,
                                y: p.y,
                                label: None,
                                color: None,
                            }
                        })
                        .collect::<Vec<_>>()
                        .into();
                    m.scene.layers = 0xffff_fff7;
                    m.scene.early = 0b10010;
                } else {
                    m.scene.selected = None;
                    m.scene.markers = Arc::from([]);
                    m.scene.layers = u32::MAX;
                    m.scene.early = 0;
                }
                let results = markers(&m.scene, &cam);
                let every = places::place(&m.scene, &cam, &results, &last);
                let grid =
                    places::place_with(&mut scratch, &m.scene, Some(&index), &cam, &results, &last);
                assert!(every == grid, "zoom {zoom} pitch {pitch} frame {f}");
                last = grid;
            }
        }
    }
}
