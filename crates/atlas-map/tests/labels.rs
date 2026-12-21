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
