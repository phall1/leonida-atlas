//! Which recorded building a ray meets: the footprint as a prism from its base to its roof.

use crate::camera::Vec3;
use crate::format::Building;
use crate::mesh::inside_footprint;
use crate::scene::CENTER;

/// The distance along `dir` (a unit vector, scene space) from `from` to where the ray first
/// meets `b`'s walls or roof.
pub fn ray_building(from: Vec3, dir: Vec3, b: &Building) -> Option<f64> {
    // In game coordinates: x east, y north, z up.
    let o = [from[0] + CENTER[0], CENTER[1] - from[2], from[1]];
    let d = [dir[0], -dir[2], dir[1]];
    let (base, top) = (f64::from(b.z), f64::from(b.z + b.height));
    let roof = roof_hit(o, d, top, &b.footprint);
    let walls = wall_hit(o, d, base, top, &b.footprint);
    match (roof, walls) {
        (Some(a), Some(w)) => Some(a.min(w)),
        (a, w) => a.or(w),
    }
}

fn roof_hit(o: Vec3, d: Vec3, top: f64, ring: &[[f32; 2]]) -> Option<f64> {
    if d[2] >= 0.0 || o[2] < top {
        return None;
    }
    let t = (top - o[2]) / d[2];
    let (x, y) = (o[0] + d[0] * t, o[1] + d[1] * t);
    inside_footprint(ring, x as f32, y as f32).then_some(t)
}

fn wall_hit(o: Vec3, d: Vec3, base: f64, top: f64, ring: &[[f32; 2]]) -> Option<f64> {
    let mut best: Option<f64> = None;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let Some(t) = segment_hit(
            o,
            d,
            [f64::from(a[0]), f64::from(a[1])],
            [f64::from(b[0]), f64::from(b[1])],
        ) else {
            continue;
        };
        let z = o[2] + d[2] * t;
        if z >= base && z <= top && best.is_none_or(|bt| t < bt) {
            best = Some(t);
        }
    }
    best
}

/// Where the ray's ground track crosses segment a–b, as a distance along the ray.
fn segment_hit(o: Vec3, d: Vec3, a: [f64; 2], b: [f64; 2]) -> Option<f64> {
    let e = [b[0] - a[0], b[1] - a[1]];
    let denom = d[0] * e[1] - d[1] * e[0];
    if denom.abs() < 1e-12 {
        return None;
    }
    let w = [a[0] - o[0], a[1] - o[1]];
    let t = (w[0] * e[1] - w[1] * e[0]) / denom;
    let s = (w[0] * d[1] - w[1] * d[0]) / denom;
    (t > 0.0 && (0.0..=1.0).contains(&s)).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::HeightKind;
    use crate::scene::to_scene;

    fn block() -> Building {
        let footprint = vec![[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0]];
        Building {
            z: 0.0,
            height: 50.0,
            kind: HeightKind::Recorded,
            name: String::new(),
            footprint,
        }
    }

    #[test]
    fn a_ray_from_above_meets_the_roof_and_from_the_side_the_wall() {
        let b = block();
        let above = to_scene(10.0, 10.0, 200.0);
        assert!((ray_building(above, [0.0, -1.0, 0.0], &b).unwrap() - 150.0).abs() < 1e-6);
        let west = to_scene(-100.0, 10.0, 20.0);
        assert!((ray_building(west, [1.0, 0.0, 0.0], &b).unwrap() - 100.0).abs() < 1e-6);
        assert!(
            ray_building(to_scene(-100.0, 10.0, 80.0), [1.0, 0.0, 0.0], &b).is_none(),
            "over the roof"
        );
        assert!(
            ray_building(west, [-1.0, 0.0, 0.0], &b).is_none(),
            "looking away"
        );
    }
}
