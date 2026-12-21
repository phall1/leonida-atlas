//! The sun's (or moon's) cascaded shadow maps: where each cascade reaches, and its light-space
//! matrix. Cascades are bounding spheres of slices of the view frustum, so their size does not
//! change as the camera turns, and their centres snap to whole texels, so shadow edges hold
//! still as the camera moves.

use crate::camera::{self, MapView, Vec3};
use crate::gpu::CASCADES;
use crate::math::{Aabb, Mat4};

/// How far toward the light (metres) beyond a cascade's sphere casters still reach it: the
/// tallest towers in a low sun.
const CASTER_REACH: f64 = 3500.0;

/// The cascades for one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cascades {
    /// World → shadow clip space (x, y in -1 … 1, depth 0 … 1), per cascade.
    pub matrices: [Mat4; CASCADES],
    /// The view depth where each cascade ends, then the shadow's strength (0: no shadows).
    pub splits: [f32; 4],
    /// World metres per texel in each cascade, then the map's size in texels.
    pub texel: [f32; 4],
    centres: [Vec3; CASCADES],
    radii: [f64; CASCADES],
    light: Vec3,
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(v: Vec3) -> Vec3 {
    let l = dot(v, v).sqrt().max(1e-12);
    [v[0] / l, v[1] / l, v[2] / l]
}

/// The light's basis: right and up across the shadow map, and toward the light.
fn light_basis(light: Vec3) -> (Vec3, Vec3, Vec3) {
    let l = normalize(light);
    let hint = if l[1].abs() > 0.99 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let right = normalize(cross(hint, l));
    let up = cross(l, right);
    (right, up, l)
}

/// The view depths where the cascades end, between `near` and `far`: mostly logarithmic.
pub fn split_depths(near: f64, far: f64) -> [f64; CASCADES] {
    std::array::from_fn(|i| {
        let t = (i + 1) as f64 / CASCADES as f64;
        let log = near * (far / near).powf(t);
        let lin = near + (far - near) * t;
        0.82 * log + 0.18 * lin
    })
}

/// How far shadows reach from the eye for a view: a few times the orbit distance, within limits.
pub fn shadow_reach(view: &MapView) -> f64 {
    (view.distance * 3.0).clamp(500.0, 9000.0)
}

impl Cascades {
    /// The cascades for `view` at `aspect`, lit from unit vector `light` (toward the light),
    /// with `strength` (0 turns shadows off), in maps `size` texels on a side.
    pub fn new(view: &MapView, aspect: f64, light: [f32; 3], strength: f32, size: u32) -> Cascades {
        let (eye, forward, _, _) = camera::basis(view);
        let light = normalize(light.map(f64::from));
        let (right, up, l) = light_basis(light);
        // A shifted (portrait) lens reaches further from the axis on one side.
        let lens = camera::lens(aspect);
        let tan_y = lens.tan_y * (1.0 + lens.shift.abs());
        let k2 = tan_y * tan_y * (1.0 + aspect * aspect);
        let far = shadow_reach(view);
        let near = (view.distance * 0.02).clamp(2.0, 60.0);
        let ends = split_depths(near, far);
        let mut out = Cascades {
            matrices: [[[0.0; 4]; 4]; CASCADES],
            splits: [0.0; 4],
            texel: [0.0; 4],
            centres: [[0.0; 3]; CASCADES],
            radii: [0.0; CASCADES],
            light,
        };
        let mut start = 0.0;
        for c in 0..CASCADES {
            let (a, b) = (start, ends[c]);
            start = b;
            // The smallest sphere round the frustum slice between depths a and b.
            let centre_depth = ((a + b) * 0.5 * (1.0 + k2)).min(b);
            let radius = ((b - centre_depth).powi(2) + b * b * k2).sqrt();
            // Quantised so it only changes in steps as the camera zooms.
            let radius = 2f64.powf((radius.log2() * 8.0).ceil() / 8.0);
            let texel = radius * 2.0 / f64::from(size);
            let centre = [
                eye[0] + forward[0] * centre_depth,
                eye[1] + forward[1] * centre_depth,
                eye[2] + forward[2] * centre_depth,
            ];
            // Snap the centre to whole texels across the map.
            let (cx, cy) = (dot(centre, right), dot(centre, up));
            let (sx, sy) = ((cx / texel).round() * texel, (cy / texel).round() * texel);
            let centre = [
                centre[0] + right[0] * (sx - cx) + up[0] * (sy - cy),
                centre[1] + right[1] * (sx - cx) + up[1] * (sy - cy),
                centre[2] + right[2] * (sx - cx) + up[2] * (sy - cy),
            ];
            let back = radius + CASTER_REACH;
            let range = back + radius + 200.0;
            let m = |axis: Vec3, scale: f64, offset: f64| {
                [
                    (axis[0] * scale) as f32,
                    (axis[1] * scale) as f32,
                    (axis[2] * scale) as f32,
                    offset as f32,
                ]
            };
            // Rows: x across, y up the map, depth from the light's side of the box.
            let rows = [
                m(right, 1.0 / radius, -dot(right, centre) / radius),
                m(up, 1.0 / radius, -dot(up, centre) / radius),
                m(l, -1.0 / range, (back + dot(l, centre)) / range),
                [0.0, 0.0, 0.0, 1.0],
            ];
            out.matrices[c] = std::array::from_fn(|col| std::array::from_fn(|row| rows[row][col]));
            out.splits[c] = b as f32;
            out.texel[c] = texel as f32;
            out.centres[c] = centre;
            out.radii[c] = radius;
        }
        out.splits[3] = strength;
        out.texel[3] = size as f32;
        out
    }

    /// Whether a box (a tile's) may cast a shadow into cascade `c`.
    pub fn reaches(&self, c: usize, b: &Aabb) -> bool {
        let (right, up, _) = light_basis(self.light);
        let r = self.radii[c];
        let centre = self.centres[c];
        let corner = |i: usize| {
            [
                if i & 1 == 0 { b.min[0] } else { b.max[0] },
                if i & 2 == 0 { b.min[1] } else { b.max[1] },
                if i & 4 == 0 { b.min[2] } else { b.max[2] },
            ]
        };
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for i in 0..8 {
            let p = corner(i);
            let d = [p[0] - centre[0], p[1] - centre[1], p[2] - centre[2]];
            let (x, y) = (dot(d, right), dot(d, up));
            lo = [lo[0].min(x), lo[1].min(y)];
            hi = [hi[0].max(x), hi[1].max(y)];
        }
        lo[0] <= r && hi[0] >= -r && lo[1] <= r && hi[1] >= -r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(m: &Mat4, p: Vec3) -> [f32; 3] {
        let v = [p[0] as f32, p[1] as f32, p[2] as f32, 1.0];
        std::array::from_fn(|r| (0..4).map(|c| m[c][r] * v[c]).sum())
    }

    #[test]
    fn the_orbit_target_falls_inside_a_cascade_with_its_depth_in_range() {
        let view = crate::camera::DOWNTOWN;
        let c = Cascades::new(&view, 1.6, [0.3, 0.6, -0.5], 1.0, 2048);
        let target = camera::target(&view);
        let (eye, forward, _, _) = camera::basis(&view);
        let depth = dot(
            [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]],
            forward,
        );
        let which = c.splits[..3]
            .iter()
            .position(|&s| depth <= f64::from(s))
            .unwrap();
        let s = apply(&c.matrices[which], target);
        assert!(s[0].abs() <= 1.0 && s[1].abs() <= 1.0, "{s:?}");
        assert!((0.0..=1.0).contains(&s[2]), "{s:?}");
        // Higher toward the light is nearer the light: a smaller depth.
        let above = apply(
            &c.matrices[which],
            [target[0], target[1] + 100.0, target[2]],
        );
        assert!(above[2] < s[2]);
        assert!(c.splits[0] < c.splits[1] && c.splits[1] < c.splits[2]);
    }

    #[test]
    fn turning_the_camera_keeps_the_cascades_size() {
        let mut view = crate::camera::DOWNTOWN;
        let a = Cascades::new(&view, 1.6, [0.3, 0.6, -0.5], 1.0, 2048);
        view.heading += 1.0;
        let b = Cascades::new(&view, 1.6, [0.3, 0.6, -0.5], 1.0, 2048);
        assert_eq!(a.texel, b.texel);
    }
}
