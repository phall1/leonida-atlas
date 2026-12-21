//! The map camera as data (port of `src/world/camera.ts`): a point on the ground it looks at,
//! how far away it is, which way it faces and how far it tilts. Gestures and fly-tos are pure
//! functions from one view to the next; [`ease`] moves the rendered camera toward the wanted
//! view, which gives inertia and the fly-to curve.
//!
//! Scene space: x east, y up, z south, in metres, centred on the island.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

pub type Vec3 = [f64; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapView {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub distance: f64,
    /// Radians; 0 faces north, positive turns the view anticlockwise (toward west). The 2D map's
    /// bearing turns clockwise: `bearing = -heading`.
    pub heading: f64,
    /// Radians from straight down; past π/2 (drone mode only) the camera looks up.
    pub pitch: f64,
    /// The fraction of the way the rendered camera closes each 1/60 s.
    pub damping: f64,
}

pub const MIN_DISTANCE: f64 = 22.0;
pub const MAX_DISTANCE: f64 = 42000.0;
/// The vertical field of view on a landscape screen, degrees.
pub const FOV_DEGREES: f64 = 50.0;

/// The camera's lens for a screen of `aspect` (width / height).
///
/// Landscape keeps [`FOV_DEGREES`] vertically. A portrait screen (a phone) would otherwise see a
/// narrow telephoto slice that is half sky, so the lens widens until the horizontal view is at
/// least two thirds of the landscape one, and shifts the picture up (an off-centre frustum, as a
/// tilt-shift lens does): the look-at point sits in the upper part of the screen, above the
/// phone's sheet, and the horizon rises toward the top edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// tan of half the vertical field of view.
    pub tan_y: f64,
    /// Where the look-at point lands on screen, in normalised device y (0 the centre, up +).
    pub shift: f64,
}

pub fn lens(aspect: f64) -> Lens {
    let base = (FOV_DEGREES.to_radians() / 2.0).tan();
    let aspect = aspect.max(0.1);
    let portrait = smoothstep(1.0, 0.55, aspect);
    Lens {
        tan_y: base.max(base * 0.66 / aspect),
        shift: 0.22 * portrait,
    }
}

/// Scene-space bounds the target may roam in (the island plus a margin).
pub struct Roam {
    pub min_x: f64,
    pub max_x: f64,
    pub min_z: f64,
    pub max_z: f64,
}
pub const ROAM: Roam = Roam {
    min_x: -9000.0,
    max_x: 9000.0,
    min_z: -11000.0,
    max_z: 11000.0,
};

/// Damping by gesture.
pub mod damping {
    pub const DRAG: f64 = 0.5;
    pub const ZOOM: f64 = 0.32;
    pub const FLING: f64 = 0.055;
    pub const FLY: f64 = 0.075;
    pub const LOOK: f64 = 0.45;
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Steepest tilt at a distance: near the street you may look at the horizon, from orbit less so.
pub fn max_pitch(distance: f64) -> f64 {
    1.47 - 0.42 * smoothstep(400.0, 25000.0, distance)
}

pub fn limit(view: MapView) -> MapView {
    let distance = view.distance.clamp(MIN_DISTANCE, MAX_DISTANCE);
    MapView {
        x: view.x.clamp(ROAM.min_x, ROAM.max_x),
        z: view.z.clamp(ROAM.min_z, ROAM.max_z),
        distance,
        pitch: view.pitch.clamp(0.02, max_pitch(distance)),
        ..view
    }
}

/// The camera's position for a view.
pub fn eye(view: &MapView) -> Vec3 {
    let s = view.pitch.sin();
    [
        view.x + view.distance * s * view.heading.sin(),
        view.y + view.distance * view.pitch.cos(),
        view.z + view.distance * s * view.heading.cos(),
    ]
}

/// The point the camera looks at.
pub fn target(view: &MapView) -> Vec3 {
    [view.x, view.y, view.z]
}

/// Drags the ground: the point that was under the finger at `from` is now under it at `to`
/// (scene x, z).
pub fn pan(view: &MapView, from: [f64; 2], to: [f64; 2]) -> MapView {
    limit(MapView {
        x: view.x + from[0] - to[0],
        z: view.z + from[1] - to[1],
        damping: damping::DRAG,
        ..*view
    })
}

/// Carries on after a fling: `velocity` in metres per second along the ground.
pub fn fling(view: &MapView, velocity: [f64; 2]) -> MapView {
    // A damped spring closing 5.5% a frame travels about v · 0.3 s before it stops.
    let glide = 0.3;
    limit(MapView {
        x: view.x + velocity[0] * glide,
        z: view.z + velocity[1] * glide,
        damping: damping::FLING,
        ..*view
    })
}

/// Zooms by `factor` (below 1 is closer) keeping `anchor` (scene x, y, z) under the cursor.
pub fn zoom_at(view: &MapView, factor: f64, anchor: Option<Vec3>) -> MapView {
    let distance = (view.distance * factor).clamp(MIN_DISTANCE, MAX_DISTANCE);
    let applied = distance / view.distance;
    let Some(a) = anchor else {
        return limit(MapView {
            distance,
            damping: damping::ZOOM,
            ..*view
        });
    };
    limit(MapView {
        x: a[0] + (view.x - a[0]) * applied,
        y: view.y + (a[1] - view.y) * (1.0 - applied),
        z: a[2] + (view.z - a[2]) * applied,
        distance,
        damping: damping::ZOOM,
        ..*view
    })
}

pub fn rotate(view: &MapView, radians: f64) -> MapView {
    MapView {
        heading: view.heading + radians,
        damping: damping::DRAG,
        ..*view
    }
}

pub fn tilt(view: &MapView, radians: f64) -> MapView {
    limit(MapView {
        pitch: view.pitch + radians,
        damping: damping::DRAG,
        ..*view
    })
}

/// Options for [`fly_to`]; `None` keeps or derives the value.
#[derive(Clone, Copy, Debug, Default)]
pub struct FlyTo {
    pub distance: Option<f64>,
    pub pitch: Option<f64>,
    pub heading: Option<f64>,
}

/// Flies to a point on the ground, framing it from `distance` metres.
pub fn fly_to(view: &MapView, target: Vec3, options: FlyTo) -> MapView {
    let distance = options
        .distance
        .unwrap_or_else(|| (view.distance * 0.25).clamp(160.0, 1800.0));
    limit(MapView {
        x: target[0],
        y: target[1],
        z: target[2],
        distance,
        heading: options.heading.unwrap_or(view.heading),
        pitch: options
            .pitch
            .unwrap_or_else(|| max_pitch(distance).min(1.05)),
        damping: damping::FLY,
    })
}

/// The whole island from high above, facing north.
pub const OVERVIEW: MapView = MapView {
    x: 0.0,
    y: 0.0,
    z: 0.0,
    distance: 26000.0,
    heading: 0.0,
    pitch: 0.35,
    damping: damping::FLY,
};

/// Downtown Vice City at golden hour, looking north-east over the bay with the low sun behind.
pub const DOWNTOWN: MapView = MapView {
    x: 2900.0,
    y: 0.0,
    z: 1500.0,
    distance: 2400.0,
    heading: 0.7,
    pitch: 1.13,
    damping: damping::FLY,
};

/// Named places to fly to: id, label, view.
pub const PRESETS: [(&str, &str, MapView); 5] = [
    ("island", "Island", OVERVIEW),
    ("downtown", "Vice City", DOWNTOWN),
    (
        "beach",
        "Vice Beach",
        MapView {
            x: 5250.0,
            y: 0.0,
            z: 1300.0,
            distance: 1300.0,
            heading: 0.9,
            pitch: 1.2,
            damping: damping::FLY,
        },
    ),
    (
        "keys",
        "Keys",
        MapView {
            x: 1400.0,
            y: 0.0,
            z: 6800.0,
            distance: 3800.0,
            heading: -0.3,
            pitch: 1.05,
            damping: damping::FLY,
        },
    ),
    (
        "kalaga",
        "Mt Kalaga",
        MapView {
            x: 0.0,
            y: 200.0,
            z: -5600.0,
            distance: 5200.0,
            heading: 2.6,
            pitch: 1.1,
            damping: damping::FLY,
        },
    ),
];

/// A view as a URL fragment (`#x,z,distance,heading,pitch,hours`).
pub fn to_hash(view: &MapView, hours: f64) -> String {
    crate::handoff::world_hash(&crate::handoff::WorldPose::of(view), hours)
}

/// Reads a URL fragment: the view and the hour, or None unless it is six finite numbers.
pub fn from_hash(hash: &str) -> Option<(MapView, f64)> {
    let parts: Vec<f64> = hash
        .trim_start_matches('#')
        .split(',')
        .map(|p| p.trim().parse::<f64>())
        .collect::<Result<_, _>>()
        .ok()?;
    let [x, z, distance, heading, pitch, hours] = parts[..] else {
        return None;
    };
    if parts.iter().any(|p| !p.is_finite()) {
        return None;
    }
    Some((
        limit(MapView {
            x,
            y: 0.0,
            z,
            distance,
            heading,
            pitch,
            damping: damping::FLY,
        }),
        hours.rem_euclid(24.0),
    ))
}

/// Orbit by keyboard: `forward`/`right` move along the ground, `up` zooms in, `turn` turns the
/// view clockwise; each in units per second, for `dt` seconds.
pub fn fly(view: &MapView, input: Axes, dt: f64) -> MapView {
    // About 1.8 view-distances a second at full speed: a screen's width in half a second.
    let step = (view.distance * 1.8).max(240.0) * dt;
    let (s, c) = view.heading.sin_cos();
    limit(MapView {
        x: view.x - s * input.forward * step + c * input.right * step,
        z: view.z - c * input.forward * step - s * input.right * step,
        distance: view.distance * (-input.up * 2.4 * dt).exp(),
        heading: view.heading - input.turn * 1.8 * dt,
        damping: damping::DRAG,
        ..*view
    })
}

/// Faces north, keeping the target.
pub fn north(view: &MapView) -> MapView {
    MapView {
        heading: (view.heading / TAU).round() * TAU,
        damping: damping::FLY,
        ..*view
    }
}

/// Movement axes, each from -1 to 1 (or boosted beyond).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Axes {
    pub forward: f64,
    pub right: f64,
    pub up: f64,
    pub turn: f64,
}

/* ---------------------------------------------------------------- drone */

/// Drone mode is a view like any other: the target sits `DRONE_REACH` metres in front of the eye,
/// so easing, which turns the camera round its target, turns it (almost) round the eye. Pitch
/// may pass π/2 to look up.
pub const DRONE_REACH: f64 = 6.0;
pub const DRONE_PITCH_MIN: f64 = 0.06;
pub const DRONE_PITCH_MAX: f64 = PI - 0.2;
/// The drone stays this far above the ground, and below this altitude.
pub const DRONE_CLEARANCE: f64 = 2.0;
pub const DRONE_CEILING: f64 = 20000.0;

/// The unit vector the camera looks along.
pub fn look_direction(view: &MapView) -> Vec3 {
    let s = view.pitch.sin();
    [
        -s * view.heading.sin(),
        -view.pitch.cos(),
        -s * view.heading.cos(),
    ]
}

/// The drone view from an eye position looking along heading and pitch.
pub fn drone_at(at: Vec3, heading: f64, pitch: f64, damping: f64) -> MapView {
    let p = pitch.clamp(DRONE_PITCH_MIN, DRONE_PITCH_MAX);
    let s = p.sin();
    MapView {
        x: at[0] - DRONE_REACH * s * heading.sin(),
        y: at[1] - DRONE_REACH * p.cos(),
        z: at[2] - DRONE_REACH * s * heading.cos(),
        distance: DRONE_REACH,
        heading,
        pitch: p,
        damping,
    }
}

/// Into drone mode: the eye stays where it is, looking where it looked.
pub fn to_drone(view: &MapView) -> MapView {
    drone_at(eye(view), view.heading, view.pitch, damping::FLY)
}

/// Mouse look: turns the drone round its eye. Positive `d_heading` turns left, positive
/// `d_pitch` looks up.
pub fn look(view: &MapView, d_heading: f64, d_pitch: f64) -> MapView {
    drone_at(
        eye(view),
        view.heading + d_heading,
        view.pitch + d_pitch,
        damping::LOOK,
    )
}

/// The drone's speed in metres per second at a height above the ground: walking pace low down,
/// a jet's high up.
pub fn drone_speed(height: f64) -> f64 {
    (height * 0.9).clamp(14.0, 2400.0)
}

/// Drone input: `forward` along the view, `right` sideways, `up` straight up; -1 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DroneInput {
    pub forward: f64,
    pub right: f64,
    pub up: f64,
    pub boost: bool,
}

/// Flies the drone for `dt` seconds: `forward` along the view (climbing or diving as it looks),
/// `right` sideways along the ground, `up` straight up. Speed follows the height above
/// `ground_at`; `boost` is four times faster. The eye stays `DRONE_CLEARANCE` above the ground
/// and inside the island's bounds.
pub fn drone_move(
    view: &MapView,
    input: DroneInput,
    dt: f64,
    ground_at: &dyn Fn(f64, f64) -> f64,
) -> MapView {
    let [ex, ey, ez] = eye(view);
    let speed = drone_speed(ey - ground_at(ex, ez)) * if input.boost { 4.0 } else { 1.0 } * dt;
    let d = look_direction(view);
    let (rx, rz) = (view.heading.cos(), -view.heading.sin());
    let x = (ex + (d[0] * input.forward + rx * input.right) * speed)
        .clamp(ROAM.min_x * 1.5, ROAM.max_x * 1.5);
    let z = (ez + (d[2] * input.forward + rz * input.right) * speed)
        .clamp(ROAM.min_z * 1.5, ROAM.max_z * 1.5);
    let y = (ey + (d[1] * input.forward + input.up) * speed)
        .clamp(ground_at(x, z) + DRONE_CLEARANCE, DRONE_CEILING);
    drone_at([x, y, z], view.heading, view.pitch, damping::DRAG)
}

/// Where a ray from `from` along unit `dir` first meets the ground, within `reach` metres.
pub fn ray_ground(
    from: Vec3,
    dir: Vec3,
    ground_at: &dyn Fn(f64, f64) -> f64,
    reach: f64,
) -> Option<Vec3> {
    let at = |t: f64| {
        [
            from[0] + dir[0] * t,
            from[1] + dir[1] * t,
            from[2] + dir[2] * t,
        ]
    };
    let above = |t: f64| {
        let p = at(t);
        p[1] - ground_at(p[0], p[2])
    };
    if above(0.0) <= 0.0 {
        return Some([from[0], ground_at(from[0], from[2]), from[2]]);
    }
    let (mut t0, mut t) = (0.0, 0.0);
    while t < reach {
        t = (t + (t * 0.03).max(3.0)).min(reach);
        if above(t) <= 0.0 {
            let hit = bisect(t0, t, above);
            let p = at(hit);
            return Some([p[0], ground_at(p[0], p[2]), p[2]]);
        }
        t0 = t;
    }
    None
}

/// Narrows (above, below) to where `above` crosses zero.
fn bisect(mut lo: f64, mut hi: f64, above: impl Fn(f64) -> f64) -> f64 {
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if above(mid) > 0.0 { lo = mid } else { hi = mid }
    }
    hi
}

/// Out of drone mode: orbit the point the drone looks at, from where it is. Looking at the sky
/// (no ground within reach), the point on the ground ahead at about twice the height instead.
pub fn to_orbit(view: &MapView, ground_at: &dyn Fn(f64, f64) -> f64) -> MapView {
    let e = eye(view);
    let target = ray_ground(e, look_direction(view), ground_at, 30000.0).unwrap_or_else(|| {
        let ahead = ((e[1] - ground_at(e[0], e[2])) * 2.0).clamp(300.0, 8000.0);
        let x = e[0] - view.heading.sin() * ahead;
        let z = e[2] - view.heading.cos() * ahead;
        [x, ground_at(x, z), z]
    });
    let o = [e[0] - target[0], e[1] - target[1], e[2] - target[2]];
    let distance = (o[0] * o[0] + o[1] * o[1] + o[2] * o[2])
        .sqrt()
        .max(MIN_DISTANCE);
    limit(MapView {
        x: target[0],
        y: target[1],
        z: target[2],
        distance,
        heading: view.heading,
        pitch: (o[1] / distance).clamp(-1.0, 1.0).acos(),
        damping: damping::FLY,
    })
}

/// Moves the rendered view toward `wanted` for `dt` seconds at the wanted view's damping: the
/// fraction closed each 1/60 s. Headings ease the short way round.
pub fn ease(rendered: &MapView, wanted: &MapView, dt: f64) -> MapView {
    let k = 1.0 - (1.0 - wanted.damping.clamp(0.0, 1.0)).powf(dt * 60.0);
    let lerp = |a: f64, b: f64| a + (b - a) * k;
    let turn = short_turn(wanted.heading - rendered.heading);
    MapView {
        x: lerp(rendered.x, wanted.x),
        y: lerp(rendered.y, wanted.y),
        z: lerp(rendered.z, wanted.z),
        // Distance eases in log space so zooming feels even at every height.
        distance: (lerp(
            rendered.distance.max(1e-3).ln(),
            wanted.distance.max(1e-3).ln(),
        ))
        .exp(),
        heading: rendered.heading + turn * k,
        pitch: lerp(rendered.pitch, wanted.pitch),
        damping: wanted.damping,
    }
}

/// Whether `a` is close enough to `b` that easing has nothing visible left to do.
pub fn settled(a: &MapView, b: &MapView) -> bool {
    let near = |p: f64, q: f64, tol: f64| (p - q).abs() <= tol;
    let metres = (a.distance * 1e-4).max(1e-3);
    near(a.x, b.x, metres)
        && near(a.y, b.y, metres)
        && near(a.z, b.z, metres)
        && near(a.distance, b.distance, metres)
        && near(short_turn(a.heading - b.heading), 0.0, 1e-5)
        && near(a.pitch, b.pitch, 1e-5)
}

/// An angle difference the short way round, within ±π.
pub fn short_turn(a: f64) -> f64 {
    let t = (a + PI).rem_euclid(TAU) - PI;
    if t <= -PI { t + TAU } else { t }
}

/// The camera's basis for a view: (eye, forward, right, up) with `up` the screen's up.
pub fn basis(view: &MapView) -> (Vec3, Vec3, Vec3, Vec3) {
    let f = look_direction(view);
    // Right is level: heading's east-ish axis (cos h, 0, -sin h).
    let r = [view.heading.cos(), 0.0, -view.heading.sin()];
    let u = cross(r, f);
    (eye(view), f, r, u)
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The unit ray from the eye through normalised device coords (nx right, ny up, each -1 … 1).
pub fn screen_ray(view: &MapView, aspect: f64, nx: f64, ny: f64) -> (Vec3, Vec3) {
    let (e, f, r, u) = basis(view);
    let Lens { tan_y: t, shift } = lens(aspect);
    let ny = ny - shift;
    let d = [
        f[0] + r[0] * nx * t * aspect + u[0] * ny * t,
        f[1] + r[1] * nx * t * aspect + u[1] * ny * t,
        f[2] + r[2] * nx * t * aspect + u[2] * ny * t,
    ];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    (e, [d[0] / len, d[1] / len, d[2] / len])
}

/// Where the ray through normalised device coords (nx, ny) meets the plane y = `ground`, within
/// 60 km of the eye (far hits near the horizon make gestures jump).
pub fn ground_point(view: &MapView, aspect: f64, nx: f64, ny: f64, ground: f64) -> Option<Vec3> {
    let (e, d) = screen_ray(view, aspect, nx, ny);
    if d[1] > -1e-4 {
        return None;
    }
    let s = (ground - e[1]) / d[1];
    (s > 0.0 && s <= 60000.0).then(|| [e[0] + d[0] * s, ground, e[2] + d[2] * s])
}

/// Where a scene point lands on screen, in normalised device coords, and its distance along the
/// view; None behind the camera.
pub fn project(view: &MapView, aspect: f64, p: Vec3) -> Option<([f64; 2], f64)> {
    let (e, f, r, u) = basis(view);
    let d = [p[0] - e[0], p[1] - e[1], p[2] - e[2]];
    let depth = dot(d, f);
    if depth <= 0.1 {
        return None;
    }
    let Lens { tan_y: t, shift } = lens(aspect);
    Some((
        [
            dot(d, r) / (depth * t * aspect),
            dot(d, u) / (depth * t) + shift,
        ],
        depth,
    ))
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The pitch at which the view looks level at the horizon.
pub const LEVEL: f64 = FRAC_PI_2;

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(h: f64) -> impl Fn(f64, f64) -> f64 {
        move |_, _| h
    }

    fn view(f: impl FnOnce(&mut MapView)) -> MapView {
        let mut v = MapView {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            distance: 1000.0,
            heading: 0.0,
            pitch: 0.8,
            ..OVERVIEW
        };
        f(&mut v);
        v
    }

    fn close(a: Vec3, b: Vec3, tol: f64) {
        for i in 0..3 {
            assert!((a[i] - b[i]).abs() < tol, "{a:?} vs {b:?}");
        }
    }

    const FORWARD: Axes = Axes {
        forward: 1.0,
        right: 0.0,
        up: 0.0,
        turn: 0.0,
    };

    #[test]
    fn forward_moves_away_along_the_ground_faster_when_higher() {
        // Heading 0 faces north: forward is −z.
        let low = fly(&view(|v| v.distance = 500.0), FORWARD, 0.1);
        let high = fly(&view(|v| v.distance = 5000.0), FORWARD, 0.1);
        assert!(low.z < 0.0);
        assert!(low.x.abs() < 1e-6);
        assert!(high.z.abs() > low.z.abs() * 5.0);
    }

    #[test]
    fn right_strafes_east_and_heading_turns_anticlockwise() {
        assert!(
            fly(
                &view(|_| {}),
                Axes {
                    right: 1.0,
                    ..Axes::default()
                },
                0.1
            )
            .x > 0.0
        );
        // Facing west (heading π/2), forward is −x.
        assert!(fly(&view(|v| v.heading = FRAC_PI_2), FORWARD, 0.1).x < 0.0);
    }

    #[test]
    fn up_zooms_turn_lowers_heading_and_moves_scale_with_dt() {
        let v = view(|_| {});
        assert!(
            fly(
                &v,
                Axes {
                    up: 1.0,
                    ..Axes::default()
                },
                0.1
            )
            .distance
                < v.distance
        );
        assert!(
            fly(
                &v,
                Axes {
                    turn: 1.0,
                    ..Axes::default()
                },
                0.1
            )
            .heading
                < 0.0
        );
        let one = fly(&v, FORWARD, 0.02);
        let two = fly(&v, FORWARD, 0.04);
        assert!((two.z - one.z * 2.0).abs() < 1e-6);
    }

    #[test]
    fn north_faces_north_by_the_nearest_whole_turn() {
        assert_eq!(north(&view(|v| v.heading = 0.4)).heading, 0.0);
        assert!((north(&view(|v| v.heading = TAU + 0.3)).heading - TAU).abs() < 1e-9);
    }

    #[test]
    fn entering_drone_keeps_the_eye_and_the_look_direction() {
        let orbit = view(|v| {
            v.x = 100.0;
            v.z = -200.0;
            v.heading = 0.7;
            v.pitch = 1.1;
        });
        let drone = to_drone(&orbit);
        close(eye(&drone), eye(&orbit), 1e-6);
        close(look_direction(&drone), look_direction(&orbit), 1e-6);
        assert_eq!(drone.distance, DRONE_REACH);
    }

    #[test]
    fn look_turns_round_the_eye_clamps_and_can_look_up() {
        let drone = to_drone(&view(|v| v.pitch = 1.2));
        let turned = look(&drone, 0.5, 0.3);
        close(eye(&turned), eye(&drone), 1e-6);
        assert!((turned.heading - 0.5).abs() < 1e-9);
        assert_eq!(look(&drone, 0.0, 10.0).pitch, DRONE_PITCH_MAX);
        assert_eq!(look(&drone, 0.0, -10.0).pitch, DRONE_PITCH_MIN);
        // Past π/2 the camera looks above the horizon.
        assert!(look_direction(&look(&drone, 0.0, 1.0))[1] > 0.0);
        assert_eq!(turned.damping, damping::LOOK);
    }

    #[test]
    fn forward_flies_along_the_view() {
        let level = to_drone(&view(|v| {
            v.y = 300.0;
            v.pitch = FRAC_PI_2;
        }));
        let y0 = eye(&level)[1];
        let moved = drone_move(
            &level,
            DroneInput {
                forward: 1.0,
                ..DroneInput::default()
            },
            1.0,
            &flat(0.0),
        );
        assert!((eye(&moved)[1] - y0).abs() < 1e-6);
        assert!(eye(&moved)[2] < eye(&level)[2]);
        let diving = to_drone(&view(|v| v.pitch = 0.5));
        let dived = drone_move(
            &diving,
            DroneInput {
                forward: 1.0,
                ..DroneInput::default()
            },
            0.5,
            &flat(0.0),
        );
        assert!(eye(&dived)[1] < eye(&diving)[1]);
    }

    #[test]
    fn speed_follows_height_and_shift_boosts_four_times() {
        assert!(drone_speed(1000.0) > drone_speed(10.0) * 10.0);
        let drone = to_drone(&view(|v| {
            v.y = 300.0;
            v.pitch = FRAC_PI_2;
        }));
        let e = eye(&drone);
        let step = |boost: bool, ground: f64| {
            let moved = drone_move(
                &drone,
                DroneInput {
                    forward: 1.0,
                    boost,
                    ..DroneInput::default()
                },
                0.1,
                &flat(ground),
            );
            (eye(&moved)[2] - e[2]).abs()
        };
        assert!((step(true, 0.0) - step(false, 0.0) * 4.0).abs() < 1e-6);
        // Over a hill the same height above sea is less height above ground: slower.
        assert!(step(false, e[1] - 50.0) < step(false, 0.0));
    }

    #[test]
    fn the_drone_never_goes_below_the_ground_plus_clearance() {
        let mut v = to_drone(&view(|v| {
            v.distance = 30.0;
            v.pitch = 0.3;
        }));
        for _ in 0..50 {
            v = drone_move(
                &v,
                DroneInput {
                    forward: 1.0,
                    right: 0.0,
                    up: -1.0,
                    boost: true,
                },
                0.1,
                &flat(5.0),
            );
        }
        assert!((eye(&v)[1] - (5.0 + DRONE_CLEARANCE)).abs() < 1e-6);
    }

    #[test]
    fn a_ray_meets_the_ground_where_it_should() {
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let hit = ray_ground([0.0, 100.0, 0.0], [0.0, -s, -s], &flat(0.0), 60000.0).unwrap();
        close(hit, [0.0, 0.0, -100.0], 1e-3);
        assert!(ray_ground([0.0, 100.0, 0.0], [0.0, 1.0, 0.0], &flat(0.0), 60000.0).is_none());
    }

    #[test]
    fn leaving_drone_orbits_the_point_looked_at() {
        let drone = to_drone(&view(|v| {
            v.x = 500.0;
            v.z = 500.0;
            v.distance = 800.0;
            v.heading = 0.3;
            v.pitch = 0.9;
        }));
        let orbit = to_orbit(&drone, &flat(0.0));
        close(eye(&orbit), eye(&drone), 1e-3);
        assert!((orbit.heading - 0.3).abs() < 1e-6);
        assert!(orbit.y.abs() < 1e-3);
        // Looking at the sky: a point on the ground ahead instead.
        let sky = to_orbit(&look(&drone, 0.0, 1.2), &flat(0.0));
        assert!(sky.distance > 0.0);
        assert!(sky.y.abs() < 1e-6);
        assert!(sky.pitch.is_finite());
    }

    #[test]
    fn limits_clamp_distance_and_pitch() {
        assert_eq!(
            limit(MapView {
                distance: 1.0,
                ..OVERVIEW
            })
            .distance,
            MIN_DISTANCE
        );
        assert_eq!(
            limit(MapView {
                distance: 1e9,
                ..OVERVIEW
            })
            .distance,
            MAX_DISTANCE
        );
        assert!(
            limit(MapView {
                pitch: 3.0,
                ..OVERVIEW
            })
            .pitch
                < FRAC_PI_2
        );
    }

    #[test]
    fn zoom_at_keeps_the_anchor_fixed() {
        let v = MapView {
            x: 0.0,
            z: 0.0,
            distance: 1000.0,
            ..OVERVIEW
        };
        let next = zoom_at(&v, 0.5, Some([200.0, 0.0, 100.0]));
        assert_eq!(next.distance, 500.0);
        assert!((next.x - 100.0).abs() < 1e-6 && (next.z - 50.0).abs() < 1e-6);
        assert_eq!(next.damping, damping::ZOOM);
    }

    #[test]
    fn pan_moves_the_target_by_the_drag() {
        let next = pan(
            &MapView {
                x: 0.0,
                z: 0.0,
                ..OVERVIEW
            },
            [10.0, 20.0],
            [4.0, 5.0],
        );
        assert_eq!([next.x, next.z], [6.0, 15.0]);
    }

    #[test]
    fn the_eye_sits_above_the_target_at_the_view_distance() {
        let [x, y, z] = eye(&MapView {
            x: 0.0,
            z: 0.0,
            distance: 1000.0,
            pitch: 0.6,
            ..OVERVIEW
        });
        assert!(((x * x + y * y + z * z).sqrt() - 1000.0).abs() < 1e-6);
        assert!(y > 0.0);
    }

    #[test]
    fn hash_round_trips() {
        let v = MapView {
            x: 1500.0,
            z: -800.0,
            distance: 2400.0,
            heading: 0.7,
            pitch: 1.1,
            ..OVERVIEW
        };
        let (back, hours) = from_hash(&to_hash(&v, 18.25)).unwrap();
        assert!((hours - 18.25).abs() < 1e-6);
        assert_eq!(back.x, 1500.0);
        assert!((back.heading - 0.7).abs() < 1e-6);
        assert!(from_hash("#nonsense").is_none());
    }

    #[test]
    fn a_phone_sees_wider_with_the_target_above_centre() {
        let landscape = lens(1.6);
        assert_eq!(landscape.shift, 0.0);
        assert!((landscape.tan_y - (FOV_DEGREES.to_radians() / 2.0).tan()).abs() < 1e-12);
        let phone = lens(390.0 / 844.0);
        assert!(phone.tan_y > landscape.tan_y && phone.shift > 0.1);
        // The target lands above the centre, and rays and projection agree.
        let v = DOWNTOWN;
        let aspect = 390.0 / 844.0;
        let ([nx, ny], _) = project(&v, aspect, target(&v)).unwrap();
        assert!(nx.abs() < 1e-9 && (ny - phone.shift).abs() < 1e-9);
        for (x, y) in [(0.3, -0.6), (-0.8, 0.7)] {
            let (e, d) = screen_ray(&v, aspect, x, y);
            let p = [
                e[0] + d[0] * 500.0,
                e[1] + d[1] * 500.0,
                e[2] + d[2] * 500.0,
            ];
            let ([px, py], _) = project(&v, aspect, p).unwrap();
            assert!((px - x).abs() < 1e-9 && (py - y).abs() < 1e-9);
        }
    }

    #[test]
    fn easing_converges_at_any_frame_rate() {
        let from = OVERVIEW;
        let to = MapView {
            x: 1000.0,
            distance: 500.0,
            heading: 0.5,
            damping: damping::DRAG,
            ..OVERVIEW
        };
        let (mut a, mut b) = (from, from);
        for _ in 0..60 {
            a = ease(&a, &to, 1.0 / 60.0);
        }
        for _ in 0..120 {
            b = ease(&b, &to, 1.0 / 120.0);
        }
        assert!((a.x - b.x).abs() < 1e-6 && (a.distance - b.distance).abs() < 1e-6);
        assert!(settled(&a, &to));
    }

    #[test]
    fn the_centre_of_the_screen_meets_the_target() {
        let v = MapView {
            x: 120.0,
            z: -40.0,
            distance: 900.0,
            pitch: 0.9,
            heading: 0.4,
            ..OVERVIEW
        };
        let hit = ground_point(&v, 1.6, 0.0, 0.0, 0.0).unwrap();
        close(hit, [120.0, 0.0, -40.0], 1e-6);
        let (ndc, _) = project(&v, 1.6, [120.0, 0.0, -40.0]).unwrap();
        assert!(ndc[0].abs() < 1e-9 && ndc[1].abs() < 1e-9);
    }
}
