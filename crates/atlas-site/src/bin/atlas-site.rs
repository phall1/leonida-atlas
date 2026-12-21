//! Prerenders the agent- and crawler-facing site into a static directory.
//!
//! `cargo gc run --release -p atlas-site -- --data data --out dist`
//!
//! Flags: `--data DIR` (atlas.json, roads.json), `--out DIR`,
//! `--server-json FILE` (default: `server.json` beside the data directory),
//! `--places none|all` (default `none`: the Worker renders place pages).

use atlas_core::Atlas;
use atlas_core::model::{AtlasData, RoadGraphData};
use atlas_site::{Inputs, Places, build};
use std::path::{Path, PathBuf};
use std::time::Instant;

type Failure = Box<dyn std::error::Error>;

struct Args {
    data: PathBuf,
    out: PathBuf,
    server_json: Option<PathBuf>,
    places: Places,
}

fn parse_places(value: &str) -> Result<Places, Failure> {
    match value {
        "none" => Ok(Places::None),
        "all" => Ok(Places::All),
        _ => Err(format!("--places takes none or all, not {value}").into()),
    }
}

fn args() -> Result<Args, Failure> {
    let mut args = Args {
        data: "data".into(),
        out: "dist".into(),
        server_json: None,
        places: Places::None,
    };
    let mut list = std::env::args().skip(1);
    while let Some(flag) = list.next() {
        let value = list.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--data" => args.data = value.into(),
            "--out" => args.out = value.into(),
            "--server-json" => args.server_json = Some(value.into()),
            "--places" => args.places = parse_places(&value)?,
            _ => return Err(format!("unknown flag {flag}; use --data DIR --out DIR [--server-json FILE] [--places none|all]").into()),
        }
    }
    Ok(args)
}

fn read(path: &Path) -> Result<Vec<u8>, Failure> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()).into())
}

fn default_server_json(data: &Path) -> PathBuf {
    let parent = data
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    parent.join("server.json")
}

fn main() -> Result<(), Failure> {
    let started = Instant::now();
    let args = args()?;
    let atlas_json = read(&args.data.join("atlas.json"))?;
    let data: AtlasData = serde_json::from_slice(&atlas_json)?;
    let roads: RoadGraphData = serde_json::from_slice(&read(&args.data.join("roads.json"))?)?;
    let atlas = Atlas::from_data(data, roads);
    let server_path = args
        .server_json
        .clone()
        .unwrap_or_else(|| default_server_json(&args.data));
    let server_json = server_path
        .exists()
        .then(|| read(&server_path))
        .transpose()?;
    let files = build(
        &Inputs {
            atlas: &atlas,
            atlas_json: &atlas_json,
            server_json: server_json.as_deref(),
        },
        args.places,
    );
    let mut bytes = 0usize;
    for (path, body) in &files {
        let target = args.out.join(path);
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&target, body).map_err(|e| format!("{}: {e}", target.display()))?;
        bytes += body.len();
    }
    println!(
        "atlas-site: {} files, {:.1} MB in {} ({:.1} s, digest {})",
        files.len(),
        bytes as f64 / 1e6,
        args.out.display(),
        started.elapsed().as_secs_f64(),
        &atlas_site::site::digest(&files)[..16]
    );
    Ok(())
}
