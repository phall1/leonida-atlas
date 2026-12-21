//! CPU cost of each step that turns a tile into meshes, over every tile of the world: the
//! average per level and the worst tiles (best of three runs, so a busy machine shows less).
//!
//! ```sh
//! cargo gc run --release -p atlas-world --example tile_costs [world dir]
//! ```

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use atlas_world::format::{Tile, TileKey, decode_tile, encode_tile, read_world};
use atlas_world::{mesh, trees};

const STEPS: [&str; 6] = ["decode", "terrain", "roads", "buildings", "trees", "total"];

fn costs(tile: &Tile, bytes: &[u8], ancestors: &[&Tile]) -> [f64; 6] {
    let mut t = [0f64; 6];
    let mut lap = Instant::now();
    let mut mark = |i: usize, t: &mut [f64; 6]| {
        t[i] = lap.elapsed().as_secs_f64() * 1000.0;
        lap = Instant::now();
    };
    std::hint::black_box(decode_tile(bytes).unwrap());
    mark(0, &mut t);
    std::hint::black_box(mesh::terrain(tile));
    mark(1, &mut t);
    std::hint::black_box(mesh::roads(tile, &|x, y| tile.height_at(x, y)));
    mark(2, &mut t);
    std::hint::black_box(mesh::buildings(&tile.buildings));
    mark(3, &mut t);
    std::hint::black_box(trees::place(tile, ancestors));
    mark(4, &mut t);
    t[5] = t[..5].iter().sum();
    t
}

fn main() {
    let base = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "data/world/3d".into());
    let tiles: HashMap<TileKey, Arc<Tile>> = read_world(std::path::Path::new(&base))
        .unwrap()
        .into_iter()
        .map(|t| (t.key, Arc::new(t)))
        .collect();
    if let Ok(name) = std::env::var("SPIN") {
        // Places one tile's trees over and over (for a profiler).
        let key = TileKey::parse(&name).unwrap();
        let ancestors: Vec<&Tile> = std::iter::successors(key.parent(), |k| k.parent())
            .filter_map(|k| tiles.get(&k).map(|t| t.as_ref()))
            .collect();
        loop {
            std::hint::black_box(trees::place(&tiles[&key], &ancestors));
        }
    }
    let mut keys: Vec<TileKey> = tiles.keys().copied().collect();
    keys.sort();
    if std::env::var("FORESTS").is_ok() {
        // A checksum of every tile's trees, to check placement changes nothing.
        let (mut count, mut sum) = (0usize, 0f64);
        for &key in &keys {
            let ancestors: Vec<&Tile> = std::iter::successors(key.parent(), |k| k.parent())
                .filter_map(|k| tiles.get(&k).map(|t| t.as_ref()))
                .collect();
            let f = trees::place(&tiles[&key], &ancestors);
            count += f.instances.len();
            for (i, t) in f.instances.iter().enumerate() {
                sum +=
                    f64::from(t.position[0] + t.position[2] * 3.0 + t.size[2]) * (i % 7 + 1) as f64;
            }
        }
        println!("trees {count} checksum {sum}");
        return;
    }
    let mut per_level = [[0f64; 6]; 4];
    let mut counts = [0f64; 4];
    let mut worst: Vec<(String, [f64; 6])> = Vec::new();
    for key in keys {
        let tile = &tiles[&key];
        let bytes = encode_tile(tile);
        let ancestors: Vec<&Tile> = std::iter::successors(key.parent(), |k| k.parent())
            .filter_map(|k| tiles.get(&k).map(|t| t.as_ref()))
            .collect();
        let mut best = costs(tile, &bytes, &ancestors);
        for _ in 0..2 {
            let again = costs(tile, &bytes, &ancestors);
            for i in 0..6 {
                best[i] = best[i].min(again[i]);
            }
        }
        let level = usize::from(key.level);
        counts[level] += 1.0;
        for i in 0..6 {
            per_level[level][i] += best[i];
        }
        worst.push((key.name(), best));
    }
    println!("{:>8} {}", "", STEPS.map(|n| format!("{n:>10}")).join(""));
    for (l, row) in per_level.iter().enumerate() {
        let avg = row.map(|v| format!("{:10.3}", v / counts[l].max(1.0)));
        println!("{:>8} {}", format!("L{l} avg"), avg.join(""));
    }
    worst.sort_by(|a, b| b.1[5].total_cmp(&a.1[5]));
    for (name, t) in worst.iter().take(8) {
        println!("{name:>8} {}", t.map(|v| format!("{v:10.3}")).join(""));
    }
}
