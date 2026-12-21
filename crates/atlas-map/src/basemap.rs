//! The island the map draws: land (with holes), landcover, coast, roads and paths, already
//! triangulated at build time (`atlas-map-basemap`, see `build.rs` here) and stored in a compact
//! binary, `basemap.bin`. Positions are metres from `origin`, so `f32` stays exact on the GPU.
//!
//! Format (little endian), version 1:
//! `b"LMAP"`, `u32` version, `f64` origin x/y, `f32` quant (metres per unit), `f64` bounds
//! (min x, min y, max x, max y, game metres); the land mesh and the cover mesh (`u32` vertex
//! count, `i16` x/y pairs in quant units, `u32` index count, `u32` indices); the cover mesh's
//! index range per [`Cover`] (`u32` start, count); then the line pool (`u32` vertex count, `i16`
//! pairs) and, per [`LineClass`], `u32` polyline count and each polyline's `u32` length, the
//! polylines following each other in the pool in class order.

use crate::camera::Bounds;

const MAGIC: &[u8; 4] = b"LMAP";
const VERSION: u32 = 1;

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
}

impl LineClass {
    pub const ALL: [LineClass; 5] = [
        LineClass::Coast,
        LineClass::Major,
        LineClass::Minor,
        LineClass::Track,
        LineClass::Path,
    ];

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
    pub line_lengths: [Vec<u32>; 5],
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
        let mut r = Reader { bytes, at: 0 };
        if r.take(4)? != MAGIC {
            return Err(BasemapError("not a basemap (bad magic)".into()));
        }
        let version = r.u32()?;
        if version != VERSION {
            return Err(BasemapError(format!(
                "version {version}, expected {VERSION}"
            )));
        }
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
        let mut line_lengths: [Vec<u32>; 5] = Default::default();
        for lengths in &mut line_lengths {
            let n = r.u32()? as usize;
            *lengths = (0..n).map(|_| r.u32()).collect::<Result<_, _>>()?;
        }
        let map = Basemap {
            origin,
            quant,
            bounds,
            land,
            cover,
            cover_ranges,
            line_points,
            line_lengths,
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
            w.u32(lengths.len() as u32);
            lengths.iter().for_each(|&n| w.u32(n));
        }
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
        Ok(())
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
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
        let raw = self.take(
            n.checked_mul(4)
                .ok_or_else(|| BasemapError("too many points".into()))?,
        )?;
        let unit = |b: &[u8]| f32::from(i16::from_le_bytes([b[0], b[1]])) * quant;
        Ok(raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| [unit(&c[..2]), unit(&c[2..])])
            .collect())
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

    fn points(&mut self, points: &[[f32; 2]]) -> Result<(), BasemapError> {
        self.u32(points.len() as u32);
        for &[x, y] in points {
            let (x, y) = (self.unit(x)?, self.unit(y)?);
            self.out.extend_from_slice(&x.to_le_bytes());
            self.out.extend_from_slice(&y.to_le_bytes());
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
            line_lengths: [vec![2], vec![3], vec![], vec![], vec![]],
        }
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
    fn bad_bytes_are_refused() {
        let bytes = square().to_bytes().unwrap();
        assert!(Basemap::from_bytes(&bytes[..bytes.len() - 3]).is_err());
        assert!(Basemap::from_bytes(b"NOPE").is_err());
        let mut far = square();
        far.line_points[0] = [40_000.0, 0.0];
        assert!(far.to_bytes().is_err());
    }
}
