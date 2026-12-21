//! The world's tile format (port of `src/world/format.ts`), built by `pipeline/world/build.ts`.
//!
//! Units are game metres: x east, y north, z up. The world is a quadtree of square tiles over a
//! fixed origin: level 0 tiles are 4096 m across and every level halves them, down to level 3
//! (512 m). Each tile holds its terrain (heights and the land, sand, vegetation, urban and wetland
//! distance fields) and, from level 1, the roads and buildings it owns. Files are gzipped
//! ([`crate::inflate`]).

use serde::Deserialize;

/// South-west corner of the world grid, in game metres.
pub const ORIGIN: [f64; 2] = [-12288.0, -8192.0];
/// Level-0 tiles across (east) and down (north).
pub const ROOT_COLS: u32 = 4;
pub const ROOT_ROWS: u32 = 5;
pub const ROOT_SIZE: f64 = 4096.0;
pub const MAX_LEVEL: u8 = 3;
/// Terrain cells per tile edge: 33 × 33 vertices, plus a one-sample border for normals.
pub const GRID: usize = 32;
pub const HEIGHTS: usize = GRID + 3;
/// Distance-field samples per tile edge (corner-aligned, so neighbours agree on edges).
pub const FIELD: usize = 65;
/// Distance fields per sample: land (coast), sand, vegetation, urban, wetland.
pub const FIELDS: usize = 5;
/// The height drawn for a footprint whose height no source records: one storey.
pub const UNKNOWN_HEIGHT: f32 = 4.0;

const MAGIC: u32 = 0x4c57_4c44; // "LWLD"
const VERSION: u8 = 3;

/// Edge length of a tile at `level`, in metres.
pub fn tile_size(level: u8) -> f64 {
    ROOT_SIZE / f64::from(1u32 << level)
}

/// Metres a distance-field byte step spans at a level: ±127 steps cover ±8 texels.
pub fn field_range(level: u8) -> f64 {
    tile_size(level) / (FIELD - 1) as f64 * 8.0
}

/// A tile's address in the quadtree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileKey {
    pub level: u8,
    pub col: u32,
    pub row: u32,
}

impl TileKey {
    pub const fn new(level: u8, col: u32, row: u32) -> TileKey {
        TileKey { level, col, row }
    }

    /// The tile's south-west corner in game metres.
    pub fn origin(self) -> [f64; 2] {
        let size = tile_size(self.level);
        [
            ORIGIN[0] + f64::from(self.col) * size,
            ORIGIN[1] + f64::from(self.row) * size,
        ]
    }

    pub fn size(self) -> f64 {
        tile_size(self.level)
    }

    /// The four tiles one level down.
    pub fn children(self) -> [TileKey; 4] {
        let (l, c, r) = (self.level + 1, self.col * 2, self.row * 2);
        [
            TileKey::new(l, c, r),
            TileKey::new(l, c + 1, r),
            TileKey::new(l, c, r + 1),
            TileKey::new(l, c + 1, r + 1),
        ]
    }

    /// `level/col_row`, as the manifest lists tiles.
    pub fn name(self) -> String {
        format!("{}/{}_{}", self.level, self.col, self.row)
    }

    /// Parses `level/col_row`.
    pub fn parse(name: &str) -> Option<TileKey> {
        let (level, rest) = name.split_once('/')?;
        let (col, row) = rest.split_once('_')?;
        Some(TileKey::new(
            level.parse().ok()?,
            col.parse().ok()?,
            row.parse().ok()?,
        ))
    }

    /// The tile's file under a base URL: `{base}/t/{level}/{col}_{row}.bin`.
    pub fn url(self, base: &str) -> String {
        format!("{base}/t/{}/{}_{}.bin", self.level, self.col, self.row)
    }
}

/// Road classes, as `cls` records them.
pub mod road_class {
    pub const MAJOR: u8 = 0;
    pub const MINOR: u8 = 1;
    pub const TRACK: u8 = 2;
}

/// How a building's height is known, from least to most direct (`HeightKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum HeightKind {
    /// No source: drawn one storey, its lower bound.
    Unknown = 0,
    /// A place is recorded that high inside it: a lower bound.
    Places = 1,
    /// The height of the real building it is modelled on.
    Counterpart = 2,
    /// A rooftop measured in game.
    Measured = 3,
    /// Recorded with the footprint itself.
    Recorded = 4,
}

impl HeightKind {
    pub fn from_u8(v: u8) -> HeightKind {
        match v {
            1 => HeightKind::Places,
            2 => HeightKind::Counterpart,
            3 => HeightKind::Measured,
            4 => HeightKind::Recorded,
            _ => HeightKind::Unknown,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Road {
    pub cls: u8,
    pub elevated: bool,
    /// x, y, z per vertex, game metres.
    pub points: Vec<[f32; 3]>,
}

/// A recorded building: a footprint extruded from its base.
#[derive(Clone, Debug, PartialEq)]
pub struct Building {
    /// Ground height under the building, metres.
    pub z: f32,
    /// Metres from base to roof. A building of unknown height stands one storey, its lower bound.
    pub height: f32,
    pub kind: HeightKind,
    /// The building's name when a source gives one, else "".
    pub name: String,
    /// The outer ring, x, y per vertex, game metres, counter-clockwise.
    pub footprint: Vec<[f32; 2]>,
}

impl Building {
    /// Whether a source records the height.
    pub fn known(&self) -> bool {
        self.kind != HeightKind::Unknown
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub key: TileKey,
    /// HEIGHTS² heights in metres, row-major from the south-west, including the border.
    pub heights: Vec<f32>,
    pub min_height: f32,
    pub max_height: f32,
    /// FIELD² × FIELDS signed bytes: distance inside (+) or outside (−) each class.
    pub fields: Vec<i8>,
    pub roads: Vec<Road>,
    pub buildings: Vec<Building>,
}

/// Why a tile could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TileError {
    NotATile,
    Version(u8),
    Truncated,
}

impl std::fmt::Display for TileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TileError::NotATile => write!(f, "not a world tile"),
            TileError::Version(v) => write!(f, "world tile version {v}, expected {VERSION}"),
            TileError::Truncated => write!(f, "world tile is truncated"),
        }
    }
}

impl std::error::Error for TileError {}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], TileError> {
        let end = self.at.checked_add(N).ok_or(TileError::Truncated)?;
        let slice = self.bytes.get(self.at..end).ok_or(TileError::Truncated)?;
        self.at = end;
        Ok(slice.try_into().expect("slice of N bytes"))
    }
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], TileError> {
        let end = self.at.checked_add(n).ok_or(TileError::Truncated)?;
        let slice = self.bytes.get(self.at..end).ok_or(TileError::Truncated)?;
        self.at = end;
        Ok(slice)
    }
    fn u8(&mut self) -> Result<u8, TileError> {
        Ok(self.take::<1>()?[0])
    }
    fn u16(&mut self) -> Result<u16, TileError> {
        Ok(u16::from_le_bytes(self.take()?))
    }
    fn i16(&mut self) -> Result<i16, TileError> {
        Ok(i16::from_le_bytes(self.take()?))
    }
    fn u32(&mut self) -> Result<u32, TileError> {
        Ok(u32::from_le_bytes(self.take()?))
    }
    fn f32(&mut self) -> Result<f32, TileError> {
        Ok(f32::from_le_bytes(self.take()?))
    }
}

/// Positions are 16-bit steps across −size/2 … 1.5·size of the tile.
struct Quant {
    origin: [f64; 2],
    size: f64,
}

impl Quant {
    fn of(key: TileKey) -> Quant {
        Quant {
            origin: key.origin(),
            size: key.size(),
        }
    }
    fn decode(&self, axis: usize, v: u16) -> f32 {
        (self.origin[axis] - self.size / 2.0 + f64::from(v) / 65535.0 * self.size * 2.0) as f32
    }
    fn encode(&self, axis: usize, v: f32) -> u16 {
        let t = (f64::from(v) - self.origin[axis] + self.size / 2.0) / (self.size * 2.0) * 65535.0;
        t.round().clamp(0.0, 65535.0) as u16
    }
}

/// Decodes an inflated tile.
pub fn decode_tile(bytes: &[u8]) -> Result<Tile, TileError> {
    let mut r = Reader { bytes, at: 0 };
    if r.u32()? != MAGIC {
        return Err(TileError::NotATile);
    }
    let version = r.u8()?;
    if version != VERSION {
        return Err(TileError::Version(version));
    }
    let key = TileKey::new(r.u8()?, u32::from(r.u16()?), u32::from(r.u16()?));
    if key.level > MAX_LEVEL {
        return Err(TileError::NotATile);
    }
    let (min_height, max_height) = (r.f32()?, r.f32()?);
    let span = (max_height - min_height).max(1e-3);
    let heights = (0..HEIGHTS * HEIGHTS)
        .map(|_| r.u16().map(|v| min_height + f32::from(v) / 65535.0 * span))
        .collect::<Result<Vec<_>, _>>()?;
    let fields = r
        .bytes(FIELD * FIELD * FIELDS)?
        .iter()
        .map(|&b| b as i8)
        .collect();
    let q = Quant::of(key);
    let roads = read_roads(&mut r, &q)?;
    let buildings = read_buildings(&mut r, &q)?;
    Ok(Tile {
        key,
        heights,
        min_height,
        max_height,
        fields,
        roads,
        buildings,
    })
}

fn read_roads(r: &mut Reader<'_>, q: &Quant) -> Result<Vec<Road>, TileError> {
    let count = r.u32()? as usize;
    let mut roads = Vec::with_capacity(count.min(1 << 16));
    for _ in 0..count {
        let flags = r.u8()?;
        let n = usize::from(r.u16()?);
        let points = (0..n)
            .map(|_| {
                Ok([
                    q.decode(0, r.u16()?),
                    q.decode(1, r.u16()?),
                    f32::from(r.i16()?) / 10.0,
                ])
            })
            .collect::<Result<Vec<_>, TileError>>()?;
        roads.push(Road {
            cls: flags & 0x7f,
            elevated: flags & 0x80 != 0,
            points,
        });
    }
    Ok(roads)
}

fn read_buildings(r: &mut Reader<'_>, q: &Quant) -> Result<Vec<Building>, TileError> {
    let count = r.u32()? as usize;
    let mut buildings = Vec::with_capacity(count.min(1 << 16));
    for _ in 0..count {
        let z = f32::from(r.i16()?) / 10.0;
        let height = f32::from(r.u16()?) / 10.0;
        let kind = HeightKind::from_u8(r.u8()?);
        let len = usize::from(r.u8()?);
        let name = String::from_utf8_lossy(r.bytes(len)?).into_owned();
        let n = usize::from(r.u16()?);
        let footprint = (0..n)
            .map(|_| Ok([q.decode(0, r.u16()?), q.decode(1, r.u16()?)]))
            .collect::<Result<Vec<_>, TileError>>()?;
        buildings.push(Building {
            z,
            height,
            kind,
            name,
            footprint,
        });
    }
    Ok(buildings)
}

/// Encodes a tile as the build does (for tests and tools; the browser only decodes).
pub fn encode_tile(tile: &Tile) -> Vec<u8> {
    let mut w = Vec::new();
    w.extend(MAGIC.to_le_bytes());
    w.push(VERSION);
    w.push(tile.key.level);
    w.extend((tile.key.col as u16).to_le_bytes());
    w.extend((tile.key.row as u16).to_le_bytes());
    w.extend(tile.min_height.to_le_bytes());
    w.extend(tile.max_height.to_le_bytes());
    let span = (tile.max_height - tile.min_height).max(1e-3);
    for h in &tile.heights {
        w.extend(
            (((h - tile.min_height) / span * 65535.0)
                .round()
                .clamp(0.0, 65535.0) as u16)
                .to_le_bytes(),
        );
    }
    w.extend(tile.fields.iter().map(|&f| f as u8));
    let q = Quant::of(tile.key);
    w.extend((tile.roads.len() as u32).to_le_bytes());
    for road in &tile.roads {
        w.push(road.cls | if road.elevated { 0x80 } else { 0 });
        w.extend((road.points.len() as u16).to_le_bytes());
        for p in &road.points {
            w.extend(q.encode(0, p[0]).to_le_bytes());
            w.extend(q.encode(1, p[1]).to_le_bytes());
            w.extend(((p[2] * 10.0).round().clamp(-32768.0, 32767.0) as i16).to_le_bytes());
        }
    }
    w.extend((tile.buildings.len() as u32).to_le_bytes());
    for b in &tile.buildings {
        w.extend(((b.z * 10.0).round().clamp(-32768.0, 32767.0) as i16).to_le_bytes());
        w.extend(((b.height * 10.0).round().clamp(1.0, 65535.0) as u16).to_le_bytes());
        w.push(b.kind as u8);
        let name = &b.name.as_bytes()[..b.name.len().min(255)];
        w.push(name.len() as u8);
        w.extend(name);
        w.extend((b.footprint.len() as u16).to_le_bytes());
        for p in &b.footprint {
            w.extend(q.encode(0, p[0]).to_le_bytes());
            w.extend(q.encode(1, p[1]).to_le_bytes());
        }
    }
    w
}

impl Tile {
    /// Bilinear height at game-metre (x, y) inside the tile (clamped to its border).
    pub fn height_at(&self, x: f64, y: f64) -> f32 {
        let [ox, oy] = self.key.origin();
        let step = self.key.size() / GRID as f64;
        let hi = HEIGHTS as f64 - 1.001;
        // Heights include a one-sample border: index 1 is the tile's west/south edge.
        let fx = ((x - ox) / step + 1.0).clamp(0.0, hi);
        let fy = ((y - oy) / step + 1.0).clamp(0.0, hi);
        bilinear(fx, fy, |i, j| self.heights[j * HEIGHTS + i])
    }

    /// A signed distance (metres, positive inside) at (x, y) for field `k`.
    pub fn field_at(&self, k: usize, x: f64, y: f64) -> f32 {
        let [ox, oy] = self.key.origin();
        let size = self.key.size();
        let hi = FIELD as f64 - 1.001;
        let fx = ((x - ox) / size * (FIELD - 1) as f64).clamp(0.0, hi);
        let fy = ((y - oy) / size * (FIELD - 1) as f64).clamp(0.0, hi);
        let v = bilinear(fx, fy, |i, j| {
            f32::from(self.fields[(j * FIELD + i) * FIELDS + k])
        });
        v / 127.0 * field_range(self.key.level) as f32
    }

    /// The field sample `k` at grid vertex (i, j), in metres.
    pub fn field_sample(&self, k: usize, i: usize, j: usize) -> f32 {
        f32::from(self.fields[(j * FIELD + i) * FIELDS + k]) / 127.0
            * field_range(self.key.level) as f32
    }

    /// The tallest roof above sea, for bounding boxes.
    pub fn top(&self) -> f32 {
        self.buildings
            .iter()
            .map(|b| b.z + b.height)
            .fold(self.max_height, f32::max)
    }
}

fn bilinear(fx: f64, fy: f64, at: impl Fn(usize, usize) -> f32) -> f32 {
    let (ix, iy) = (fx.floor() as usize, fy.floor() as usize);
    let (tx, ty) = ((fx - ix as f64) as f32, (fy - iy as f64) as f32);
    let bottom = at(ix, iy) * (1.0 - tx) + at(ix + 1, iy) * tx;
    let top = at(ix, iy + 1) * (1.0 - tx) + at(ix + 1, iy + 1) * tx;
    bottom * (1.0 - ty) + top * ty
}

/// A named region from the manifest (for labels).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Region {
    pub name: String,
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub importance: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct HeightRange {
    pub min: f64,
    pub max: f64,
}

/// The world manifest (`{base}/world.json`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Manifest {
    pub version: String,
    #[serde(rename = "maxLevel")]
    pub max_level: u8,
    /// Tile names (`level/col_row`) that exist, per level.
    pub tiles: Vec<Vec<String>>,
    #[serde(default)]
    pub regions: Vec<Region>,
    pub heights: HeightRange,
}

impl Manifest {
    pub fn parse(json: &str) -> Result<Manifest, String> {
        serde_json::from_str(json).map_err(|e| format!("world manifest: {e}"))
    }

    /// Every tile that exists.
    pub fn keys(&self) -> impl Iterator<Item = TileKey> + '_ {
        self.tiles
            .iter()
            .flatten()
            .filter_map(|name| TileKey::parse(name))
    }

    /// The level-0 tiles that exist.
    pub fn roots(&self) -> Vec<TileKey> {
        self.keys().filter(|k| k.level == 0).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Tile {
        let key = TileKey::new(3, 10, 12);
        let mut heights = vec![0f32; HEIGHTS * HEIGHTS];
        for j in 0..HEIGHTS {
            for i in 0..HEIGHTS {
                heights[j * HEIGHTS + i] = i as f32 * 0.5 + j as f32 * 0.25 - 2.0;
            }
        }
        let mut fields = vec![0i8; FIELD * FIELD * FIELDS];
        for j in 0..FIELD {
            for i in 0..FIELD {
                fields[(j * FIELD + i) * FIELDS] = i as i8 - 32;
            }
        }
        let [x, y] = key.origin().map(|v| v as f32);
        Tile {
            key,
            heights,
            min_height: -2.0,
            max_height: 23.5,
            fields,
            roads: vec![Road {
                cls: 1,
                elevated: true,
                points: vec![[x + 10.0, y + 20.0, 4.5], [x + 300.0, y + 40.0, 12.2]],
            }],
            buildings: vec![Building {
                z: 1.5,
                height: 87.0,
                kind: HeightKind::Measured,
                name: "Torre Ñandú".into(),
                footprint: vec![
                    [x + 200.0, y + 220.0],
                    [x + 224.0, y + 220.0],
                    [x + 224.0, y + 236.0],
                    [x + 210.0, y + 240.0],
                ],
            }],
        }
    }

    #[test]
    fn encode_and_decode_round_trip_within_quantisation() {
        let tile = sample();
        let back = decode_tile(&encode_tile(&tile)).unwrap();
        assert_eq!(back.key, tile.key);
        for i in (0..tile.heights.len()).step_by(37) {
            assert!((back.heights[i] - tile.heights[i]).abs() < 0.05);
        }
        assert_eq!(back.fields, tile.fields);
        assert_eq!(back.roads.len(), 1);
        assert!(back.roads[0].elevated);
        assert_eq!(back.roads[0].cls, 1);
        for (a, b) in back.roads[0]
            .points
            .iter()
            .flatten()
            .zip(tile.roads[0].points.iter().flatten())
        {
            assert!((a - b).abs() < 0.2, "{a} vs {b}");
        }
        let b = &back.buildings[0];
        assert_eq!(b.footprint.len(), 4);
        for (p, q) in b
            .footprint
            .iter()
            .flatten()
            .zip(tile.buildings[0].footprint.iter().flatten())
        {
            assert!((p - q).abs() < 0.05);
        }
        assert!((b.height - 87.0).abs() < 0.1);
        assert!(b.known());
        assert_eq!(b.kind, HeightKind::Measured);
        assert_eq!(b.name, "Torre Ñandú");
    }

    #[test]
    fn height_at_interpolates_with_the_one_sample_border() {
        let tile = sample();
        let [x, y] = tile.key.origin();
        let step = tile_size(3) / (HEIGHTS - 3) as f64;
        // The tile's south-west corner is sample (1, 1).
        assert!((tile.height_at(x, y) - (0.5 + 0.25 - 2.0)).abs() < 1e-5);
        assert!((tile.height_at(x + step / 2.0, y) - (0.75 + 0.25 - 2.0)).abs() < 1e-5);
    }

    #[test]
    fn field_at_returns_signed_metres() {
        let tile = sample();
        let [x, y] = tile.key.origin();
        assert!(
            (f64::from(tile.field_at(0, x, y)) - (-32.0 / 127.0) * field_range(3)).abs() < 1e-4
        );
        assert!(tile.field_at(0, x + tile_size(3) / 2.0, y).abs() < 1e-5);
    }

    #[test]
    fn tile_keys_name_and_parse() {
        let k = TileKey::new(2, 7, 9);
        assert_eq!(TileKey::parse(&k.name()), Some(k));
        assert_eq!(k.url("/3d"), "/3d/t/2/7_9.bin");
        assert_eq!(k.children()[0].level, 3);
    }

    /// Every real tile decodes (set ATLAS_WORLD to the built `data/world/3d`).
    #[test]
    fn real_tiles_decode() {
        let Ok(base) = std::env::var("ATLAS_WORLD") else {
            return;
        };
        let manifest =
            Manifest::parse(&std::fs::read_to_string(format!("{base}/world.json")).unwrap())
                .unwrap();
        let mut count = 0;
        for key in manifest.keys() {
            let raw = crate::inflate::gunzip(&std::fs::read(key.url(&base)).unwrap()).unwrap();
            let tile = decode_tile(&raw).unwrap_or_else(|e| panic!("{}: {e}", key.name()));
            assert_eq!(tile.key, key);
            count += 1;
        }
        assert!(count > 100, "{count} tiles");
    }
}
