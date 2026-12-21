//! Map text: area names, place names and results, placed in priority order and skipped where they
//! would overlap one already placed (`src/web/engine/labels.ts`). Placement is pure; `view` turns
//! the placed labels into absolutely positioned Rune text over the map's slot, so Rune shapes and
//! draws the glyphs (the same text system as the rest of the app, on the web too).
//!
//! Sizes are estimated from the character count, as the TS engine does before a label is first
//! rasterised; the text element is given the estimated box and centres its line inside it.

use std::sync::Arc;

use crate::camera::Camera;
use crate::layout::{FrameLayout, point_shows};
use crate::palette::{LabelPaint, MapPalette};
use crate::scene::{MapScene, PointIndex};

/// Labels keep this far from the screen's edges.
const EDGE: f64 = 4.0;
/// Collision boxes shrink by this much on every side, so neighbours may nearly touch.
const PAD: f64 = 2.0;
/// At most this many place names per view.
const MAX_PLACES: usize = 60;
/// Too many candidates in view (zoomed out over a dense area): no place names.
const MAX_CANDIDATES: usize = 1500;

/// A label's look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelStyle {
    City,
    Area,
    Minor,
    Place,
    Result,
    /// A results disc's count.
    Count,
}

impl LabelStyle {
    /// Font size (CSS px), weight and halo width.
    pub fn metrics(self) -> (f32, f32, f32) {
        match self {
            LabelStyle::City => (19.0, 800.0, 3.5),
            LabelStyle::Area => (12.5, 600.0, 3.0),
            LabelStyle::Minor => (11.0, 500.0, 2.6),
            LabelStyle::Place => (11.5, 600.0, 3.0),
            LabelStyle::Result => (12.5, 700.0, 3.5),
            LabelStyle::Count => (12.0, 700.0, 0.0),
        }
    }

    pub fn paint(self, palette: &MapPalette) -> LabelPaint {
        let l = &palette.labels;
        match self {
            LabelStyle::City => l.city,
            LabelStyle::Area => l.area,
            LabelStyle::Minor => l.minor,
            LabelStyle::Place => l.place,
            LabelStyle::Result => l.result,
            LabelStyle::Count => LabelPaint {
                color: palette.on_signal,
                halo: palette.on_signal.with_alpha(0.0),
            },
        }
    }

    /// The estimated box of `text` in this style (CSS px), halo included.
    pub fn size(self, text: &str) -> (f64, f64) {
        let (size, weight, halo) = self.metrics();
        let (size, halo) = (f64::from(size), f64::from(halo));
        let per_char = if weight >= 700.0 { 0.6 } else { 0.56 };
        let w = text.chars().count() as f64 * size * per_char + halo * 2.0 + 2.0;
        (w.ceil(), (size * 1.25 + halo * 2.0).ceil())
    }
}

/// A placed label: its text, the top-left and size of its box (CSS px), its style and opacity.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: Arc<str>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub style: LabelStyle,
    pub alpha: f32,
}

/// Places labels without overlap, in the order asked.
pub struct Placer {
    width: f64,
    height: f64,
    taken: Vec<[f64; 4]>,
    pub placed: Vec<Label>,
}

impl Placer {
    pub fn new(width: f64, height: f64) -> Placer {
        Placer {
            width,
            height,
            taken: Vec::new(),
            placed: Vec::new(),
        }
    }

    /// Keeps labels off a mark of radius `r` at (x, y).
    pub fn reserve(&mut self, x: f64, y: f64, r: f64) {
        self.taken.push([x - r, y - r, x + r, y + r]);
    }

    fn free(&self, b: [f64; 4]) -> bool {
        self.taken
            .iter()
            .all(|t| b[0] >= t[2] || b[2] <= t[0] || b[1] >= t[3] || b[3] <= t[1])
    }

    /// Places `text` centred on `at`, or with its top `dy` below it. A `forced` label always shows,
    /// sliding along to stay whole at the screen's edge. Returns whether it was placed.
    pub fn place(
        &mut self,
        text: &Arc<str>,
        [x, y]: [f64; 2],
        dy: Option<f64>,
        style: LabelStyle,
        alpha: f32,
        forced: bool,
    ) -> bool {
        let (w, h) = style.size(text);
        let slide = if forced {
            (EDGE - (x - w / 2.0)).max(0.0) + (self.width - EDGE - (x + w / 2.0)).min(0.0)
        } else {
            0.0
        };
        let x0 = x + slide - w / 2.0;
        let y0 = dy.map_or(y - h / 2.0, |dy| y + dy);
        let inside =
            x0 >= EDGE && x0 + w <= self.width - EDGE && y0 >= EDGE && y0 + h <= self.height - EDGE;
        let b = [x0 + PAD, y0 + PAD, x0 + w - PAD, y0 + h - PAD];
        if !forced && !(inside && self.free(b)) {
            return false;
        }
        self.taken.push(b);
        self.placed.push(Label {
            text: Arc::clone(text),
            x: x0,
            y: y0,
            w,
            h,
            style,
            alpha,
        });
        true
    }
}

fn region_style(kind: crate::scene::RegionKind) -> LabelStyle {
    use crate::scene::RegionKind::*;
    match kind {
        City => LabelStyle::City,
        Island | Nature | District => LabelStyle::Area,
        Neighborhood => LabelStyle::Minor,
    }
}

/// Every label for this view, most important first: results, area names (biggest first), then
/// place names (highlights, then nearest the centre). Disc counts are returned too.
pub fn layout(
    scene: &MapScene,
    index: &PointIndex,
    camera: &Camera,
    frame: &FrameLayout,
) -> Vec<Label> {
    let p = camera.projector();
    let zoom = camera.zoom;
    let mut placer = Placer::new(camera.width, camera.height);
    for s in &frame.markers.singles {
        placer.reserve(s.at[0], s.at[1], 8.5);
    }
    for d in &frame.markers.discs {
        placer.reserve(d.at[0], d.at[1], d.radius + 2.0);
        let count: Arc<str> = d.members.len().to_string().into();
        let (w, h) = LabelStyle::Count.size(&count);
        placer.placed.push(Label {
            text: count,
            x: d.at[0] - w / 2.0,
            y: d.at[1] - h / 2.0,
            w,
            h,
            style: LabelStyle::Count,
            alpha: 1.0,
        });
    }
    // Only the top result may overlap; the rest give way to each other.
    for (i, s) in frame.markers.singles.iter().enumerate() {
        if let Some(text) = &scene.markers[s.index].label {
            placer.place(
                text,
                [s.at[0], s.at[1]],
                Some(12.0),
                LabelStyle::Result,
                1.0,
                i == 0,
            );
        }
    }
    let mut regions: Vec<_> = scene.regions.iter().collect();
    regions.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then(b.importance.total_cmp(&a.importance))
    });
    for r in regions {
        let (from, to) = r.kind.zoom_range();
        if zoom < from || zoom > to {
            continue;
        }
        let Some(at) = p.project(r.x, r.y, 0.0) else {
            continue;
        };
        let alpha =
            (((zoom - from) / 0.5 + 0.001).min(1.0) * if scene.dim { 0.5 } else { 1.0 }) as f32;
        placer.place(
            &r.name,
            [at[0], at[1]],
            None,
            region_style(r.kind),
            alpha,
            false,
        );
    }
    if !scene.dim && zoom >= 13.0 {
        place_names(scene, index, camera, &frame.hidden, &mut placer);
    }
    placer.placed
}

/// The zoom a place's name shows from, by tier.
fn name_zoom(priority: u8) -> f64 {
    match priority {
        0 => 13.0,
        1 => 15.0,
        _ => 16.2,
    }
}

fn place_names(
    scene: &MapScene,
    index: &PointIndex,
    camera: &Camera,
    hidden: &[u32],
    placer: &mut Placer,
) {
    let zoom = camera.zoom;
    let mut candidates: Vec<usize> = index
        .within(&camera.footprint(0.0))
        .map(|i| i as usize)
        .filter(|&i| {
            zoom >= name_zoom(scene.points[i].priority)
                && point_shows(scene, i, zoom)
                && hidden.binary_search(&(i as u32)).is_err()
        })
        .collect();
    if candidates.len() > MAX_CANDIDATES {
        return;
    }
    let near =
        |i: usize| (scene.points[i].x - camera.x).powi(2) + (scene.points[i].y - camera.y).powi(2);
    candidates.sort_by(|&a, &b| {
        scene.points[a]
            .priority
            .cmp(&scene.points[b].priority)
            .then(near(a).total_cmp(&near(b)))
    });
    let p = camera.projector();
    let mut drawn = 0;
    for i in candidates {
        let pt = &scene.points[i];
        let Some(at) = p.project(pt.x, pt.y, 0.0) else {
            continue;
        };
        let r = if pt.priority == 0 || zoom > 15.6 {
            12.0
        } else {
            5.0
        };
        if placer.place(
            &pt.label,
            [at[0], at[1]],
            Some(r + 1.0),
            LabelStyle::Place,
            1.0,
            false,
        ) {
            drawn += 1;
        }
        if drawn >= MAX_PLACES {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgba;
    use crate::layout::MarkerLayout;
    use crate::scene::{MapPoint, MapRegion, RegionKind};

    fn region(name: &str, kind: RegionKind, x: f64, importance: f64) -> MapRegion {
        MapRegion {
            name: name.into(),
            kind,
            x,
            y: 0.0,
            importance,
        }
    }

    fn frame(markers: &MarkerLayout) -> FrameLayout {
        FrameLayout {
            markers: markers.clone(),
            hidden: Vec::new(),
        }
    }

    #[test]
    fn labels_never_overlap_and_bigger_areas_win() {
        let scene = MapScene {
            regions: vec![
                region("Small", RegionKind::Neighborhood, 0.0, 9.0),
                region("Vice City", RegionKind::City, 0.0, 1.0),
            ]
            .into(),
            ..MapScene::default()
        };
        let camera = Camera::new(0.0, 0.0, 14.0, 400.0, 300.0);
        let index = PointIndex::new(&scene.points);
        let none = MarkerLayout::default();
        let labels = layout(&scene, &index, &camera, &frame(&none));
        assert_eq!(
            labels.iter().map(|l| &*l.text).collect::<Vec<_>>(),
            vec!["Vice City"]
        );
    }

    #[test]
    fn region_names_show_in_their_zoom_band() {
        let scene = MapScene {
            regions: vec![region("Ocean Beach", RegionKind::Neighborhood, 0.0, 1.0)].into(),
            ..MapScene::default()
        };
        let index = PointIndex::new(&scene.points);
        let none = MarkerLayout::default();
        let at = |zoom| {
            layout(
                &scene,
                &index,
                &Camera::new(0.0, 0.0, zoom, 400.0, 300.0),
                &frame(&none),
            )
            .len()
        };
        assert_eq!((at(12.0), at(14.0), at(18.0)), (0, 1, 0));
    }

    #[test]
    fn place_names_go_highlights_first_and_stay_on_screen() {
        let pt = |id, x, priority| MapPoint {
            id,
            x,
            y: 0.0,
            color: Rgba::hex(0xffffff),
            layer: 0,
            priority,
            label: format!("Place {id}").into(),
            glyph: crate::scene::NO_GLYPH,
        };
        let camera = Camera::new(0.0, 0.0, 17.0, 400.0, 300.0);
        let k = camera.scale();
        let scene = MapScene {
            points: vec![pt(1, 0.0, 2), pt(2, 4.0 / k, 0), pt(3, 900.0 / k, 0)].into(),
            ..MapScene::default()
        };
        let index = PointIndex::new(&scene.points);
        let none = MarkerLayout::default();
        let labels = layout(&scene, &index, &camera, &frame(&none));
        // Place 2 (a highlight) wins the spot it shares with place 1; place 3 is off screen.
        assert_eq!(
            labels.iter().map(|l| &*l.text).collect::<Vec<_>>(),
            vec!["Place 2"]
        );
        assert!(
            labels
                .iter()
                .all(|l| l.x >= EDGE && l.x + l.w <= 400.0 - EDGE)
        );
    }

    #[test]
    fn a_forced_label_slides_to_stay_whole() {
        let mut p = Placer::new(200.0, 100.0);
        let text: Arc<str> = "A rather long result name".into();
        assert!(p.place(
            &text,
            [2.0, 50.0],
            Some(12.0),
            LabelStyle::Result,
            1.0,
            true
        ));
        assert!(p.placed[0].x >= EDGE - 1e-9);
        assert!(!p.place(
            &text,
            [2.0, 50.0],
            Some(12.0),
            LabelStyle::Result,
            1.0,
            false
        ));
    }
}
