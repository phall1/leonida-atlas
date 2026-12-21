//! Coordinates (port of `src/world/scene.ts` and `src/domain/World.ts`).
//!
//! Game metres: x east, y north, z up, origin at the centre of the 32,768 m game grid. The 3D
//! scene is centred on the island so single-precision positions stay exact to the millimetre:
//! scene x east, y up, z south.

/// The scene's centre in game metres.
pub const CENTER: [f64; 2] = [-3584.0, 768.0];

/// Game (x east, y north, z up) to scene (x east, y up, z south).
pub fn to_scene(x: f64, y: f64, z: f64) -> [f64; 3] {
    [x - CENTER[0], z, -(y - CENTER[1])]
}

/// Scene x and z back to game x and y.
pub fn to_game(sx: f64, sz: f64) -> [f64; 2] {
    [sx + CENTER[0], -sz + CENTER[1]]
}

/// [`to_scene`] in f32, for vertex data.
pub fn to_scene_f32(x: f32, y: f32, z: f32) -> [f32; 3] {
    [x - CENTER[0] as f32, z, -(y - CENTER[1] as f32)]
}

/// Leonida's playable extent with a margin of sea: `[min_x, min_y, max_x, max_y]`.
pub const LEONIDA_BOUNDS: [f64; 4] = [-11000.0, -9500.0, 4500.0, 10500.0];

/// The web map draws game metres as WGS84 degrees near (0, 0): one degree spans this many metres.
pub const METRES_PER_DEGREE: f64 = 111_319.490_793;

pub fn to_lng_lat(x: f64, y: f64) -> [f64; 2] {
    [x / METRES_PER_DEGREE, y / METRES_PER_DEGREE]
}

pub fn from_lng_lat(lng: f64, lat: f64) -> [f64; 2] {
    [lng * METRES_PER_DEGREE, lat * METRES_PER_DEGREE]
}

/// Compass bearing from a to b in degrees, 0 = north.
pub fn bearing(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((b[0] - a[0]).atan2(b[1] - a[1]).to_degrees() + 360.0) % 360.0
}

/// The eight-point compass name of a bearing in degrees.
pub fn compass_point(degrees: f64) -> &'static str {
    const COMPASS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    COMPASS[((degrees / 45.0).round() as i64).rem_euclid(8) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_and_game_coordinates_invert() {
        let [sx, _, sz] = to_scene(1234.0, -567.0, 0.0);
        assert_eq!(to_game(sx, sz), [1234.0, -567.0]);
    }

    #[test]
    fn bearings_and_degrees() {
        assert_eq!(bearing([0.0, 0.0], [0.0, 10.0]), 0.0);
        assert_eq!(bearing([0.0, 0.0], [10.0, 0.0]), 90.0);
        assert_eq!(compass_point(359.0), "N");
        assert_eq!(compass_point(135.0), "SE");
        let [lng, lat] = to_lng_lat(1000.0, -2000.0);
        let back = from_lng_lat(lng, lat);
        assert!((back[0] - 1000.0).abs() < 1e-9 && (back[1] + 2000.0).abs() < 1e-9);
    }
}
