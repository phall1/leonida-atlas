//! The few matrices the renderer needs: a view from a camera basis, a reversed-Z infinite
//! perspective, and frustum side planes for culling. Column-major, as WGSL reads them.

use crate::camera::{self, MapView, Vec3};

pub type Mat4 = [[f32; 4]; 4];

/// The near plane, metres. Reversed-Z with a float depth buffer keeps precision to the horizon.
pub const NEAR: f32 = 0.5;

pub fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [[0.0; 4]; 4];
    for (c, col) in out.iter_mut().enumerate() {
        for (r, v) in col.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[k][r] * b[c][k]).sum();
        }
    }
    out
}

/// The view matrix for a camera at `eye` relative to `origin` (both scene metres; the renderer
/// draws relative to an origin near the camera to keep f32 exact).
pub fn view(view: &MapView, origin: Vec3) -> Mat4 {
    let (e, f, r, u) = camera::basis(view);
    let e = [
        (e[0] - origin[0]) as f32,
        (e[1] - origin[1]) as f32,
        (e[2] - origin[2]) as f32,
    ];
    let (f, r, u) = (
        f.map(|v| v as f32),
        r.map(|v| v as f32),
        u.map(|v| v as f32),
    );
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    [
        [r[0], u[0], -f[0], 0.0],
        [r[1], u[1], -f[1], 0.0],
        [r[2], u[2], -f[2], 0.0],
        [-dot(r, e), -dot(u, e), dot(f, e), 1.0],
    ]
}

/// A reversed-Z perspective with an infinite far plane: depth 1 at `NEAR`, 0 at infinity.
/// Portrait screens get [`camera::lens`]'s wider, shifted view.
pub fn projection(aspect: f32) -> Mat4 {
    let lens = camera::lens(f64::from(aspect));
    let f = 1.0 / lens.tan_y as f32;
    [
        [f / aspect, 0.0, 0.0, 0.0],
        [0.0, f, 0.0, 0.0],
        [0.0, -lens.shift as f32, 0.0, -1.0],
        [0.0, 0.0, NEAR, 0.0],
    ]
}

/// The inverse of a view-projection whose view is a rigid motion and projection is [`projection`]:
/// clip → world, for the sky's rays.
pub fn inverse(m: &Mat4) -> Mat4 {
    // General 4×4 inverse by cofactors (the matrices here are always invertible).
    let a: [f32; 16] = std::array::from_fn(|i| m[i / 4][i % 4]);
    let mut inv = [0f32; 16];
    inv[0] = a[5] * a[10] * a[15] - a[5] * a[11] * a[14] - a[9] * a[6] * a[15]
        + a[9] * a[7] * a[14]
        + a[13] * a[6] * a[11]
        - a[13] * a[7] * a[10];
    inv[4] = -a[4] * a[10] * a[15] + a[4] * a[11] * a[14] + a[8] * a[6] * a[15]
        - a[8] * a[7] * a[14]
        - a[12] * a[6] * a[11]
        + a[12] * a[7] * a[10];
    inv[8] = a[4] * a[9] * a[15] - a[4] * a[11] * a[13] - a[8] * a[5] * a[15]
        + a[8] * a[7] * a[13]
        + a[12] * a[5] * a[11]
        - a[12] * a[7] * a[9];
    inv[12] = -a[4] * a[9] * a[14] + a[4] * a[10] * a[13] + a[8] * a[5] * a[14]
        - a[8] * a[6] * a[13]
        - a[12] * a[5] * a[10]
        + a[12] * a[6] * a[9];
    inv[1] = -a[1] * a[10] * a[15] + a[1] * a[11] * a[14] + a[9] * a[2] * a[15]
        - a[9] * a[3] * a[14]
        - a[13] * a[2] * a[11]
        + a[13] * a[3] * a[10];
    inv[5] = a[0] * a[10] * a[15] - a[0] * a[11] * a[14] - a[8] * a[2] * a[15]
        + a[8] * a[3] * a[14]
        + a[12] * a[2] * a[11]
        - a[12] * a[3] * a[10];
    inv[9] = -a[0] * a[9] * a[15] + a[0] * a[11] * a[13] + a[8] * a[1] * a[15]
        - a[8] * a[3] * a[13]
        - a[12] * a[1] * a[11]
        + a[12] * a[3] * a[9];
    inv[13] = a[0] * a[9] * a[14] - a[0] * a[10] * a[13] - a[8] * a[1] * a[14]
        + a[8] * a[2] * a[13]
        + a[12] * a[1] * a[10]
        - a[12] * a[2] * a[9];
    inv[2] = a[1] * a[6] * a[15] - a[1] * a[7] * a[14] - a[5] * a[2] * a[15]
        + a[5] * a[3] * a[14]
        + a[13] * a[2] * a[7]
        - a[13] * a[3] * a[6];
    inv[6] = -a[0] * a[6] * a[15] + a[0] * a[7] * a[14] + a[4] * a[2] * a[15]
        - a[4] * a[3] * a[14]
        - a[12] * a[2] * a[7]
        + a[12] * a[3] * a[6];
    inv[10] = a[0] * a[5] * a[15] - a[0] * a[7] * a[13] - a[4] * a[1] * a[15]
        + a[4] * a[3] * a[13]
        + a[12] * a[1] * a[7]
        - a[12] * a[3] * a[5];
    inv[14] = -a[0] * a[5] * a[14] + a[0] * a[6] * a[13] + a[4] * a[1] * a[14]
        - a[4] * a[2] * a[13]
        - a[12] * a[1] * a[6]
        + a[12] * a[2] * a[5];
    inv[3] = -a[1] * a[6] * a[11] + a[1] * a[7] * a[10] + a[5] * a[2] * a[11]
        - a[5] * a[3] * a[10]
        - a[9] * a[2] * a[7]
        + a[9] * a[3] * a[6];
    inv[7] = a[0] * a[6] * a[11] - a[0] * a[7] * a[10] - a[4] * a[2] * a[11]
        + a[4] * a[3] * a[10]
        + a[8] * a[2] * a[7]
        - a[8] * a[3] * a[6];
    inv[11] = -a[0] * a[5] * a[11] + a[0] * a[7] * a[9] + a[4] * a[1] * a[11]
        - a[4] * a[3] * a[9]
        - a[8] * a[1] * a[7]
        + a[8] * a[3] * a[5];
    inv[15] = a[0] * a[5] * a[10] - a[0] * a[6] * a[9] - a[4] * a[1] * a[10]
        + a[4] * a[2] * a[9]
        + a[8] * a[1] * a[6]
        - a[8] * a[2] * a[5];
    let det = a[0] * inv[0] + a[1] * inv[4] + a[2] * inv[8] + a[3] * inv[12];
    let k = if det.abs() > 1e-30 { 1.0 / det } else { 0.0 };
    std::array::from_fn(|c| std::array::from_fn(|r| inv[c * 4 + r] * k))
}

/// An axis-aligned box in scene metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    /// Distance from a point to the box (0 inside).
    pub fn distance(&self, p: Vec3) -> f64 {
        let d: [f64; 3] =
            std::array::from_fn(|i| (self.min[i] - p[i]).max(0.0).max(p[i] - self.max[i]));
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    }
}

/// The frustum's four side planes (a·p + d ≥ 0 inside), in scene metres.
#[derive(Clone, Copy, Debug)]
pub struct Frustum {
    planes: [[f64; 4]; 4],
}

impl Frustum {
    /// From a view-projection built relative to `origin`.
    pub fn new(view_proj: &Mat4, origin: Vec3) -> Frustum {
        let row = |r: usize| {
            [
                view_proj[0][r] as f64,
                view_proj[1][r] as f64,
                view_proj[2][r] as f64,
                view_proj[3][r] as f64,
            ]
        };
        let (x, y, w) = (row(0), row(1), row(3));
        let plane = |s: f64, a: [f64; 4]| {
            let p = [
                w[0] + s * a[0],
                w[1] + s * a[1],
                w[2] + s * a[2],
                w[3] + s * a[3],
            ];
            // Shift from origin-relative to scene coordinates.
            [
                p[0],
                p[1],
                p[2],
                p[3] - (p[0] * origin[0] + p[1] * origin[1] + p[2] * origin[2]),
            ]
        };
        Frustum {
            planes: [plane(1.0, x), plane(-1.0, x), plane(1.0, y), plane(-1.0, y)],
        }
    }

    /// Whether any of the box may be in view.
    pub fn intersects(&self, b: &Aabb) -> bool {
        self.planes.iter().all(|p| {
            // The box corner furthest along the plane's normal.
            let q = [0, 1, 2].map(|i| if p[i] >= 0.0 { b.max[i] } else { b.min[i] });
            p[0] * q[0] + p[1] * q[1] + p[2] * q[2] + p[3] >= 0.0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frustum_sees_the_target_and_not_behind() {
        let v = MapView {
            x: 0.0,
            z: 0.0,
            distance: 1000.0,
            pitch: 0.9,
            heading: 0.0,
            ..camera::OVERVIEW
        };
        let origin = camera::eye(&v);
        let vp = mul(&projection(1.5), &view(&v, origin));
        let f = Frustum::new(&vp, origin);
        let around = |x: f64, z: f64| Aabb {
            min: [x - 5.0, -1.0, z - 5.0],
            max: [x + 5.0, 1.0, z + 5.0],
        };
        assert!(f.intersects(&around(0.0, 0.0)));
        assert!(!f.intersects(&around(0.0, 5000.0)), "behind the camera");
        assert!(!f.intersects(&around(8000.0, 0.0)), "far to the side");
        // The target projects to the centre at a depth between 0 and 1.
        let t = [
            (0.0 - origin[0]) as f32,
            (0.0 - origin[1]) as f32,
            (0.0 - origin[2]) as f32,
            1.0,
        ];
        let clip: [f32; 4] = std::array::from_fn(|r| (0..4).map(|k| vp[k][r] * t[k]).sum());
        assert!((clip[0] / clip[3]).abs() < 1e-4 && (clip[1] / clip[3]).abs() < 1e-4);
        let depth = clip[2] / clip[3];
        assert!(depth > 0.0 && depth < 1.0);
        let back = mul(&inverse(&vp), &vp);
        for (c, col) in back.iter().enumerate() {
            for (r, v) in col.iter().enumerate() {
                assert!(
                    (v - if c == r { 1.0 } else { 0.0 }).abs() < 1e-3,
                    "{back:?}"
                );
            }
        }
    }

    #[test]
    fn the_inverse_turns_clip_points_into_view_rays() {
        let v = MapView {
            x: 2900.0,
            z: 1500.0,
            distance: 2400.0,
            pitch: 1.13,
            heading: 0.7,
            ..camera::OVERVIEW
        };
        // Landscape, and a phone's shifted portrait lens.
        for aspect in [1.6, 0.4625] {
            let eye = camera::eye(&v);
            let inv = inverse(&mul(&projection(aspect as f32), &view(&v, eye)));
            for (nx, ny) in [(0.0, 0.0), (-0.8, 0.9), (0.5, -0.7), (-0.83, 0.6)] {
                let c = [nx as f32, ny as f32, 0.5, 1.0];
                let p: [f32; 4] = std::array::from_fn(|r| (0..4).map(|k| inv[k][r] * c[k]).sum());
                let d = [p[0] / p[3], p[1] / p[3], p[2] / p[3]];
                let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                let (_, want) = camera::screen_ray(&v, aspect, nx, ny);
                for i in 0..3 {
                    assert!(
                        (f64::from(d[i] / len) - want[i]).abs() < 1e-3,
                        "{nx},{ny}: {d:?} vs {want:?}"
                    );
                }
            }
        }
    }
}
