//! Trees and palms inside the recorded vegetation cover: where they stand (per terrain tile, on
//! the CPU) and the low-poly shapes the GPU instances.
//!
//! Nothing here invents cover: a tree stands only where the tile's vegetation distance field is
//! inside the cover, never on a recorded road or inside a recorded footprint. Placement is a
//! jittered grid in world metres hashed from position, so the same trees stand in the same places
//! every frame and in every tile that covers them. Density and size follow the field (thin at the
//! cover's edge, taller deep inside) and the cover class: sparse palms and shade trees in town,
//! scattered palms and low sea grape on the coast, broadleaf wood with clearings inland, and
//! cypress domes in and beside the marsh. Each tree is turned, scaled and stretched by its own
//! stable numbers.

use bytemuck::{Pod, Zeroable};

use crate::format::{Tile, TileKey};
use crate::mesh::HALF_WIDTH;
use crate::scene::to_scene_f32;

/// Field indices (see `format::FIELDS`).
const LAND: usize = 0;
const SAND: usize = 1;
const VEGETATION: usize = 2;
const URBAN: usize = 3;
const WETLAND: usize = 4;

/// Tiles nearer the eye than this (metres) draw full trees; farther ones crowns only.
pub const NEAR: f64 = 700.0;
/// Metres between candidate trees.
pub const SPACING: f64 = 7.0;
/// The share of the near trees a level-2 (far) tile keeps.
const FAR_SHARE: f32 = 0.2;
/// Occupancy cells, metres.
const CELL: f64 = 3.0;

/// Tree kinds, in the order a tile's instances are sorted.
pub const PALM: usize = 0;
pub const BROADLEAF: usize = 1;
/// Bald cypress, in the wetland's domes.
pub const CYPRESS: usize = 2;
pub const KINDS: usize = 3;

/// One tree: where its trunk meets the ground (scene metres), and its look.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct TreeInstance {
    pub position: [f32; 3],
    /// Scale, vertical stretch, a stable number in [0, 1) (it also turns the tree), and the kind
    /// ([`PALM`], [`BROADLEAF`] or [`CYPRESS`]).
    pub size: [f32; 4],
}

/// A vertex of a tree's shape, in metres for a reference tree.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct TreeVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// 0 trunk, 1 leaves; then how far up the crown (0 inside and below, 1 the top).
    pub part: [f32; 2],
}

/// A tile's trees, sorted by kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Forest {
    pub instances: Vec<TreeInstance>,
    /// Where each kind's instances end.
    pub ends: [usize; KINDS],
}

impl Forest {
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }
}

fn hash(x: i64, y: i64, salt: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ salt.wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Cells of a tile taken by roads and buildings. Only cells some candidate tree stands in are
/// asked about, so a feature far from every candidate is skipped (a summed-area table of those
/// cells answers in constant time); downtown tiles hold thousands of footprints and few trees.
struct Occupancy {
    origin: [f64; 2],
    n: usize,
    cells: Vec<bool>,
    /// Blocks of [`BLOCK`]² cells across.
    blocks: usize,
    /// Summed-area table of the blocks holding a cell asked about, (blocks + 1)².
    asked: Vec<u32>,
}

/// Cells per side of an [`Occupancy`] block.
const BLOCK: usize = 8;

impl Occupancy {
    fn new(key: TileKey, points: impl Iterator<Item = (f64, f64)>) -> Occupancy {
        let n = (key.size() / CELL).ceil() as usize;
        let blocks = n.div_ceil(BLOCK);
        let w = blocks + 1;
        let mut o = Occupancy {
            origin: key.origin(),
            n,
            cells: vec![false; n * n],
            blocks,
            asked: vec![0; w * w],
        };
        for (x, y) in points {
            if let Some(c) = o.cell(x, y) {
                let (i, j) = (c % n / BLOCK, c / n / BLOCK);
                o.asked[(j + 1) * w + i + 1] = 1;
            }
        }
        for j in 1..w {
            for i in 1..w {
                o.asked[j * w + i] += o.asked[(j - 1) * w + i] + o.asked[j * w + i - 1]
                    - o.asked[(j - 1) * w + i - 1];
            }
        }
        o
    }

    /// Whether a block holding an asked-about cell meets columns i0..=i1, rows j0..=j1.
    fn asked_in(&self, i0: usize, j0: usize, i1: usize, j1: usize) -> bool {
        let w = self.blocks + 1;
        let (i0, j0, i1, j1) = (i0 / BLOCK, j0 / BLOCK, i1 / BLOCK, j1 / BLOCK);
        let at = |i: usize, j: usize| self.asked[j * w + i];
        at(i1 + 1, j1 + 1) + at(i0, j0) > at(i0, j1 + 1) + at(i1 + 1, j0)
    }

    fn cell(&self, x: f64, y: f64) -> Option<usize> {
        let i = ((x - self.origin[0]) / CELL).floor();
        let j = ((y - self.origin[1]) / CELL).floor();
        let n = self.n as f64;
        (i >= 0.0 && j >= 0.0 && i < n && j < n).then(|| j as usize * self.n + i as usize)
    }

    fn taken(&self, x: f64, y: f64) -> bool {
        self.cell(x, y).is_some_and(|c| self.cells[c])
    }

    /// Marks every cell that comes within `reach` metres of segment a–b, in pieces about as long
    /// as the band is wide: the cells near a piece are those within its box, and the boxes of a
    /// long diagonal road in one piece cover far more cells than the road comes near.
    fn segment(&mut self, a: [f64; 2], b: [f64; 2], reach: f64) {
        let r = reach + CELL * 0.71;
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        let pieces = (length / (2.0 * r).max(CELL * 4.0)).ceil().max(1.0);
        let at = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        for k in 0..pieces as usize {
            let (from, to) = (k as f64 / pieces, (k + 1) as f64 / pieces);
            self.piece(at(from), at(to), r);
        }
    }

    /// Marks every cell whose centre is within `r` of segment a–b (reach plus half a cell's
    /// diagonal, so a cell counts when any of it comes within reach).
    fn piece(&mut self, a: [f64; 2], b: [f64; 2], r: f64) {
        let cell = |v: f64, o: f64| ((v - o) / CELL).floor();
        let n = self.n as f64;
        let i0 = cell(a[0].min(b[0]) - r, self.origin[0]).max(0.0);
        let j0 = cell(a[1].min(b[1]) - r, self.origin[1]).max(0.0);
        let i1 = cell(a[0].max(b[0]) + r, self.origin[0]).min(n - 1.0);
        let j1 = cell(a[1].max(b[1]) + r, self.origin[1]).min(n - 1.0);
        if i0 > i1 || j0 > j1 || !self.asked_in(i0 as usize, j0 as usize, i1 as usize, j1 as usize)
        {
            return;
        }
        let d = [b[0] - a[0], b[1] - a[1]];
        let len2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
        for j in j0 as usize..=j1 as usize {
            let cy = self.origin[1] + (j as f64 + 0.5) * CELL;
            for i in i0 as usize..=i1 as usize {
                let cx = self.origin[0] + (i as f64 + 0.5) * CELL;
                let t = (((cx - a[0]) * d[0] + (cy - a[1]) * d[1]) / len2).clamp(0.0, 1.0);
                let (ex, ey) = (cx - a[0] - d[0] * t, cy - a[1] - d[1] * t);
                if ex * ex + ey * ey <= r * r {
                    self.cells[j * self.n + i] = true;
                }
            }
        }
    }

    fn footprint(&mut self, ring: &[[f32; 2]]) {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in ring {
            for k in 0..2 {
                lo[k] = lo[k].min(f64::from(p[k]));
                hi[k] = hi[k].max(f64::from(p[k]));
            }
        }
        let size = self.n as f64 * CELL;
        if hi[0] < self.origin[0]
            || hi[1] < self.origin[1]
            || lo[0] > self.origin[0] + size
            || lo[1] > self.origin[1] + size
        {
            return;
        }
        // Nothing asked about within reach of the outline (see `segment`): nothing to mark.
        let reach = 1.0 + CELL * 0.71;
        let cell = |v: f64, o: f64| ((v - o) / CELL).floor().clamp(0.0, size / CELL - 1.0) as usize;
        if !self.asked_in(
            cell(lo[0] - reach, self.origin[0]),
            cell(lo[1] - reach, self.origin[1]),
            cell(hi[0] + reach, self.origin[0]),
            cell(hi[1] + reach, self.origin[1]),
        ) {
            return;
        }
        // Cells whose centre is inside, then the outline itself so thin walls count too.
        let i0 = (((lo[0] - self.origin[0]) / CELL).floor().max(0.0)) as usize;
        let j0 = (((lo[1] - self.origin[1]) / CELL).floor().max(0.0)) as usize;
        let i1 = (((hi[0] - self.origin[0]) / CELL).ceil() as usize).min(self.n);
        let j1 = (((hi[1] - self.origin[1]) / CELL).ceil() as usize).min(self.n);
        // A scanline per row of cell centres: the same even-odd test as
        // `mesh::inside_footprint`, but one pass over the ring per row instead of per cell
        // (footprints with thousands of vertices over a whole tile took hundreds of ms).
        let mut crossings: Vec<f32> = Vec::new();
        for j in j0..j1 {
            let cy = (self.origin[1] + (j as f64 + 0.5) * CELL) as f32;
            crate::mesh::crossings(ring, cy, &mut crossings);
            if crossings.is_empty() {
                continue;
            }
            // Inside where an odd number of crossings lie strictly right of the centre.
            let mut left = 0;
            for i in i0..i1 {
                let cx = (self.origin[0] + (i as f64 + 0.5) * CELL) as f32;
                while left < crossings.len() && crossings[left] <= cx {
                    left += 1;
                }
                if (crossings.len() - left) % 2 == 1 {
                    self.cells[j * self.n + i] = true;
                }
            }
        }
        for k in 0..ring.len() {
            let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
            self.segment(
                [f64::from(a[0]), f64::from(a[1])],
                [f64::from(b[0]), f64::from(b[1])],
                1.0,
            );
        }
    }

    /// Roads (with a margin for the crown) and footprints from `sources`.
    fn mark(&mut self, sources: &[&Tile]) {
        for t in sources {
            for r in &t.roads {
                let half = f64::from(HALF_WIDTH.get(usize::from(r.cls)).copied().unwrap_or(3.0));
                for w in r.points.windows(2) {
                    self.segment(
                        [f64::from(w[0][0]), f64::from(w[0][1])],
                        [f64::from(w[1][0]), f64::from(w[1][1])],
                        half + 1.5,
                    );
                }
            }
            for b in &t.buildings {
                if b.footprint.len() >= 3 {
                    self.footprint(&b.footprint);
                }
            }
        }
    }
}

/// Smooth value noise in [0, 1] on a lattice of `cell` metres: patches of denser and thinner
/// wood with soft edges (a hash per cell alone gives square blocks).
fn patches(x: f64, y: f64, cell: f64, salt: u64) -> f32 {
    let (gx, gy) = (x / cell, y / cell);
    let (i, j) = (gx.floor(), gy.floor());
    let (fx, fy) = ((gx - i) as f32, (gy - j) as f32);
    let (i, j) = (i as i64, j as i64);
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let a = hash(i, j, salt);
    let b = hash(i + 1, j, salt);
    let c = hash(i, j + 1, salt);
    let d = hash(i + 1, j + 1, salt);
    let top = a + (b - a) * ux;
    let bottom = c + (d - c) * ux;
    top + (bottom - top) * uy
}

/// What kind of cover a point is in, which sets how thick the trees stand and which grow there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cover {
    /// Streets and yards: sparse, evenly spaced palms and shade trees.
    Town,
    /// In and beside the Everglades: cypress domes and strands, open between.
    Wetland,
    /// Dunes and the coastal strip: scattered palms and low sea grape.
    Coast,
    /// Hammocks and pine flatwoods inland: broadleaf wood with clearings.
    Wood,
}

impl Cover {
    fn at(urban: f32, wet: f32, sand: f32, land: f32) -> Cover {
        if urban > 0.0 {
            Cover::Town
        } else if wet > -40.0 {
            // In the marsh or on its edge (cypress strands border the sawgrass).
            Cover::Wetland
        } else if sand > -8.0 || land < 40.0 {
            Cover::Coast
        } else {
            Cover::Wood
        }
    }

    /// The share of candidate spots with a tree at `(x, y)`, deep in the cover.
    fn density(self, x: f64, y: f64) -> f32 {
        let broad = patches(x, y, 90.0, 11);
        let fine = patches(x, y, 26.0, 12);
        match self {
            Cover::Town => 0.32,
            // Domes: dense where the patch noise peaks, open sawgrass between.
            Cover::Wetland => 0.85 * smoothstep(0.52, 0.72, broad * 0.75 + fine * 0.25),
            Cover::Coast => 0.3 * (0.4 + 0.6 * fine),
            // Clearings where the broad noise is low, thick wood where it is high.
            Cover::Wood => smoothstep(0.22, 0.6, broad) * (0.55 + 0.45 * fine),
        }
    }

    /// The kind of tree for a stable number `r` in [0, 1).
    fn species(self, r: f32) -> usize {
        let (palm, broadleaf) = match self {
            Cover::Town => (0.65, 0.35),
            Cover::Wetland => (0.12, 0.1),
            Cover::Coast => (0.7, 0.3),
            Cover::Wood => (0.15, 0.8),
        };
        if r < palm {
            PALM
        } else if r < palm + broadleaf {
            BROADLEAF
        } else {
            CYPRESS
        }
    }
}

/// Scale and vertical stretch of a tree of `kind`, from stable numbers `a`, `b` and how deep in
/// the cover it stands (`deep`, 0 at the edge … 1).
fn proportions(kind: usize, cover: Cover, a: f32, b: f32, deep: f32) -> (f32, f32) {
    match kind {
        PALM => (0.62 + 0.7 * a, 0.8 + 0.4 * b),
        BROADLEAF if cover == Cover::Coast => (0.35 + 0.3 * a, 0.6 + 0.3 * b),
        BROADLEAF => (0.55 + 0.45 * deep + 0.45 * a, 0.75 + 0.5 * b),
        _ => (0.75 + 0.3 * deep + 0.4 * a, 0.85 + 0.45 * b),
    }
}

/// The trees of terrain tile `tile`, kept clear of the roads and footprints of `tile` and of
/// `others` (its loaded ancestors, which own the larger features over it). Level 3 tiles get
/// every tree; level 2 a stable subset of the same trees; coarser tiles none.
pub fn place(tile: &Tile, others: &[&Tile]) -> Forest {
    let key = tile.key;
    if key.level < 2 {
        return Forest::default();
    }
    let share = if key.level >= 3 { 1.0 } else { FAR_SHARE };
    let [ox, oy] = key.origin();
    let size = key.size();
    let (i0, j0) = ((ox / SPACING).ceil() as i64, (oy / SPACING).ceil() as i64);
    let (i1, j1) = (
        ((ox + size) / SPACING).ceil() as i64,
        ((oy + size) / SPACING).ceil() as i64,
    );
    // Every spot that would hold a tree were it clear of roads and footprints, then the ones
    // that are.
    let mut candidates = Vec::new();
    for gj in j0..j1 {
        for gi in i0..i1 {
            if hash(gi, gj, 1) > share {
                continue;
            }
            let x = (gi as f64 + 0.1 + 0.8 * f64::from(hash(gi, gj, 2))) * SPACING;
            let y = (gj as f64 + 0.1 + 0.8 * f64::from(hash(gi, gj, 3))) * SPACING;
            if x < ox || y < oy || x >= ox + size || y >= oy + size {
                continue;
            }
            let veg = tile.field_at(VEGETATION, x, y);
            if veg <= 0.0 {
                continue;
            }
            let land = tile.field_at(LAND, x, y);
            if land < 3.0 {
                continue;
            }
            let cover = Cover::at(
                tile.field_at(URBAN, x, y),
                tile.field_at(WETLAND, x, y),
                tile.field_at(SAND, x, y),
                land,
            );
            // Thin at the cover's edge.
            let density = smoothstep(0.0, 14.0, veg) * cover.density(x, y);
            if hash(gi, gj, 4) <= density {
                candidates.push((gi, gj, x, y, veg, cover));
            }
        }
    }
    if candidates.is_empty() {
        return Forest::default();
    }
    let mut occupied = Occupancy::new(key, candidates.iter().map(|c| (c.2, c.3)));
    let mut sources = vec![tile];
    sources.extend_from_slice(others);
    occupied.mark(&sources);
    let mut kinds: [Vec<TreeInstance>; KINDS] = Default::default();
    for (gi, gj, x, y, veg, cover) in candidates {
        if occupied.taken(x, y) {
            continue;
        }
        {
            let kind = cover.species(hash(gi, gj, 5));
            let seed = hash(gi, gj, 6);
            let deep = smoothstep(0.0, 40.0, veg);
            let (scale, stretch) = proportions(kind, cover, seed, hash(gi, gj, 8), deep);
            let scale = if key.level >= 3 { scale } else { scale * 1.25 };
            let ground = tile.height_at(x, y) - 0.2;
            kinds[kind].push(TreeInstance {
                position: to_scene_f32(x as f32, y as f32, ground),
                size: [scale, stretch, seed, kind as f32],
            });
        }
    }
    let mut forest = Forest::default();
    for (k, list) in kinds.into_iter().enumerate() {
        forest.instances.extend(list);
        forest.ends[k] = forest.instances.len();
    }
    forest
}

/// Index ranges of the shapes in [`shapes`]'s buffers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shapes {
    /// (first index, count) of each kind near, then each kind far: `lod * KINDS + kind`.
    pub ranges: [(u32, u32); 2 * KINDS],
}

struct Builder {
    vertices: Vec<TreeVertex>,
    indices: Vec<u32>,
}

impl Builder {
    fn vertex(&mut self, p: [f32; 3], n: [f32; 3], part: [f32; 2]) -> u32 {
        self.vertices.push(TreeVertex {
            position: p,
            normal: normalize(n),
            part,
        });
        (self.vertices.len() - 1) as u32
    }

    /// A tapering trunk of `sides` along `spine` (points and radii).
    fn trunk(&mut self, spine: &[([f32; 3], f32)], sides: usize) {
        let base = self.vertices.len() as u32;
        for &(c, r) in spine {
            for s in 0..sides {
                let a = s as f32 / sides as f32 * std::f32::consts::TAU;
                let (x, z) = (a.cos(), a.sin());
                self.vertex([c[0] + x * r, c[1], c[2] + z * r], [x, 0.0, z], [0.0, 0.0]);
            }
        }
        let k = sides as u32;
        for ring in 0..spine.len() as u32 - 1 {
            for s in 0..k {
                let a = base + ring * k + s;
                let b = base + ring * k + (s + 1) % k;
                self.indices.extend([a, b, a + k, b, b + k, a + k]);
            }
        }
    }

    /// An icosahedron at `c`, radii `r` (x, y, z), normals radial; `crown` maps height to 0 … 1.
    fn blob(&mut self, c: [f32; 3], r: [f32; 3], crown: (f32, f32)) {
        let t = (1.0 + 5f32.sqrt()) / 2.0;
        let pts = [
            [-1.0, t, 0.0],
            [1.0, t, 0.0],
            [-1.0, -t, 0.0],
            [1.0, -t, 0.0],
            [0.0, -1.0, t],
            [0.0, 1.0, t],
            [0.0, -1.0, -t],
            [0.0, 1.0, -t],
            [t, 0.0, -1.0],
            [t, 0.0, 1.0],
            [-t, 0.0, -1.0],
            [-t, 0.0, 1.0],
        ];
        let faces: [[u32; 3]; 20] = [
            [0, 11, 5],
            [0, 5, 1],
            [0, 1, 7],
            [0, 7, 10],
            [0, 10, 11],
            [1, 5, 9],
            [5, 11, 4],
            [11, 10, 2],
            [10, 7, 6],
            [7, 1, 8],
            [3, 9, 4],
            [3, 4, 2],
            [3, 2, 6],
            [3, 6, 8],
            [3, 8, 9],
            [4, 9, 5],
            [2, 4, 11],
            [6, 2, 10],
            [8, 6, 7],
            [9, 8, 1],
        ];
        self.ellipsoid(c, r, crown, &pts, &faces);
    }

    fn octahedron(&mut self, c: [f32; 3], r: [f32; 3], crown: (f32, f32)) {
        let pts = [
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
        ];
        let faces: [[u32; 3]; 8] = [
            [0, 2, 4],
            [4, 2, 1],
            [1, 2, 5],
            [5, 2, 0],
            [4, 3, 0],
            [1, 3, 4],
            [5, 3, 1],
            [0, 3, 5],
        ];
        self.ellipsoid(c, r, crown, &pts, &faces);
    }

    fn ellipsoid(
        &mut self,
        c: [f32; 3],
        r: [f32; 3],
        crown: (f32, f32),
        pts: &[[f32; 3]],
        faces: &[[u32; 3]],
    ) {
        let base = self.vertices.len() as u32;
        for p in pts {
            let u = normalize(*p);
            let at = [c[0] + u[0] * r[0], c[1] + u[1] * r[1], c[2] + u[2] * r[2]];
            let n = [u[0] / r[0], u[1] / r[1], u[2] / r[2]];
            let up = ((at[1] - crown.0) / (crown.1 - crown.0)).clamp(0.0, 1.0);
            self.vertex(at, n, [1.0, up]);
        }
        for f in faces {
            self.indices.extend(f.map(|i| base + i));
        }
    }

    /// A palm frond from `top` toward azimuth `a`: a drooping, tapering strip.
    fn frond(&mut self, top: [f32; 3], a: f32, length: f32, lift: f32) {
        let (dx, dz) = (a.cos(), a.sin());
        let side = [-dz, 0.0, dx];
        let base = self.vertices.len() as u32;
        let segments = 3;
        for k in 0..=segments {
            let s = k as f32 / segments as f32;
            let reach = s * length;
            let y = length * (lift * s - 0.7 * s * s);
            let c = [top[0] + dx * reach, top[1] + y, top[2] + dz * reach];
            let w = 0.75 * (std::f32::consts::PI * (0.15 + 0.85 * s)).sin().max(0.08);
            // Slope of the frond for its normal.
            let dy = length * (lift - 1.4 * s) / length;
            let along = normalize([dx, dy, dz]);
            let n = cross(along, side);
            let n = if n[1] < 0.0 { [-n[0], -n[1], -n[2]] } else { n };
            let up = 1.0 - 0.6 * s;
            self.vertex(
                [c[0] + side[0] * w, c[1] - 0.12 * w, c[2] + side[2] * w],
                n,
                [1.0, up],
            );
            self.vertex(
                [c[0] - side[0] * w, c[1] - 0.12 * w, c[2] - side[2] * w],
                n,
                [1.0, up],
            );
        }
        for k in 0..segments as u32 {
            let a = base + k * 2;
            self.indices.extend([a, a + 1, a + 2, a + 1, a + 3, a + 2]);
        }
    }
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
    [v[0] / l, v[1] / l, v[2] / l]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The tree shapes, in metres for a reference tree (a 12 m palm, a 10 m broadleaf, a 14 m
/// cypress), near shapes first, then far ones, each in [`PALM`], [`BROADLEAF`], [`CYPRESS`] order.
pub fn shapes() -> (Vec<TreeVertex>, Vec<u32>, Shapes) {
    let mut b = Builder {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    let mut ranges = [(0, 0); 2 * KINDS];
    let start = |b: &Builder| b.indices.len() as u32;
    // Palm: a slightly curved trunk, fronds drooping all round.
    let s = start(&b);
    let spine: Vec<([f32; 3], f32)> = (0..=3)
        .map(|k| {
            let t = k as f32 / 3.0;
            ([0.7 * t * t, 11.0 * t, 0.0], 0.24 - 0.08 * t)
        })
        .collect();
    b.trunk(&spine, 5);
    let top = [0.7, 11.0, 0.0];
    for k in 0..8 {
        let a = k as f32 / 8.0 * std::f32::consts::TAU + 0.3 * (k % 2) as f32;
        let lift = if k % 2 == 0 { 0.55 } else { 0.25 };
        b.frond(top, a, 4.3, lift);
    }
    b.blob([0.7, 11.0, 0.0], [0.55, 0.6, 0.55], (10.0, 11.6));
    ranges[PALM] = (s, start(&b) - s);
    // Broadleaf: a short trunk and a lumpy crown of three blobs.
    let s = start(&b);
    b.trunk(&[([0.0, 0.0, 0.0], 0.3), ([0.1, 4.8, 0.0], 0.2)], 5);
    b.blob([0.0, 6.4, 0.0], [3.4, 2.7, 3.4], (3.7, 10.0));
    b.blob([1.4, 7.6, -0.9], [2.3, 2.0, 2.3], (3.7, 10.0));
    b.blob([-1.2, 7.3, 1.1], [2.1, 1.9, 2.1], (3.7, 10.0));
    ranges[BROADLEAF] = (s, start(&b) - s);
    // Cypress: a straight, flared trunk and a narrow crown in tiers, flat-topped with age.
    let s = start(&b);
    b.trunk(
        &[
            ([0.0, 0.0, 0.0], 0.55),
            ([0.0, 1.2, 0.0], 0.3),
            ([0.0, 9.0, 0.0], 0.18),
        ],
        5,
    );
    b.blob([0.0, 6.6, 0.0], [2.1, 3.2, 2.1], (3.6, 14.0));
    b.blob([0.3, 9.6, 0.2], [1.8, 2.8, 1.8], (3.6, 14.0));
    b.blob([-0.2, 12.2, -0.1], [2.0, 1.6, 2.0], (3.6, 14.0));
    ranges[CYPRESS] = (s, start(&b) - s);
    // Far: crowns only.
    let s = start(&b);
    b.octahedron([0.7, 10.8, 0.0], [4.0, 1.2, 4.0], (9.6, 12.0));
    b.trunk(&[([0.0, 0.0, 0.0], 0.25), ([0.7, 10.0, 0.0], 0.2)], 3);
    ranges[KINDS + PALM] = (s, start(&b) - s);
    let s = start(&b);
    b.octahedron([0.0, 6.8, 0.0], [3.6, 3.0, 3.6], (3.8, 9.8));
    ranges[KINDS + BROADLEAF] = (s, start(&b) - s);
    let s = start(&b);
    b.octahedron([0.0, 9.0, 0.0], [1.9, 5.0, 1.9], (4.0, 14.0));
    ranges[KINDS + CYPRESS] = (s, start(&b) - s);
    (b.vertices, b.indices, Shapes { ranges })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{Building, FIELD, FIELDS, HEIGHTS, HeightKind, Road};

    /// A level-3 tile: land everywhere, vegetation in the west half only.
    fn tile() -> Tile {
        let mut fields = vec![0i8; FIELD * FIELD * FIELDS];
        for j in 0..FIELD {
            for i in 0..FIELD {
                let cell = &mut fields[(j * FIELD + i) * FIELDS..][..FIELDS];
                let veg = if i < FIELD / 2 - 2 { 120 } else { -120 };
                cell.copy_from_slice(&[120, -120, veg, -120, -120]);
            }
        }
        Tile {
            key: TileKey::new(3, 20, 20),
            heights: vec![2.0; HEIGHTS * HEIGHTS],
            min_height: 2.0,
            max_height: 2.0,
            fields,
            roads: vec![],
            buildings: vec![],
        }
    }

    fn game(t: &TreeInstance) -> [f32; 2] {
        let [x, y] = crate::scene::to_game(f64::from(t.position[0]), f64::from(t.position[2]));
        [x as f32, y as f32]
    }

    #[test]
    fn trees_stand_only_inside_the_vegetation_and_the_same_every_time() {
        let t = tile();
        let forest = place(&t, &[]);
        assert!(forest.instances.len() > 500, "{}", forest.instances.len());
        let [ox, _] = t.key.origin();
        let middle = ox as f32 + t.key.size() as f32 / 2.0;
        for tree in &forest.instances {
            assert!(game(tree)[0] < middle, "a tree outside the cover");
        }
        assert_eq!(forest, place(&t, &[]));
        // Sorted by kind.
        assert_eq!(forest.ends[KINDS - 1], forest.instances.len());
        let mut start = 0;
        for (k, &end) in forest.ends.iter().enumerate() {
            assert!(
                forest.instances[start..end]
                    .iter()
                    .all(|t| t.size[3] as usize == k)
            );
            start = end;
        }
    }

    #[test]
    fn no_tree_on_a_road_or_in_a_footprint() {
        let mut t = tile();
        let [ox, oy] = t.key.origin();
        let (ox, oy) = (ox as f32, oy as f32);
        let road = Road {
            cls: 1,
            elevated: false,
            points: vec![[ox + 60.0, oy, 2.0], [ox + 60.0, oy + 512.0, 2.0]],
        };
        let square = vec![
            [ox + 100.0, oy + 100.0],
            [ox + 180.0, oy + 100.0],
            [ox + 180.0, oy + 180.0],
            [ox + 100.0, oy + 180.0],
        ];
        // The footprint belongs to an ancestor: it still keeps trees out.
        let mut parent = tile();
        parent.key = TileKey::new(2, 10, 10);
        parent.buildings.push(Building {
            z: 2.0,
            height: 10.0,
            kind: HeightKind::Measured,
            name: String::new(),
            footprint: square.clone(),
        });
        t.roads.push(road);
        let forest = place(&t, &[&parent]);
        assert!(!forest.is_empty());
        for tree in &forest.instances {
            let [x, y] = game(tree);
            assert!((x - (ox + 60.0)).abs() > 4.6, "a tree on the road at {x}");
            assert!(
                !crate::mesh::inside_footprint(&square, x, y),
                "a tree in a building"
            );
        }
    }

    #[test]
    fn shapes_index_their_own_vertices() {
        let (v, i, s) = shapes();
        assert!(i.iter().all(|&k| (k as usize) < v.len()));
        let total: u32 = s.ranges.iter().map(|r| r.1).sum();
        assert_eq!(total as usize, i.len());
        // Far shapes are much cheaper than near ones.
        for k in 0..KINDS {
            assert!(s.ranges[KINDS + k].1 * 2 < s.ranges[k].1, "kind {k}");
        }
    }
}
