//! Build time only (`build` feature): the basemap GeoJSON (`data/basemap/*.geojson`, written by
//! `scripts/build-basemap.ts`) to a triangulated [`Basemap`]. Positions there are degrees, where a
//! degree is `METRES_PER_DEGREE` game metres on both axes (`data/basemap/meta.json`).

use serde_json::Value;

use crate::basemap::{Basemap, BasemapError, Cover, LineClass, Mesh};
use crate::camera::Bounds;

/// Game metres per GeoJSON degree (`metresPerDegree` in meta.json; src/domain/World.ts).
pub const METRES_PER_DEGREE: f64 = 111_319.490_793;
/// Metres per stored unit: half a metre is finer than the traced data.
pub const QUANT: f32 = 0.5;

/// A polygon in game metres: the outer ring, then its holes.
pub type Polygon = Vec<Vec<[f64; 2]>>;

/// The four GeoJSON files and meta.json, as text.
pub struct Sources<'a> {
    pub meta: &'a str,
    pub land: &'a str,
    pub landcover: &'a str,
    pub roads: &'a str,
    pub paths: &'a str,
}

fn err(message: impl Into<String>) -> BasemapError {
    BasemapError(message.into())
}

fn parse(name: &str, text: &str) -> Result<Value, BasemapError> {
    serde_json::from_str(text).map_err(|e| err(format!("{name}: {e}")))
}

/// Builds the basemap from its sources.
pub fn basemap(src: &Sources<'_>) -> Result<Basemap, BasemapError> {
    let bounds = meta_bounds(&parse("meta.json", src.meta)?)?;
    let origin = bounds.centre();
    let land = polygons(&parse("land.geojson", src.land)?, |_| true);
    let cover_doc = parse("landcover.geojson", src.landcover)?;
    let roads = parse("roads.geojson", src.roads)?;
    let paths = parse("paths.geojson", src.paths)?;

    let land_mesh = triangulate(&land, origin)?;
    let mut cover = Mesh::default();
    let mut cover_ranges = [(0, 0); 4];
    for (i, class) in Cover::ALL.into_iter().enumerate() {
        let polys = polygons(&cover_doc, |kind| kind == Some(class.name()));
        let start = cover.indices.len() as u32;
        append(&mut cover, triangulate(&polys, origin)?);
        cover_ranges[i] = (start, cover.indices.len() as u32 - start);
    }

    let coast: Vec<Vec<[f64; 2]>> = land.iter().flatten().cloned().collect();
    let mut lines = LinePool::default();
    lines.add(LineClass::Coast, &coast, origin);
    for class in [LineClass::Major, LineClass::Minor, LineClass::Track] {
        lines.add(
            class,
            &linestrings(&roads, |p| {
                p.get("class").and_then(Value::as_str) == Some(class.name())
            }),
            origin,
        );
    }
    lines.add(LineClass::Path, &linestrings(&paths, |_| true), origin);

    Ok(Basemap {
        origin,
        quant: QUANT,
        bounds,
        land: land_mesh,
        cover,
        cover_ranges,
        line_points: lines.points,
        line_lengths: lines.lengths,
    })
}

fn meta_bounds(meta: &Value) -> Result<Bounds, BasemapError> {
    let b = &meta["bounds"];
    let get = |k: &str| {
        b[k].as_f64()
            .ok_or_else(|| err(format!("meta.json: bounds.{k}")))
    };
    Ok(Bounds::new(
        get("minX")?,
        get("minY")?,
        get("maxX")?,
        get("maxY")?,
    ))
}

fn metres(position: &Value) -> Option<[f64; 2]> {
    let p = position.as_array()?;
    Some([
        p.first()?.as_f64()? * METRES_PER_DEGREE,
        p.get(1)?.as_f64()? * METRES_PER_DEGREE,
    ])
}

fn ring(value: &Value) -> Vec<[f64; 2]> {
    value
        .as_array()
        .map(|r| r.iter().filter_map(metres).collect())
        .unwrap_or_default()
}

fn features(doc: &Value) -> impl Iterator<Item = &Value> {
    doc["features"].as_array().into_iter().flatten()
}

/// Every polygon (and each part of a multipolygon) whose `kind` passes `keep`.
fn polygons(doc: &Value, keep: impl Fn(Option<&str>) -> bool) -> Vec<Polygon> {
    let mut out = Vec::new();
    for f in features(doc).filter(|f| keep(f["properties"]["kind"].as_str())) {
        let g = &f["geometry"];
        let parts: Vec<&Value> = match g["type"].as_str() {
            Some("Polygon") => vec![&g["coordinates"]],
            Some("MultiPolygon") => g["coordinates"]
                .as_array()
                .map(|a| a.iter().collect())
                .unwrap_or_default(),
            _ => vec![],
        };
        out.extend(parts.into_iter().map(|p| {
            p.as_array()
                .map(|rings| rings.iter().map(ring).collect())
                .unwrap_or_default()
        }));
    }
    out
}

/// Every line (and each part of a multiline) whose properties pass `keep`.
fn linestrings(doc: &Value, keep: impl Fn(&Value) -> bool) -> Vec<Vec<[f64; 2]>> {
    let mut out = Vec::new();
    for f in features(doc).filter(|f| keep(&f["properties"])) {
        let g = &f["geometry"];
        match g["type"].as_str() {
            Some("LineString") => out.push(ring(&g["coordinates"])),
            Some("MultiLineString") => {
                out.extend(g["coordinates"].as_array().into_iter().flatten().map(ring))
            }
            _ => {}
        }
    }
    out
}

fn local(p: [f64; 2], origin: (f64, f64)) -> [f32; 2] {
    [(p[0] - origin.0) as f32, (p[1] - origin.1) as f32]
}

/// Ear-cuts each polygon (holes included) into one mesh.
fn triangulate(polys: &[Polygon], origin: (f64, f64)) -> Result<Mesh, BasemapError> {
    let mut mesh = Mesh::default();
    for poly in polys {
        let mut flat = Vec::new();
        let mut holes = Vec::new();
        for (i, r) in poly.iter().enumerate() {
            if i > 0 {
                holes.push(flat.len() / 2);
            }
            // GeoJSON closes rings by repeating the first point; earcut wants it once.
            let open = if r.len() > 1 && r.first() == r.last() {
                &r[..r.len() - 1]
            } else {
                &r[..]
            };
            flat.extend(open.iter().flat_map(|p| [p[0] - origin.0, p[1] - origin.1]));
        }
        if flat.len() < 6 {
            continue;
        }
        let tris = earcutr::earcut(&flat, &holes, 2).map_err(|e| err(format!("earcut: {e:?}")))?;
        let base = mesh.positions.len() as u32;
        mesh.positions.extend(
            flat.as_chunks::<2>()
                .0
                .iter()
                .map(|p| [p[0] as f32, p[1] as f32]),
        );
        mesh.indices
            .extend(tris.into_iter().map(|i| base + i as u32));
    }
    Ok(mesh)
}

fn append(into: &mut Mesh, mesh: Mesh) {
    let base = into.positions.len() as u32;
    into.positions.extend(mesh.positions);
    into.indices
        .extend(mesh.indices.into_iter().map(|i| i + base));
}

#[derive(Default)]
struct LinePool {
    points: Vec<[f32; 2]>,
    lengths: [Vec<u32>; 5],
}

impl LinePool {
    fn add(&mut self, class: LineClass, lines: &[Vec<[f64; 2]>], origin: (f64, f64)) {
        for line in lines.iter().filter(|l| l.len() >= 2) {
            self.points.extend(line.iter().map(|&p| local(p, origin)));
            self.lengths[class.index()].push(line.len() as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const META: &str = r#"{"bounds":{"minX":-1000,"minY":-1000,"maxX":1000,"maxY":1000}}"#;

    fn deg(m: f64) -> f64 {
        m / METRES_PER_DEGREE
    }

    fn square(half: f64) -> String {
        let (a, b) = (deg(-half), deg(half));
        format!("[[{a},{a}],[{b},{a}],[{b},{b}],[{a},{b}],[{a},{a}]]")
    }

    #[test]
    fn land_with_a_hole_triangulates_and_outlines_both_rings() {
        let land = format!(
            r#"{{"features":[{{"properties":{{"kind":"land"}},"geometry":{{"type":"Polygon","coordinates":[{},{}]}}}}]}}"#,
            square(500.0),
            square(100.0)
        );
        let cover = format!(
            r#"{{"features":[{{"properties":{{"kind":"sand"}},"geometry":{{"type":"Polygon","coordinates":[{}]}}}}]}}"#,
            square(50.0)
        );
        let road = format!(
            r#"{{"features":[{{"properties":{{"class":"minor"}},"geometry":{{"type":"LineString","coordinates":[[0,0],[{},0]]}}}}]}}"#,
            deg(300.0)
        );
        let map = basemap(&Sources {
            meta: META,
            land: &land,
            landcover: &cover,
            roads: &road,
            paths: r#"{"features":[]}"#,
        })
        .unwrap();
        // A square with a square hole: 8 triangles, and none covers the hole's centre.
        assert_eq!(map.land.indices.len(), 24);
        assert_eq!(map.polylines(LineClass::Coast).count(), 2);
        assert_eq!(
            map.polylines(LineClass::Minor).next().unwrap(),
            &[[0.0, 0.0], [300.0, 0.0]]
        );
        assert_eq!(map.cover_ranges[2], (0, 6));
        assert_eq!(map.cover_ranges[0].1, 0);
        let decoded = Basemap::from_bytes(&map.to_bytes().unwrap()).unwrap();
        assert_eq!(decoded.land.indices, map.land.indices);
    }
}
