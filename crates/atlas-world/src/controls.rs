//! World gestures (port of `src/world/controls.ts`), as state the app keeps and handlers it
//! attaches to the world's effect slot.
//!
//! Orbit (the default): a drag moves the ground, a right or modified drag turns and tilts, the
//! wheel and a pinch zoom at the pointer, a twist turns, a double click flies in, and the keyboard
//! flies (WASD or arrows, Q/E turn, R/F or +/- zoom, Shift faster, N north). Drone (V): a drag
//! looks around, WASD flies along the view, Space/E up, C/Q down, Shift boosts, the wheel nudges.
//!
//! Every gesture is measured against the rendered camera and the ground, and becomes a pure
//! camera function call (`camera.rs`). Held keys ease in and out ([`approach`]), so the camera
//! accelerates smoothly; [`WorldControls::tick`] advances them and eases the rendered camera
//! toward the wanted one each frame.

use std::collections::BTreeSet;
use std::f64::consts::PI;

use rune::{Drag, Key, KeyEvent, MagnifyEvent, Phase, RotateEvent, WheelEvent};

use crate::camera::{self, Axes, DroneInput, MapView, Vec3};
use crate::ground::Ground;

/// Orbit keys go this much faster with Shift; the drone boosts (`drone_move`).
pub const ORBIT_BOOST: f64 = 3.0;
/// How fast held keys ease in and out, per second.
const RATE_IN: f64 = 7.0;
const RATE_OUT: f64 = 9.0;

/// Eases `current` toward `target` over `dt` seconds at `rate` per second: frame-rate independent.
pub fn approach(current: f64, target: f64, dt: f64, rate: f64) -> f64 {
    target + (current - target) * (-rate * dt).exp()
}

/// Eases each axis of `speed` toward `want` × `boost` over `dt` seconds, in place; an axis let go
/// settles to exactly 0. Whether anything still moves.
pub fn ease_axes(speed: &mut Axes, want: Axes, boost: f64, dt: f64) -> bool {
    let mut moving = false;
    for (s, w) in [
        (&mut speed.forward, want.forward),
        (&mut speed.right, want.right),
        (&mut speed.up, want.up),
        (&mut speed.turn, want.turn),
    ] {
        let target = w * boost;
        *s = approach(
            *s,
            target,
            dt,
            if target == 0.0 { RATE_OUT } else { RATE_IN },
        );
        if target == 0.0 && s.abs() < 0.003 {
            *s = 0.0;
        }
        moving |= *s != 0.0;
    }
    moving
}

#[derive(Clone, Copy)]
enum Axis {
    Forward,
    Right,
    Up,
    Turn,
}

/// Which key (by `KeyboardEvent.code` name, so WASD is where it is) drives which axis, and which way.
fn orbit_key(code: &str) -> Option<(Axis, f64)> {
    Some(match code {
        "KeyW" | "ArrowUp" => (Axis::Forward, 1.0),
        "KeyS" | "ArrowDown" => (Axis::Forward, -1.0),
        "KeyD" | "ArrowRight" => (Axis::Right, 1.0),
        "KeyA" | "ArrowLeft" => (Axis::Right, -1.0),
        "KeyR" | "Equal" | "NumpadAdd" => (Axis::Up, 1.0),
        "KeyF" | "Minus" | "NumpadSubtract" => (Axis::Up, -1.0),
        "KeyE" => (Axis::Turn, 1.0),
        "KeyQ" => (Axis::Turn, -1.0),
        _ => return None,
    })
}

fn drone_key(code: &str) -> Option<(Axis, f64)> {
    Some(match code {
        "KeyW" | "ArrowUp" => (Axis::Forward, 1.0),
        "KeyS" | "ArrowDown" => (Axis::Forward, -1.0),
        "KeyD" | "ArrowRight" => (Axis::Right, 1.0),
        "KeyA" | "ArrowLeft" => (Axis::Right, -1.0),
        "Space" | "KeyE" | "KeyR" => (Axis::Up, 1.0),
        "KeyC" | "KeyQ" | "KeyF" => (Axis::Up, -1.0),
        _ => return None,
    })
}

/// The axes held keys ask for.
pub fn key_axes<'a>(held: impl IntoIterator<Item = &'a str>, drone: bool) -> Axes {
    let mut axes = Axes::default();
    for code in held {
        let Some((axis, sign)) = (if drone {
            drone_key(code)
        } else {
            orbit_key(code)
        }) else {
            continue;
        };
        let slot = match axis {
            Axis::Forward => &mut axes.forward,
            Axis::Right => &mut axes.right,
            Axis::Up => &mut axes.up,
            Axis::Turn => &mut axes.turn,
        };
        *slot = (*slot + sign).clamp(-1.0, 1.0);
    }
    axes
}

/// The code name of a Rune key, as the key maps above know it.
pub fn key_code(key: &Key) -> Option<&'static str> {
    Some(match key {
        Key::Up => "ArrowUp",
        Key::Down => "ArrowDown",
        Key::Left => "ArrowLeft",
        Key::Right => "ArrowRight",
        Key::Text(t) => match t.to_ascii_lowercase().as_str() {
            "w" => "KeyW",
            "a" => "KeyA",
            "s" => "KeyS",
            "d" => "KeyD",
            "q" => "KeyQ",
            "e" => "KeyE",
            "r" => "KeyR",
            "f" => "KeyF",
            "c" => "KeyC",
            "v" => "KeyV",
            "n" => "KeyN",
            " " => "Space",
            "=" | "+" => "Equal",
            "-" | "_" => "Minus",
            _ => return None,
        },
        _ => return None,
    })
}

/// Orbit or free flight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Orbit,
    Drone,
}

/// What a drag is doing, from its press to its release.
#[derive(Clone, Copy, Debug)]
struct DragState {
    /// The ground height the drag holds the finger to.
    anchor: f64,
    /// Turning and tilting rather than moving.
    turning: bool,
    last: [f64; 2],
    last_time: f64,
    /// Ground velocity, metres per second (scene x, z), smoothed.
    velocity: [f64; 2],
}

/// A tap the app may act on (open a label, a building card), in slot points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tap {
    pub x: f64,
    pub y: f64,
}

/// The world camera's state: the view the gestures want, the view drawn, the mode, the hour, and
/// what the keys and pointer are doing. The app keeps one in its state and hands it to the
/// renderer every frame.
#[derive(Clone)]
pub struct WorldControls {
    /// Where gestures want the camera.
    pub wanted: MapView,
    /// Where the camera is drawn this frame (eases toward `wanted`).
    pub rendered: MapView,
    pub mode: Mode,
    /// Local solar time, 0 … 24.
    pub hours: f64,
    /// The slot's size in points, as last laid out.
    pub viewport: [f64; 2],
    /// Ground heights under the camera, shared with the renderer.
    pub ground: Ground,
    /// The last tap on the slot that was not a gesture, for the app to resolve.
    pub tapped: Option<Tap>,
    held: BTreeSet<&'static str>,
    shift: bool,
    speed: Axes,
    drag: Option<DragState>,
}

impl WorldControls {
    pub fn new(view: MapView, hours: f64, ground: Ground) -> WorldControls {
        WorldControls {
            wanted: view,
            rendered: view,
            mode: Mode::Orbit,
            hours: hours.rem_euclid(24.0),
            viewport: [1280.0, 800.0],
            ground,
            tapped: None,
            held: BTreeSet::new(),
            shift: false,
            speed: Axes::default(),
            drag: None,
        }
    }

    /// Opens at a `#x,z,distance,heading,pitch,hours` hash, or `fallback` at `hours`.
    pub fn from_hash(hash: &str, fallback: MapView, hours: f64, ground: Ground) -> WorldControls {
        let (view, hours) = camera::from_hash(hash).unwrap_or((fallback, hours));
        WorldControls::new(view, hours, ground)
    }

    /// The URL hash for the view and hour, for sharing.
    pub fn hash(&self) -> String {
        camera::to_hash(&self.shareable(), self.hours)
    }

    /// The orbit view to share or hand to the 2D map: in drone mode, the ground under the eye seen
    /// from its height.
    pub fn shareable(&self) -> MapView {
        if self.mode == Mode::Orbit {
            return self.wanted;
        }
        let [x, y, z] = camera::eye(&self.wanted);
        let height = y - self.ground.at(x, z);
        MapView {
            x,
            y: 0.0,
            z,
            distance: (height * 1.5).max(60.0),
            pitch: self.wanted.pitch.min(1.2),
            ..self.wanted
        }
    }

    pub fn drone(&self) -> bool {
        self.mode == Mode::Drone
    }

    fn aspect(&self) -> f64 {
        self.viewport[0] / self.viewport[1].max(1.0)
    }

    /// Normalised device coords of a slot point.
    fn ndc(&self, x: f64, y: f64) -> [f64; 2] {
        [
            x / self.viewport[0].max(1.0) * 2.0 - 1.0,
            1.0 - y / self.viewport[1].max(1.0) * 2.0,
        ]
    }

    /// Where the ray under slot point (x, y) meets the plane at `height`.
    pub fn ground_point(&self, x: f64, y: f64, height: f64) -> Option<Vec3> {
        let [nx, ny] = self.ndc(x, y);
        camera::ground_point(&self.rendered, self.aspect(), nx, ny, height)
    }

    /// The ground under slot point (x, y): a first guess on the sea plane, refined once with the
    /// terrain there.
    pub fn pick_ground(&self, x: f64, y: f64) -> Option<Vec3> {
        let first = self.ground_point(x, y, 0.0)?;
        let h = self.ground.at(first[0], first[2]);
        self.ground_point(x, y, h).or(Some(first))
    }

    /// The ray from the eye under slot point (x, y), for picking.
    pub fn ray(&self, x: f64, y: f64) -> (Vec3, Vec3) {
        let [nx, ny] = self.ndc(x, y);
        camera::screen_ray(&self.rendered, self.aspect(), nx, ny)
    }

    /// Sets the hour of the day.
    pub fn set_hours(&mut self, hours: f64) {
        self.hours = hours.rem_euclid(24.0);
    }

    /// Flies to a view (a preset, a search hit).
    pub fn go(&mut self, view: MapView) {
        if self.mode == Mode::Drone {
            self.mode = Mode::Orbit;
        }
        self.wanted = camera::limit(view);
    }

    /// Into drone mode or back to orbit (the V key).
    pub fn toggle_drone(&mut self) {
        self.held.clear();
        self.speed = Axes::default();
        match self.mode {
            Mode::Orbit => {
                self.mode = Mode::Drone;
                self.wanted = camera::to_drone(&self.rendered);
            }
            Mode::Drone => {
                self.mode = Mode::Orbit;
                let ground = self.ground.clone();
                self.wanted = camera::to_orbit(&self.rendered, &|x, z| ground.at(x, z));
            }
        }
    }

    /* ------------------------------------------------------------ pointer */

    /// A drag on the slot (`El::on_drag`). `secondary` is a right-button drag (turn and tilt).
    pub fn on_drag(&mut self, d: &Drag, secondary: bool) {
        self.viewport = [f64::from(d.w).max(1.0), f64::from(d.h).max(1.0)];
        let (x, y) = (f64::from(d.x), f64::from(d.y));
        match d.phase {
            Phase::Down => self.drag_down(
                x,
                y,
                secondary || d.press_mods.shift || d.press_mods.ctrl || d.press_mods.alt,
            ),
            Phase::Move => self.drag_move(x, y, d.time),
            Phase::Up => self.drag_up(d, x, y),
        }
    }

    fn drag_down(&mut self, x: f64, y: f64, turning: bool) {
        let anchor = if self.drone() {
            0.0
        } else {
            self.pick_ground(x, y).map_or(0.0, |p| p[1])
        };
        self.drag = Some(DragState {
            anchor,
            turning: turning && !self.drone(),
            last: [x, y],
            last_time: f64::NAN,
            velocity: [0.0; 2],
        });
    }

    fn drag_move(&mut self, x: f64, y: f64, time: f64) {
        let Some(mut state) = self.drag else { return };
        let [px, py] = state.last;
        state.last = [x, y];
        let (w, h) = (self.viewport[0], self.viewport[1]);
        if self.drone() {
            // A drag looks: the world follows the finger, as in Street View.
            let k = PI / w.max(320.0);
            self.wanted = camera::look(&self.wanted, (x - px) * k, (y - py) * k);
        } else if state.turning {
            self.wanted = camera::tilt(
                &camera::rotate(&self.wanted, -(x - px) / w * PI * 1.2),
                (y - py) / h * 1.6,
            );
        } else if let (Some(from), Some(to)) = (
            self.ground_point(px, py, state.anchor),
            self.ground_point(x, y, state.anchor),
        ) {
            self.wanted = camera::pan(&self.wanted, [from[0], from[2]], [to[0], to[2]]);
            let dt = if state.last_time.is_finite() {
                (time - state.last_time).max(1e-3)
            } else {
                1.0 / 60.0
            };
            let k = 0.35;
            state.velocity = [
                state.velocity[0] * (1.0 - k) + (from[0] - to[0]) / dt * k,
                state.velocity[1] * (1.0 - k) + (from[2] - to[2]) / dt * k,
            ];
        }
        state.last_time = time;
        self.drag = Some(state);
    }

    fn drag_up(&mut self, d: &Drag, x: f64, y: f64) {
        let Some(state) = self.drag.take() else {
            return;
        };
        let still = (f64::from(d.x - d.start_x)).hypot(f64::from(d.y - d.start_y)) < 8.0;
        if still && !state.turning {
            self.tap(x, y, d.clicks);
            return;
        }
        // A drag let go while still moving carries on (orbit only).
        let fresh = state.last_time.is_finite() && d.time - state.last_time < 0.08;
        if !self.drone()
            && !state.turning
            && fresh
            && state.velocity[0].hypot(state.velocity[1]) > 2.0
        {
            self.wanted = camera::fling(&self.wanted, state.velocity);
        }
    }

    /// A press that hardly moved: a double tap flies in (orbit); otherwise the app resolves it.
    fn tap(&mut self, x: f64, y: f64, clicks: u32) {
        if clicks >= 2 && !self.drone() {
            if let Some(anchor) = self.pick_ground(x, y) {
                self.wanted = camera::fly_to(&self.wanted, anchor, camera::FlyTo::default());
            }
            return;
        }
        self.tapped = Some(Tap { x, y });
    }

    /// The wheel over the slot (`El::on_wheel`): zoom at the pointer, or nudge the drone.
    pub fn on_wheel(&mut self, e: &WheelEvent) -> bool {
        // Rune's dy moves content down; the DOM's deltaY (scrolling toward the user) is its opposite.
        let delta = f64::from(-e.dy);
        if self.drone() {
            let input = DroneInput {
                forward: (-delta / 100.0).clamp(-1.0, 1.0),
                boost: e.mods.shift,
                ..DroneInput::default()
            };
            let ground = self.ground.clone();
            self.wanted = camera::drone_move(&self.wanted, input, 0.12, &|x, z| ground.at(x, z));
            return true;
        }
        // Scrolling toward the user (positive deltaY) zooms out.
        let factor = (delta * 0.0016).exp();
        let anchor = self.pick_ground(f64::from(e.x), f64::from(e.y));
        self.wanted = camera::zoom_at(&self.wanted, factor, anchor);
        true
    }

    /// A pinch over the slot (`El::on_magnify`): zoom at its centre.
    pub fn on_magnify(&mut self, e: &MagnifyEvent) -> bool {
        let factor = 1.0 / (1.0 + f64::from(e.delta)).max(0.05);
        if self.drone() {
            let up = (1.0 - factor) * 3.0;
            let ground = self.ground.clone();
            self.wanted = camera::drone_move(
                &self.wanted,
                DroneInput {
                    forward: up,
                    ..DroneInput::default()
                },
                0.12,
                &|x, z| ground.at(x, z),
            );
            return true;
        }
        let anchor = self.pick_ground(f64::from(e.x), f64::from(e.y));
        self.wanted = camera::zoom_at(&self.wanted, factor, anchor);
        true
    }

    /// A two-finger twist (`El::on_rotate`): positive degrees turn anticlockwise.
    pub fn on_rotate(&mut self, e: &RotateEvent) -> bool {
        if self.drone() {
            return false;
        }
        self.wanted = camera::rotate(&self.wanted, f64::from(e.degrees).to_radians());
        true
    }

    /* ------------------------------------------------------------ keys */

    /// A key press over the world (`El::on_key`): held movement keys, V for drone, N for north.
    /// Returns whether the world took it.
    pub fn on_key(&mut self, e: &KeyEvent) -> bool {
        self.shift = e.mods.shift;
        if e.mods.cmd || e.mods.ctrl || e.mods.alt {
            return false;
        }
        let Some(code) = key_code(&e.key) else {
            return false;
        };
        match code {
            "KeyV" => self.toggle_drone(),
            "KeyN" if !self.drone() => self.wanted = camera::north(&self.wanted),
            _ if key_axes([code], self.drone()) != Axes::default() => {
                self.held.insert(code);
            }
            _ => return false,
        }
        true
    }

    /// A key release (`El::on_key_up`).
    pub fn on_key_up(&mut self, e: &KeyEvent) -> bool {
        self.shift = e.mods.shift;
        let Some(code) = key_code(&e.key) else {
            return false;
        };
        self.held.remove(code)
    }

    /// Lets go of every key (focus lost).
    pub fn release_keys(&mut self) {
        self.held.clear();
        self.shift = false;
    }

    /* ------------------------------------------------------------ frames */

    /// Advances held keys and eases the drawn camera toward the wanted one for `dt` seconds.
    /// Whether the camera still moves (keep drawing frames).
    pub fn tick(&mut self, dt: f64) -> bool {
        let dt = dt.clamp(0.0, 0.1);
        let want = key_axes(self.held.iter().copied(), self.drone());
        let boost = if !self.drone() && self.shift {
            ORBIT_BOOST
        } else {
            1.0
        };
        let keys = ease_axes(&mut self.speed, want, boost, dt);
        if keys {
            self.fly_keys(dt);
        }
        if self.drone() {
            self.keep_above_ground();
        }
        let next = camera::ease(&self.rendered, &self.wanted, dt);
        let moving = !camera::settled(&next, &self.wanted);
        self.rendered = if moving { next } else { self.wanted };
        keys || moving
    }

    fn fly_keys(&mut self, dt: f64) {
        let s = self.speed;
        if self.drone() {
            let ground = self.ground.clone();
            let input = DroneInput {
                forward: s.forward,
                right: s.right,
                up: s.up,
                boost: self.shift,
            };
            self.wanted = camera::drone_move(&self.wanted, input, dt, &|x, z| ground.at(x, z));
        } else {
            self.wanted = camera::fly(&self.wanted, s, dt);
        }
    }

    /// Tiles arriving can raise the ground under a resting drone: lift it clear.
    fn keep_above_ground(&mut self) {
        let e = camera::eye(&self.wanted);
        let floor = self.ground.at(e[0], e[2]) + camera::DRONE_CLEARANCE;
        if e[1] < floor {
            self.wanted = camera::drone_at(
                [e[0], floor, e[2]],
                self.wanted.heading,
                self.wanted.pitch,
                self.wanted.damping,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_keys_ease_in_and_out_at_any_frame_rate() {
        assert_eq!(approach(0.0, 1.0, 0.0, 7.0), 0.0);
        assert!((approach(0.0, 1.0, 10.0, 7.0) - 1.0).abs() < 1e-6);
        // Two half steps land where one whole step does.
        let two = approach(approach(0.0, 1.0, 0.05, 7.0), 1.0, 0.05, 7.0);
        assert!((two - approach(0.0, 1.0, 0.1, 7.0)).abs() < 1e-9);
    }

    #[test]
    fn axes_ease_toward_the_keys_boosted_and_settle() {
        let mut speed = Axes::default();
        let want = Axes {
            forward: 1.0,
            ..Axes::default()
        };
        assert!(ease_axes(&mut speed, want, 3.0, 0.05));
        assert!(speed.forward > 0.0);
        for _ in 0..100 {
            ease_axes(&mut speed, want, 3.0, 0.05);
        }
        assert!((speed.forward - 3.0).abs() < 1e-3);
        let mut moving = true;
        for _ in 0..200 {
            if !moving {
                break;
            }
            moving = ease_axes(&mut speed, Axes::default(), 1.0, 0.05);
        }
        assert!(!moving);
        assert_eq!(speed.forward, 0.0);
    }

    #[test]
    fn keys_map_to_axes_by_mode() {
        assert_eq!(
            key_axes(["KeyW", "KeyD"], false),
            Axes {
                forward: 1.0,
                right: 1.0,
                up: 0.0,
                turn: 0.0
            }
        );
        assert_eq!(key_axes(["KeyE"], false).turn, 1.0);
        assert_eq!(key_axes(["KeyE"], true).up, 1.0);
        assert_eq!(key_axes(["Space", "KeyR"], true).up, 1.0);
        assert_eq!(key_axes(["KeyW", "KeyS"], true).forward, 0.0);
        assert_eq!(key_axes(["KeyC"], true).up, -1.0);
        assert_eq!(key_code(&Key::Text("W".into())), Some("KeyW"));
        assert_eq!(key_code(&Key::Up), Some("ArrowUp"));
    }

    fn key(text: &str) -> KeyEvent {
        KeyEvent {
            key: Key::Text(text.into()),
            mods: Default::default(),
        }
    }

    #[test]
    fn a_held_key_flies_and_letting_go_settles() {
        let mut c = WorldControls::new(
            MapView {
                distance: 1000.0,
                ..camera::OVERVIEW
            },
            12.0,
            Ground::default(),
        );
        assert!(c.on_key(&key("w")));
        for _ in 0..30 {
            c.tick(1.0 / 60.0);
        }
        assert!(c.wanted.z < -10.0, "flew north: {}", c.wanted.z);
        assert!(c.on_key_up(&key("w")));
        let mut frames = 0;
        while c.tick(1.0 / 60.0) && frames < 2000 {
            frames += 1;
        }
        assert!(frames < 2000, "the camera comes to rest");
        assert_eq!(c.rendered, c.wanted);
    }

    #[test]
    fn v_toggles_drone_keeping_the_eye() {
        let mut c = WorldControls::new(
            MapView {
                distance: 800.0,
                pitch: 1.0,
                ..camera::OVERVIEW
            },
            12.0,
            Ground::default(),
        );
        let before = camera::eye(&c.rendered);
        assert!(c.on_key(&key("v")));
        assert!(c.drone());
        let after = camera::eye(&c.wanted);
        for i in 0..3 {
            assert!((before[i] - after[i]).abs() < 1e-6);
        }
        assert!(c.on_key(&key("v")));
        assert!(!c.drone());
        assert!(c.wanted.distance > 100.0);
    }
}
