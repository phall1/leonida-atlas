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
        ..Basemap::default()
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
    lengths: [Vec<u32>; crate::basemap::LINE_CLASSES],
}

impl LinePool {
    fn add(&mut self, class: LineClass, lines: &[Vec<[f64; 2]>], origin: (f64, f64)) {
        for line in lines.iter().filter(|l| l.len() >= 2) {
            self.points.extend(line.iter().map(|&p| local(p, origin)));
            self.lengths[class.index()].push(line.len() as u32);
        }
    }
}

// ---------------------------------------------------------------- the 3D world's tiles

pub use world::{add_world, read_world};

mod world {
    use std::collections::HashMap;
    use std::path::Path;

    use atlas_world::format::{MAX_LEVEL, Tile, TileKey, decode_tile, road_class};

    use super::{err, local};
    use crate::basemap::{Basemap, BasemapError, Buildings, LineClass, Relief};

    /// Metres per relief texel: a step over the terrain's own 16 m grid, which is all the
    /// first view's file can afford (about 90 KB compressed).
    pub const RELIEF_CELL: f32 = 24.0;
    /// A road this far above the ground under it is a bridge or an overpass (metres).
    const LIFT: f32 = 3.5;
    /// The shortest lifted stretch drawn as a bridge, metres.
    const MIN_SPAN: f64 = 24.0;
    /// The level whose tiles carry every road class at full detail.
    const ROAD_LEVEL: u8 = 2;
    /// Height exaggeration for the hillshade: Leonida is mostly flat.
    const RELIEF_Z: f64 = 2.2;
    /// Shade bytes per unit of light off flat.
    const RELIEF_GAIN: f64 = 300.0;

    /// Every tile under `dir/t/`, decoded.
    pub fn read_world(dir: &Path) -> Result<Vec<Tile>, BasemapError> {
        let mut tiles = Vec::new();
        for level in 0..=MAX_LEVEL {
            let folder = dir.join("t").join(level.to_string());
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("bin") {
                    continue;
                }
                let bytes =
                    std::fs::read(&path).map_err(|e| err(format!("{}: {e}", path.display())))?;
                let raw = atlas_world::inflate::gunzip(&bytes)
                    .map_err(|e| err(format!("{}: {e}", path.display())))?;
                tiles.push(decode_tile(&raw).map_err(|e| err(format!("{}: {e}", path.display())))?);
            }
        }
        if tiles.is_empty() {
            return Err(err(format!("no world tiles under {}", dir.display())));
        }
        Ok(tiles)
    }

    /// The terrain: the finest tile under a point gives its height.
    struct Ground<'a> {
        tiles: HashMap<TileKey, &'a Tile>,
    }

    impl<'a> Ground<'a> {
        fn new(tiles: &'a [Tile]) -> Ground<'a> {
            Ground {
                tiles: tiles.iter().map(|t| (t.key, t)).collect(),
            }
        }

        fn height(&self, x: f64, y: f64) -> Option<f32> {
            (0..=MAX_LEVEL).rev().find_map(|level| {
                let size = atlas_world::format::tile_size(level);
                let [ox, oy] = atlas_world::format::ORIGIN;
                let (col, row) = (((x - ox) / size).floor(), ((y - oy) / size).floor());
                if col < 0.0 || row < 0.0 {
                    return None;
                }
                let key = TileKey::new(level, col as u32, row as u32);
                self.tiles.get(&key).map(|t| t.height_at(x, y))
            })
        }
    }

    /// The road's points with a point at least every `STEP` metres between them, the height
    /// interpolated, so a long straight piece is tested along its length, not only at its ends.
    fn densify(points: &[[f32; 3]]) -> Vec<[f64; 3]> {
        const STEP: f64 = 16.0;
        let mut out = Vec::with_capacity(points.len());
        for w in points.windows(2) {
            let (a, b) = (w[0].map(f64::from), w[1].map(f64::from));
            let steps = ((b[0] - a[0]).hypot(b[1] - a[1]) / STEP).ceil().max(1.0) as usize;
            out.extend((0..steps).map(|k| {
                let t = k as f64 / steps as f64;
                [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
            }));
        }
        out.extend(points.last().map(|p| p.map(f64::from)));
        out
    }

    impl Ground<'_> {
        /// Whether a road point at `p` (x, y, z) stands clear of the ground: `LIFT` above the
        /// highest ground round it, so a road cut into a hillside (the ground's samples are
        /// coarser than the road) doesn't count, while one over a valley, a road or water does.
        fn under(&self, p: [f64; 3]) -> bool {
            const REACH: f64 = 14.0;
            let around = [
                (0.0, 0.0),
                (REACH, 0.0),
                (-REACH, 0.0),
                (0.0, REACH),
                (0.0, -REACH),
            ];
            let top = around
                .iter()
                .map(|(dx, dy)| self.height(p[0] + dx, p[1] + dy))
                .try_fold(f32::MIN, |top, h| h.map(|h| top.max(h)));
            top.is_some_and(|g| p[2] - f64::from(g) > f64::from(LIFT))
        }
    }

    /// Adds the world's recorded buildings, its bridges and its relief to `map`.
    pub fn add_world(map: &mut Basemap, tiles: &[Tile]) -> Result<(), BasemapError> {
        let ground = Ground::new(tiles);
        map.buildings = buildings(tiles, map.origin)?;
        bridges(map, tiles, &ground);
        map.relief = relief(map, &ground);
        Ok(())
    }

    fn buildings(tiles: &[Tile], origin: (f64, f64)) -> Result<Buildings, BasemapError> {
        let mut out = Buildings::default();
        let mut seen = std::collections::HashSet::new();
        for b in tiles.iter().flat_map(|t| &t.buildings) {
            let mut ring: Vec<[f64; 2]> = b
                .footprint
                .iter()
                .map(|p| [f64::from(p[0]), f64::from(p[1])])
                .collect();
            if ring.len() > 1 && ring.first() == ring.last() {
                ring.pop();
            }
            if ring.len() < 3 {
                continue;
            }
            // A building on a tile edge is owned once; skip any repeat all the same.
            let key = ring
                .iter()
                .map(|p| ((p[0] * 2.0) as i64, (p[1] * 2.0) as i64))
                .collect::<Vec<_>>();
            if !seen.insert(key) {
                continue;
            }
            out.points.extend(ring.iter().map(|&p| local(p, origin)));
            out.lengths.push(ring.len() as u32);
            out.heights.push(b.height.max(1.0));
        }
        out.cut_roofs();
        Ok(out)
    }

    /// The stretches of road the world lifts off the ground, by class.
    fn bridges(map: &mut Basemap, tiles: &[Tile], ground: &Ground<'_>) {
        let mut runs: [Vec<Vec<[f64; 2]>>; 3] = Default::default();
        for road in tiles
            .iter()
            .filter(|t| t.key.level == ROAD_LEVEL)
            .flat_map(|t| &t.roads)
        {
            let slot = match road.cls {
                road_class::MAJOR => 0,
                road_class::MINOR => 1,
                road_class::TRACK => 2,
                _ => continue,
            };
            let points = densify(&road.points);
            let lifted: Vec<bool> = points.iter().map(|&p| ground.under(p)).collect();
            let n = lifted.len();
            // Each lifted run, with the vertex either side, where the ramp starts.
            let mut i = 0;
            while i < n {
                if !lifted[i] {
                    i += 1;
                    continue;
                }
                let start = i.saturating_sub(1);
                while i < n && lifted[i] {
                    i += 1;
                }
                let end = (i + 1).min(n);
                let run: Vec<[f64; 2]> = points[start..end].iter().map(|p| [p[0], p[1]]).collect();
                let length: f64 = run
                    .windows(2)
                    .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
                    .sum();
                if length >= MIN_SPAN {
                    runs[slot].push(run);
                }
            }
        }
        let origin = map.origin;
        for (slot, class) in [
            LineClass::MajorBridge,
            LineClass::MinorBridge,
            LineClass::TrackBridge,
        ]
        .into_iter()
        .enumerate()
        {
            let lengths = &mut map.line_lengths[class.index()];
            lengths.clear();
            for run in &runs[slot] {
                map.line_points
                    .extend(run.iter().map(|&p| local(p, origin)));
                lengths.push(run.len() as u32);
            }
        }
    }

    /// The hillshade at `RELIEF_CELL` over the island's box.
    fn relief(map: &Basemap, ground: &Ground<'_>) -> Relief {
        let b = map.bounds;
        let cell = f64::from(RELIEF_CELL);
        let (width, height) = (
            ((b.max_x - b.min_x) / cell).ceil() as usize,
            ((b.max_y - b.min_y) / cell).ceil() as usize,
        );
        let h = |i: usize, j: usize| {
            let (x, y) = (
                b.min_x + (i as f64 + 0.5) * cell,
                b.min_y + (j as f64 + 0.5) * cell,
            );
            f64::from(ground.height(x, y).unwrap_or(0.0).max(0.0))
        };
        let heights: Vec<f64> = (0..height)
            .flat_map(|j| (0..width).map(move |i| (i, j)))
            .map(|(i, j)| h(i, j))
            .collect();
        // A light blur first: the terrain is fitted to scattered samples, and each one would
        // otherwise shade as a tiny crater.
        let raw = |i: usize, j: usize| heights[j.min(height - 1) * width + i.min(width - 1)];
        let smooth: Vec<f64> = (0..height)
            .flat_map(|j| (0..width).map(move |i| (i, j)))
            .map(|(i, j)| {
                let (l, d) = (i.saturating_sub(1), j.saturating_sub(1));
                (4.0 * raw(i, j)
                    + 2.0 * (raw(l, j) + raw(i + 1, j) + raw(i, d) + raw(i, j + 1))
                    + raw(l, d)
                    + raw(i + 1, d)
                    + raw(l, j + 1)
                    + raw(i + 1, j + 1))
                    / 16.0
            })
            .collect();
        let at = |i: usize, j: usize| smooth[j.min(height - 1) * width + i.min(width - 1)];
        // Light from the north-west, 40 degrees up.
        let (lx, ly, lz) = (-0.541_675, 0.541_675, 0.642_788);
        let shade = (0..height)
            .flat_map(|j| (0..width).map(move |i| (i, j)))
            .map(|(i, j)| {
                let dx = (at(i + 1, j) - at(i.saturating_sub(1), j)) / (2.0 * cell) * RELIEF_Z;
                let dy = (at(i, j + 1) - at(i, j.saturating_sub(1))) / (2.0 * cell) * RELIEF_Z;
                let len = (dx * dx + dy * dy + 1.0).sqrt();
                let lit = (-dx * lx - dy * ly + lz) / len;
                (128.0 + (lit - lz) * RELIEF_GAIN).round().clamp(0.0, 255.0) as u8
            })
            .collect();
        Relief {
            min: [
                (b.min_x - map.origin.0) as f32,
                (b.min_y - map.origin.1) as f32,
            ],
            cell: RELIEF_CELL,
            width: width as u32,
            height: height as u32,
            shade,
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
