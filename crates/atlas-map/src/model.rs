//! The map's state in the app: the scene, the camera and what the pointer is doing. Gestures
//! arrive as plain calls (`press`, `drag_to`, `release`, `wheel`, `magnify`, `rotate`, `hover`),
//! which `view::map_view` wires to Rune's element handlers; animations advance in `step`, which
//! the app calls from its `poll`. Everything here is testable without a GPU or a window.

use std::cell::RefCell;
use std::f64::consts::PI;
use std::rc::Rc;
use std::sync::Arc;

use crate::basemap::Basemap;
use crate::camera::{Bounds, Camera, Padding, angle_delta, scale_at};
use crate::labels::{self, Label, LabelFades};
use crate::layout::{FrameLayout, Hit, declutter, markers, pick};
use crate::scene::{MapScene, PointIndex};

/// Pan glide: the velocity keeps this fraction of itself every millisecond (UIScrollView's normal rate).
const PAN_RATE: f64 = 0.998;
/// A press that moves less than this (CSS px) is a tap.
const TAP_SLOP: f64 = 4.0;
/// Wheel zoom per pixel of scroll (and per notch of 100).
const WHEEL_ZOOM: f64 = 0.0028;
/// Turn and tilt per pixel of a secondary drag.
const TURN_PER_PX: f64 = 0.006;
const TILT_PER_PX: f64 = 0.006;

/// What the map tells the app.
#[derive(Clone, Debug, PartialEq)]
pub enum MapEvent {
    /// A tap: what it hit, if anything, and the ground point (game metres).
    Tap { hit: Option<Hit>, x: f64, y: f64 },
    /// The pointer moved onto or off a mark.
    Hover(Option<Hit>),
    /// The camera came to rest after a gesture or an animation.
    MoveEnd,
}

/// What a drag does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DragMode {
    /// The ground follows the pointer.
    Pan,
    /// Horizontal travel turns the map, vertical travel tilts it (secondary button or a modifier).
    Turn,
}

#[derive(Clone, Copy, Debug)]
struct Grab {
    mode: DragMode,
    /// The ground point under the press (pan), and where the press was.
    ground: [f64; 2],
    start: [f64; 2],
    camera: Camera,
    moved: bool,
}

/// An animated move to a camera.
#[derive(Clone, Copy, Debug)]
struct Flight {
    from: Camera,
    to: Camera,
    /// Seconds; starts on the first `step` after it is asked for.
    start: Option<f64>,
    duration: f64,
    /// Zoom levels the flight backs out by mid-way over a long distance.
    bump: f64,
}

/// Pan momentum after a release, CSS px per millisecond.
#[derive(Clone, Copy, Debug)]
struct Fling {
    vx: f64,
    vy: f64,
    last: Option<f64>,
}

/// The map's state: put one in the app's state and hand `map_view` a lens to it.
pub struct MapModel {
    pub scene: MapScene,
    pub camera: Camera,
    /// Space the page draws over the map (fits and fly-tos keep clear of it).
    pub padding: Padding,
    /// The mark under the mouse.
    pub hovered: Option<Hit>,
    events: Vec<MapEvent>,
    grab: Option<Grab>,
    flight: Option<Flight>,
    fling: Option<Fling>,
    /// The camera has been placed (a fit or a jump), so a resize keeps it.
    placed: bool,
    index: RefCell<Option<Rc<PointIndex>>>,
    /// What labels showed last frame and how far each has faded.
    labels: RefCell<LabelFades>,
}

impl Default for MapModel {
    fn default() -> Self {
        MapModel::new(MapScene::default())
    }
}

impl MapModel {
    pub fn new(scene: MapScene) -> MapModel {
        MapModel {
            scene,
            camera: Camera::default(),
            padding: Padding::default(),
            hovered: None,
            events: Vec::new(),
            grab: None,
            flight: None,
            fling: None,
            placed: false,
            index: RefCell::new(None),
            labels: RefCell::default(),
        }
    }

    /// Hands over the basemap and, the first time, fits the island in view.
    pub fn set_basemap(&mut self, basemap: Arc<Basemap>) {
        self.scene.basemap = Some(basemap);
        self.place();
    }

    /// The events since the last call.
    pub fn take_events(&mut self) -> Vec<MapEvent> {
        std::mem::take(&mut self.events)
    }

    /// The point grid, rebuilt when the points change.
    pub fn index(&self) -> Rc<PointIndex> {
        let mut slot = self.index.borrow_mut();
        match slot.as_ref() {
            Some(index) if index.is_for(&self.scene.points) => Rc::clone(index),
            _ => Rc::clone(slot.insert(Rc::new(PointIndex::new(&self.scene.points)))),
        }
    }

    /// This view's results discs and decluttered highlights.
    pub fn layout(&self) -> FrameLayout {
        let markers = markers(&self.scene, &self.camera);
        let hidden = declutter(&self.scene, &self.camera, &markers);
        FrameLayout { markers, hidden }
    }

    /// The labels to draw this frame: placed (keeping last frame's where they still fit) and
    /// fading in or out.
    pub fn labels(&self, layout: &FrameLayout) -> Vec<Label> {
        let mut fades = self.labels.borrow_mut();
        let placed = labels::layout(
            &self.scene,
            &self.index(),
            &self.camera,
            layout,
            Some(&fades),
        );
        fades.update(placed, &self.camera)
    }

    /// What lies under CSS pixel (x, y), within `slack` px.
    pub fn pick(&self, x: f64, y: f64, slack: f64) -> Option<Hit> {
        let layout = self.layout();
        pick(
            &self.scene,
            &self.index(),
            &self.camera,
            &layout.hidden,
            &layout.markers,
            [x, y],
            slack,
        )
    }

    /// Whether a gesture, a glide or a flight is moving the camera.
    pub fn is_moving(&self) -> bool {
        self.grab.is_some_and(|g| g.moved) || self.flight.is_some() || self.fling.is_some()
    }

    // ------------------------------------------------------------ viewport and limits

    /// The slot's size in CSS px.
    pub fn resize(&mut self, width: f64, height: f64) {
        if (width - self.camera.width).abs() < 0.01 && (height - self.camera.height).abs() < 0.01 {
            return;
        }
        self.camera = self.camera.sized(width, height);
        self.place();
    }

    /// Fits the island the first time both the basemap and a real viewport are here.
    fn place(&mut self) {
        if self.placed || self.camera.width < 2.0 {
            return;
        }
        let Some(b) = self.scene.basemap.as_ref().map(|b| b.bounds) else {
            return;
        };
        self.camera = self.camera.fit(&b, self.padding, 19.5);
        self.placed = true;
    }

    fn clamp(&self, camera: Camera) -> Camera {
        match self.scene.limits() {
            Some(b) => camera.clamp_to(&b),
            None => camera,
        }
    }

    // ------------------------------------------------------------ commands

    /// Straight to a camera.
    pub fn jump(&mut self, camera: Camera) {
        self.stop();
        self.camera = self.clamp(camera.sized(self.camera.width, self.camera.height));
        self.placed = true;
    }

    /// Flies to centre (x, y) at `zoom` in the padded view, over `seconds`.
    pub fn fly_to(&mut self, x: f64, y: f64, zoom: f64, seconds: f64) {
        let c = self.camera;
        let to = c.centred(x, y, zoom, self.padding, c.pitch, c.bearing);
        self.animate(to, seconds);
    }

    /// Flies to the view that fits `bounds` (grown by `margin` metres), no closer than `max_zoom`.
    pub fn fit(&mut self, bounds: &Bounds, margin: f64, max_zoom: f64, seconds: f64) {
        let to = self
            .camera
            .fit(&bounds.grow(margin), self.padding, max_zoom)
            .with_pitch(self.camera.pitch);
        self.animate(to, seconds);
    }

    /// Zooms by `delta` levels around CSS pixel `around`, over `seconds`.
    pub fn zoom_by(&mut self, delta: f64, around: [f64; 2], seconds: f64) {
        let base = self.flight.map_or(self.camera, |f| f.to);
        let to = base.zoom_around(delta, around[0], around[1]);
        self.animate(to, seconds);
    }

    /// Turns the map so `bearing` (radians clockwise from north) is up.
    pub fn set_bearing(&mut self, bearing: f64, seconds: f64) {
        let base = self.flight.map_or(self.camera, |f| f.to);
        self.animate(base.with_bearing(bearing), seconds);
    }

    /// Tilts to `pitch` radians (0 is straight down).
    pub fn set_pitch(&mut self, pitch: f64, seconds: f64) {
        let base = self.flight.map_or(self.camera, |f| f.to);
        self.animate(base.with_pitch(pitch), seconds);
    }

    fn animate(&mut self, to: Camera, seconds: f64) {
        self.fling = None;
        let from = self.camera;
        let to = self.clamp(to);
        let dist_px =
            (to.x - from.x).hypot(to.y - from.y) * scale_at(from.zoom).min(scale_at(to.zoom));
        let bump = (dist_px / from.width.max(1.0)).log2().clamp(0.0, 2.5);
        self.flight = Some(Flight {
            from,
            to,
            start: None,
            duration: (seconds * (1.0 + bump * 0.15)).max(1e-3),
            bump,
        });
        self.placed = true;
    }

    fn stop(&mut self) {
        self.flight = None;
        self.fling = None;
    }

    /// Advances a flight or a glide to `now` (seconds, any steady clock); true while still moving.
    pub fn step(&mut self, now: f64) -> bool {
        let fading = self.labels.get_mut().advance(now);
        if let Some(f) = self.flight.as_mut() {
            let start = *f.start.get_or_insert(now);
            let k = ((now - start) / f.duration).clamp(0.0, 1.0);
            let f = *f;
            self.camera = flight_at(&f, ease(k));
            if k >= 1.0 {
                self.flight = None;
                self.events.push(MapEvent::MoveEnd);
            }
            return true;
        }
        let Some(fling) = self.fling.as_mut() else {
            return fading;
        };
        let last = fling.last.replace(now).unwrap_or(now - 1.0 / 60.0);
        // A stale clock (the first frame after rest) steps one frame, not the whole pause.
        let dt = match (now - last) * 1000.0 {
            ms if ms > 100.0 => 1000.0 / 60.0,
            ms => ms.max(0.0),
        };
        let travel = |v: f64| v * (PAN_RATE.powf(dt) - 1.0) / PAN_RATE.ln();
        let (dx, dy) = (travel(fling.vx), travel(fling.vy));
        fling.vx *= PAN_RATE.powf(dt);
        fling.vy *= PAN_RATE.powf(dt);
        let done = fling.vx.hypot(fling.vy) < 0.012;
        self.camera = self.clamp(self.camera.pan_by(dx, dy));
        if done {
            self.fling = None;
            self.events.push(MapEvent::MoveEnd);
        }
        !done || fading
    }

    // ------------------------------------------------------------ gestures

    /// A press at CSS pixel (x, y); `turn` for a secondary button or a turning modifier.
    pub fn press(&mut self, x: f64, y: f64, turn: bool) {
        // A press catches the map mid-glide, like a thumb on a spinning list.
        self.stop();
        let mode = if turn { DragMode::Turn } else { DragMode::Pan };
        self.grab = Some(Grab {
            mode,
            ground: self.camera.unproject(x, y),
            start: [x, y],
            camera: self.camera,
            moved: false,
        });
    }

    /// The pointer moved to (x, y) while pressed.
    pub fn drag_to(&mut self, x: f64, y: f64) {
        let Some(grab) = self.grab.as_mut() else {
            return;
        };
        let (dx, dy) = (x - grab.start[0], y - grab.start[1]);
        grab.moved |= dx.hypot(dy) > TAP_SLOP;
        if !grab.moved {
            return;
        }
        let grab = *grab;
        self.hovered = None;
        self.camera = match grab.mode {
            DragMode::Pan => {
                self.clamp(self.camera.keep_under(grab.ground[0], grab.ground[1], x, y))
            }
            DragMode::Turn => {
                let (cx, cy) = (self.camera.width / 2.0, self.camera.height / 2.0);
                let turned = grab.camera.with_pitch(grab.camera.pitch - dy * TILT_PER_PX);
                turned.rotate_around(-dx * TURN_PER_PX, cx, cy)
            }
        };
    }

    /// The press ended at (x, y). `velocity` is the pointer's (CSS px per second), `clicks` which
    /// click of a run this was (2 for a double click), `touch` whether a finger made it.
    pub fn release(&mut self, x: f64, y: f64, velocity: [f64; 2], clicks: u32, touch: bool) {
        let Some(grab) = self.grab.take() else { return };
        if grab.moved {
            let (vx, vy) = (velocity[0] / 1000.0, velocity[1] / 1000.0);
            if grab.mode == DragMode::Pan && vx.hypot(vy) > 0.05 {
                self.fling = Some(Fling { vx, vy, last: None });
            } else {
                self.events.push(MapEvent::MoveEnd);
            }
            return;
        }
        if clicks >= 2 {
            self.zoom_by(1.0, [x, y], 0.3);
            return;
        }
        self.tap(x, y, touch);
    }

    fn tap(&mut self, x: f64, y: f64, touch: bool) {
        let hit = self.pick(x, y, if touch { 14.0 } else { 6.0 });
        if let Some(Hit::Disc(b)) = &hit {
            let b = *b;
            self.fit(&b, 300.0, 17.0, 0.6);
        }
        let [gx, gy] = self.camera.unproject(x, y);
        self.events.push(MapEvent::Tap { hit, x: gx, y: gy });
    }

    /// A wheel or two-finger scroll of (dx, dy) px at (x, y). A touchscreen's two-finger pan
    /// (`touch`) moves the map; anything else zooms around the pointer.
    pub fn wheel(&mut self, dx: f64, dy: f64, x: f64, y: f64, touch: bool) {
        self.stop();
        self.camera = if touch {
            self.clamp(self.camera.pan_by(dx, dy))
        } else {
            self.clamp(self.camera.zoom_around(-dy * WHEEL_ZOOM, x, y))
        };
        self.placed = true;
    }

    /// A pinch: scale by `1 + delta` around (x, y).
    pub fn magnify(&mut self, delta: f64, x: f64, y: f64) {
        self.stop();
        self.camera = self.clamp(
            self.camera
                .zoom_around((1.0 + delta).max(0.01).log2(), x, y),
        );
    }

    /// A two-finger turn of `degrees` (positive counterclockwise) around (x, y).
    pub fn rotate(&mut self, degrees: f64, x: f64, y: f64) {
        self.stop();
        self.camera = self.clamp(self.camera.rotate_around(degrees * PI / 180.0, x, y));
    }

    /// The mouse moved to (x, y) with no button down.
    pub fn hover(&mut self, x: f64, y: f64) {
        if self.grab.is_some() {
            return;
        }
        let hit = self.pick(x, y, 5.0);
        if hit != self.hovered {
            self.hovered = hit.clone();
            self.events.push(MapEvent::Hover(hit));
        }
    }
}

fn ease(t: f64) -> f64 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

fn flight_at(f: &Flight, e: f64) -> Camera {
    let (a, b) = (f.from, f.to);
    let lerp = |x: f64, y: f64| x + (y - x) * e;
    Camera {
        x: lerp(a.x, b.x),
        y: lerp(a.y, b.y),
        pitch: lerp(a.pitch, b.pitch),
        ..a
    }
    .with_zoom(lerp(a.zoom, b.zoom) - f.bump * (PI * e).sin())
    .with_bearing(a.bearing + angle_delta(a.bearing, b.bearing) * e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::basemap::Basemap;
    use crate::color::Rgba;
    use crate::scene::MapPoint;

    fn model() -> MapModel {
        let mut m = MapModel::default();
        m.resize(400.0, 300.0);
        m.set_basemap(Arc::new(Basemap {
            bounds: Bounds::new(-5000.0, -5000.0, 5000.0, 5000.0),
            ..Basemap::default()
        }));
        m.jump(Camera::new(0.0, 0.0, 15.0, 400.0, 300.0));
        m
    }

    #[test]
    fn the_island_is_fitted_once_both_basemap_and_viewport_are_here() {
        let mut m = MapModel::default();
        m.set_basemap(Arc::new(Basemap {
            bounds: Bounds::new(-5000.0, -5000.0, 5000.0, 5000.0),
            ..Basemap::default()
        }));
        assert_eq!(m.camera.zoom, 11.0, "no viewport yet");
        m.resize(400.0, 300.0);
        let p = m.camera.project(5000.0, 5000.0).unwrap();
        assert!(p[0] <= 400.5 && p[1] >= -0.5, "the island fits: {p:?}");
        let fitted = m.camera;
        m.resize(500.0, 300.0);
        assert_eq!(
            (m.camera.x, m.camera.zoom),
            (fitted.x, fitted.zoom),
            "a resize keeps the camera"
        );
    }

    #[test]
    fn a_drag_pans_the_ground_under_the_pointer_and_a_fling_glides_to_rest() {
        let mut m = model();
        let g = m.camera.unproject(100.0, 100.0);
        m.press(100.0, 100.0, false);
        m.drag_to(150.0, 120.0);
        let p = m.camera.project(g[0], g[1]).unwrap();
        assert!((p[0] - 150.0).abs() < 0.01 && (p[1] - 120.0).abs() < 0.01);
        m.release(150.0, 120.0, [600.0, 0.0], 1, false);
        assert!(m.is_moving());
        let before = m.camera.x;
        let mut t = 0.0;
        while m.step(t) {
            t += 1.0 / 60.0;
            assert!(t < 10.0, "the glide ends");
        }
        assert!(m.camera.x < before, "dragging right moves the camera west");
        assert_eq!(m.take_events(), vec![MapEvent::MoveEnd]);
    }

    #[test]
    fn a_tap_reports_the_place_under_it_and_a_double_click_zooms_in() {
        let mut m = model();
        m.scene.points = vec![MapPoint {
            id: 42,
            x: 0.0,
            y: 0.0,
            color: Rgba::hex(0xffffff),
            layer: 0,
            priority: 0,
            label: "Bank".into(),
        }]
        .into();
        m.press(203.0, 150.0, false);
        m.release(203.0, 150.0, [0.0; 2], 1, false);
        assert!(matches!(
            m.take_events()[..],
            [MapEvent::Tap {
                hit: Some(Hit::Point(42)),
                ..
            }]
        ));
        m.press(50.0, 50.0, false);
        m.release(50.0, 50.0, [0.0; 2], 2, false);
        let mut t = 0.0;
        while m.step(t) {
            t += 0.05;
        }
        assert!((m.camera.zoom - 16.0).abs() < 1e-6);
    }

    #[test]
    fn wheel_zooms_around_the_pointer_and_a_touch_pan_moves() {
        let mut m = model();
        let g = m.camera.unproject(30.0, 40.0);
        m.wheel(0.0, -100.0, 30.0, 40.0, false);
        assert!((m.camera.zoom - 15.28).abs() < 1e-9);
        let p = m.camera.project(g[0], g[1]).unwrap();
        assert!((p[0] - 30.0).abs() < 0.01 && (p[1] - 40.0).abs() < 0.01);
        let z = m.camera.zoom;
        m.wheel(10.0, 0.0, 30.0, 40.0, true);
        assert_eq!(m.camera.zoom, z);
    }

    #[test]
    fn a_secondary_drag_turns_and_tilts() {
        let mut m = model();
        m.press(200.0, 150.0, true);
        m.drag_to(250.0, 100.0);
        assert!(m.camera.bearing < 0.0 && m.camera.pitch > 0.0);
    }

    #[test]
    fn pinch_and_twist_zoom_and_turn() {
        let mut m = model();
        m.magnify(1.0, 200.0, 150.0);
        assert!((m.camera.zoom - 16.0).abs() < 1e-9);
        m.rotate(90.0, 200.0, 150.0);
        assert!((m.camera.bearing - PI / 2.0).abs() < 1e-9);
    }

    #[test]
    fn a_flight_lands_on_its_target_and_the_camera_stays_over_the_island() {
        let mut m = model();
        m.fly_to(1000.0, 2000.0, 16.0, 0.9);
        let mut t = 0.0;
        while m.step(t) {
            t += 0.05;
        }
        assert!(
            (m.camera.x - 1000.0).abs() < 1e-6
                && (m.camera.y - 2000.0).abs() < 1e-6
                && m.camera.zoom == 16.0
        );
        m.fly_to(90_000.0, 0.0, 16.0, 0.1);
        while m.step(t) {
            t += 0.05;
        }
        assert_eq!(m.camera.x, 5600.0, "clamped to the island and its margin");
    }
}
