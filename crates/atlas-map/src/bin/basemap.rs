//! `atlas-map-basemap`: the basemap GeoJSON to `basemap.bin`, and (with `--sample`) the demo's
//! places and area names from `data/atlas.json` to `sample.bin`.
//!
//! ```text
//! cargo run -p atlas-map --features build --bin atlas-map-basemap -- \
//!     --geojson data/basemap --out dist/basemap.bin [--world data/world/3d] \
//!     [--sample data/atlas.json sample.bin]
//! ```

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use atlas_map::basemap::{Basemap, LineClass};
use atlas_map::build::{Sources, basemap};

struct Args {
    geojson: PathBuf,
    /// The 3D world's tiles (buildings, bridges, relief); skipped when the folder is missing.
    world: PathBuf,
    out: PathBuf,
    sample: Option<(PathBuf, PathBuf)>,
}

fn args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let mut world = PathBuf::from("data/world/3d");
    let (mut geojson, mut out, mut sample) = (
        PathBuf::from("data/basemap"),
        PathBuf::from("basemap.bin"),
        None,
    );
    while let Some(arg) = it.next() {
        let mut next = || {
            it.next()
                .map(PathBuf::from)
                .ok_or(format!("{arg} needs a value"))
        };
        match arg.as_str() {
            "--geojson" => geojson = next()?,
            "--out" => out = next()?,
            "--world" => world = next()?,
            "--sample" => sample = Some((next()?, next()?)),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(Args {
        geojson,
        world,
        out,
        sample,
    })
}

fn read(dir: &Path, name: &str) -> Result<String, String> {
    std::fs::read_to_string(dir.join(name))
        .map_err(|e| format!("{}: {e}", dir.join(name).display()))
}

fn run() -> Result<(), String> {
    let a = args()?;
    let texts = [
        "meta.json",
        "land.geojson",
        "landcover.geojson",
        "roads.geojson",
        "paths.geojson",
    ]
    .map(|n| read(&a.geojson, n));
    let [meta, land, landcover, roads, paths] = texts;
    let (meta, land, landcover, roads, paths) = (meta?, land?, landcover?, roads?, paths?);
    let mut map = basemap(&Sources {
        meta: &meta,
        land: &land,
        landcover: &landcover,
        roads: &roads,
        paths: &paths,
    })
    .map_err(|e| e.to_string())?;
    if a.world.is_dir() {
        let tiles = atlas_map::build::read_world(&a.world).map_err(|e| e.to_string())?;
        atlas_map::build::add_world(&mut map, &tiles).map_err(|e| e.to_string())?;
        println!(
            "{}: {} tiles, {} buildings, {} bridges, relief {}x{}",
            a.world.display(),
            tiles.len(),
            map.buildings.len(),
            [
                LineClass::MajorBridge,
                LineClass::MinorBridge,
                LineClass::TrackBridge
            ]
            .map(|c| map.line_lengths[c.index()].len())
            .iter()
            .sum::<usize>(),
            map.relief.width,
            map.relief.height
        );
    } else {
        eprintln!(
            "{}: no world tiles; no buildings, bridges or relief",
            a.world.display()
        );
    }
    let bytes = map.to_bytes().map_err(|e| e.to_string())?;
    Basemap::from_bytes(&bytes).map_err(|e| e.to_string())?;
    std::fs::write(&a.out, &bytes).map_err(|e| format!("{}: {e}", a.out.display()))?;
    let segments: usize = map
        .line_lengths
        .iter()
        .flatten()
        .map(|&n| n.saturating_sub(1) as usize)
        .sum();
    println!(
        "{}: {} bytes, {} land triangles, {} cover triangles, {} polylines ({segments} segments)",
        a.out.display(),
        bytes.len(),
        map.land.indices.len() / 3,
        map.cover.indices.len() / 3,
        map.line_lengths.iter().map(Vec::len).sum::<usize>()
    );
    if let Some((atlas, out)) = a.sample {
        let text =
            std::fs::read_to_string(&atlas).map_err(|e| format!("{}: {e}", atlas.display()))?;
        let bytes = atlas_map::sample::from_atlas_json(&text)?;
        std::fs::write(&out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
        println!("{}: {} bytes", out.display(), bytes.len());
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("atlas-map-basemap: {e}");
            ExitCode::FAILURE
        }
    }
}
