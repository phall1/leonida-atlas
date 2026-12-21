//! Geometry built from decoded tiles (port of `src/world/meshes.ts`): terrain grids with skirts,
//! road ribbons with elevated decks and pillars, and recorded buildings extruded from their
//! footprints. Plain vertex arrays in scene space; the shaders shade them.

use bytemuck::{Pod, Zeroable};

use crate::format::{Building, FIELD, Tile};
use crate::scene::to_scene_f32;

/// Terrain vertices per tile edge: one per distance-field sample, so every class boundary is
/// per-vertex exact.
pub const VERTS: usize = FIELD;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct TerrainVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// Signed distances in metres: land (coast), sand, vegetation, urban.
    pub field: [f32; 4],
    /// Wetland distance, and water depth below the surface (0 on land).
    pub extra: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct RoadVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// Metres along, across (−1 … 1), kind (0 highway, 1 street, 2 track, 3 deck side, 4 pillar),
    /// half width.
    pub road: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct BuildingVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// Metres along the wall, metres above the base, height, 1 when a source records the height.
    pub building: [f32; 4],
    /// A stable number in [0, 1) per building (for its facade), its footprint's area in m², the
    /// part ([`PART_WALL`] …), and the building's index in its tile (to tell which one a ray hit).
    pub style: [f32; 4],
}

/// Which part of a building a vertex belongs to (`style[2]`).
pub const PART_WALL: f32 = 0.0;
pub const PART_ROOF: f32 = 1.0;
/// The inside face of the parapet round a flat roof.
pub const PART_PARAPET: f32 = 2.0;
/// The parapet's coping, on top.
pub const PART_CAP: f32 = 3.0;

/// A mesh: vertices and triangle indices.
#[derive(Clone, Debug, Default)]
pub struct Mesh<V> {
    pub vertices: Vec<V>,
    pub indices: Vec<u32>,
}

impl<V> Mesh<V> {
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

/// The border vertices of the grid, in order round it.
fn border() -> Vec<usize> {
    let n = VERTS;
    let mut ring = Vec::with_capacity(4 * (n - 1));
    ring.extend(0..n - 1);
    ring.extend((0..n - 1).map(|j| j * n + n - 1));
    ring.extend((1..n).rev().map(|i| (n - 1) * n + i));
    ring.extend((1..n).rev().map(|j| j * n));
    ring
}

/// The terrain's triangles, the same for every tile: the grid, then the skirt (both windings).
pub fn terrain_indices() -> Vec<u32> {
    let n = VERTS;
    let mut index = Vec::with_capacity((n - 1) * (n - 1) * 6 + 4 * (n - 1) * 12);
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let a = (j * n + i) as u32;
            let n = n as u32;
            index.extend([a, a + n, a + 1, a + 1, a + n, a + n + 1]);
        }
    }
    let ring = border();
    let count = ring.len();
    for r in 0..count {
        let (a, b) = (ring[r] as u32, ring[(r + 1) % count] as u32);
        let (da, db) = ((n * n + r) as u32, (n * n + (r + 1) % count) as u32);
        index.extend([a, da, b, b, da, db, a, b, da, b, db, da]);
    }
    index
}

/// A tile's terrain: 65 × 65 vertices on the distance-field samples plus skirts that hide cracks
/// between levels. Water vertices sit at the water's surface.
pub fn terrain(tile: &Tile) -> Vec<TerrainVertex> {
    let n = VERTS;
    let size = tile.key.size();
    let [ox, oy] = tile.key.origin();
    let step = size / (n - 1) as f64;
    let mut vertices = Vec::with_capacity(n * n + 4 * (n - 1));
    let mut surface = vec![0f32; n * n];
    for j in 0..n {
        for i in 0..n {
            let (x, y) = (ox + i as f64 * step, oy + j as f64 * step);
            let h = tile.height_at(x, y);
            let f = |k| tile.field_sample(k, i, j);
            // Water where the fields say so, and wherever the ground lies below the sea (a
            // coast drawn a little off its heights would otherwise leave pits under the sea).
            let wet = f(0) < 0.0 || h < -0.3;
            let top = if wet { h.max(0.0) } else { h };
            surface[j * n + i] = top;
            vertices.push(TerrainVertex {
                position: to_scene_f32(x as f32, y as f32, top),
                normal: [0.0, 1.0, 0.0],
                field: [f(0), f(1), f(2), f(3)],
                extra: [f(4), if wet { (-h).max(0.0) } else { 0.0 }],
            });
        }
    }
    // Normals from the surface, central differences (the border samples beyond the edges).
    for j in 0..n {
        for i in 0..n {
            let at = |di: isize, dj: isize| -> f32 {
                let (ii, jj) = (i as isize + di, j as isize + dj);
                if (0..n as isize).contains(&ii) && (0..n as isize).contains(&jj) {
                    return surface[jj as usize * n + ii as usize];
                }
                tile.height_at(ox + ii as f64 * step, oy + jj as f64 * step)
            };
            let s = 2.0 * step as f32;
            // Game y is scene −z.
            let v = [-(at(1, 0) - at(-1, 0)) / s, 1.0, (at(0, 1) - at(0, -1)) / s];
            vertices[j * n + i].normal = normalize(v);
        }
    }
    // Skirt: the border vertices again, dropped by a few metres.
    let drop = 2.0 + size as f32 * 0.006;
    for k in border() {
        let mut v = vertices[k];
        v.position[1] -= drop;
        vertices.push(v);
    }
    vertices
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
    [v[0] / len, v[1] / len, v[2] / len]
}

pub(crate) const HALF_WIDTH: [f32; 3] = [8.0, 4.6, 2.2];

/// Road kinds the road shader knows, past the classes.
const DECK_SIDE: f32 = 3.0;
const PILLAR: f32 = 4.0;

struct RoadBuilder<'a> {
    mesh: Mesh<RoadVertex>,
    ground: &'a dyn Fn(f64, f64) -> f32,
}

impl RoadBuilder<'_> {
    fn vertex(&mut self, game: [f32; 3], normal: [f32; 3], road: [f32; 4]) -> u32 {
        self.mesh.vertices.push(RoadVertex {
            position: to_scene_f32(game[0], game[1], game[2]),
            normal,
            road,
        });
        (self.mesh.vertices.len() - 1) as u32
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.mesh.indices.extend([a, c, b, b, c, d]);
    }

    fn road(&mut self, cls: u8, elevated: bool, pts: &[[f32; 3]]) {
        let n = pts.len();
        if n < 2 {
            return;
        }
        let half = HALF_WIDTH.get(usize::from(cls)).copied().unwrap_or(3.0);
        let lift = if cls == 0 { 0.32 } else { 0.26 };
        let kind = f32::from(cls);
        let mut u = 0.0f32;
        let mut prev: Option<[u32; 4]> = None;
        for i in 0..n {
            let [x, y, z] = pts[i];
            let seg = if i > 0 {
                (x - pts[i - 1][0]).hypot(y - pts[i - 1][1])
            } else {
                0.0
            };
            u += seg;
            let (nx, ny) = mitre(pts, i, half);
            let surface = z + lift;
            let left = self.vertex(
                [x + nx, y + ny, surface],
                [0.0, 1.0, 0.0],
                [u, -1.0, kind, half],
            );
            let right = self.vertex(
                [x - nx, y - ny, surface],
                [0.0, 1.0, 0.0],
                [u, 1.0, kind, half],
            );
            let sides = elevated.then(|| self.deck(x, y, z, nx, ny, surface, u, half));
            if let Some([pl, pr, ..]) = prev {
                self.quad(pl, pr, left, right);
            }
            if let (Some([_, _, pbl, pbr]), Some([sl, bl, sr, br])) = (prev, sides) {
                // Deck sides from the edge down, and the underside.
                self.quad(pbl - 1, pbl, sl, bl);
                self.quad(pbr, pbr - 1, br, sr);
                self.mesh.indices.extend([pbl, bl, pbr, pbr, bl, br]);
            }
            if elevated
                && z - (self.ground)(f64::from(x), f64::from(y)) > 4.0
                && (u / 36.0).floor() != ((u - seg) / 36.0).floor()
            {
                self.pillar(
                    x,
                    y,
                    surface - deck_depth(z, (self.ground)(f64::from(x), f64::from(y))),
                    u,
                    half,
                );
            }
            let s = sides.unwrap_or([0; 4]);
            prev = Some([left, right, s[1], s[3]]);
        }
    }

    /// Deck sides at one road vertex: (top left, bottom left, top right, bottom right).
    #[allow(clippy::too_many_arguments)]
    fn deck(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        nx: f32,
        ny: f32,
        surface: f32,
        u: f32,
        half: f32,
    ) -> [u32; 4] {
        let depth = deck_depth(z, (self.ground)(f64::from(x), f64::from(y)));
        let data = [u, 0.0, DECK_SIDE, half];
        let n = [0.0, 0.2, 0.0];
        let sl = self.vertex([x + nx * 1.02, y + ny * 1.02, surface + 0.8], n, data);
        let bl = self.vertex([x + nx * 1.02, y + ny * 1.02, surface - depth], n, data);
        let sr = self.vertex([x - nx * 1.02, y - ny * 1.02, surface + 0.8], n, data);
        let br = self.vertex([x - nx * 1.02, y - ny * 1.02, surface - depth], n, data);
        [sl, bl, sr, br]
    }

    /// A square pillar from under the deck down into the ground.
    fn pillar(&mut self, x: f32, y: f32, top: f32, u: f32, half: f32) {
        let g = (self.ground)(f64::from(x), f64::from(y)) - 3.0;
        let s = 1.3;
        let corners = [
            [x + s, y + s],
            [x - s, y + s],
            [x - s, y - s],
            [x + s, y - s],
        ];
        for e in 0..4 {
            let ([px, py], [qx, qy]) = (corners[e], corners[(e + 1) % 4]);
            let (mx, my) = ((px + qx) / 2.0 - x, (py + qy) / 2.0 - y);
            let n = normalize([mx, 0.0, -my]);
            let data = [u, 0.0, PILLAR, half];
            let a = self.vertex([px, py, top], n, data);
            let b = self.vertex([qx, qy, top], n, data);
            let d1 = self.vertex([px, py, g], n, data);
            let d2 = self.vertex([qx, qy, g], n, data);
            self.mesh.indices.extend([a, d1, b, b, d1, d2]);
        }
    }
}

fn deck_depth(z: f32, ground: f32) -> f32 {
    if z - ground > 2.5 { 1.6 } else { 0.0 }
}

/// The offset to a road's left edge at vertex `i`: the average of the neighbouring segments'
/// normals, mitred, limited so sharp turns do not spike.
fn mitre(pts: &[[f32; 3]], i: usize, half: f32) -> (f32, f32) {
    let n = pts.len();
    let [x, y, _] = pts[i];
    let (ax, ay) = if i > 0 {
        (x - pts[i - 1][0], y - pts[i - 1][1])
    } else {
        (pts[i + 1][0] - x, pts[i + 1][1] - y)
    };
    let (bx, by) = if i < n - 1 {
        (pts[i + 1][0] - x, pts[i + 1][1] - y)
    } else {
        (ax, ay)
    };
    let la = ax.hypot(ay).max(1e-6);
    let lb = bx.hypot(by).max(1e-6);
    let (mut dx, mut dy) = (ax / la + bx / lb, ay / la + by / lb);
    let ld = dx.hypot(dy);
    if ld < 1e-6 {
        (dx, dy) = (ax / la, ay / la);
    } else {
        (dx, dy) = (dx / ld, dy / ld);
    }
    let cos_half = ((ax / la) * dx + (ay / la) * dy).max(0.5);
    let w = half / cos_half;
    (-dy * w, dx * w)
}

/// Road ribbons for a tile: one strip per road with mitred joins, lifted just above the ground;
/// elevated roads get deck sides and pillars down to `ground` (game x, y → height).
pub fn roads(tile: &Tile, ground: &dyn Fn(f64, f64) -> f32) -> Mesh<RoadVertex> {
    let mut b = RoadBuilder {
        mesh: Mesh::default(),
        ground,
    };
    for r in &tile.roads {
        b.road(r.cls, r.elevated, &r.points);
    }
    b.mesh
}

/// Sinks a building into the ground so it never floats over a coarser terrain.
const SINK: f32 = 4.0;

/// A stable number in [0, 1) per building, from its first vertex.
pub fn building_seed(b: &Building) -> f32 {
    let [x, y] = b.footprint.first().copied().unwrap_or_default();
    let s = (f64::from(x) * 12.9898 + f64::from(y) * 78.233).sin().abs() * 43758.5453;
    (s % 1.0) as f32
}

/// A tile's recorded buildings as one mesh: each footprint extruded from its base to its roof,
/// walls and a flat roof. Nothing is invented: a footprint draws at its recorded height, or one
/// storey when no source records it.
pub fn buildings(list: &[Building]) -> Mesh<BuildingVertex> {
    let mut mesh = Mesh::default();
    for (k, b) in list.iter().enumerate() {
        if b.footprint.len() >= 3 {
            building(&mut mesh, b, k as f32);
        }
    }
    mesh
}

/// The parapet round a flat roof, metres: the roof sits this far below the recorded height, so
/// the building's top stays where the sources put it.
pub fn parapet(b: &Building) -> f32 {
    match (b.known(), b.height) {
        (true, h) if h >= 8.0 => 1.1,
        (_, h) if h >= 3.0 => 0.5,
        _ => 0.0,
    }
}

const PARAPET_THICKNESS: f32 = 0.35;

fn building(mesh: &mut Mesh<BuildingVertex>, b: &Building, which: f32) {
    let ring = ccw(&b.footprint);
    let seed = building_seed(b);
    let area = signed_area(&ring) / 2.0;
    let known = if b.known() { 1.0 } else { 0.0 };
    let (bottom, top) = (b.z - SINK, b.z + b.height);
    let push = |mesh: &mut Mesh<BuildingVertex>,
                [x, y]: [f32; 2],
                z: f32,
                normal: [f32; 3],
                along: f32,
                part: f32| {
        mesh.vertices.push(BuildingVertex {
            position: to_scene_f32(x, y, z),
            normal,
            building: [along, z - b.z, b.height, known],
            style: [seed, area, part, which],
        });
        (mesh.vertices.len() - 1) as u32
    };
    // Walls: one quad per edge, normals outward (the ring is counter-clockwise).
    let mut u = 0.0;
    for i in 0..ring.len() {
        let (a, c) = (ring[i], ring[(i + 1) % ring.len()]);
        let len = (c[0] - a[0]).hypot(c[1] - a[1]).max(1e-6);
        // Game (dy, −dx) outward; scene z is −north.
        let n = [(c[1] - a[1]) / len, 0.0, (c[0] - a[0]) / len];
        let a0 = push(mesh, a, bottom, n, u, PART_WALL);
        let b0 = push(mesh, c, bottom, n, u + len, PART_WALL);
        let a1 = push(mesh, a, top, n, u, PART_WALL);
        let b1 = push(mesh, c, top, n, u + len, PART_WALL);
        mesh.indices.extend([a0, a1, b0, a1, b1, b0]);
        u += len;
    }
    let lip = parapet(b);
    let inner = (lip > 0.0)
        .then(|| inset(&ring, PARAPET_THICKNESS))
        .flatten();
    let (roof_ring, roof_z) = match &inner {
        Some(inner) => (inner.clone(), top - lip),
        None => (ring.clone(), top),
    };
    if let Some(inner) = &inner {
        // The parapet's inside faces (pointing inward) and its coping.
        let mut u = 0.0;
        for i in 0..inner.len() {
            let j = (i + 1) % inner.len();
            let (a, c) = (inner[i], inner[j]);
            let len = (c[0] - a[0]).hypot(c[1] - a[1]).max(1e-6);
            let n = [-(c[1] - a[1]) / len, 0.0, -(c[0] - a[0]) / len];
            let a0 = push(mesh, a, roof_z, n, u, PART_PARAPET);
            let b0 = push(mesh, c, roof_z, n, u + len, PART_PARAPET);
            let a1 = push(mesh, a, top, n, u, PART_PARAPET);
            let b1 = push(mesh, c, top, n, u + len, PART_PARAPET);
            mesh.indices.extend([a0, b0, a1, a1, b0, b1]);
            u += len;
            let up = [0.0, 1.0, 0.0];
            let o0 = push(mesh, ring[i], top, up, 0.0, PART_CAP);
            let o1 = push(mesh, ring[j], top, up, 0.0, PART_CAP);
            let i0 = push(mesh, a, top, up, 0.0, PART_CAP);
            let i1 = push(mesh, c, top, up, 0.0, PART_CAP);
            mesh.indices.extend([o0, o1, i0, i0, o1, i1]);
        }
    }
    // Roof: the footprint (inside the parapet) triangulated.
    let first = mesh.vertices.len() as u32;
    for &p in &roof_ring {
        push(mesh, p, roof_z, [0.0, 1.0, 0.0], 0.0, PART_ROOF);
    }
    for [i, j, k] in triangulate(&roof_ring) {
        // Counter-clockwise in game x/y: the cross product of its edges points up (+y) in scene
        // space. Pipelines draw both faces anyway.
        mesh.indices.extend([first + i, first + j, first + k]);
    }
}

/// A counter-clockwise ring moved `d` metres inward, mitred at the corners; None when it would
/// fold over itself (a footprint too narrow for a parapet).
pub fn inset(ring: &[[f32; 2]], d: f32) -> Option<Vec<[f32; 2]>> {
    let n = ring.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (p, a, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
        let (e1, e2) = ([a[0] - p[0], a[1] - p[1]], [c[0] - a[0], c[1] - a[1]]);
        let (l1, l2) = (e1[0].hypot(e1[1]), e2[0].hypot(e2[1]));
        if l1 < d * 2.0 || l2 < d * 2.0 {
            return None;
        }
        // Left of each edge is inside a counter-clockwise ring.
        let n1 = [-e1[1] / l1, e1[0] / l1];
        let n2 = [-e2[1] / l2, e2[0] / l2];
        let (mx, my) = (n1[0] + n2[0], n1[1] + n2[1]);
        let ml = mx.hypot(my);
        if ml < 0.2 {
            return None;
        }
        let cos_half = (n1[0] * mx + n1[1] * my) / ml;
        let reach = d / cos_half.max(0.3);
        out.push([a[0] + mx / ml * reach, a[1] + my / ml * reach]);
    }
    // A footprint thinner than the parapet turns inside out: its area changes sign.
    (signed_area(&out) > signed_area(ring) * 0.2).then_some(out)
}

/// Twice the signed area of a ring (positive counter-clockwise).
fn signed_area(ring: &[[f32; 2]]) -> f32 {
    (0..ring.len())
        .map(|i| {
            let ([ax, ay], [bx, by]) = (ring[i], ring[(i + 1) % ring.len()]);
            ax * by - bx * ay
        })
        .sum()
}

/// The ring counter-clockwise, without a repeated closing vertex.
fn ccw(ring: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut r: Vec<[f32; 2]> = ring.to_vec();
    if r.len() > 1 && r.first() == r.last() {
        r.pop();
    }
    if signed_area(&r) < 0.0 {
        r.reverse();
    }
    r
}

/// Ear-clipping triangulation of a simple counter-clockwise ring: triangles of ring indices.
pub fn triangulate(ring: &[[f32; 2]]) -> Vec<[u32; 3]> {
    let mut left: Vec<usize> = (0..ring.len()).collect();
    let mut out = Vec::with_capacity(ring.len().saturating_sub(2));
    let mut guard = 0;
    // Search on from the last ear: ears cluster, and restarting at the first vertex made big
    // footprints cubic (60 ms for one tile).
    let mut from = 0;
    while left.len() > 3 && guard < ring.len() * ring.len() {
        guard += 1;
        let n = left.len();
        let Some(ear) = (0..n)
            .map(|k| (from + k) % n)
            .find(|&i| is_ear(ring, &left, i))
        else {
            break;
        };
        from = ear.saturating_sub(1);
        out.push([
            left[(ear + n - 1) % n] as u32,
            left[ear] as u32,
            left[(ear + 1) % n] as u32,
        ]);
        left.remove(ear);
    }
    // What is left (a triangle, or a degenerate remainder) as a fan.
    for i in 1..left.len().saturating_sub(1) {
        out.push([left[0] as u32, left[i] as u32, left[i + 1] as u32]);
    }
    out
}

fn is_ear(ring: &[[f32; 2]], left: &[usize], i: usize) -> bool {
    let n = left.len();
    let (a, b, c) = (
        ring[left[(i + n - 1) % n]],
        ring[left[i]],
        ring[left[(i + 1) % n]],
    );
    if cross(a, b, c) <= 0.0 {
        return false;
    }
    !left.iter().any(|&k| {
        let p = ring[k];
        p != a && p != b && p != c && inside_triangle(p, a, b, c)
    })
}

fn cross(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn inside_triangle(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0
}

/// Whether game-metre (x, y) is inside a footprint ring.
pub fn inside_footprint(ring: &[[f32; 2]], x: f32, y: f32) -> bool {
    let mut inside = false;
    let n = ring.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (yi, yj) = (ring[i][1], ring[j][1]);
        if (yi > y) != (yj > y) && x < crossing(ring[i], ring[j], y) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Where edge a–b crosses the line at `y` (the edge must straddle it).
fn crossing([xi, yi]: [f32; 2], [xj, yj]: [f32; 2], y: f32) -> f32 {
    (xj - xi) * (y - yi) / (yj - yi) + xi
}

/// Every x where the ring crosses the line at `y`, sorted (the edges [`inside_footprint`]
/// counts): a point on the line is inside when an odd number lie strictly to its right.
pub fn crossings(ring: &[[f32; 2]], y: f32, out: &mut Vec<f32>) {
    out.clear();
    let n = ring.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        if (ring[i][1] > y) != (ring[j][1] > y) {
            out.push(crossing(ring[i], ring[j], y));
        }
        j = i;
    }
    out.sort_by(f32::total_cmp);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{HEIGHTS, HeightKind, TileKey};

    #[test]
    fn an_l_shaped_roof_triangulates_inside_its_footprint() {
        let ring = [
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 10.0],
            [10.0, 10.0],
            [10.0, 20.0],
            [0.0, 20.0],
        ];
        let tris = triangulate(&ring);
        assert_eq!(tris.len(), 4);
        let area: f32 = tris
            .iter()
            .map(|t| {
                cross(
                    ring[t[0] as usize],
                    ring[t[1] as usize],
                    ring[t[2] as usize],
                ) / 2.0
            })
            .sum();
        assert!((area - 300.0).abs() < 1e-3);
        for t in tris {
            let c = [0, 1].map(|axis| (0..3).map(|k| ring[t[k] as usize][axis]).sum::<f32>() / 3.0);
            assert!(inside_footprint(&ring, c[0], c[1]));
        }
    }

    #[test]
    fn a_building_stands_at_its_recorded_height() {
        let b = Building {
            z: 2.0,
            height: 87.0,
            kind: HeightKind::Measured,
            name: String::new(),
            footprint: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
        };
        let mesh = buildings(&[b]);
        let top = mesh
            .vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::MIN, f32::max);
        assert_eq!(top, 89.0);
        // Walls, the parapet's inside and coping, and the roof 1.1 m down inside it.
        assert_eq!(mesh.indices.len(), 4 * 6 + 4 * 12 + 2 * 3);
        let roof = mesh
            .vertices
            .iter()
            .filter(|v| v.style[2] == PART_ROOF)
            .map(|v| v.position[1])
            .fold(f32::MIN, f32::max);
        assert!((roof - (89.0 - 1.1)).abs() < 1e-4);
        // The roof faces up in scene space.
        let n = mesh.indices.len();
        let p: Vec<[f32; 3]> = mesh.indices[n - 3..n]
            .iter()
            .map(|&i| mesh.vertices[i as usize].position)
            .collect();
        let (e1, e2) = (
            [p[1][0] - p[0][0], p[1][2] - p[0][2]],
            [p[2][0] - p[0][0], p[2][2] - p[0][2]],
        );
        // y of the normal of (e1 × e2) with x, z in a right-handed scene: z·x − x·z.
        assert!(e1[1] * e2[0] - e1[0] * e2[1] > 0.0);
    }

    #[test]
    fn terrain_has_a_grid_and_a_skirt() {
        let tile = Tile {
            key: TileKey::new(3, 10, 12),
            heights: vec![1.0; HEIGHTS * HEIGHTS],
            min_height: 1.0,
            max_height: 1.0,
            fields: vec![10; FIELD * FIELD * 5],
            roads: vec![],
            buildings: vec![],
        };
        let v = terrain(&tile);
        assert_eq!(v.len(), VERTS * VERTS + 4 * (VERTS - 1));
        assert!(terrain_indices().iter().all(|&i| (i as usize) < v.len()));
        assert!((v[0].normal[1] - 1.0).abs() < 1e-6);
        assert!(v[VERTS * VERTS].position[1] < v[0].position[1]);
    }
}
