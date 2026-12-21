//! The bulk downloads under `/downloads/`: the whole dataset as JSON,
//! entities and places as NDJSON, places as GeoJSON, a manifest with
//! SHA-256 checksums, and an index page. A port of `scripts/emit-downloads.ts`.

use crate::discovery::sha256_hex;
use crate::json::pretty;
use atlas_core::catalogue::SITE;
use atlas_core::model::{AtlasData, Place};
use atlas_core::wire::{js_round, to_fixed1, to_js_json};
use serde::Serialize;
use serde_json::{Value, json};

/// Game metres per map degree (`src/domain/World.ts`).
const METRES_PER_DEGREE: f64 = 111_319.490_793;

struct File {
    name: &'static str,
    description: &'static str,
    media_type: &'static str,
    body: Vec<u8>,
}

fn js_json<T: Serialize>(value: &T) -> String {
    to_js_json(&serde_json::to_value(value).expect("dataset records serialise"))
}

fn ndjson<T: Serialize>(items: &[T]) -> Vec<u8> {
    let mut out = String::new();
    for item in items {
        out.push_str(&js_json(item));
        out.push('\n');
    }
    out.into_bytes()
}

fn degrees(metres: f64) -> f64 {
    js_round(metres / METRES_PER_DEGREE * 1e7) / 1e7
}

fn feature(p: &Place) -> Value {
    json!({
        "type": "Feature",
        "id": p.id,
        "geometry": { "type": "Point", "coordinates": [degrees(p.position.x.0), degrees(p.position.y.0)] },
        "properties": {
            "id": p.id, "name": p.name, "category": p.category,
            "x": p.position.x.0, "y": p.position.y.0, "z": p.position.z.map(|z| z.0),
            "area": p.area, "confidence": p.confidence, "sources": p.sources,
            "url": format!("{SITE}/places/{}", p.id)
        }
    })
}

fn geojson(places: &[Place]) -> Vec<u8> {
    to_js_json(&json!({ "type": "FeatureCollection", "features": places.iter().map(feature).collect::<Vec<_>>() })).into_bytes()
}

fn files(data: &AtlasData, atlas_json: &[u8]) -> Vec<File> {
    vec![
        File {
            name: "atlas.json",
            description: "Everything: sources, layers, categories, regions, places, vehicles, weapons, species and entities.",
            media_type: "application/json",
            body: atlas_json.to_vec(),
        },
        File {
            name: "entities.ndjson",
            description: "One knowledge-layer entity per line (facts with status and source, relations).",
            media_type: "application/x-ndjson",
            body: ndjson(&data.entities),
        },
        File {
            name: "places.ndjson",
            description: "One place per line.",
            media_type: "application/x-ndjson",
            body: ndjson(&data.places),
        },
        File {
            name: "places.geojson",
            description: "Places as a GeoJSON FeatureCollection. Coordinates are game metres mapped to degrees near (0, 0) (1 degree = 111,319.49 m), as the web map draws them; the original x/y are in properties.",
            media_type: "application/geo+json",
            body: geojson(&data.places),
        },
    ]
}

/// The data version: the first 16 hex digits of the SHA-256 of `atlas.json`.
pub fn data_version(atlas_json: &[u8]) -> String {
    sha256_hex(atlas_json)[..16].to_owned()
}

fn manifest(data: &AtlasData, version: &str, files: &[File]) -> Value {
    json!({
        "name": "Leonida Atlas dataset",
        "version": version,
        "builtAt": data.built_at,
        "licence": "Each record carries its sources; licences per source are in `sources` inside atlas.json and at https://gta.phall.io/api/overview. Facts derived from GTA Atlas are CC BY-SA 4.0; gtadb.org and gta6help data are CC BY 4.0.",
        "files": files.iter().map(|f| json!({
            "name": f.name, "url": format!("{SITE}/downloads/{}", f.name), "mediaType": f.media_type,
            "bytes": f.body.len(), "sha256": sha256_hex(&f.body), "description": f.description
        })).collect::<Vec<_>>(),
        "sources": data.sources.iter().map(|s| json!({ "id": s.id, "name": s.name, "url": s.url, "license": s.license, "attribution": s.attribution })).collect::<Vec<_>>()
    })
}

fn row(f: &Value) -> String {
    let bytes = f["bytes"].as_f64().unwrap_or(0.0);
    format!(
        "<tr><td><a href=\"{name}\">{name}</a></td><td>{} MB</td><td><code>{}</code></td><td>{}</td></tr>",
        to_fixed1(bytes / 1e6),
        f["sha256"].as_str().unwrap_or_default(),
        f["description"].as_str().unwrap_or_default(),
        name = f["name"].as_str().unwrap_or_default()
    )
}

fn index_html(data: &AtlasData, version: &str, manifest: &Value) -> String {
    let rows: String = manifest["files"]
        .as_array()
        .map(|files| files.iter().map(row).collect())
        .unwrap_or_default();
    format!(
        "<!doctype html>
<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
<title>Downloads · Leonida Atlas</title><link rel=\"canonical\" href=\"{SITE}/downloads/\">
<meta name=\"description\" content=\"The whole Leonida Atlas dataset for offline use: JSON, NDJSON and GeoJSON, version {version}.\">
<style>body{{font:16px/1.55 ui-sans-serif,system-ui,sans-serif;color:#d6e0e6;background:#0b1d2a;max-width:60rem;margin:0 auto;padding:2rem 1.25rem}}a{{color:#7dd3fc}}h1{{color:#fff}}table{{border-collapse:collapse;font-size:.9rem}}td,th{{border-bottom:1px solid #ffffff1a;padding:.4rem;text-align:left;vertical-align:top}}code{{font-size:.75rem;word-break:break-all}}</style></head>
<body><p><a href=\"/\">Leonida Atlas</a></p><h1>Downloads</h1>
<p>Data version <code>{version}</code>, built {built}. Checksums and licences are in <a href=\"manifest.json\">manifest.json</a>. Every record names its sources; see <a href=\"/api/overview\">/api/overview</a> for each source's licence.</p>
<table><thead><tr><th>File</th><th>Size</th><th>SHA-256</th><th>Contents</th></tr></thead><tbody>{rows}</tbody></table>
</body></html>
",
        built = data.built_at
    )
}

/// Every file under `downloads/`: `(name, bytes)`.
pub fn downloads(data: &AtlasData, atlas_json: &[u8]) -> Vec<(String, Vec<u8>)> {
    let version = data_version(atlas_json);
    let files = files(data, atlas_json);
    let manifest = manifest(data, &version, &files);
    let index = index_html(data, &version, &manifest);
    let mut out: Vec<(String, Vec<u8>)> = files
        .into_iter()
        .map(|f| (f.name.to_owned(), f.body))
        .collect();
    out.push(("manifest.json".into(), pretty(&manifest).into_bytes()));
    out.push(("index.html".into(), index.into_bytes()));
    out
}
