//! World geometry: distances, bearings and the map's degree projection.

use crate::model::Point;
use crate::wire::js_round;

/// The web map draws game metres as WGS84 degrees near (0, 0).
pub const METRES_PER_DEGREE: f64 = 111_319.490_793;

pub fn distance(a: Point, b: Point) -> f64 {
    hypot(a.x - b.x, a.y - b.y)
}

/// `Math.hypot(x, y)` exactly as V8 computes it: scale by the larger magnitude, Kahan-sum the
/// squares, take the (correctly rounded) square root. Platform libm `hypot`s differ in the last
/// bit between macOS, Linux and wasm; this gives the same bits everywhere, and the same bits
/// as the JavaScript engine the API's answers were first defined by.
pub fn hypot(x: f64, y: f64) -> f64 {
    let (x, y) = (x.abs(), y.abs());
    let max = x.max(y);
    if max == f64::INFINITY {
        return f64::INFINITY;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut compensation) = (0.0_f64, 0.0_f64);
    for value in [x, y] {
        let n = value / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

/// Squared distance, as the store's SQL computed it for ordering.
pub fn distance_sq(a: Point, b: Point) -> f64 {
    (a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)
}

/// Compass bearing from a to b in degrees, 0 = north.
pub fn bearing(a: Point, b: Point) -> f64 {
    (libm::atan2(b.x - a.x, b.y - a.y) * 180.0 / std::f64::consts::PI + 360.0) % 360.0
}

const COMPASS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

pub fn compass_point(degrees: f64) -> &'static str {
    COMPASS[(js_round(degrees / 45.0) as i64).rem_euclid(8) as usize]
}

/// Game metres to the map's [lng, lat].
pub fn to_lng_lat(p: Point) -> [f64; 2] {
    [p.x / METRES_PER_DEGREE, p.y / METRES_PER_DEGREE]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearings_name_compass_points() {
        let o = Point { x: 0.0, y: 0.0 };
        assert_eq!(compass_point(bearing(o, Point { x: 0.0, y: 10.0 })), "N");
        assert_eq!(compass_point(bearing(o, Point { x: 10.0, y: 10.0 })), "NE");
        assert_eq!(compass_point(bearing(o, Point { x: -10.0, y: 0.0 })), "W");
        assert_eq!(compass_point(bearing(o, Point { x: -1.0, y: 100.0 })), "N");
    }
}
