//! Writes `atlas.bin` and `atlas-version.json` from `data/atlas.json` and
//! `data/roads.json`.
//!
//! `cargo gc run -p atlas-core --bin bundle -- --data data --out dist/data`

use atlas_core::model::{AtlasData, RoadGraphData};
use atlas_core::{Atlas, Bundle, FORMAT_VERSION};
use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

type Failure = Box<dyn std::error::Error>;

struct Args {
    data: PathBuf,
    out: PathBuf,
}

fn args() -> Result<Args, Failure> {
    let mut data = PathBuf::from("data");
    let mut out = PathBuf::from("dist/data");
    let mut list = std::env::args().skip(1);
    while let Some(flag) = list.next() {
        let value = list.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--data" => data = value.into(),
            "--out" => out = value.into(),
            _ => return Err(format!("unknown flag {flag}; use --data DIR --out DIR").into()),
        }
    }
    Ok(Args { data, out })
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, Failure> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()).into())
}

fn gzip_len(bytes: &[u8]) -> Result<usize, Failure> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(bytes)?;
    Ok(encoder.finish()?.len())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn main() -> Result<(), Failure> {
    let args = args()?;
    let data: AtlasData = read_json(&args.data.join("atlas.json"))?;
    let roads: RoadGraphData = read_json(&args.data.join("roads.json"))?;
    let (version, built_at) = (data.version.clone(), data.built_at.clone());
    let bytes = Bundle::new(data, roads).encode();
    let started = Instant::now();
    Atlas::from_bytes(&bytes)?;
    let decode_ms = started.elapsed().as_secs_f64() * 1000.0;
    let gzip = gzip_len(&bytes)?;
    let manifest = serde_json::json!({
        "format": FORMAT_VERSION,
        "dataVersion": version,
        "builtAt": built_at,
        "sha256": hex(&Sha256::digest(&bytes)),
        "bytes": bytes.len(),
        "gzipBytes": gzip,
    });
    std::fs::create_dir_all(&args.out)?;
    std::fs::write(args.out.join("atlas.bin"), &bytes)?;
    std::fs::write(
        args.out.join("atlas-version.json"),
        serde_json::to_string_pretty(&manifest)? + "\n",
    )?;
    println!(
        "atlas.bin: {} bytes ({} gzipped), decodes in {decode_ms:.1} ms",
        bytes.len(),
        gzip
    );
    Ok(())
}
