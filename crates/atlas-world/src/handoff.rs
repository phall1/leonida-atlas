//! The hand-off between the 2D map (`/`) and the 3D world (`/3d/`) (port of
//! `src/world/handoff.ts`): each opens the other where it is looking, at about the same zoom and
//! bearing.
//!
//! The 2D map: a centre in game metres, a MapLibre-style zoom, pitch from straight down and
//! bearing clockwise from north. Its `?at=x,y,zoom,bearing,pitch` opens it there.
//! The 3D world: a scene-space target (x east, z south, centred on the island), a distance, a
//! heading (anticlockwise) and a pitch. Its hash `#x,z,distance,heading,pitch,hours` opens it there.

use std::f64::consts::{PI, TAU};

use crate::camera::{FOV_DEGREES, MapView};
use crate::scene::{to_game, to_scene};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapCamera2D {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
    pub pitch: f64,
    pub bearing: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldPose {
    pub x: f64,
    pub z: f64,
    pub distance: f64,
    pub heading: f64,
    pub pitch: f64,
}

impl WorldPose {
    pub fn of(view: &MapView) -> WorldPose {
        WorldPose {
            x: view.x,
            z: view.z,
            distance: view.distance,
            heading: view.heading,
            pitch: view.pitch,
        }
    }
}

/// The 2D map's pixels per metre at zoom 0: 512 px per 360° of 111,319.49 m.
const K_2D: f64 = 512.0 / (360.0 * 111_319.490_793);
/// The 2D map's zoom and pitch range.
pub const ZOOM_2D_MIN: f64 = 9.0;
pub const ZOOM_2D_MAX: f64 = 19.5;
pub const PITCH_2D_MAX: f64 = 1.1;
/// The least tilt the 3D world opens at from the 2D map.
pub const MIN_TILT: f64 = 0.6;
/// The hour the 3D world opens at from the 2D map unless told otherwise (golden hour).
pub const DEFAULT_HOURS: f64 = 18.7;

fn fov() -> f64 {
    FOV_DEGREES.to_radians()
}

/// An angle in (-π, π].
fn wrap(a: f64) -> f64 {
    let t = (a + PI) % TAU;
    (if t <= 0.0 { t + TAU } else { t }) - PI
}

/// The 3D pose over the same ground as the 2D map on a screen `height` CSS pixels tall: the same
/// centre, and the distance at which the 3D camera's field of view spans as many metres as the
/// 2D map shows top to bottom. A flat map opens tilted a little (`MIN_TILT`).
pub fn world_view_of(map: &MapCamera2D, height: f64) -> WorldPose {
    let [x, _, z] = to_scene(map.x, map.y, 0.0);
    let metres_tall = height / (2f64.powf(map.zoom) * K_2D);
    WorldPose {
        x,
        z,
        distance: metres_tall / 2.0 / (fov() / 2.0).tan(),
        heading: -map.bearing,
        pitch: map.pitch.max(MIN_TILT),
    }
}

/// The 2D map's camera for a 3D pose (the inverse of [`world_view_of`]), within the 2D map's
/// zoom and pitch range.
pub fn map_view_of(pose: &WorldPose, height: f64) -> MapCamera2D {
    let [x, y] = to_game(pose.x, pose.z);
    let metres_tall = 2.0 * pose.distance * (fov() / 2.0).tan();
    MapCamera2D {
        x,
        y,
        zoom: (height / metres_tall / K_2D)
            .log2()
            .clamp(ZOOM_2D_MIN, ZOOM_2D_MAX),
        pitch: pose.pitch.clamp(0.0, PITCH_2D_MAX),
        bearing: wrap(-pose.heading),
    }
}

/// JavaScript's `Math.round`: halves round up.
fn round_js(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// The 3D world's URL hash for a pose and an hour of the day.
pub fn world_hash(pose: &WorldPose, hours: f64) -> String {
    format!(
        "#{},{},{},{:.2},{:.2},{:.2}",
        round_js(pose.x),
        round_js(pose.z),
        round_js(pose.distance),
        pose.heading,
        pose.pitch,
        hours
    )
}

/// The 2D map's `?at=` value.
pub fn format_at(map: &MapCamera2D) -> String {
    format!(
        "{},{},{:.2},{:.3},{:.3}",
        round_js(map.x),
        round_js(map.y),
        map.zoom,
        map.bearing,
        map.pitch
    )
}

/// Reads `?at=`: None unless it is five finite numbers.
pub fn parse_at(value: Option<&str>) -> Option<MapCamera2D> {
    let parts: Vec<f64> = value?
        .split(',')
        .map(|p| p.trim().parse::<f64>())
        .collect::<Result<_, _>>()
        .ok()?;
    let [x, y, zoom, bearing, pitch] = parts[..] else {
        return None;
    };
    if parts.iter().any(|p| !p.is_finite()) {
        return None;
    }
    Some(MapCamera2D {
        x,
        y,
        zoom: zoom.clamp(ZOOM_2D_MIN, ZOOM_2D_MAX),
        bearing: wrap(bearing),
        pitch: pitch.clamp(0.0, PITCH_2D_MAX),
    })
}

/// The 3D world's address for the 2D map's camera, at `hours` (golden hour by default).
pub fn world_href(map: &MapCamera2D, height: f64, hours: Option<f64>) -> String {
    format!(
        "/3d/{}",
        world_hash(&world_view_of(map, height), hours.unwrap_or(DEFAULT_HOURS))
    )
}

/// The 2D map's address for a 3D pose.
pub fn map_href(pose: &WorldPose, height: f64) -> String {
    format!("/?at={}", format_at(&map_view_of(pose, height)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::from_hash;

    fn close(a: &[f64], b: &[f64], tol: f64) {
        for (x, y) in a.iter().zip(b) {
            assert!((x - y).abs() < tol, "{a:?} vs {b:?}");
        }
    }

    #[test]
    fn map_to_world_and_back_keeps_centre_bearing_and_zoom() {
        let map = MapCamera2D {
            x: -684.0,
            y: -732.0,
            zoom: 15.0,
            pitch: 0.9,
            bearing: 0.8,
        };
        let pose = world_view_of(&map, 900.0);
        assert!((pose.heading + 0.8).abs() < 1e-9);
        let back = map_view_of(&pose, 900.0);
        close(
            &[back.x, back.y, back.zoom, back.bearing, back.pitch],
            &[map.x, map.y, map.zoom, map.bearing, map.pitch],
            1e-6,
        );
    }

    #[test]
    fn a_flat_map_opens_tilted_and_zoom_in_means_closer() {
        let at = |zoom: f64| {
            world_view_of(
                &MapCamera2D {
                    x: 0.0,
                    y: 0.0,
                    zoom,
                    pitch: 0.0,
                    bearing: 0.0,
                },
                900.0,
            )
        };
        assert!(at(14.0).pitch > 0.5);
        assert!((at(16.0).distance - at(15.0).distance / 2.0).abs() < 1e-6);
    }

    #[test]
    fn the_hash_from_the_map_opens_the_world_there() {
        let href = world_href(
            &MapCamera2D {
                x: 1000.0,
                y: 2000.0,
                zoom: 14.0,
                pitch: 0.5,
                bearing: 0.8,
            },
            900.0,
            Some(12.0),
        );
        let (view, hours) = from_hash(&href[href.find('#').unwrap()..]).unwrap();
        assert!((hours - 12.0).abs() < 1e-6);
        assert_eq!(view.x, 1000.0 + 3584.0);
        assert_eq!(view.z, -(2000.0 - 768.0));
        assert_eq!(
            world_hash(
                &WorldPose {
                    x: 1.0,
                    z: 2.0,
                    distance: 3.0,
                    heading: 0.5,
                    pitch: 1.0
                },
                6.0
            ),
            "#1,2,3,0.50,1.00,6.00"
        );
    }

    #[test]
    fn at_round_trips_and_rejects_junk() {
        let map = MapCamera2D {
            x: 120.0,
            y: -340.0,
            zoom: 13.5,
            pitch: 0.4,
            bearing: -1.2,
        };
        let parsed = parse_at(Some(&format_at(&map))).unwrap();
        close(
            &[
                parsed.x,
                parsed.y,
                parsed.zoom,
                parsed.bearing,
                parsed.pitch,
            ],
            &[map.x, map.y, map.zoom, map.bearing, map.pitch],
            1e-2,
        );
        assert!(parse_at(Some("1,2,3")).is_none());
        assert!(parse_at(Some("a,b,c,d,e")).is_none());
        assert!(parse_at(None).is_none());
        assert_eq!(parse_at(Some("0,0,99,0,9")).unwrap().zoom, 19.5);
        assert!(
            map_href(
                &WorldPose {
                    x: 0.0,
                    z: 0.0,
                    distance: 1000.0,
                    heading: 0.0,
                    pitch: 0.5
                },
                900.0
            )
            .starts_with("/?at=-3584,768,")
        );
    }
}
