//! World geometry: distances, bearings and the map's degree projection.

use crate::model::Point;
use crate::wire::js_round;

/// The web map draws game metres as WGS84 degrees near (0, 0).
pub const METRES_PER_DEGREE: f64 = 111_319.490_793;

pub fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Squared distance, as the store's SQL computed it for ordering.
pub fn distance_sq(a: Point, b: Point) -> f64 {
    (a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)
}

/// Compass bearing from a to b in degrees, 0 = north.
pub fn bearing(a: Point, b: Point) -> f64 {
    ((b.x - a.x).atan2(b.y - a.y) * 180.0 / std::f64::consts::PI + 360.0) % 360.0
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
