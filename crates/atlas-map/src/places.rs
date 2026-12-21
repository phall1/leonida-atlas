//! Which places draw this view, and as what: screen-space collision for the category blips, as
//! the labels have. A real map shows a curated set, not every point it knows: the selection and
//! the results first, then highlights before detail and the layer list's order within a tier.
//! Each place that wins room draws as a blip (plate, rim, glyph); one that loses it draws as a
//! small dot where a dot still fits, and not at all where it does not. A grid caps how many
//! blips a patch of screen holds, and when the map tilts each place is judged at its own zoom,
//! so far places shrink to dots and fade out before they stack at the horizon.
//!
//! Placement is pure ([`place`]); [`PlaceFades`] remembers last frame's marks (a blip that
//! showed keeps its room ahead of newcomers, so blips do not take turns while the map pans) and
//! fades each mark in and out, a blip turning into a dot through nothing.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

use crate::camera::Camera;
use crate::layout::MarkerLayout;
use crate::scene::{MapPoint, MapScene, PointIndex};
use crate::style::{is_blip, point_radius, tier_zoom};

/// How a place draws this view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum PlaceMark {
    #[default]
    None = 0,
    Dot = 1,
    Blip = 2,
}

/// Clear space between two blips' plates (CSS px).
pub const BLIP_GAP: f64 = 5.0;
/// A blip that did not show last frame needs this much more room to come in.
pub const NEWCOMER: f64 = 4.0;
/// The density cap: at most `BLIPS_PER_CELL` blips in each `BLIP_CELL`-px square (on the
/// ground, at the centre's scale).
pub const BLIP_CELL: f64 = 180.0;
pub const BLIPS_PER_CELL: usize = 3;
/// Clear space round a dot (CSS px): dots are a density, never a pile.
pub const DOT_GAP: f64 = 6.0;
/// Tilted, a place this many zoom levels below the centre's no longer shows (the shader fades
/// it over the last level), so the horizon stays clear.
pub const HORIZON: f64 = 2.2;
/// Seconds a mark takes to fade in or out (DESIGN.md "Motion": 180 ms for small things).
pub const FADE_SECONDS: f64 = 0.18;

/// A place's own zoom: the camera's, less how much further its ground is than the centre's.
pub fn place_zoom(camera: &Camera, p: &crate::camera::Projector, x: f64, y: f64) -> f64 {
    if camera.pitch <= 0.01 {
        return camera.zoom;
    }
    camera.zoom - (p.clip_w(x, y) / camera.distance()).max(0.05).log2()
}

/// Circles taken on screen, in a dense grid over the view (and a margin round it). A circle
/// outside the grid files under the nearest edge cell: clamping keeps every neighbour that
/// could touch within the cells a query scans, and the distance test is exact.
struct Taken {
    cell: f64,
    origin: [f64; 2],
    cols: i64,
    rows: i64,
    cells: Vec<Vec<[f64; 3]>>,
}

impl Taken {
    /// An empty grid; [`Taken::reset`] sizes it before use.
    fn empty() -> Taken {
        Taken {
            cell: 1.0,
            origin: [0.0; 2],
            cols: 0,
            rows: 0,
            cells: Vec::new(),
        }
    }

    /// Empties the grid and lays it out as `cell`-px squares over a `w` × `h` view and `MARGIN`
    /// px round it, keeping the cells' allocations.
    fn reset(&mut self, cell: f64, w: f64, h: f64) {
        const MARGIN: f64 = 32.0;
        let cols = (((w + 2.0 * MARGIN) / cell).ceil() as i64).clamp(1, 4096);
        let rows = (((h + 2.0 * MARGIN) / cell).ceil() as i64).clamp(1, 4096);
        *self = Taken {
            cell,
            origin: [-MARGIN, -MARGIN],
            cols,
            rows,
            cells: std::mem::take(&mut self.cells),
        };
        self.cells.resize_with((cols * rows) as usize, Vec::new);
        self.cells.iter_mut().for_each(Vec::clear);
    }

    /// The cell under `at`, unclamped.
    fn key(&self, at: [f64; 2]) -> (i64, i64) {
        (
            ((at[0] - self.origin[0]) / self.cell).floor() as i64,
            ((at[1] - self.origin[1]) / self.cell).floor() as i64,
        )
    }

    fn slot(&self, cx: i64, cy: i64) -> usize {
        (cy.clamp(0, self.rows - 1) * self.cols + cx.clamp(0, self.cols - 1)) as usize
    }

    fn take(&mut self, at: [f64; 2], r: f64) {
        let (cx, cy) = self.key(at);
        let slot = self.slot(cx, cy);
        self.cells[slot].push([at[0], at[1], r]);
    }

    /// Whether a circle of radius `r` at `at` keeps `gap` clear of every taken circle. Radii
    /// stay under half a cell, so the neighbouring cells hold every circle that could touch.
    fn free(&self, at: [f64; 2], r: f64, gap: f64) -> bool {
        let (cx, cy) = self.key(at);
        let reach = ((r + gap) / self.cell).ceil() as i64 + 1;
        let (x0, x1) = ((cx - reach).max(0), (cx + reach).min(self.cols - 1));
        let (y0, y1) = ((cy - reach).max(0), (cy + reach).min(self.rows - 1));
        // A query beyond the grid scans its nearest edge cells, where the circles beyond it file.
        let (x0, x1) = (x0.min(self.cols - 1), x1.max(0));
        let (y0, y1) = (y0.min(self.rows - 1), y1.max(0));
        for y in y0..=y1 {
            for x in x0..=x1 {
                let list = &self.cells[(y * self.cols + x) as usize];
                for q in list {
                    let (dx, dy, need) = (q[0] - at[0], q[1] - at[1], q[2] + r + gap);
                    if dx * dx + dy * dy < need * need {
                        return false;
                    }
                }
            }
        }
        true
    }
}

/// A cheap hasher for small integer keys (the density grid's cells); SipHash is needlessly slow
/// in the per-frame placement loop.
#[derive(Default)]
struct CellHasher(u64);

impl Hasher for CellHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }

    fn write_u32(&mut self, n: u32) {
        self.write_u64(u64::from(n));
    }

    fn write_i64(&mut self, n: i64) {
        self.write_u64(n as u64);
    }

    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type CellHash = BuildHasherDefault<CellHasher>;

/// How the candidates rank: the selection, then results, then the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    Selected,
    Result,
    Place,
}

struct Candidate {
    /// The order it is placed in: class, tier, layer and whether it showed last frame packed in
    /// one word, then its distance from the centre (8 px steps), its id and its index.
    rank: (u32, u32, u32, u32),
    i: usize,
    at: [f64; 2],
    zoom: f64,
    class: Class,
}

/// Placement's working memory, kept from one view to the next so that placing allocates
/// nothing but the marks it returns.
pub struct PlaceScratch {
    candidates: Vec<Candidate>,
    result_ids: HashSet<u32, CellHash>,
    blips: Taken,
    dots: Taken,
    per_cell: HashMap<(i64, i64), usize, CellHash>,
}

impl Default for PlaceScratch {
    fn default() -> Self {
        PlaceScratch {
            candidates: Vec::new(),
            result_ids: HashSet::default(),
            blips: Taken::empty(),
            dots: Taken::empty(),
            per_cell: HashMap::default(),
        }
    }
}

/// Places draw this far past the view's edges (CSS px), so they do not pop in at the edge.
const SCREEN_MARGIN: f64 = 24.0;

/// Decides every place's mark for this view; `last` is last frame's (empty for none). Results
/// (`results`) keep their own marks clear.
pub fn place(
    scene: &MapScene,
    camera: &Camera,
    results: &MarkerLayout,
    last: &[PlaceMark],
) -> Vec<PlaceMark> {
    place_with(
        &mut PlaceScratch::default(),
        scene,
        None,
        camera,
        results,
        last,
    )
}

/// [`place`], reusing `scratch` and looking places up in `index` (the grid of
/// `scene.points`) instead of visiting every one: only places near the view can draw.
pub fn place_with(
    scratch: &mut PlaceScratch,
    scene: &MapScene,
    index: Option<&PointIndex>,
    camera: &Camera,
    results: &MarkerLayout,
    last: &[PlaceMark],
) -> Vec<PlaceMark> {
    let mut marks = vec![PlaceMark::None; scene.points.len()];
    let p = camera.projector();
    let (w, h) = (camera.width, camera.height);
    let was = |i: usize| last.get(i).copied().unwrap_or_default();
    let PlaceScratch {
        candidates,
        result_ids,
        blips,
        dots,
        per_cell,
    } = scratch;
    result_ids.clear();
    result_ids.extend(scene.markers.iter().map(|m| m.id));
    candidates.clear();
    let (cx, cy) = (w / 2.0, h / 2.0);
    let flat = camera.pitch <= 0.01;
    let mut consider = |i: usize| {
        let pt: &MapPoint = &scene.points[i];
        if !scene.shows_layer(pt.layer) {
            return;
        }
        let class = if scene.selected == Some(pt.id) {
            Class::Selected
        } else if result_ids.contains(&pt.id) {
            Class::Result
        } else {
            Class::Place
        };
        let tier = tier_zoom(pt.priority, scene.is_early(pt.layer));
        // Flat, every place is at the camera's zoom: a tier not yet shown needs no projecting.
        if class == Class::Place && flat && camera.zoom < tier {
            return;
        }
        let Some(at) = p.project(pt.x, pt.y, 0.0).filter(|s| {
            s[0] > -SCREEN_MARGIN
                && s[1] > -SCREEN_MARGIN
                && s[0] < w + SCREEN_MARGIN
                && s[1] < h + SCREEN_MARGIN
        }) else {
            return;
        };
        let zoom = place_zoom(camera, &p, pt.x, pt.y);
        let shows = zoom >= tier && zoom >= camera.zoom - HORIZON;
        if class != Class::Place || shows {
            // The selection and results, then highlights before detail, the layer list's order
            // within a tier, what showed last frame ahead of newcomers, then the nearest the
            // centre (and the id, then the index, so the order is total).
            let head = (class as u32) << 24
                | u32::from(pt.priority) << 16
                | u32::from(pt.layer) << 8
                | (255 - u32::from(was(i) as u8));
            let near = (((at[0] - cx).powi(2) + (at[1] - cy).powi(2)).sqrt() / 8.0) as u32;
            candidates.push(Candidate {
                rank: (head, near, pt.id, i as u32),
                i,
                at,
                zoom,
                class,
            });
        }
    };
    let index = index.filter(|ix| ix.is_for(&scene.points));
    // Flat and zoomed out past every tier, no place shows on its own: only the selection and
    // the results can, and the index finds them by id.
    let early_shown = scene.early & scene.layers != 0;
    let first_tier = (0..=3)
        .map(|t| tier_zoom(t, false))
        .fold(f64::INFINITY, f64::min);
    let forced_only = flat && !early_shown && camera.zoom < first_tier;
    match index {
        Some(ix) if forced_only && ix.ids_unique() => {
            let mut wanted: Vec<usize> = scene
                .selected
                .into_iter()
                .chain(scene.markers.iter().map(|m| m.id))
                .filter_map(|id| ix.of_id(id))
                .collect();
            wanted.sort_unstable();
            wanted.dedup();
            wanted.into_iter().for_each(&mut consider);
        }
        // Only places in the view's footprint (and its margin) can be on screen.
        Some(ix) => match ix.try_within(&camera.footprint(SCREEN_MARGIN + 8.0)) {
            Some(cells) => cells.for_each(|i| consider(i as usize)),
            None => (0..scene.points.len()).for_each(&mut consider),
        },
        None => (0..scene.points.len()).for_each(&mut consider),
    }
    candidates.sort_unstable_by_key(|c| c.rank);
    blips.reset(32.0, w, h);
    dots.reset(16.0, w, h);
    per_cell.clear();
    // The density grid is fixed to the ground (at the centre's scale), so a pan does not move
    // places from one cell to another and make blips take turns.
    let ground_cell = BLIP_CELL / camera.scale();
    let cell = |i: usize| {
        let pt = &scene.points[i];
        (
            (pt.x / ground_cell).floor() as i64,
            (pt.y / ground_cell).floor() as i64,
        )
    };
    let mut reserved = false;
    for c in candidates.iter() {
        if c.class == Class::Place && !reserved {
            // Results' own marks: after the results' places, before everything else.
            reserved = true;
            for s in &results.singles {
                blips.take(s.at, 8.5);
            }
            for d in &results.discs {
                blips.take(d.at, d.radius + 2.0);
            }
        }
        let pt = &scene.points[c.i];
        let forced = c.class != Class::Place;
        if is_blip(pt.priority, c.zoom) {
            let r = point_radius(pt.priority, c.zoom, true);
            let gap = BLIP_GAP
                + if was(c.i) == PlaceMark::Blip {
                    0.0
                } else {
                    NEWCOMER
                };
            let room = per_cell.get(&cell(c.i)).copied().unwrap_or(0) < BLIPS_PER_CELL;
            if forced || (room && blips.free(c.at, r, gap)) {
                blips.take(c.at, r);
                *per_cell.entry(cell(c.i)).or_default() += 1;
                marks[c.i] = PlaceMark::Blip;
                continue;
            }
        }
        let r = point_radius(pt.priority, c.zoom, false);
        if forced || (blips.free(c.at, r, 2.0) && dots.free(c.at, r, DOT_GAP)) {
            dots.take(c.at, r);
            marks[c.i] = PlaceMark::Dot;
        }
    }
    marks
}

/// Last frame's marks and how far each place has faded. A mark that changes fades out, then in
/// as its new kind; the first marks ever placed show at once. Advance it every frame.
#[derive(Clone, Debug, Default)]
pub struct PlaceFades {
    points: Option<Arc<[MapPoint]>>,
    /// What each place should show.
    target: Vec<PlaceMark>,
    /// What each place shows now, and how far it has faded in.
    shown: Vec<PlaceMark>,
    alpha: Vec<f32>,
    last: Option<f64>,
    primed: bool,
    /// Whether a mark is still fading (kept up to date by `update` and `advance`, so asking is
    /// free every frame).
    fading: bool,
    /// Changes whenever what a place shows (its mark or its fade) may have changed.
    version: u64,
}

impl PlaceFades {
    /// Last frame's marks, by point index (empty before the first).
    pub fn targets(&self, points: &Arc<[MapPoint]>) -> &[PlaceMark] {
        if self.is_for(points) {
            &self.target
        } else {
            &[]
        }
    }

    fn is_for(&self, points: &Arc<[MapPoint]>) -> bool {
        self.points.as_ref().is_some_and(|p| Arc::ptr_eq(p, points))
    }

    /// Takes this frame's marks.
    pub fn update(&mut self, points: &Arc<[MapPoint]>, marks: Vec<PlaceMark>) {
        if !self.is_for(points) || self.shown.len() != marks.len() {
            self.points = Some(Arc::clone(points));
            self.shown = vec![PlaceMark::None; marks.len()];
            self.alpha = vec![0.0; marks.len()];
            self.primed = false;
            self.version += 1;
        }
        if !self.primed && marks.iter().any(|m| *m != PlaceMark::None) {
            self.primed = true;
            self.shown.clone_from(&marks);
            self.alpha = marks
                .iter()
                .map(|m| if *m == PlaceMark::None { 0.0 } else { 1.0 })
                .collect();
            self.version += 1;
        }
        if self.target != marks {
            self.target = marks;
            self.version += 1;
        }
        self.fading = self.any_fading();
    }

    /// What place `i` draws as now and how far it has faded in.
    pub fn state(&self, i: usize) -> (PlaceMark, f32) {
        (
            self.shown.get(i).copied().unwrap_or_default(),
            self.alpha.get(i).copied().unwrap_or(0.0),
        )
    }

    /// What every place draws as now and how far each has faded in, by point index.
    pub fn states(&self) -> (&[PlaceMark], &[f32]) {
        (&self.shown, &self.alpha)
    }

    /// A number that changes whenever what a place draws may have changed: the same number,
    /// the same [`PlaceFades::states`].
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Whether any mark is still fading.
    pub fn fading(&self) -> bool {
        self.fading
    }

    fn any_fading(&self) -> bool {
        self.target
            .iter()
            .zip(&self.shown)
            .zip(&self.alpha)
            .any(|((t, s), a)| t != s || (*t != PlaceMark::None && *a < 1.0))
    }

    /// Moves every mark toward its target to `now` (seconds); true while one is still fading.
    pub fn advance(&mut self, now: f64) -> bool {
        let last = self.last.replace(now).unwrap_or(now);
        if !self.fading {
            return false;
        }
        let dt = match now - last {
            dt if dt > 0.1 => 1.0 / 60.0,
            dt => dt.max(0.0),
        };
        let step = (dt / FADE_SECONDS) as f32;
        let mut fading = false;
        for ((t, s), a) in self
            .target
            .iter()
            .zip(self.shown.iter_mut())
            .zip(self.alpha.iter_mut())
        {
            if t == s {
                if *t != PlaceMark::None {
                    *a = (*a + step).min(1.0);
                    fading |= *a < 1.0;
                }
            } else {
                *a = (*a - step).max(0.0);
                if *a <= 0.0 {
                    *s = *t;
                }
                fading |= *t != *s || (*t != PlaceMark::None && *a < 1.0);
            }
        }
        self.fading = fading;
        self.version += 1;
        fading
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgba;
    use crate::scene::{Marker, NO_GLYPH};

    fn point(id: u32, x: f64, y: f64, priority: u8, layer: u8) -> MapPoint {
        MapPoint {
            id,
            x,
            y,
            color: Rgba::hex(0xffffff),
            layer,
            priority,
            label: Arc::from(format!("p{id}")),
            glyph: NO_GLYPH,
        }
    }

    fn scene(points: Vec<MapPoint>) -> MapScene {
        MapScene {
            points: points.into(),
            ..MapScene::default()
        }
    }

    fn camera(zoom: f64) -> Camera {
        Camera::new(0.0, 0.0, zoom, 800.0, 600.0)
    }

    #[test]
    fn overlapping_blips_give_way_by_tier_then_layer_and_become_dots() {
        let c = camera(16.5);
        let k = c.scale();
        let s = scene(vec![
            point(1, 0.0, 0.0, 2, 3),
            point(2, 6.0 / k, 0.0, 0, 5),
            point(3, 12.0 / k, 0.0, 2, 1),
            point(4, 300.0 / k, 0.0, 2, 3),
        ]);
        let marks = place(&s, &c, &MarkerLayout::default(), &[]);
        // The highlight wins its room; the detail beside it turns into a dot or gives way.
        assert_eq!(marks[1], PlaceMark::Blip);
        assert_ne!(marks[0], PlaceMark::Blip);
        assert_ne!(marks[2], PlaceMark::Blip);
        assert_eq!(marks[3], PlaceMark::Blip, "far enough apart");
        // No two blips overlap, whatever the order.
        let blips: Vec<f64> = (0..4)
            .filter(|&i| marks[i] == PlaceMark::Blip)
            .map(|i| s.points[i].x * k)
            .collect();
        for a in &blips {
            for b in &blips {
                assert!(a == b || (a - b).abs() >= 2.0 * point_radius(2, 16.5, true));
            }
        }
    }

    #[test]
    fn a_crowd_is_capped_per_patch_of_screen() {
        let c = camera(17.0);
        let k = c.scale();
        // A 12 × 12 grid of places 30 px apart: plenty of room each, too many for the patch.
        let pts: Vec<MapPoint> = (0..144)
            .map(|n| {
                let (i, j) = (f64::from(n % 12), f64::from(n / 12));
                point(n, (i * 30.0 - 165.0) / k, (j * 30.0 - 165.0) / k, 2, 0)
            })
            .collect();
        let s = scene(pts);
        let marks = place(&s, &c, &MarkerLayout::default(), &[]);
        let blips = marks.iter().filter(|m| **m == PlaceMark::Blip).count();
        let dots = marks.iter().filter(|m| **m == PlaceMark::Dot).count();
        // 360 px square spans at most 9 cells (3 × 3, on the ground): 27 blips at most.
        assert!(blips <= 9 * BLIPS_PER_CELL, "{blips} blips");
        assert!(blips >= 4, "{blips} blips");
        assert!(dots > 0, "the rest stay as dots where they fit");
    }

    #[test]
    fn the_selection_and_results_always_show_as_blips() {
        let c = camera(16.5);
        let k = c.scale();
        let mut s = scene(vec![
            point(1, 0.0, 0.0, 0, 0),
            point(2, 4.0 / k, 0.0, 3, 9),
            point(3, -4.0 / k, 0.0, 3, 9),
        ]);
        s.selected = Some(2);
        s.markers = vec![Marker {
            id: 3,
            x: -4.0 / k,
            y: 0.0,
            label: None,
            color: None,
        }]
        .into();
        let results = crate::layout::markers(&s, &c);
        let marks = place(&s, &c, &results, &[]);
        assert_eq!(marks[1], PlaceMark::Blip, "selected");
        assert_eq!(marks[2], PlaceMark::Blip, "a result");
        assert_ne!(marks[0], PlaceMark::Blip, "the highlight gives way to both");
    }

    #[test]
    fn a_blip_that_showed_keeps_its_room_against_a_newcomer() {
        let c = camera(16.5);
        let k = c.scale();
        let r = point_radius(2, 16.5, true);
        // Just far enough for two blips that both showed, not for a newcomer.
        let d = (2.0 * r + BLIP_GAP + 1.0) / k;
        let s = scene(vec![point(1, 0.0, 0.0, 2, 0), point(2, d, 0.0, 2, 0)]);
        let first = place(&s, &c, &MarkerLayout::default(), &[]);
        assert_eq!(first.iter().filter(|m| **m == PlaceMark::Blip).count(), 1);
        let both = [PlaceMark::Blip, PlaceMark::Blip];
        let kept = place(&s, &c, &MarkerLayout::default(), &both);
        assert_eq!(kept, both.to_vec());
    }

    #[test]
    fn tilted_far_places_shrink_to_dots_and_the_horizon_clears() {
        let c = camera(16.0).with_pitch(1.0);
        let p = c.projector();
        // Walk up the screen's centre line: the place's own zoom falls with distance.
        let near = p.unproject(400.0, 560.0);
        let far = p.unproject(400.0, 40.0);
        assert!(place_zoom(&c, &p, near[0], near[1]) > place_zoom(&c, &p, far[0], far[1]) + 1.0);
        let s = scene(vec![
            point(1, near[0], near[1], 2, 0),
            point(2, far[0], far[1], 2, 0),
        ]);
        let marks = place(&s, &c, &MarkerLayout::default(), &[]);
        assert_eq!(marks[0], PlaceMark::Blip);
        assert_ne!(marks[1], PlaceMark::Blip);
    }

    #[test]
    fn tiers_still_reveal_in_order() {
        let s = scene(vec![point(1, 0.0, 0.0, 0, 0), point(2, 500.0, 0.0, 3, 0)]);
        let at = |zoom| place(&s, &camera(zoom), &MarkerLayout::default(), &[]);
        assert_eq!(at(11.9), vec![PlaceMark::None; 2], "a calm first view");
        assert_eq!(at(12.4), vec![PlaceMark::Dot, PlaceMark::None]);
        assert_eq!(at(13.5)[0], PlaceMark::Blip);
        assert_eq!(at(14.6)[1], PlaceMark::Dot);
    }

    #[test]
    fn the_fades_version_moves_only_when_a_mark_may_change() {
        let pts: Arc<[MapPoint]> = vec![point(1, 0.0, 0.0, 0, 0), point(2, 9.0, 0.0, 0, 0)].into();
        let mut f = PlaceFades::default();
        f.update(&pts, vec![PlaceMark::Blip, PlaceMark::None]);
        let v = f.version();
        assert!(!f.fading(), "the first marks show at once");
        // The same marks again (a pan that changes nothing), and time passing at rest.
        f.update(&pts, vec![PlaceMark::Blip, PlaceMark::None]);
        assert!(!f.advance(0.5));
        assert_eq!(f.version(), v);
        // A new mark fades in: the version moves while it does, then rests.
        f.update(&pts, vec![PlaceMark::Blip, PlaceMark::Dot]);
        assert!(f.fading());
        assert_ne!(f.version(), v);
        let mut t = 0.5;
        while f.advance(t) {
            t += 1.0 / 60.0;
        }
        assert_eq!(f.states().0, &[PlaceMark::Blip, PlaceMark::Dot]);
        let rested = f.version();
        assert!(!f.advance(t + 1.0));
        assert_eq!(f.version(), rested);
    }

    #[test]
    fn marks_fade_out_before_they_change_kind() {
        let pts: Arc<[MapPoint]> = vec![point(1, 0.0, 0.0, 0, 0)].into();
        let mut f = PlaceFades::default();
        f.update(&pts, vec![PlaceMark::Blip]);
        assert_eq!(
            f.state(0),
            (PlaceMark::Blip, 1.0),
            "the first marks show at once"
        );
        f.advance(0.0);
        f.update(&pts, vec![PlaceMark::Dot]);
        assert!(f.advance(0.09));
        let (kind, alpha) = f.state(0);
        assert_eq!(kind, PlaceMark::Blip);
        assert!(alpha < 0.6);
        f.advance(0.18);
        assert_eq!(f.state(0).0, PlaceMark::Dot);
        f.advance(0.27);
        assert!(!f.advance(0.36));
        assert_eq!(f.state(0), (PlaceMark::Dot, 1.0));
    }
}
