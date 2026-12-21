//! The island the map draws: land (with holes), landcover, coast, roads and paths, already
//! triangulated at build time (`atlas-map-basemap`, see `build.rs` here) and stored in a compact
//! binary, `basemap.bin`. Positions are metres from `origin`, so `f32` stays exact on the GPU.
//!
//! Format (little endian), version 2:
//! `b"LMAP"`, `u32` version, `f64` origin x/y, `f32` quant (metres per unit), `f64` bounds
//! (min x, min y, max x, max y, game metres); the land mesh and the cover mesh (`u32` vertex
//! count, `i16` x/y pairs in quant units, `u32` index count, `u32` indices); the cover mesh's
//! index range per [`Cover`] (`u32` start, count); then the line pool (`u32` vertex count, `i16`
//! pairs) and, per [`LineClass`], `u32` polyline count and each polyline's `u32` length, the
//! polylines following each other in the pool in class order.
//!
//! Version 2 stores every point pool as `i16` steps from the point before (wrapping), adds the
//! three bridge classes to the line pool and then, from the 3D world's
//! tiles: the recorded buildings ([`Buildings`]: `u32` building count, each ring's `u32`
//! length and `u16` height in decimetres, then the rings' points as a pool of `i16` pairs; the
//! roofs are ear-cut when the file is read) and the relief ([`Relief`]: `f32`
//! south-west corner x/y from the origin, `f32` metres per texel, `u32` width and height, then
//! one shade byte per texel, 128 for flat ground). Version 1 files still decode, without them.

use crate::camera::Bounds;

const MAGIC: &[u8; 4] = b"LMAP";
const VERSION: u32 = 2;

/// Landcover classes, in the order the cover mesh stores them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cover {
    Urban,
    Vegetation,
    Sand,
    Wetland,
}

impl Cover {
    pub const ALL: [Cover; 4] = [Cover::Urban, Cover::Vegetation, Cover::Sand, Cover::Wetland];

    /// The class a GeoJSON `kind` names.
    pub fn from_name(name: &str) -> Option<Cover> {
        Cover::ALL.into_iter().find(|c| c.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Cover::Urban => "urban",
            Cover::Vegetation => "vegetation",
            Cover::Sand => "sand",
            Cover::Wetland => "wetland",
        }
    }
}

/// Line classes, in the order the line pool stores them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineClass {
    /// The outline of the land.
    Coast,
    Major,
    Minor,
    Track,
    Path,
    /// The stretches of each road class that the world's road graph lifts off the ground
    /// (bridges and overpasses), drawn again above everything at ground level.
    MajorBridge,
    MinorBridge,
    TrackBridge,
}

/// How many line classes there are.
pub const LINE_CLASSES: usize = 8;

impl LineClass {
    pub const ALL: [LineClass; LINE_CLASSES] = [
        LineClass::Coast,
        LineClass::Major,
        LineClass::Minor,
        LineClass::Track,
        LineClass::Path,
        LineClass::MajorBridge,
        LineClass::MinorBridge,
        LineClass::TrackBridge,
    ];

    /// The classes version 1 files hold.
    const V1: usize = 5;

    /// The bridge class of a road class.
    pub fn bridge(self) -> Option<LineClass> {
        match self {
            LineClass::Major => Some(LineClass::MajorBridge),
            LineClass::Minor => Some(LineClass::MinorBridge),
            LineClass::Track => Some(LineClass::TrackBridge),
            _ => None,
        }
    }

    /// The class a road's GeoJSON `class` names (`major`, `minor`, `track`), or `path`.
    pub fn from_name(name: &str) -> Option<LineClass> {
        LineClass::ALL.into_iter().find(|c| c.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            LineClass::Coast => "coast",
            LineClass::Major => "major",
            LineClass::Minor => "minor",
            LineClass::Track => "track",
            LineClass::Path => "path",
            LineClass::MajorBridge => "major-bridge",
            LineClass::MinorBridge => "minor-bridge",
            LineClass::TrackBridge => "track-bridge",
        }
    }

    pub fn index(self) -> usize {
        LineClass::ALL.iter().position(|c| *c == self).unwrap_or(0)
    }
}

/// Triangles: positions in metres from the basemap's origin, and indices into them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

/// Recorded building footprints, for the street view: each a ring (counter-clockwise, metres
/// from the basemap's origin) and the height a source records, else one storey.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Buildings {
    /// Every ring's points, building after building.
    pub points: Vec<[f32; 2]>,
    /// Points per ring.
    pub lengths: Vec<u32>,
    /// Metres from base to roof, per building.
    pub heights: Vec<f32>,
    /// The roofs' triangles, indices into `points` (made from the rings; not stored).
    pub roofs: Vec<u32>,
}

impl Buildings {
    /// Ear-cuts every ring into `roofs`.
    pub fn cut_roofs(&mut self) {
        let mut roofs = Vec::with_capacity(self.points.len() * 3);
        let mut at = 0usize;
        for &n in &self.lengths {
            let ring = &self.points[at..at + n as usize];
            let flat: Vec<f64> = ring
                .iter()
                .flat_map(|p| [f64::from(p[0]), f64::from(p[1])])
                .collect();
            if let Ok(tris) = earcutr::earcut(&flat, &[], 2) {
                roofs.extend(tris.into_iter().map(|i| (at + i) as u32));
            }
            at += n as usize;
        }
        self.roofs = roofs;
    }
}

impl Buildings {
    pub fn len(&self) -> usize {
        self.lengths.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lengths.is_empty()
    }

    /// Each building's ring and height.
    pub fn iter(&self) -> impl Iterator<Item = (&[[f32; 2]], f32)> {
        let mut at = 0usize;
        self.lengths.iter().zip(&self.heights).map(move |(&n, &h)| {
            let ring = &self.points[at..at + n as usize];
            at += n as usize;
            (ring, h)
        })
    }
}

/// The terrain's hillshade over the island: one byte per texel, 128 for flat ground, brighter
/// where a slope faces the light (north-west), darker where it faces away.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Relief {
    /// South-west corner, metres from the basemap's origin.
    pub min: [f32; 2],
    /// Metres per texel.
    pub cell: f32,
    pub width: u32,
    pub height: u32,
    /// Row 0 is the southern edge.
    pub shade: Vec<u8>,
}

impl Relief {
    pub fn is_empty(&self) -> bool {
        self.shade.is_empty()
    }
}

/// A decoded basemap.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Basemap {
    /// Game metres that position (0, 0) stands for.
    pub origin: (f64, f64),
    /// Metres per stored unit.
    pub quant: f32,
    /// The mapped island, game metres (the camera's limits come from it).
    pub bounds: Bounds,
    pub land: Mesh,
    pub cover: Mesh,
    /// The cover mesh's index range for each [`Cover`], in `Cover::ALL` order.
    pub cover_ranges: [(u32, u32); 4],
    /// Every polyline's vertices, class after class.
    pub line_points: Vec<[f32; 2]>,
    /// Polyline lengths for each [`LineClass`], in `LineClass::ALL` order.
    pub line_lengths: [Vec<u32>; LINE_CLASSES],
    pub buildings: Buildings,
    pub relief: Relief,
}

/// Why bytes are not a basemap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasemapError(pub String);

impl std::fmt::Display for BasemapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "basemap: {}", self.0)
    }
}

impl std::error::Error for BasemapError {}

impl Basemap {
    /// The polylines of a class, each a run of points (metres from the origin).
    pub fn polylines(&self, class: LineClass) -> impl Iterator<Item = &[[f32; 2]]> {
        let start: u32 = self.line_lengths[..class.index()].iter().flatten().sum();
        let mut at = start as usize;
        self.line_lengths[class.index()].iter().map(move |&n| {
            let run = &self.line_points[at..at + n as usize];
            at += n as usize;
            run
        })
    }

    /// Decodes `basemap.bin`.
    pub fn from_bytes(bytes: &[u8]) -> Result<Basemap, BasemapError> {
        let mut r = Reader {
            bytes,
            at: 0,
            delta: false,
        };
        if r.take(4)? != MAGIC {
            return Err(BasemapError("not a basemap (bad magic)".into()));
        }
        let version = r.u32()?;
        if version != VERSION && version != 1 {
            return Err(BasemapError(format!(
                "version {version}, expected {VERSION}"
            )));
        }
        r.delta = version >= 2;
        let origin = (r.f64()?, r.f64()?);
        let quant = r.f32()?;
        let bounds = Bounds::new(r.f64()?, r.f64()?, r.f64()?, r.f64()?);
        let land = r.mesh(quant)?;
        let cover = r.mesh(quant)?;
        let mut cover_ranges = [(0, 0); 4];
        for range in &mut cover_ranges {
            *range = (r.u32()?, r.u32()?);
        }
        let line_points = r.points(quant)?;
        let mut line_lengths: [Vec<u32>; LINE_CLASSES] = Default::default();
        let classes = if version == 1 {
            LineClass::V1
        } else {
            LINE_CLASSES
        };
        for lengths in &mut line_lengths[..classes] {
            *lengths = r.u32s()?;
        }
        let (buildings, relief) = if version == 1 {
            Default::default()
        } else {
            (r.buildings(quant)?, r.relief()?)
        };
        let map = Basemap {
            origin,
            quant,
            bounds,
            land,
            cover,
            cover_ranges,
            line_points,
            line_lengths,
            buildings,
            relief,
        };
        map.check()?;
        Ok(map)
    }

    /// Encodes `basemap.bin`; fails when a position doesn't fit the format.
    pub fn to_bytes(&self) -> Result<Vec<u8>, BasemapError> {
        self.check()?;
        let mut w = Writer {
            out: Vec::new(),
            quant: self.quant,
        };
        w.out.extend_from_slice(MAGIC);
        w.u32(VERSION);
        for v in [self.origin.0, self.origin.1] {
            w.out.extend_from_slice(&v.to_le_bytes());
        }
        w.out.extend_from_slice(&self.quant.to_le_bytes());
        let b = self.bounds;
        for v in [b.min_x, b.min_y, b.max_x, b.max_y] {
            w.out.extend_from_slice(&v.to_le_bytes());
        }
        w.mesh(&self.land)?;
        w.mesh(&self.cover)?;
        for (start, count) in self.cover_ranges {
            w.u32(start);
            w.u32(count);
        }
        w.points(&self.line_points)?;
        for lengths in &self.line_lengths {
            w.u32s(lengths);
        }
        w.buildings(&self.buildings)?;
        w.relief(&self.relief);
        Ok(w.out)
    }

    /// Indices in range, cover ranges inside the cover mesh, polylines inside the pool.
    fn check(&self) -> Result<(), BasemapError> {
        for (name, mesh) in [("land", &self.land), ("cover", &self.cover)] {
            let n = mesh.positions.len() as u32;
            if mesh.indices.len() % 3 != 0 || mesh.indices.iter().any(|&i| i >= n) {
                return Err(BasemapError(format!("{name} mesh has a bad index")));
            }
        }
        if self
            .cover_ranges
            .iter()
            .any(|&(s, c)| (s + c) as usize > self.cover.indices.len())
        {
            return Err(BasemapError("cover range past the mesh".into()));
        }
        let total: u64 = self
            .line_lengths
            .iter()
            .flatten()
            .map(|&n| u64::from(n))
            .sum();
        if total != self.line_points.len() as u64 {
            return Err(BasemapError(
                "polylines don't add up to the line pool".into(),
            ));
        }
        let b = &self.buildings;
        let ring_points: u64 = b.lengths.iter().map(|&n| u64::from(n)).sum();
        if b.heights.len() != b.lengths.len()
            || ring_points != b.points.len() as u64
            || !b.roofs.len().is_multiple_of(3)
            || b.roofs.iter().any(|&i| i as usize >= b.points.len())
        {
            return Err(BasemapError("buildings don't add up".into()));
        }
        let r = &self.relief;
        if r.shade.len() as u64 != u64::from(r.width) * u64::from(r.height) {
            return Err(BasemapError("relief size".into()));
        }
        Ok(())
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    /// Version 2 stores points as steps from the one before.
    delta: bool,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], BasemapError> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&e| e <= self.bytes.len())
            .ok_or_else(|| BasemapError("truncated".into()))?;
        let s = &self.bytes[self.at..end];
        self.at = end;
        Ok(s)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], BasemapError> {
        Ok(self.take(N)?.try_into().expect("N bytes"))
    }

    fn u32(&mut self) -> Result<u32, BasemapError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn f32(&mut self) -> Result<f32, BasemapError> {
        Ok(f32::from_le_bytes(self.array()?))
    }

    fn f64(&mut self) -> Result<f64, BasemapError> {
        Ok(f64::from_le_bytes(self.array()?))
    }

    fn points(&mut self, quant: f32) -> Result<Vec<[f32; 2]>, BasemapError> {
        let n = self.u32()? as usize;
        let delta = self.delta;
        let raw = self.take(
            n.checked_mul(4)
                .ok_or_else(|| BasemapError("too many points".into()))?,
        )?;
        let unit = |b: &[u8]| i16::from_le_bytes([b[0], b[1]]);
        let mut at = [0i16; 2];
        Ok(raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| {
                let (x, y) = (unit(&c[..2]), unit(&c[2..]));
                at = if delta {
                    [at[0].wrapping_add(x), at[1].wrapping_add(y)]
                } else {
                    [x, y]
                };
                [f32::from(at[0]) * quant, f32::from(at[1]) * quant]
            })
            .collect())
    }

    fn u16(&mut self) -> Result<u16, BasemapError> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    fn u32s(&mut self) -> Result<Vec<u32>, BasemapError> {
        let n = self.u32()? as usize;
        let raw = self.take(
            n.checked_mul(4)
                .ok_or_else(|| BasemapError("too many values".into()))?,
        )?;
        Ok(raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&c| u32::from_le_bytes(c))
            .collect())
    }

    fn buildings(&mut self, quant: f32) -> Result<Buildings, BasemapError> {
        let n = self.u32()? as usize;
        let mut lengths = Vec::with_capacity(n.min(1 << 20));
        let mut heights = Vec::with_capacity(n.min(1 << 20));
        for _ in 0..n {
            lengths.push(self.u32()?);
            heights.push(f32::from(self.u16()?) / 10.0);
        }
        let points = self.points(quant)?;
        if lengths.iter().map(|&n| n as usize).sum::<usize>() != points.len() {
            return Err(BasemapError("buildings don't add up".into()));
        }
        let mut buildings = Buildings {
            points,
            lengths,
            heights,
            roofs: Vec::new(),
        };
        buildings.cut_roofs();
        Ok(buildings)
    }

    fn relief(&mut self) -> Result<Relief, BasemapError> {
        let min = [self.f32()?, self.f32()?];
        let cell = self.f32()?;
        let (width, height) = (self.u32()?, self.u32()?);
        let n = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| BasemapError("relief too big".into()))?;
        let shade = self.take(n)?.to_vec();
        Ok(Relief {
            min,
            cell,
            width,
            height,
            shade,
        })
    }

    fn mesh(&mut self, quant: f32) -> Result<Mesh, BasemapError> {
        let positions = self.points(quant)?;
        let n = self.u32()? as usize;
        let raw = self.take(
            n.checked_mul(4)
                .ok_or_else(|| BasemapError("too many indices".into()))?,
        )?;
        let indices = raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&c| u32::from_le_bytes(c))
            .collect();
        Ok(Mesh { positions, indices })
    }
}

struct Writer {
    out: Vec<u8>,
    quant: f32,
}

impl Writer {
    fn u32(&mut self, v: u32) {
        self.out.extend_from_slice(&v.to_le_bytes());
    }

    fn u32s(&mut self, values: &[u32]) {
        self.u32(values.len() as u32);
        values.iter().for_each(|&n| self.u32(n));
    }

    fn f32(&mut self, v: f32) {
        self.out.extend_from_slice(&v.to_le_bytes());
    }

    fn buildings(&mut self, b: &Buildings) -> Result<(), BasemapError> {
        self.u32(b.lengths.len() as u32);
        for (&n, &h) in b.lengths.iter().zip(&b.heights) {
            self.u32(n);
            let dm = (h * 10.0).round().clamp(1.0, f32::from(u16::MAX)) as u16;
            self.out.extend_from_slice(&dm.to_le_bytes());
        }
        self.points(&b.points)
    }

    fn relief(&mut self, r: &Relief) {
        self.f32(r.min[0]);
        self.f32(r.min[1]);
        self.f32(r.cell);
        self.u32(r.width);
        self.u32(r.height);
        self.out.extend_from_slice(&r.shade);
    }

    fn unit(&self, v: f32) -> Result<i16, BasemapError> {
        let q = (v / self.quant).round();
        if q < f32::from(i16::MIN) || q > f32::from(i16::MAX) {
            return Err(BasemapError(format!(
                "{v} m from the origin doesn't fit at {} m per unit",
                self.quant
            )));
        }
        Ok(q as i16)
    }

    /// Points as steps from the one before (wrapping), which compress far better than
    /// positions: neighbours in a ring or a road are a few metres apart.
    fn points(&mut self, points: &[[f32; 2]]) -> Result<(), BasemapError> {
        self.u32(points.len() as u32);
        let mut at = [0i16; 2];
        for &[x, y] in points {
            let (x, y) = (self.unit(x)?, self.unit(y)?);
            let step = [x.wrapping_sub(at[0]), y.wrapping_sub(at[1])];
            at = [x, y];
            self.out.extend_from_slice(&step[0].to_le_bytes());
            self.out.extend_from_slice(&step[1].to_le_bytes());
        }
        Ok(())
    }

    fn mesh(&mut self, mesh: &Mesh) -> Result<(), BasemapError> {
        self.points(&mesh.positions)?;
        self.u32(mesh.indices.len() as u32);
        mesh.indices.iter().for_each(|&i| self.u32(i));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn square() -> Basemap {
        Basemap {
            origin: (100.0, -50.0),
            quant: 0.5,
            bounds: Bounds::new(0.0, -150.0, 200.0, 50.0),
            land: Mesh {
                positions: vec![[-50.0, -50.0], [50.0, -50.0], [50.0, 50.0], [-50.0, 50.0]],
                indices: vec![0, 1, 2, 0, 2, 3],
            },
            cover: Mesh {
                positions: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]],
                indices: vec![0, 1, 2],
            },
            cover_ranges: [(0, 3), (3, 0), (3, 0), (3, 0)],
            line_points: vec![
                [-50.0, -50.0],
                [50.0, -50.0],
                [0.0, 0.0],
                [10.5, 3.0],
                [20.0, 0.0],
            ],
            line_lengths: [
                vec![2],
                vec![3],
                vec![],
                vec![],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            buildings: {
                let mut b = Buildings {
                    points: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 8.0], [0.0, 8.0]],
                    lengths: vec![4],
                    heights: vec![12.5],
                    roofs: Vec::new(),
                };
                b.cut_roofs();
                b
            },
            relief: Relief {
                min: [-60.0, -60.0],
                cell: 16.0,
                width: 3,
                height: 2,
                shade: vec![128, 140, 100, 128, 128, 255],
            },
        }
    }

    #[test]
    fn a_version_1_file_still_reads_without_buildings_or_relief() {
        let mut v1 = Vec::from(*MAGIC);
        v1.extend(1u32.to_le_bytes());
        for v in [5.0f64, 6.0] {
            v1.extend(v.to_le_bytes());
        }
        v1.extend(0.5f32.to_le_bytes());
        for v in [0.0f64, 0.0, 10.0, 10.0] {
            v1.extend(v.to_le_bytes());
        }
        // Two empty meshes, four cover ranges, one line of two absolute points.
        v1.extend([0u8; 16]);
        v1.extend([0u8; 32]);
        v1.extend(2u32.to_le_bytes());
        for q in [4i16, 2, 4, 6] {
            v1.extend(q.to_le_bytes());
        }
        v1.extend(1u32.to_le_bytes());
        v1.extend(2u32.to_le_bytes());
        v1.extend([0u8; 16]);
        let map = Basemap::from_bytes(&v1).unwrap();
        assert_eq!(map.line_points, vec![[2.0, 1.0], [2.0, 3.0]]);
        assert!(map.buildings.is_empty() && map.relief.is_empty());
        assert!(map.line_lengths[LineClass::MajorBridge.index()].is_empty());
    }

    #[test]
    fn a_basemap_survives_the_round_trip() {
        let map = square();
        assert_eq!(Basemap::from_bytes(&map.to_bytes().unwrap()).unwrap(), map);
    }

    #[test]
    fn polylines_come_back_by_class() {
        let map = square();
        let major: Vec<_> = map.polylines(LineClass::Major).collect();
        assert_eq!(major, vec![&[[0.0, 0.0], [10.5, 3.0], [20.0, 0.0]][..]]);
        assert_eq!(map.polylines(LineClass::Coast).count(), 1);
        assert_eq!(map.polylines(LineClass::Path).count(), 0);
    }

    #[test]
    fn buildings_come_back_with_their_heights() {
        let map = square();
        let all: Vec<_> = map.buildings.iter().collect();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].0.len(), 4);
        assert_eq!(all[0].1, 12.5);
        assert_eq!(map.buildings.roofs.len(), 6, "two roof triangles");
    }

    #[test]
    fn bad_bytes_are_refused() {
        let bytes = square().to_bytes().unwrap();
        assert!(Basemap::from_bytes(&bytes[..bytes.len() - 3]).is_err());
        assert!(Basemap::from_bytes(b"NOPE").is_err());
        let mut far = square();
        far.line_points[0] = [40_000.0, 0.0];
        assert!(far.to_bytes().is_err());
    }
}
