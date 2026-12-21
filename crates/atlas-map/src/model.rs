//! The map's state in the app: the scene, the camera and what the pointer is doing. Gestures
//! arrive as plain calls (`press`, `drag_to_at`, `release_at`, `scroll`, `pinch`, `twist`,
//! `hover`), which `view::map_view` wires to Rune's element handlers; animations advance in
//! `step`, which the app calls from its `poll`. Everything here is testable without a GPU or a
//! window.
//!
//! Motion (DESIGN.md "Motion"): the map follows the finger, then physics. A drag, a pinch and a
//! twist each leave a velocity, measured over their last 100 ms, that decays exponentially
//! (pan 0.998/ms); wheel zoom glides to its target about the pointer; flights take the van Wijk
//! path (`FlyPath`). Every animation is a closed form of the time since it started or of the
//! frame's `dt`, so it ends in the same place at 60, 120 or 144 Hz.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::f64::consts::PI;
use std::rc::Rc;
use std::sync::Arc;

use crate::basemap::Basemap;
use crate::camera::{Bounds, Camera, FlyPath, MAX_ZOOM, MIN_ZOOM, Padding};
use crate::labels::{self, Label, LabelFades};
use crate::layout::{FrameLayout, Hit, markers, pick};
use crate::places::{self, PlaceFades};
use crate::scene::{MapScene, PointIndex};

/// Pan glide: the velocity keeps this fraction of itself every millisecond (UIScrollView's normal rate).
const PAN_RATE: f64 = 0.998;
/// Zoom and turn coast after a pinch or a twist: shorter than a pan's, as Apple Maps'.
const SPIN_RATE: f64 = 0.995;
/// A press that moves less than this (CSS px) is a tap.
const TAP_SLOP: f64 = 4.0;
/// Wheel zoom per pixel of scroll (and per notch of 100).
const WHEEL_ZOOM: f64 = 0.0028;
/// Turn and tilt per pixel of a secondary drag.
const TURN_PER_PX: f64 = 0.006;
const TILT_PER_PX: f64 = 0.006;
/// How a wheel zoom catches up with its target: the gap shrinks by e every `tau` seconds. A
/// notched wheel glides; a trackpad's small pixel steps land within a couple of frames.
const WHEEL_TAU: f64 = 0.075;
const PRECISE_TAU: f64 = 0.03;
/// Velocity is measured over the gesture's last this many seconds; a finger that rested longer
/// than `REST` before lifting throws nothing.
const SAMPLE_WINDOW: f64 = 0.1;
const REST: f64 = 0.08;
/// Fastest throws taken: CSS px per ms, zoom levels per ms, radians per ms.
const MAX_PAN_SPEED: f64 = 6.0;
const MAX_ZOOM_SPEED: f64 = 0.008;
const MAX_TURN_SPEED: f64 = 0.006;
/// Below these speeds a coast is over (what remains to travel is under a pixel's worth).
const PAN_REST: f64 = 0.012;
const SPIN_REST: f64 = 2e-5;
/// A flight's speed in path lengths (screenfuls) per second, as MapLibre's `flyTo` default.
const FLY_SPEED: f64 = 1.6;
/// A long flight may take this many times the duration it was asked for, and no longer.
const FLY_STRETCH: f64 = 2.5;
/// The longest step a coast takes after a stall (the first frame after rest, a hidden tab).
const MAX_STEP_MS: f64 = 100.0;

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

/// Where a multi-event gesture (a pinch, a twist, a touch pan) is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GesturePhase {
    Began,
    Moved,
    /// The fingers lifted: what they threw coasts on.
    Ended,
    /// The system took the gesture away: nothing coasts.
    Cancelled,
}

/// A scroll from a wheel, a trackpad or a touchscreen's two-finger pan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scroll {
    /// A touchscreen's two-finger pan: it moves the map. Anything else zooms.
    pub touch: bool,
    /// Pixel-precise deltas (a trackpad), applied almost at once; a notched wheel glides.
    pub precise: bool,
    pub phase: GesturePhase,
    /// The event's time, seconds on `step`'s clock (`Tx::clock`); NaN when unknown.
    pub t: f64,
}

impl Default for Scroll {
    fn default() -> Self {
        Scroll {
            touch: false,
            precise: false,
            phase: GesturePhase::Moved,
            t: f64::NAN,
        }
    }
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

/// How a flight's progress follows the clock.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Curve {
    /// Slow in and out: a flight across the map.
    InOut,
    /// DESIGN.md's `cubic-bezier(.2, .8, .2, 1)`: a turn or tilt the player asked for.
    Out,
}

/// An animated move to a camera along the van Wijk path.
#[derive(Clone, Copy, Debug)]
struct Flight {
    path: FlyPath,
    /// Seconds; starts on the first `step` after it is asked for.
    start: Option<f64>,
    duration: f64,
    curve: Curve,
}

/// A zoom catching up with its target, keeping the ground under `anchor` (CSS px) in place.
#[derive(Clone, Copy, Debug)]
struct Glide {
    target: f64,
    anchor: [f64; 2],
    ground: [f64; 2],
    tau: f64,
    last: Option<f64>,
}

/// What a gesture threw: pan (CSS px per ms), zoom (levels per ms) and turn (radians per ms,
/// about `around`), each decaying exponentially.
#[derive(Clone, Copy, Debug, Default)]
struct Coast {
    pan: [f64; 2],
    zoom: f64,
    turn: f64,
    around: [f64; 2],
    last: Option<f64>,
}

impl Coast {
    fn is_over(&self) -> bool {
        self.pan[0].hypot(self.pan[1]) < PAN_REST
            && self.zoom.abs() < SPIN_REST
            && self.turn.abs() < SPIN_REST
    }
}

/// Recent samples of a gesture, for the velocity it ends with: time (seconds) and up to three
/// accumulated values (screen x and y, or zoom levels and radians turned).
#[derive(Clone, Debug, Default)]
struct Track {
    samples: VecDeque<(f64, [f64; 3])>,
}

impl Track {
    fn clear(&mut self) {
        self.samples.clear();
    }

    fn push(&mut self, t: f64, v: [f64; 3]) {
        if !t.is_finite() {
            return;
        }
        // A clock that went backwards starts a new track rather than a negative velocity.
        if self.samples.back().is_some_and(|&(last, _)| t < last) {
            self.samples.clear();
        }
        while self
            .samples
            .front()
            .is_some_and(|&(t0, _)| t - t0 > SAMPLE_WINDOW * 1.5)
        {
            self.samples.pop_front();
        }
        self.samples.push_back((t, v));
    }

    /// The velocity per millisecond over the last `SAMPLE_WINDOW`, or None without two samples
    /// at least 8 ms apart. Zero when the gesture rested before `end`.
    fn velocity(&self, end: f64) -> Option<[f64; 3]> {
        let &(t1, v1) = self.samples.back()?;
        if end.is_finite() && end - t1 > REST {
            return Some([0.0; 3]);
        }
        let &(t0, v0) = self.samples.iter().find(|(t, _)| t1 - t <= SAMPLE_WINDOW)?;
        let dt = (t1 - t0) * 1000.0;
        (dt >= 8.0).then(|| [0, 1, 2].map(|i| (v1[i] - v0[i]) / dt))
    }
}

/// The time to step a coast by, ms: the frame's own, or one 60 Hz frame after a stall.
fn step_ms(last: Option<f64>, now: f64) -> f64 {
    match last.map(|l| (now - l) * 1000.0) {
        Some(ms) if (0.0..=MAX_STEP_MS).contains(&ms) => ms,
        _ => 1000.0 / 60.0,
    }
}

/// How far a velocity `v` (per ms) decaying at `rate` per ms travels in `ms`.
fn travel(v: f64, rate: f64, ms: f64) -> f64 {
    v * (rate.powf(ms) - 1.0) / rate.ln()
}

fn clamp_speed(v: f64, max: f64) -> f64 {
    if v.is_finite() {
        v.clamp(-max, max)
    } else {
        0.0
    }
}

/// The map's state: put one in the app's state and hand `map_view` a lens to it.
pub struct MapModel {
    pub scene: MapScene,
    pub camera: Camera,
    /// Space the page draws over the map (fits and fly-tos keep clear of it).
    pub padding: Padding,
    /// The mark under the mouse.
    pub hovered: Option<Hit>,
    /// The player asked for reduced motion (`Cx::is_reduced_motion`): flights land at once and
    /// nothing coasts. The app sets it; Rune hands it to views, not to the map.
    pub reduce_motion: bool,
    events: Vec<MapEvent>,
    grab: Option<Grab>,
    flight: Option<Flight>,
    glide: Option<Glide>,
    coast: Option<Coast>,
    /// A drag's pointer positions, for the velocity it is thrown with.
    pan_track: Track,
    /// A pinch's accumulated zoom and a twist's accumulated turn.
    spin_track: Track,
    spin_sum: [f64; 2],
    /// A pinch's centre at its last event (CSS px): the ground under it follows the fingers.
    pinch_at: Option<[f64; 2]>,
    /// A touchscreen pan's accumulated travel.
    touch_sum: [f64; 2],
    /// The camera has been placed (a fit or a jump), so a resize keeps it.
    placed: bool,
    index: RefCell<Option<Rc<PointIndex>>>,
    /// What labels showed last frame and how far each has faded.
    labels: RefCell<LabelFades>,
    /// How each place drew last frame and how far its mark has faded.
    places: RefCell<PlaceFades>,
    /// The last layout and what it was placed from.
    layout_memo: RefCell<Option<LayoutMemo>>,
    /// Placement's buffers, kept between views.
    place_scratch: RefCell<places::PlaceScratch>,
    /// The last labels placed and what they were placed from.
    labels_memo: RefCell<Option<LabelsMemo>>,
}

/// Everything [`MapModel::layout`] reads besides last frame's marks.
#[derive(Clone, Debug)]
struct LayoutKey {
    camera: Camera,
    points: Arc<[crate::scene::MapPoint]>,
    markers: Arc<[crate::scene::Marker]>,
    selected: Option<u32>,
    layers: u32,
    early: u32,
}

impl LayoutKey {
    fn of(scene: &MapScene, camera: &Camera) -> LayoutKey {
        LayoutKey {
            camera: *camera,
            points: Arc::clone(&scene.points),
            markers: Arc::clone(&scene.markers),
            selected: scene.selected,
            layers: scene.layers,
            early: scene.early,
        }
    }

    fn same(&self, o: &LayoutKey) -> bool {
        self.camera == o.camera
            && Arc::ptr_eq(&self.points, &o.points)
            && (Arc::ptr_eq(&self.markers, &o.markers) || self.markers == o.markers)
            && self.selected == o.selected
            && self.layers == o.layers
            && self.early == o.early
    }
}

/// A layout and what it was placed from.
#[derive(Clone, Debug)]
struct LayoutMemo {
    key: LayoutKey,
    layout: Rc<FrameLayout>,
}

/// Everything [`labels::layout`] reads: the layout (which carries the camera, points and
/// results it was placed for), the camera, the area names, the faces and what showed last.
struct LabelsKey {
    layout: Rc<FrameLayout>,
    camera: Camera,
    points: Arc<[crate::scene::MapPoint]>,
    regions: Arc<[crate::scene::MapRegion]>,
    dim: bool,
    fonts: crate::fonts::MapFonts,
    font_epoch: u64,
    shown: u64,
}

impl LabelsKey {
    fn same(&self, o: &LabelsKey) -> bool {
        Rc::ptr_eq(&self.layout, &o.layout)
            && self.camera == o.camera
            && Arc::ptr_eq(&self.points, &o.points)
            && Arc::ptr_eq(&self.regions, &o.regions)
            && self.dim == o.dim
            && self.fonts == o.fonts
            && self.font_epoch == o.font_epoch
            && self.shown == o.shown
    }
}

/// Labels placed and what they were placed from.
struct LabelsMemo {
    key: LabelsKey,
    placed: Vec<Label>,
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
            reduce_motion: false,
            events: Vec::new(),
            grab: None,
            flight: None,
            glide: None,
            coast: None,
            pan_track: Track::default(),
            spin_track: Track::default(),
            spin_sum: [0.0; 2],
            pinch_at: None,
            touch_sum: [0.0; 2],
            placed: false,
            index: RefCell::new(None),
            labels: RefCell::default(),
            places: RefCell::default(),
            layout_memo: RefCell::default(),
            place_scratch: RefCell::default(),
            labels_memo: RefCell::default(),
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

    /// This view's results discs and each place's mark (blip, dot or none), placed keeping
    /// last frame's blips where they still fit; the marks then fade toward it.
    ///
    /// Places are placed once per view: the view, the renderer and picking all ask for the
    /// layout, often several times a frame, and most frames (a hovered row, a typed key, an idle
    /// redraw) leave the map as it was. Asking again with the same inputs answers the same
    /// layout. Placing again from its own marks would let a crowd's blips trade places on every
    /// call (a newcomer needs more room than a blip that showed), and the marks would fade back
    /// and forth for as long as the map stood still.
    pub fn layout(&self) -> Rc<FrameLayout> {
        let key = LayoutKey::of(&self.scene, &self.camera);
        if let Some(memo) = self.layout_memo.borrow().as_ref()
            && memo.key.same(&key)
        {
            return Rc::clone(&memo.layout);
        }
        let index = self.index();
        let mut fades = self.places.borrow_mut();
        let markers = markers(&self.scene, &self.camera);
        let marks = places::place_with(
            &mut self.place_scratch.borrow_mut(),
            &self.scene,
            Some(&index),
            &self.camera,
            &markers,
            fades.targets(&self.scene.points),
        );
        fades.update(&self.scene.points, marks.clone());
        let layout = Rc::new(FrameLayout { markers, marks });
        *self.layout_memo.borrow_mut() = Some(LayoutMemo {
            key,
            layout: Rc::clone(&layout),
        });
        layout
    }

    /// Whether every place's mark has finished fading (nothing about the places is moving).
    pub fn marks_settled(&self) -> bool {
        !self.places.borrow().fading()
    }

    /// How place `i` draws now (its mark and how far it has faded in).
    pub fn place_state(&self, i: usize) -> (places::PlaceMark, f32) {
        self.places.borrow().state(i)
    }

    /// How every place draws now, by point index (`PlaceFades::states`), with a version that
    /// changes whenever they may have.
    pub fn with_place_states<R>(
        &self,
        f: impl FnOnce(u64, &[places::PlaceMark], &[f32]) -> R,
    ) -> R {
        let fades = self.places.borrow();
        let (shown, alpha) = fades.states();
        f(fades.version(), shown, alpha)
    }

    /// The labels to draw this frame: placed (keeping last frame's where they still fit) and
    /// fading in or out.
    ///
    /// Placing is skipped when nothing it reads has changed since the last call (a typed key,
    /// a hovered row or an idle redraw over a still map): the same inputs place the same labels.
    pub fn labels(&self, layout: &Rc<FrameLayout>) -> Vec<Label> {
        let mut fades = self.labels.borrow_mut();
        let key = LabelsKey {
            layout: Rc::clone(layout),
            camera: self.camera,
            points: Arc::clone(&self.scene.points),
            regions: Arc::clone(&self.scene.regions),
            dim: self.scene.dim,
            fonts: self.scene.fonts,
            font_epoch: rune::text::font_epoch(),
            shown: fades.generation(),
        };
        let mut memo = self.labels_memo.borrow_mut();
        let placed = match memo.as_ref() {
            Some(m) if m.key.same(&key) => m.placed.clone(),
            _ => {
                let placed = labels::layout(
                    &self.scene,
                    &self.index(),
                    &self.camera,
                    layout,
                    Some(&fades),
                );
                *memo = Some(LabelsMemo {
                    key,
                    placed: placed.clone(),
                });
                placed
            }
        };
        fades.update(placed, &self.camera)
    }

    /// What lies under CSS pixel (x, y), within `slack` px.
    pub fn pick(&self, x: f64, y: f64, slack: f64) -> Option<Hit> {
        let layout = self.layout();
        pick(
            &self.scene,
            &self.index(),
            &self.camera,
            &layout.marks,
            &layout.markers,
            [x, y],
            slack,
        )
    }

    /// Whether a gesture, a glide or a flight is moving the camera.
    pub fn is_moving(&self) -> bool {
        self.grab.is_some_and(|g| g.moved)
            || self.flight.is_some()
            || self.glide.is_some()
            || self.coast.is_some()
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

    /// Flies to centre (x, y) at `zoom` in the padded view, over about `seconds` (longer for a
    /// long way, up to `FLY_STRETCH` times).
    pub fn fly_to(&mut self, x: f64, y: f64, zoom: f64, seconds: f64) {
        let c = self.camera;
        let to = c.centred(x, y, zoom, self.padding, c.pitch, c.bearing);
        self.animate(to, seconds, Curve::InOut);
    }

    /// Flies to the view that fits `bounds` (grown by `margin` metres), no closer than `max_zoom`.
    pub fn fit(&mut self, bounds: &Bounds, margin: f64, max_zoom: f64, seconds: f64) {
        let to = self
            .camera
            .fit(&bounds.grow(margin), self.padding, max_zoom)
            .with_pitch(self.camera.pitch);
        self.animate(to, seconds, Curve::InOut);
    }

    /// Zooms by `delta` levels around CSS pixel `around`, over about `seconds`: the ground under
    /// `around` stays put the whole way.
    pub fn zoom_by(&mut self, delta: f64, around: [f64; 2], seconds: f64) {
        if let Some(f) = self.flight {
            let to = f.path.at(1.0).zoom_around(delta, around[0], around[1]);
            self.animate(to, seconds, Curve::Out);
            return;
        }
        // Four time constants close all but 2% of the gap, then it lands.
        self.glide_zoom(delta, around, (seconds / 4.0).max(1e-3));
    }

    /// Turns the map so `bearing` (radians clockwise from north) is up.
    pub fn set_bearing(&mut self, bearing: f64, seconds: f64) {
        let base = self.destination();
        self.animate(base.with_bearing(bearing), seconds, Curve::Out);
    }

    /// Tilts to `pitch` radians (0 is straight down).
    pub fn set_pitch(&mut self, pitch: f64, seconds: f64) {
        let base = self.destination();
        self.animate(base.with_pitch(pitch), seconds, Curve::Out);
    }

    /// Where the camera is headed: a flight's end, or the camera itself.
    fn destination(&self) -> Camera {
        self.flight.map_or(self.camera, |f| f.path.at(1.0))
    }

    fn animate(&mut self, to: Camera, seconds: f64, curve: Curve) {
        self.coast = None;
        self.glide = None;
        let to = self.clamp(to);
        self.placed = true;
        if self.reduce_motion || seconds.is_nan() || seconds <= 0.0 {
            // No travel under reduced motion: the map is simply there.
            self.camera = to;
            self.flight = None;
            self.events.push(MapEvent::MoveEnd);
            return;
        }
        let path = FlyPath::new(self.camera, to);
        let duration = (path.length() / FLY_SPEED).clamp(seconds, seconds * FLY_STRETCH);
        self.flight = Some(Flight {
            path,
            start: None,
            duration,
            curve,
        });
    }

    /// Adds `delta` levels to the wheel zoom's target, about CSS pixel `around`.
    fn glide_zoom(&mut self, delta: f64, around: [f64; 2], tau: f64) {
        self.flight = None;
        self.coast = None;
        let base = self.glide.map_or(self.camera.zoom, |g| g.target);
        let target = (base + delta).clamp(MIN_ZOOM, MAX_ZOOM);
        if self.reduce_motion {
            self.glide = None;
            self.camera = self.clamp(self.camera.zoom_around(
                target - self.camera.zoom,
                around[0],
                around[1],
            ));
            self.placed = true;
            return;
        }
        // A new pointer position re-anchors on whatever ground is under it now.
        let ground = self.camera.unproject(around[0], around[1]);
        let last = self.glide.and_then(|g| g.last);
        self.glide = Some(Glide {
            target,
            anchor: around,
            ground,
            tau,
            last,
        });
        self.placed = true;
    }

    fn stop(&mut self) {
        self.flight = None;
        self.glide = None;
        self.coast = None;
    }

    /// Advances flights, glides and coasts to `now` (seconds, the clock `Tx::clock` and `poll`
    /// share); true while still moving. A `MoveEnd` follows the last of them.
    pub fn step(&mut self, now: f64) -> bool {
        let fading = self.labels.get_mut().advance(now) | self.places.get_mut().advance(now);
        let was = self.flight.is_some() || self.glide.is_some() || self.coast.is_some();
        if !was {
            return fading;
        }
        self.step_flight(now);
        self.step_glide(now);
        self.step_coast(now);
        let moving = self.flight.is_some() || self.glide.is_some() || self.coast.is_some();
        if !moving && !self.grab.is_some_and(|g| g.moved) {
            self.events.push(MapEvent::MoveEnd);
        }
        true
    }

    fn step_flight(&mut self, now: f64) {
        let Some(f) = self.flight.as_mut() else {
            return;
        };
        let start = *f.start.get_or_insert(now);
        let k = ((now - start) / f.duration).clamp(0.0, 1.0);
        let e = match f.curve {
            Curve::InOut => ease_in_out(k),
            Curve::Out => ease_out(k),
        };
        self.camera = f.path.at(e).sized(self.camera.width, self.camera.height);
        if k >= 1.0 {
            self.flight = None;
        }
    }

    fn step_glide(&mut self, now: f64) {
        let Some(g) = self.glide.as_mut() else {
            return;
        };
        let ms = step_ms(g.last.replace(now), now);
        let gap = g.target - self.camera.zoom;
        let zoom = if gap.abs() < 0.002 {
            g.target
        } else {
            g.target - gap * (-ms / 1000.0 / g.tau).exp()
        };
        let g = *g;
        self.camera = self.clamp(self.camera.with_zoom(zoom).keep_under(
            g.ground[0],
            g.ground[1],
            g.anchor[0],
            g.anchor[1],
        ));
        if zoom == g.target {
            self.glide = None;
        }
    }

    fn step_coast(&mut self, now: f64) {
        let Some(c) = self.coast.as_mut() else {
            return;
        };
        let ms = step_ms(c.last.replace(now), now);
        let (dx, dy) = (
            travel(c.pan[0], PAN_RATE, ms),
            travel(c.pan[1], PAN_RATE, ms),
        );
        let (dz, dt) = (travel(c.zoom, SPIN_RATE, ms), travel(c.turn, SPIN_RATE, ms));
        c.pan = c.pan.map(|v| v * PAN_RATE.powf(ms));
        c.zoom *= SPIN_RATE.powf(ms);
        c.turn *= SPIN_RATE.powf(ms);
        let c = *c;
        let [ax, ay] = c.around;
        let mut cam = self.camera.pan_by(dx, dy);
        if dz != 0.0 {
            cam = cam.zoom_around(dz, ax, ay);
        }
        if dt != 0.0 {
            cam = cam.rotate_around(dt, ax, ay);
        }
        self.camera = self.clamp(cam);
        if c.is_over() {
            self.coast = None;
        }
    }

    /// Starts a coast with what a gesture threw, unless it threw nothing (or motion is reduced).
    fn throw(&mut self, coast: Coast) {
        if self.reduce_motion || coast.is_over() {
            self.events.push(MapEvent::MoveEnd);
            return;
        }
        self.coast = Some(coast);
    }

    // ------------------------------------------------------------ gestures

    /// A press at CSS pixel (x, y); `turn` for a secondary button or a turning modifier.
    pub fn press(&mut self, x: f64, y: f64, turn: bool) {
        // A press catches the map mid-glide, like a thumb on a spinning list.
        self.stop();
        self.pan_track.clear();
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
        self.drag_to_at(x, y, f64::NAN);
    }

    /// The pointer moved to (x, y) while pressed, at time `t` (seconds, `step`'s clock): the
    /// samples a release measures its throw from.
    pub fn drag_to_at(&mut self, x: f64, y: f64, t: f64) {
        let Some(grab) = self.grab.as_mut() else {
            return;
        };
        let (dx, dy) = (x - grab.start[0], y - grab.start[1]);
        grab.moved |= dx.hypot(dy) > TAP_SLOP;
        self.pan_track.push(t, [x, y, 0.0]);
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
        self.release_at(x, y, velocity, clicks, touch, f64::NAN);
    }

    /// `release` at time `t` (seconds, `step`'s clock). The throw is measured from the drag's
    /// last 100 ms when it has them, else taken from `velocity`, and capped.
    pub fn release_at(
        &mut self,
        x: f64,
        y: f64,
        velocity: [f64; 2],
        clicks: u32,
        touch: bool,
        t: f64,
    ) {
        let Some(grab) = self.grab.take() else { return };
        if grab.moved {
            if grab.mode != DragMode::Pan {
                self.events.push(MapEvent::MoveEnd);
                return;
            }
            self.pan_track.push(t, [x, y, 0.0]);
            let measured = self.pan_track.velocity(t).map(|v| [v[0], v[1]]);
            let [vx, vy] = measured.unwrap_or([velocity[0] / 1000.0, velocity[1] / 1000.0]);
            let pan = [
                clamp_speed(vx, MAX_PAN_SPEED),
                clamp_speed(vy, MAX_PAN_SPEED),
            ];
            // Slower than this is a placement, not a throw.
            let pan = if pan[0].hypot(pan[1]) > 0.05 {
                pan
            } else {
                [0.0; 2]
            };
            self.throw(Coast {
                pan,
                last: t.is_finite().then_some(t),
                ..Coast::default()
            });
            return;
        }
        if clicks >= 2 {
            self.zoom_by(1.0, [x, y], 0.3);
            return;
        }
        self.tap(x, y, touch);
    }

    /// The system took the press away: the map stays where it is and nothing is thrown or tapped.
    pub fn cancel_drag(&mut self) {
        self.pan_track.clear();
        if self.grab.take().is_some_and(|g| g.moved) {
            self.events.push(MapEvent::MoveEnd);
        }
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
        self.scroll(
            dx,
            dy,
            x,
            y,
            Scroll {
                touch,
                ..Scroll::default()
            },
        );
    }

    /// A scroll of (dx, dy) px at (x, y). A wheel or trackpad glides the zoom toward a target
    /// that each event moves, keeping the ground under the pointer; a touchscreen pan moves the
    /// map with the fingers and coasts when they lift.
    pub fn scroll(&mut self, dx: f64, dy: f64, x: f64, y: f64, s: Scroll) {
        if !s.touch {
            if dy != 0.0 {
                let tau = if s.precise { PRECISE_TAU } else { WHEEL_TAU };
                self.glide_zoom(-dy * WHEEL_ZOOM, [x, y], tau);
            }
            return;
        }
        if s.phase == GesturePhase::Began {
            self.stop();
            self.pan_track.clear();
            self.touch_sum = [0.0; 2];
        }
        self.flight = None;
        self.glide = None;
        self.coast = None;
        self.camera = self.clamp(self.camera.pan_by(dx, dy));
        self.placed = true;
        self.touch_sum = [self.touch_sum[0] + dx, self.touch_sum[1] + dy];
        self.pan_track
            .push(s.t, [self.touch_sum[0], self.touch_sum[1], 0.0]);
        match s.phase {
            GesturePhase::Ended => {
                let v = self.pan_track.velocity(s.t).unwrap_or([0.0; 3]);
                self.pan_track.clear();
                self.throw(Coast {
                    pan: [
                        clamp_speed(v[0], MAX_PAN_SPEED),
                        clamp_speed(v[1], MAX_PAN_SPEED),
                    ],
                    last: s.t.is_finite().then_some(s.t),
                    ..Coast::default()
                });
            }
            GesturePhase::Cancelled => self.events.push(MapEvent::MoveEnd),
            _ => {}
        }
    }

    /// A pinch: scale by `1 + delta` around (x, y), straight away.
    pub fn magnify(&mut self, delta: f64, x: f64, y: f64) {
        self.pinch(delta, x, y, f64::NAN, GesturePhase::Moved);
    }

    /// A Ctrl + wheel notch's zoom (`MagnifyEvent::wheel`): scale by `1 + delta`, gliding.
    pub fn magnify_glide(&mut self, delta: f64, x: f64, y: f64) {
        self.glide_zoom((1.0 + delta).max(0.01).log2(), [x, y], WHEEL_TAU);
    }

    /// A pinch event at time `t`: the zoom follows the fingers about their centre (x, y), the
    /// ground under the centre moves with it, and the zoom coasts on when they lift.
    pub fn pinch(&mut self, delta: f64, x: f64, y: f64, t: f64, phase: GesturePhase) {
        if phase == GesturePhase::Began {
            self.begin_spin();
        }
        self.coast = None;
        let dz = (1.0 + delta).max(0.01).log2();
        // Untimed events stand alone; a timed pinch carries the ground from its last centre.
        let from = self.pinch_at.filter(|_| t.is_finite()).unwrap_or([x, y]);
        let [gx, gy] = self.camera.unproject(from[0], from[1]);
        self.camera = self.clamp(
            self.camera
                .with_zoom(self.camera.zoom + dz)
                .keep_under(gx, gy, x, y),
        );
        self.pinch_at = t.is_finite().then_some([x, y]);
        self.spin_sum[0] += dz;
        self.spin_track
            .push(t, [self.spin_sum[0], self.spin_sum[1], 0.0]);
        self.end_spin(x, y, t, phase);
    }

    /// A two-finger turn of `degrees` (positive counterclockwise) around (x, y).
    pub fn rotate(&mut self, degrees: f64, x: f64, y: f64) {
        self.twist(degrees, x, y, f64::NAN, GesturePhase::Moved);
    }

    /// A twist event at time `t`: the map turns with the fingers about (x, y), and coasts on when
    /// they lift.
    pub fn twist(&mut self, degrees: f64, x: f64, y: f64, t: f64, phase: GesturePhase) {
        if phase == GesturePhase::Began {
            self.begin_spin();
        }
        self.flight = None;
        self.glide = None;
        self.coast = None;
        let turn = degrees * PI / 180.0;
        self.camera = self.clamp(self.camera.rotate_around(turn, x, y));
        self.spin_sum[1] += turn;
        self.spin_track
            .push(t, [self.spin_sum[0], self.spin_sum[1], 0.0]);
        self.end_spin(x, y, t, phase);
    }

    fn begin_spin(&mut self) {
        self.stop();
        self.spin_track.clear();
        self.spin_sum = [0.0; 2];
        self.pinch_at = None;
    }

    /// At a pinch's or twist's end, throws its zoom and turn.
    fn end_spin(&mut self, x: f64, y: f64, t: f64, phase: GesturePhase) {
        self.flight = None;
        self.glide = None;
        self.placed = true;
        let thrown = match phase {
            GesturePhase::Ended => self.spin_track.velocity(t).unwrap_or([0.0; 3]),
            GesturePhase::Cancelled => [0.0; 3],
            _ => return,
        };
        self.spin_track.clear();
        self.spin_sum = [0.0; 2];
        self.pinch_at = None;
        self.throw(Coast {
            zoom: clamp_speed(thrown[0], MAX_ZOOM_SPEED),
            turn: clamp_speed(thrown[1], MAX_TURN_SPEED),
            around: [x, y],
            last: t.is_finite().then_some(t),
            ..Coast::default()
        });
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

/// Slow in, slow out (cubic): a flight.
fn ease_in_out(t: f64) -> f64 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// DESIGN.md's transition curve, `cubic-bezier(.2, .8, .2, 1)`, at time fraction `t`.
fn ease_out(t: f64) -> f64 {
    cubic_bezier([0.2, 0.8], [0.2, 1.0], t)
}

/// A CSS `cubic-bezier(p1, p2)` at time fraction `t`: solves x(s) = t by Newton then bisection.
fn cubic_bezier(p1: [f64; 2], p2: [f64; 2], t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    let axis = |a: f64, b: f64, s: f64| {
        let u = 1.0 - s;
        3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
    };
    let slope = |a: f64, b: f64, s: f64| {
        let u = 1.0 - s;
        3.0 * u * u * a + 6.0 * u * s * (b - a) + 3.0 * s * s * (1.0 - b)
    };
    let mut s = t;
    for _ in 0..8 {
        let dx = slope(p1[0], p2[0], s);
        if dx.abs() < 1e-6 {
            break;
        }
        s = (s - (axis(p1[0], p2[0], s) - t) / dx).clamp(0.0, 1.0);
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..30 {
        let x = axis(p1[0], p2[0], s);
        if (x - t).abs() < 1e-7 {
            break;
        }
        if x < t {
            lo = s
        } else {
            hi = s
        }
        s = (lo + hi) / 2.0;
    }
    axis(p1[1], p2[1], s)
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
            glyph: crate::scene::NO_GLYPH,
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
        assert_eq!(m.camera.zoom, 15.0, "a notch glides rather than jumps");
        let mut t = 0.0;
        let mut zooms = vec![m.camera.zoom];
        while m.step(t) {
            t += 1.0 / 120.0;
            // The ground under the pointer stays under it at every step.
            let p = m.camera.project(g[0], g[1]).unwrap();
            assert!(
                (p[0] - 30.0).abs() < 0.01 && (p[1] - 40.0).abs() < 0.01,
                "{p:?}"
            );
            zooms.push(m.camera.zoom);
        }
        assert!((m.camera.zoom - 15.28).abs() < 1e-9, "lands on the target");
        assert!(zooms.windows(2).all(|w| w[1] >= w[0]), "no overshoot");
        assert!(t < 0.5, "glides in well under half a second: {t}");
        assert_eq!(m.take_events(), vec![MapEvent::MoveEnd]);
        let z = m.camera.zoom;
        m.wheel(10.0, 0.0, 30.0, 40.0, true);
        assert_eq!(m.camera.zoom, z);
    }

    #[test]
    fn wheel_notches_add_up_and_the_last_pointer_anchors() {
        let mut m = model();
        for _ in 0..3 {
            m.wheel(0.0, -100.0, 200.0, 150.0, false);
        }
        let g = m.camera.unproject(100.0, 80.0);
        m.wheel(0.0, -100.0, 100.0, 80.0, false);
        let mut t = 0.0;
        while m.step(t) {
            t += 1.0 / 60.0;
            let p = m.camera.project(g[0], g[1]).unwrap();
            assert!((p[0] - 100.0).abs() < 0.01 && (p[1] - 80.0).abs() < 0.01);
        }
        assert!((m.camera.zoom - (15.0 + 4.0 * 0.28)).abs() < 1e-9);
    }

    /// Steps the model at `hz` until it rests; returns the resting camera and the events.
    fn settle(m: &mut MapModel, hz: f64, start: f64) -> (Camera, Vec<MapEvent>) {
        let mut t = start;
        while m.step(t) {
            t += 1.0 / hz;
            assert!(t < start + 20.0, "comes to rest");
        }
        (m.camera, m.take_events())
    }

    #[test]
    fn a_throw_ends_in_the_same_place_at_60_and_120_hz() {
        let throw = |hz: f64| {
            let mut m = wide();
            m.press(100.0, 100.0, false);
            for i in 1..=6 {
                let t = 10.0 + f64::from(i) * 0.016;
                m.drag_to_at(100.0 + f64::from(i) * 12.0, 100.0, t);
            }
            m.release_at(172.0, 100.0, [0.0; 2], 1, false, 10.1);
            settle(&mut m, hz, 10.1)
        };
        let (a, ea) = throw(60.0);
        let (b, eb) = throw(120.0);
        let (c, _) = throw(144.0);
        let px = |p: Camera, q: Camera| (p.x - q.x).hypot(p.y - q.y) * p.scale();
        assert!(
            px(a, b) < 1.0 && px(a, c) < 1.0,
            "{} {}",
            px(a, b),
            px(a, c)
        );
        assert_eq!((ea, eb), (vec![MapEvent::MoveEnd], vec![MapEvent::MoveEnd]));
        // The throw was measured from the samples (0.75 px/ms) and carried the map well on.
        let start = model().camera.pan_by(-72.0, 0.0);
        assert!(px(a, start) > 100.0);
    }

    #[test]
    fn a_rest_before_lifting_throws_nothing_and_absurd_speeds_are_capped() {
        let mut m = model();
        m.press(100.0, 100.0, false);
        m.drag_to_at(160.0, 100.0, 1.0);
        m.drag_to_at(200.0, 100.0, 1.02);
        m.release_at(200.0, 100.0, [0.0; 2], 1, false, 1.5);
        assert!(!m.is_moving());
        assert_eq!(m.take_events(), vec![MapEvent::MoveEnd]);
        let mut m = wide();
        m.press(100.0, 100.0, false);
        m.drag_to_at(110.0, 100.0, 1.0);
        m.drag_to_at(5000.0, 100.0, 1.01);
        m.release_at(5000.0, 100.0, [0.0; 2], 1, false, 1.01);
        let dragged = m.camera;
        let (rest, _) = settle(&mut m, 60.0, 1.01);
        let coast = (rest.x - dragged.x).hypot(rest.y - dragged.y) * rest.scale();
        // 6 px/ms at 0.998/ms coasts at most 6 / -ln(0.998) = 3000 px.
        assert!(coast < 3000.0 && coast > 2000.0, "{coast}");
    }

    #[test]
    fn a_pinch_follows_its_centre_and_coasts_after_the_fingers_lift() {
        let mut m = model();
        let g = m.camera.unproject(200.0, 150.0);
        m.pinch(0.0, 200.0, 150.0, 1.0, GesturePhase::Began);
        let mut t = 1.0;
        for i in 1..=5 {
            t += 0.016;
            let at = 200.0 + f64::from(i) * 4.0;
            m.pinch(0.05, at, 150.0, t, GesturePhase::Moved);
            let p = m.camera.project(g[0], g[1]).unwrap();
            assert!((p[0] - at).abs() < 0.01 && (p[1] - 150.0).abs() < 0.01);
        }
        let lifted = m.camera.zoom;
        m.pinch(0.0, 220.0, 150.0, t, GesturePhase::Ended);
        assert!(m.is_moving());
        let (rest, events) = settle(&mut m, 120.0, t);
        assert!(
            rest.zoom > lifted + 0.05,
            "the zoom coasts on: {lifted} → {}",
            rest.zoom
        );
        assert_eq!(events, vec![MapEvent::MoveEnd]);
    }

    #[test]
    fn a_twist_coasts_and_a_cancelled_one_does_not() {
        let mut m = model();
        m.twist(0.0, 200.0, 150.0, 1.0, GesturePhase::Began);
        for i in 1..=5 {
            m.twist(
                3.0,
                200.0,
                150.0,
                1.0 + f64::from(i) * 0.016,
                GesturePhase::Moved,
            );
        }
        let lifted = m.camera.bearing;
        m.twist(0.0, 200.0, 150.0, 1.08, GesturePhase::Ended);
        let (rest, events) = settle(&mut m, 60.0, 1.08);
        assert!(rest.bearing > lifted + 0.05);
        assert_eq!(events, vec![MapEvent::MoveEnd]);
        let mut m = model();
        m.twist(0.0, 200.0, 150.0, 1.0, GesturePhase::Began);
        m.twist(5.0, 200.0, 150.0, 1.016, GesturePhase::Moved);
        m.twist(0.0, 200.0, 150.0, 1.03, GesturePhase::Cancelled);
        assert!(!m.is_moving());
        assert_eq!(m.take_events(), vec![MapEvent::MoveEnd]);
    }

    /// A model over an island wide enough that no limit stops a coast or a flight.
    fn wide() -> MapModel {
        let mut m = model();
        m.scene.basemap = Some(Arc::new(Basemap {
            bounds: Bounds::new(-50_000.0, -50_000.0, 50_000.0, 50_000.0),
            ..Basemap::default()
        }));
        m
    }

    #[test]
    fn a_long_flight_backs_out_mid_way_and_lands_exactly_once() {
        let mut m = wide();
        m.fly_to(12_000.0, 9_000.0, 16.0, 0.9);
        let mut t = 0.0;
        let mut lowest = f64::INFINITY;
        let mut frames = 0;
        while m.step(t) {
            t += 1.0 / 120.0;
            lowest = lowest.min(m.camera.zoom);
            frames += 1;
        }
        assert!(lowest < 13.0, "backs out to see both ends: {lowest}");
        assert!(
            t > 0.9 && t < 0.9 * FLY_STRETCH + 0.05,
            "longer than asked, within the cap: {t}"
        );
        assert!(frames > 100);
        assert_eq!(
            (m.camera.x, m.camera.y, m.camera.zoom),
            (12_000.0, 9_000.0, 16.0)
        );
        assert_eq!(m.take_events(), vec![MapEvent::MoveEnd]);
        assert!(!m.step(t + 1.0), "at rest");
    }

    #[test]
    fn reduced_motion_lands_flights_at_once_and_throws_nothing() {
        let mut m = model();
        m.reduce_motion = true;
        m.fly_to(1000.0, 2000.0, 16.0, 0.9);
        assert_eq!(
            (m.camera.x, m.camera.y, m.camera.zoom),
            (1000.0, 2000.0, 16.0)
        );
        assert!(!m.is_moving());
        m.press(100.0, 100.0, false);
        m.drag_to_at(150.0, 100.0, 1.0);
        m.drag_to_at(200.0, 100.0, 1.016);
        m.release_at(200.0, 100.0, [0.0; 2], 1, false, 1.016);
        assert!(!m.is_moving());
        m.wheel(0.0, -100.0, 30.0, 40.0, false);
        assert!((m.camera.zoom - 16.28).abs() < 1e-9 && !m.is_moving());
    }

    #[test]
    fn a_turn_uses_the_design_curve_and_lands() {
        assert!((cubic_bezier([0.2, 0.8], [0.2, 1.0], 0.0)).abs() < 1e-9);
        assert!((cubic_bezier([0.2, 0.8], [0.2, 1.0], 1.0) - 1.0).abs() < 1e-9);
        assert!(
            ease_out(0.2) > 0.6,
            "fast out of the gate: {}",
            ease_out(0.2)
        );
        let mut m = model();
        m.set_bearing(1.0, 0.28);
        let (rest, events) = settle(&mut m, 120.0, 0.0);
        assert!((rest.bearing - 1.0).abs() < 1e-12);
        assert_eq!(events, vec![MapEvent::MoveEnd]);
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

    #[test]
    fn a_layout_is_placed_once_per_view_and_its_marks_settle() {
        let mut m = model();
        // A crowd, so last frame's marks matter (blips keep their room ahead of newcomers).
        m.scene.points = (0..400)
            .map(|n| MapPoint {
                id: n,
                x: f64::from(n % 20) * 3.0 - 30.0,
                y: f64::from(n / 20) * 3.0 - 30.0,
                color: Rgba::hex(0xffffff),
                layer: 0,
                priority: (n % 3) as u8,
                label: format!("p{n}").into(),
                glyph: crate::scene::NO_GLYPH,
            })
            .collect::<Vec<_>>()
            .into();
        let first = m.layout();
        let mut t = 0.0;
        for _ in 0..60 {
            assert_eq!(
                m.layout().marks,
                first.marks,
                "the same view, the same marks"
            );
            t += 1.0 / 60.0;
            m.step(t);
        }
        assert!(m.marks_settled(), "a still map's marks finish fading");
        // A move places again.
        m.camera.x += 7.0;
        let moved = m.layout();
        assert_eq!(moved.marks, m.places.borrow().targets(&m.scene.points));
        m.camera.x -= 7.0;
        m.scene.selected = Some(5);
        let picked = m.layout();
        assert_ne!(
            picked.marks[5],
            places::PlaceMark::None,
            "the selection always shows"
        );
        assert!(
            m.layout_memo
                .borrow()
                .as_ref()
                .is_some_and(|l| l.key.selected == Some(5))
        );
    }
}
