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

// ---------------------------------------------------------------- bridges

/// A road sample this far above the ground (metres) is lifted.
pub const LIFT_ON: f64 = 4.0;
/// A lifted stretch carries on while the road stays this far above the ground (hysteresis).
pub const LIFT_OFF: f64 = 1.5;
/// Lifted stretches closer than this along the road (metres) are one.
pub const LIFT_GAP: f64 = 24.0;
/// The shortest bridge over water or a road, metres.
pub const MIN_SPAN: f64 = 30.0;
/// A stretch over neither is a viaduct only this long and this high (metres).
pub const VIADUCT_SPAN: f64 = 160.0;
pub const VIADUCT_LIFT: f64 = 12.0;

/// One sample along a road: how far along it (metres), how far above the ground, and whether
/// it is lifted over water or another road.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub along: f64,
    pub lift: f64,
    pub anchored: bool,
}

/// The bridges along one road, as sample ranges `[start, end)` that take in the ramp's sample
/// either side. A stretch starts above `LIFT_ON` and carries on above `LIFT_OFF`; stretches a
/// short gap apart join; one counts if it is anchored over water or a road and `MIN_SPAN`
/// long, or a long, high viaduct. So noise in the ground never paints a bridge, and a real one
/// is one piece, not fragments.
pub fn lifted_runs(samples: &[Sample]) -> Vec<(usize, usize)> {
    let n = samples.len();
    // Above LIFT_OFF, with a sample above LIFT_ON somewhere in it.
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < n {
        if samples[i].lift <= LIFT_OFF {
            i += 1;
            continue;
        }
        let start = i;
        while i < n && samples[i].lift > LIFT_OFF {
            i += 1;
        }
        if samples[start..i].iter().any(|s| s.lift > LIFT_ON) {
            match runs.last_mut() {
                Some(last) if samples[start].along - samples[last.1 - 1].along < LIFT_GAP => {
                    last.1 = i;
                }
                _ => runs.push((start, i)),
            }
        }
    }
    runs.into_iter()
        .filter(|&(a, b)| {
            let run = &samples[a..b];
            let span = run[run.len() - 1].along - run[0].along;
            let anchored = run.iter().any(|s| s.anchored);
            let top = run.iter().map(|s| s.lift).fold(0.0, f64::max);
            (anchored && span >= MIN_SPAN) || (span >= VIADUCT_SPAN && top >= VIADUCT_LIFT)
        })
        .map(|(a, b)| (a.saturating_sub(1), (b + 1).min(n)))
        .collect()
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
    /// Below this distance inside the coast (metres; negative is out at sea) a road is over water.
    const WATER: f32 = -4.0;
    /// A road passes over another one that runs within this far of it (metres, on the ground)
    /// and at least `ROAD_CLEARANCE` lower.
    const ROAD_REACH: f64 = 6.0;
    const ROAD_CLEARANCE: f64 = 4.5;
    /// The level whose tiles carry every road class at full detail.
    const ROAD_LEVEL: u8 = 2;
    /// Height exaggeration for the hillshade: Leonida is mostly flat.
    const RELIEF_Z: f64 = 1.6;
    /// Slopes (rise over run, exaggerated) below the first are drawn flat, above the second in
    /// full: a plain's noise stays quiet, a hill reads.
    const RELIEF_FLAT: (f64, f64) = (0.02, 0.09);

    fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Shade bytes per unit of light off flat.
    const RELIEF_GAIN: f64 = 260.0;

    /// A separable Gaussian blur of a `width` × `height` grid, `sigma` in cells.
    fn gaussian(grid: &[f64], width: usize, height: usize, sigma: f64) -> Vec<f64> {
        let r = (sigma * 3.0).ceil() as isize;
        let kernel: Vec<f64> = (-r..=r)
            .map(|k| (-(k * k) as f64 / (2.0 * sigma * sigma)).exp())
            .collect();
        let total: f64 = kernel.iter().sum();
        let pass = |src: &[f64], horizontal: bool| -> Vec<f64> {
            (0..height)
                .flat_map(|j| (0..width).map(move |i| (i, j)))
                .map(|(i, j)| {
                    (-r..=r)
                        .zip(&kernel)
                        .map(|(k, w)| {
                            let (x, y) = if horizontal {
                                ((i as isize + k).clamp(0, width as isize - 1) as usize, j)
                            } else {
                                (i, (j as isize + k).clamp(0, height as isize - 1) as usize)
                            };
                            src[y * width + x] * w
                        })
                        .sum::<f64>()
                        / total
                })
                .collect()
        };
        pass(&pass(grid, true), false)
    }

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
        const STEP: f64 = 8.0;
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
        /// The finest tile under a point.
        fn tile(&self, x: f64, y: f64) -> Option<&Tile> {
            (0..=MAX_LEVEL).rev().find_map(|level| {
                let size = atlas_world::format::tile_size(level);
                let [ox, oy] = atlas_world::format::ORIGIN;
                let (col, row) = (((x - ox) / size).floor(), ((y - oy) / size).floor());
                if col < 0.0 || row < 0.0 {
                    return None;
                }
                self.tiles
                    .get(&TileKey::new(level, col as u32, row as u32))
                    .copied()
            })
        }

        /// How far a road point at `p` (x, y, z) stands above the ground: above the highest
        /// ground round it, so a road cut into a hillside (the ground's samples are coarser
        /// than the road) or running over a pit in the fitted terrain does not count.
        fn lift(&self, p: [f64; 3]) -> f64 {
            const REACH: f64 = 12.0;
            let around = [
                (0.0, 0.0),
                (REACH, 0.0),
                (-REACH, 0.0),
                (0.0, REACH),
                (0.0, -REACH),
            ];
            around
                .iter()
                .map(|(dx, dy)| self.height(p[0] + dx, p[1] + dy))
                .try_fold(f32::MIN, |top, h| h.map(|h| top.max(h)))
                .map_or(0.0, |g| p[2] - f64::from(g))
        }

        /// Whether (x, y) is out over water, a few metres past the coast.
        fn over_water(&self, x: f64, y: f64) -> bool {
            self.tile(x, y).is_some_and(|t| t.field_at(0, x, y) < WATER)
        }
    }

    /// A segment's ends (x, y, z) and its tag.
    type Segment<T> = ([f64; 3], [f64; 3], T);

    /// Line segments in a grid, for "what runs near here".
    struct SegmentGrid<T> {
        cell: f64,
        cells: HashMap<(i64, i64), Vec<Segment<T>>>,
    }

    impl<T: Copy> SegmentGrid<T> {
        fn new(cell: f64) -> Self {
            SegmentGrid {
                cell,
                cells: HashMap::new(),
            }
        }

        fn key(&self, x: f64, y: f64) -> (i64, i64) {
            (
                (x / self.cell).floor() as i64,
                (y / self.cell).floor() as i64,
            )
        }

        fn add(&mut self, a: [f64; 3], b: [f64; 3], tag: T) {
            let (k0, k1) = (self.key(a[0], a[1]), self.key(b[0], b[1]));
            for i in k0.0.min(k1.0)..=k0.0.max(k1.0) {
                for j in k0.1.min(k1.1)..=k0.1.max(k1.1) {
                    self.cells.entry((i, j)).or_default().push((a, b, tag));
                }
            }
        }

        /// Every segment within `reach` of (x, y): its tag, distance and height there.
        fn near(&self, x: f64, y: f64, reach: f64) -> impl Iterator<Item = (T, f64, f64)> + '_ {
            let (cx, cy) = self.key(x, y);
            let r = (reach / self.cell).ceil() as i64;
            (-r..=r)
                .flat_map(move |dx| (-r..=r).map(move |dy| (cx + dx, cy + dy)))
                .filter_map(|k| self.cells.get(&k))
                .flatten()
                .filter_map(move |&(a, b, tag)| {
                    let (abx, aby) = (b[0] - a[0], b[1] - a[1]);
                    let l2 = abx * abx + aby * aby;
                    let t = if l2 > 0.0 {
                        (((x - a[0]) * abx + (y - a[1]) * aby) / l2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let d = (a[0] + abx * t - x).hypot(a[1] + aby * t - y);
                    (d <= reach).then(|| (tag, d, a[2] + (b[2] - a[2]) * t))
                })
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

    /// The stretches of road the world lifts off the ground, as the basemap's class of the road
    /// they carry. A stretch is a bridge only where it is over water or over another road
    /// (or a long, high viaduct): a fitted terrain's pits under an ordinary road are not.
    fn bridges(map: &mut Basemap, tiles: &[Tile], ground: &Ground<'_>) {
        let roads: Vec<(u8, Vec<[f64; 3]>)> = tiles
            .iter()
            .filter(|t| t.key.level == ROAD_LEVEL)
            .flat_map(|t| &t.roads)
            .filter(|r| [road_class::MAJOR, road_class::MINOR, road_class::TRACK].contains(&r.cls))
            .map(|r| (r.cls, densify(&r.points)))
            .collect();
        let mut decks = SegmentGrid::new(32.0);
        for (n, (_, points)) in roads.iter().enumerate() {
            for w in points.windows(2) {
                decks.add(w[0], w[1], n);
            }
        }
        // The basemap's own roads, so a bridge is drawn in the class of the road it carries.
        let origin = map.origin;
        let mut drawn = SegmentGrid::new(32.0);
        for class in [LineClass::Major, LineClass::Minor, LineClass::Track] {
            for line in map.polylines(class) {
                for w in line.windows(2) {
                    let at =
                        |p: [f32; 2]| [f64::from(p[0]) + origin.0, f64::from(p[1]) + origin.1, 0.0];
                    drawn.add(at(w[0]), at(w[1]), class);
                }
            }
        }
        let mut runs: [Vec<Vec<[f64; 2]>>; 3] = Default::default();
        for (n, (cls, points)) in roads.iter().enumerate() {
            let mut along = 0.0;
            let samples: Vec<super::Sample> = points
                .iter()
                .enumerate()
                .map(|(i, &p)| {
                    if i > 0 {
                        along += (p[0] - points[i - 1][0]).hypot(p[1] - points[i - 1][1]);
                    }
                    let lift = ground.lift(p);
                    let anchored = lift > super::LIFT_ON
                        && (ground.over_water(p[0], p[1])
                            || decks
                                .near(p[0], p[1], ROAD_REACH)
                                .any(|(m, _, z)| m != n && z < p[2] - ROAD_CLEARANCE));
                    super::Sample {
                        along,
                        lift,
                        anchored,
                    }
                })
                .collect();
            for (a, b) in super::lifted_runs(&samples) {
                let run: Vec<[f64; 2]> = points[a..b].iter().map(|p| [p[0], p[1]]).collect();
                // The class most of the run lies on in the basemap, else the world's own.
                let mut votes = [0usize; 3];
                for p in &points[a..b] {
                    if let Some((class, _, _)) = drawn
                        .near(p[0], p[1], 8.0)
                        .min_by(|x, y| x.1.total_cmp(&y.1))
                    {
                        votes[match class {
                            LineClass::Major => 0,
                            LineClass::Minor => 1,
                            _ => 2,
                        }] += 1;
                    }
                }
                let slot = match votes.iter().enumerate().max_by_key(|(_, v)| **v) {
                    Some((slot, v)) if *v > 0 => slot,
                    _ => usize::from(*cls).min(2),
                };
                runs[slot].push(run);
            }
        }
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
        // A wide Gaussian blur first (σ 2.5 cells, 60 m): the terrain is fitted to
        // scattered samples, and each one would otherwise shade as a pit or a blob.
        let smooth = gaussian(&heights, width, height, 2.5);
        let at = |i: isize, j: isize| {
            let (i, j) = (
                i.clamp(0, width as isize - 1) as usize,
                j.clamp(0, height as isize - 1) as usize,
            );
            smooth[j * width + i]
        };
        // Sobel gradients, then a multidirectional light (USGS: north-west strongest, with
        // west, north and south-west fill), so relief reads as gentle form, not a single
        // raking light's noise.
        let lights: [(f64, f64); 4] = [(315.0, 0.4), (270.0, 0.2), (0.0, 0.2), (225.0, 0.2)];
        let altitude = 45f64.to_radians();
        let shade: Vec<u8> = (0..height)
            .flat_map(|j| (0..width).map(move |i| (i as isize, j as isize)))
            .map(|(i, j)| {
                let dx = ((at(i + 1, j - 1) + 2.0 * at(i + 1, j) + at(i + 1, j + 1))
                    - (at(i - 1, j - 1) + 2.0 * at(i - 1, j) + at(i - 1, j + 1)))
                    / (8.0 * cell)
                    * RELIEF_Z;
                let dy = ((at(i - 1, j + 1) + 2.0 * at(i, j + 1) + at(i + 1, j + 1))
                    - (at(i - 1, j - 1) + 2.0 * at(i, j - 1) + at(i + 1, j - 1)))
                    / (8.0 * cell)
                    * RELIEF_Z;
                let len = (dx * dx + dy * dy + 1.0).sqrt();
                let lit: f64 = lights
                    .iter()
                    .map(|&(azimuth, weight)| {
                        // Azimuth clockwise from north; y points north.
                        let az = f64::to_radians(azimuth);
                        let (lx, ly) = (az.sin() * altitude.cos(), az.cos() * altitude.cos());
                        weight * (-dx * lx - dy * ly + altitude.sin()) / len
                    })
                    .sum();
                // Gentle slopes (the fitted terrain's low bumps over the plains) fade toward
                // flat; hills and the mountain keep their full shading.
                let slope = (dx * dx + dy * dy).sqrt();
                let form = smoothstep(RELIEF_FLAT.0, RELIEF_FLAT.1, slope);
                (128.0 + (lit - altitude.sin()) * RELIEF_GAIN * form)
                    .round()
                    .clamp(0.0, 255.0) as u8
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

    fn samples(lifts: &[f64], anchored: impl Fn(usize) -> bool) -> Vec<Sample> {
        lifts
            .iter()
            .enumerate()
            .map(|(i, &lift)| Sample {
                along: i as f64 * 8.0,
                lift,
                anchored: anchored(i) && lift > LIFT_ON,
            })
            .collect()
    }

    #[test]
    fn noise_in_the_ground_never_makes_a_bridge() {
        // A road over pits in a fitted terrain: lifted here and there, over neither water nor a
        // road, never long and high enough for a viaduct.
        let lifts = [
            0.0, 5.0, 0.5, 6.0, 7.0, 0.0, 0.0, 4.5, 4.8, 5.2, 4.1, 0.3, 0.0,
        ];
        assert!(lifted_runs(&samples(&lifts, |_| false)).is_empty());
        // The same bumps marked over water but too short a span.
        let short = [0.0, 5.0, 0.0, 0.0, 0.0];
        assert!(lifted_runs(&samples(&short, |_| true)).is_empty());
    }

    #[test]
    fn a_bridge_over_water_is_one_piece_with_its_ramps() {
        // Up the ramp, a dip below LIFT_ON (but above LIFT_OFF) mid-span, a short gap, down.
        let lifts = [
            0.0, 0.5, 2.0, 4.5, 6.0, 7.0, 3.0, 6.5, 7.0, 1.0, 6.0, 5.0, 2.0, 0.5, 0.0,
        ];
        let runs = lifted_runs(&samples(&lifts, |i| (4..9).contains(&i)));
        assert_eq!(runs, vec![(1, 14)], "one run, a sample of ramp either side");
    }

    #[test]
    fn a_long_high_viaduct_counts_without_water_or_a_road_under_it() {
        let mut lifts = vec![0.0];
        lifts.extend(std::iter::repeat_n(14.0, 25));
        lifts.push(0.0);
        assert_eq!(lifted_runs(&samples(&lifts, |_| false)), vec![(0, 27)]);
        let low: Vec<f64> = lifts.iter().map(|l| l.min(6.0)).collect();
        assert!(
            lifted_runs(&samples(&low, |_| false)).is_empty(),
            "not high enough"
        );
    }
}
