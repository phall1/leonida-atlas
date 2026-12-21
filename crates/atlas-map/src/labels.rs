//! Map text: area names, place names and results, placed in priority order and skipped where they
//! would overlap one already placed. Placement is pure; [`LabelFades`] remembers what showed last
//! frame (so a label that showed keeps its place: hysteresis, no flicker while panning) and fades
//! labels in and out; `view` turns the drawn labels into absolutely positioned Rune text over the
//! map's slot, so Rune shapes and draws the glyphs in the theme's faces.
//!
//! Every box is measured by Rune (`rune::text::measure`) in the face, size, weight and tracking
//! the label is drawn in, so collision boxes are the real ink boxes plus the halo.
//!
//! The basemap's roads carry no names (`data/basemap/roads.geojson`: class, z, gps, oneway), so
//! there are no street labels: the map never invents a name.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use rune::TextStyle;

use crate::camera::Camera;
use crate::fonts::MapFonts;
use crate::layout::{FrameLayout, point_shows};
use crate::palette::{LabelPaint, MapPalette};
use crate::places::PlaceMark;
use crate::scene::{MapScene, PointIndex, RegionKind};

/// Labels keep this far from the screen's edges.
const EDGE: f64 = 4.0;
/// Collision boxes shrink by this much on every side, so neighbours may nearly touch.
const PAD: f64 = 2.0;
/// A label that did not show last frame needs this much more clearance to come in, so two
/// labels at the edge of colliding do not take turns frame after frame.
const NEWCOMER: f64 = 3.0;
/// At most this many place names per view.
const MAX_PLACES: usize = 60;
/// Too many candidates in view (zoomed out over a dense area): no place names.
const MAX_CANDIDATES: usize = 1500;
/// Seconds a label takes to fade in or out (DESIGN.md "Motion": 180 ms for small things).
pub const FADE_SECONDS: f64 = 0.18;

/// A label's look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LabelStyle {
    /// City names: the display face, never all caps.
    City,
    /// Islands, nature areas and districts.
    Area,
    /// Neighbourhoods: small tracked capitals.
    Minor,
    Place,
    Result,
    /// A results disc's count.
    Count,
}

impl LabelStyle {
    /// The Rune text style: face, size (CSS px), weight and tracking.
    pub fn text_style(self, fonts: &MapFonts) -> TextStyle {
        let text = |size, weight| TextStyle::new(size, weight).family(fonts.text);
        match self {
            LabelStyle::City => TextStyle::new(20.0, 800.0).family(fonts.display),
            LabelStyle::Area => text(13.0, 600.0).tracking(0.2),
            LabelStyle::Minor => text(10.5, 600.0).tracking(1.4),
            LabelStyle::Place => text(11.5, 600.0),
            LabelStyle::Result => text(12.5, 700.0),
            LabelStyle::Count => text(12.0, 700.0),
        }
    }

    /// The halo's width outside the glyphs (CSS px); 0 draws none.
    pub fn halo(self) -> f32 {
        match self {
            LabelStyle::City => 2.6,
            LabelStyle::Area | LabelStyle::Result => 2.2,
            LabelStyle::Minor | LabelStyle::Place => 2.0,
            LabelStyle::Count => 0.0,
        }
    }

    /// Whether the style sets its text in capitals.
    pub fn caps(self) -> bool {
        self == LabelStyle::Minor
    }

    pub fn paint(self, palette: &MapPalette) -> LabelPaint {
        let l = &palette.labels;
        // Secondary names: a solid, muted tier (the theme's colour a step toward the land) on a
        // halo of the land itself, so they read as quieter type, not as greyed-out type.
        let quiet = |p: LabelPaint, toward: f32| LabelPaint {
            color: p.color.over(toward, palette.land),
            halo: palette.land.with_alpha(p.halo.a),
        };
        match self {
            LabelStyle::City => l.city,
            LabelStyle::Area => quiet(l.area, 0.82),
            LabelStyle::Minor => quiet(l.minor, 1.0),
            LabelStyle::Place => l.place,
            LabelStyle::Result => l.result,
            LabelStyle::Count => LabelPaint {
                color: palette.on_signal,
                halo: palette.on_signal.with_alpha(0.0),
            },
        }
    }

    /// The box of `text` set in this style (CSS px), halo included, as Rune measures it.
    pub fn size(self, text: &str, fonts: &MapFonts) -> (f64, f64) {
        let (w, h) = rune::text::measure(text, &[], self.text_style(fonts), None);
        let halo = f64::from(self.halo());
        (
            (f64::from(w) + halo * 2.0).ceil(),
            (f64::from(h) + halo * 2.0).ceil(),
        )
    }
}

/// A label's text as drawn (in capitals where its style sets them) and its box.
#[derive(Clone)]
struct Measured {
    text: Arc<str>,
    w: f64,
    h: f64,
}

/// Label text measured once per string, style and faces: names come back frame after frame,
/// and measuring (shaping) is the costly part of placing them. Emptied when Rune's fonts change
/// (a face loading changes every measure) and when it grows past `MEASURED_CAP` strings.
#[derive(Default)]
struct MeasureCache {
    font_epoch: u64,
    entries: usize,
    by_look: HashMap<(LabelStyle, MapFonts), HashMap<Arc<str>, Measured>>,
}

const MEASURED_CAP: usize = 16_384;

thread_local! {
    static MEASURED: RefCell<MeasureCache> = RefCell::default();
}

impl MeasureCache {
    /// Forgets every measure when Rune's fonts have changed since the last call.
    fn sync() {
        let epoch = rune::text::font_epoch();
        MEASURED.with_borrow_mut(|c| {
            if c.font_epoch != epoch {
                *c = MeasureCache {
                    font_epoch: epoch,
                    ..MeasureCache::default()
                };
            }
        });
    }

    /// `text` set in `style`: as drawn, and its box (`LabelStyle::size`).
    fn get(style: LabelStyle, fonts: &MapFonts, text: &str, shared: Option<&Arc<str>>) -> Measured {
        MEASURED.with_borrow_mut(|c| {
            if let Some(m) = c.by_look.get(&(style, *fonts)).and_then(|m| m.get(text)) {
                return m.clone();
            }
            if c.entries >= MEASURED_CAP {
                c.by_look.clear();
                c.entries = 0;
            }
            let key: Arc<str> = shared.map_or_else(|| Arc::from(text), Arc::clone);
            let drawn = if style.caps() {
                Arc::from(text.to_uppercase())
            } else {
                Arc::clone(&key)
            };
            let (w, h) = style.size(&drawn, fonts);
            let m = Measured { text: drawn, w, h };
            c.by_look
                .entry((style, *fonts))
                .or_default()
                .insert(key, m.clone());
            c.entries += 1;
            m
        })
    }
}

/// Which thing a label names: its identity across frames (and its element's key).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LabelKey {
    /// An area name, by its index in `MapScene::regions`.
    Region(u32),
    /// A place name, by `MapPoint::id`.
    Place(u32),
    /// A result's name, by `Marker::id`.
    Result(u32),
    /// A results disc's count, by its first member's `Marker::id`.
    Count(u32),
}

/// A placed label: its text (as drawn), the top-left and size of its box (CSS px), its style and
/// opacity, and the ground point it hangs from.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub key: LabelKey,
    pub text: Arc<str>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub style: LabelStyle,
    pub alpha: f32,
    /// Game metres it names.
    pub world: [f64; 2],
    /// Its top this far below the point, or None to centre on it.
    pub dy: Option<f64>,
}

/// Places labels without overlap, in the order asked.
pub struct Placer<'a> {
    width: f64,
    height: f64,
    fonts: MapFonts,
    shown: Option<&'a LabelFades>,
    taken: Vec<[f64; 4]>,
    pub placed: Vec<Label>,
}

/// What to place: a label's identity, text, ground point and look.
pub struct Ask<'t> {
    pub key: LabelKey,
    pub text: &'t Arc<str>,
    pub world: [f64; 2],
    /// Where it projects on screen (CSS px).
    pub at: [f64; 2],
    pub dy: Option<f64>,
    pub style: LabelStyle,
    pub alpha: f32,
    /// Always shows, sliding along to stay whole at the screen's edge.
    pub forced: bool,
}

impl<'a> Placer<'a> {
    /// A placer for a `width` × `height` view; `shown` is what showed last frame.
    pub fn new(width: f64, height: f64, fonts: MapFonts, shown: Option<&'a LabelFades>) -> Self {
        MeasureCache::sync();
        Placer {
            width,
            height,
            fonts,
            shown,
            taken: Vec::new(),
            placed: Vec::new(),
        }
    }

    fn was_shown(&self, key: LabelKey) -> bool {
        self.shown.is_some_and(|f| f.is_shown(key))
    }

    /// Keeps labels off a mark of radius `r` at (x, y).
    pub fn reserve(&mut self, x: f64, y: f64, r: f64) {
        self.taken.push([x - r, y - r, x + r, y + r]);
    }

    fn free(&self, b: [f64; 4], margin: f64) -> bool {
        self.taken.iter().all(|t| {
            b[0] >= t[2] + margin
                || b[2] + margin <= t[0]
                || b[1] >= t[3] + margin
                || b[3] + margin <= t[1]
        })
    }

    /// Places a label; returns whether it was placed.
    pub fn place(&mut self, ask: Ask<'_>) -> bool {
        let style = ask.style;
        let Measured { text, w, h } =
            MeasureCache::get(style, &self.fonts, ask.text, Some(ask.text));
        let [x, y] = ask.at;
        let slide = if ask.forced {
            (EDGE - (x - w / 2.0)).max(0.0) + (self.width - EDGE - (x + w / 2.0)).min(0.0)
        } else {
            0.0
        };
        let x0 = x + slide - w / 2.0;
        let y0 = ask.dy.map_or(y - h / 2.0, |dy| y + dy);
        // A label that showed may run to the very edge before it gives way; a newcomer keeps clear.
        let old = self.was_shown(ask.key);
        let (edge, margin) = if old { (0.0, 0.0) } else { (EDGE, NEWCOMER) };
        let inside =
            x0 >= edge && x0 + w <= self.width - edge && y0 >= edge && y0 + h <= self.height - edge;
        let b = [x0 + PAD, y0 + PAD, x0 + w - PAD, y0 + h - PAD];
        if !ask.forced && !(inside && self.free(b, margin)) {
            return false;
        }
        self.taken.push(b);
        self.placed.push(Label {
            key: ask.key,
            text,
            x: x0,
            y: y0,
            w,
            h,
            style,
            alpha: ask.alpha,
            world: ask.world,
            dy: ask.dy,
        });
        true
    }
}

/// `n` in decimal digits, written into `buf`.
fn decimal(mut n: usize, buf: &mut [u8; 20]) -> &str {
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    std::str::from_utf8(&buf[i..]).expect("ASCII digits")
}

fn region_style(kind: RegionKind) -> LabelStyle {
    match kind {
        RegionKind::City => LabelStyle::City,
        RegionKind::Island | RegionKind::Nature | RegionKind::District => LabelStyle::Area,
        RegionKind::Neighborhood => LabelStyle::Minor,
    }
}

/// Every label for this view, most important first: results, area names (biggest first), then
/// place names (highlights, then nearest the centre). Disc counts are returned too. Labels in
/// `shown` (last frame's) keep their place ahead of newcomers of the same rank.
pub fn layout(
    scene: &MapScene,
    index: &PointIndex,
    camera: &Camera,
    frame: &FrameLayout,
    shown: Option<&LabelFades>,
) -> Vec<Label> {
    let p = camera.projector();
    let zoom = camera.zoom;
    let mut placer = Placer::new(camera.width, camera.height, scene.fonts, shown);
    for s in &frame.markers.singles {
        placer.reserve(s.at[0], s.at[1], 8.5);
    }
    for d in &frame.markers.discs {
        placer.reserve(d.at[0], d.at[1], d.radius + 2.0);
        let mut digits = [0u8; 20];
        let count = decimal(d.members.len(), &mut digits);
        let Measured { text, w, h } =
            MeasureCache::get(LabelStyle::Count, &scene.fonts, count, None);
        placer.placed.push(Label {
            key: LabelKey::Count(scene.markers[d.members[0]].id),
            text,
            x: d.at[0] - w / 2.0,
            y: d.at[1] - h / 2.0,
            w,
            h,
            style: LabelStyle::Count,
            alpha: 1.0,
            world: [d.x, d.y],
            dy: None,
        });
    }
    // Only the top result may overlap; the rest give way to each other.
    for (i, s) in frame.markers.singles.iter().enumerate() {
        let m = &scene.markers[s.index];
        if let Some(text) = &m.label {
            placer.place(Ask {
                key: LabelKey::Result(m.id),
                text,
                world: [m.x, m.y],
                at: s.at,
                dy: Some(12.0),
                style: LabelStyle::Result,
                alpha: 1.0,
                forced: i == 0,
            });
        }
    }
    let was = |key| shown.is_some_and(|f| f.is_shown(key));
    // Only the names in their zoom band and in front of the camera are asked for, so only they
    // are ranked.
    let mut regions: Vec<(u32, bool, &crate::scene::MapRegion, [f64; 2])> = (0..)
        .zip(scene.regions.iter())
        .filter_map(|(i, r)| {
            let (from, to) = r.kind.zoom_range();
            if zoom < from || zoom > to {
                return None;
            }
            let at = p.project(r.x, r.y, 0.0)?;
            Some((i, was(LabelKey::Region(i)), r, at))
        })
        .collect();
    regions.sort_by(|(_, a_was, a, _), (_, b_was, b, _)| {
        a.kind
            .cmp(&b.kind)
            .then(b_was.cmp(a_was))
            .then(b.importance.total_cmp(&a.importance))
    });
    for (i, _, r, at) in regions {
        let (from, _) = r.kind.zoom_range();
        // A name fades in over the first quarter level past its zoom, then stands solid: never
        // a resting half-opacity name that reads as disabled.
        let alpha =
            (((zoom - from) / 0.25 + 0.001).min(1.0) * if scene.dim { 0.5 } else { 1.0 }) as f32;
        placer.place(Ask {
            key: LabelKey::Region(i),
            text: &r.name,
            world: [r.x, r.y],
            at,
            dy: None,
            style: region_style(r.kind),
            alpha,
            forced: false,
        });
    }
    if !scene.dim && zoom >= 13.0 {
        place_names(scene, index, camera, &frame.marks, &mut placer);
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
    marks: &[PlaceMark],
    placer: &mut Placer<'_>,
) {
    let zoom = camera.zoom;
    let mut candidates: Vec<usize> = index
        .within(&camera.footprint(0.0))
        .map(|i| i as usize)
        .filter(|&i| {
            zoom >= name_zoom(scene.points[i].priority)
                && point_shows(scene, i, zoom)
                && marks.get(i) == Some(&PlaceMark::Blip)
        })
        .collect();
    if candidates.len() > MAX_CANDIDATES {
        return;
    }
    let near =
        |i: usize| (scene.points[i].x - camera.x).powi(2) + (scene.points[i].y - camera.y).powi(2);
    let was = |i: usize| placer.was_shown(LabelKey::Place(scene.points[i].id));
    // Highlights first; within a tier, what showed last frame keeps its place, then the nearest.
    candidates.sort_by_cached_key(|&i| {
        (
            scene.points[i].priority,
            !was(i),
            (near(i) * 16.0) as u64,
            scene.points[i].id,
        )
    });
    let p = camera.projector();
    let mut drawn = 0;
    for i in candidates {
        let pt = &scene.points[i];
        let Some(at) = p.project(pt.x, pt.y, 0.0) else {
            continue;
        };
        // Tilted, only the nearer places are named: far names would stack at the horizon.
        let own = crate::places::place_zoom(camera, &p, pt.x, pt.y);
        if own < zoom - 0.6 {
            continue;
        }
        let r = crate::style::point_radius(pt.priority, own, true);
        if placer.place(Ask {
            key: LabelKey::Place(pt.id),
            text: &pt.label,
            world: [pt.x, pt.y],
            at,
            dy: Some(r + 1.0),
            style: LabelStyle::Place,
            alpha: 1.0,
            forced: false,
        }) {
            drawn += 1;
        }
        if drawn >= MAX_PLACES {
            break;
        }
    }
}

/// A label on its way in or out.
#[derive(Clone, Debug)]
struct Fade {
    label: Label,
    /// It was placed in the last update (it showed).
    was: bool,
    /// How far it has faded in (0–1), and whether it is going in (1) or out (0).
    alpha: f32,
    target: f32,
}

/// What showed last frame and how far each label has faded: labels fade in when they are
/// placed and out when they are not (following the map as they go), and a label that showed
/// keeps its place ahead of newcomers. Advance it with [`LabelFades::advance`] every frame.
#[derive(Clone, Debug, Default)]
pub struct LabelFades {
    fades: HashMap<LabelKey, Fade>,
    /// The clock at the last advance, seconds.
    last: Option<f64>,
    /// Labels have been placed before: from now on, new ones fade in.
    primed: bool,
    /// Changes whenever the set of labels that showed changes (what placing reads of it).
    generation: u64,
}

impl LabelFades {
    /// Whether the label showed (or was fading in) last frame.
    pub fn is_shown(&self, key: LabelKey) -> bool {
        self.fades.get(&key).is_some_and(|f| f.target > 0.5)
    }

    /// A number that changes whenever the labels that show change: placing with the same
    /// inputs and the same generation places the same labels.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether any label is still fading.
    pub fn fading(&self) -> bool {
        self.fades.values().any(|f| f.alpha != f.target)
    }

    /// Takes this frame's placed labels and returns what to draw: each placed label at its
    /// current fade, plus labels fading out, re-projected through `camera` so they move with
    /// the map. The first labels ever placed show at once.
    pub fn update(&mut self, placed: Vec<Label>, camera: &Camera) -> Vec<Label> {
        let mut shown_before = 0;
        for f in self.fades.values_mut() {
            f.was = f.target > 0.5;
            shown_before += usize::from(f.was);
            f.target = 0.0;
        }
        let (mut shown_now, mut changed) = (0, false);
        let start = if self.primed { 0.0 } else { 1.0 };
        self.primed |= !placed.is_empty();
        let mut out = Vec::with_capacity(placed.len() + 8);
        for label in placed {
            if label.style == LabelStyle::Count {
                out.push(label);
                continue;
            }
            let fade = self.fades.entry(label.key).or_insert_with(|| Fade {
                label: label.clone(),
                was: false,
                alpha: start,
                target: 1.0,
            });
            changed |= !fade.was || fade.target > 0.5;
            shown_now += 1;
            fade.target = 1.0;
            fade.label = label.clone();
            out.push(Label {
                alpha: label.alpha * fade.alpha,
                ..label
            });
        }
        if changed || shown_now != shown_before {
            self.generation += 1;
        }
        let p = camera.projector();
        self.fades.retain(|_, f| {
            if f.target > 0.5 {
                return true;
            }
            let Some([sx, sy]) = p.project(f.label.world[0], f.label.world[1], 0.0) else {
                return false;
            };
            let l = &mut f.label;
            l.x = sx - l.w / 2.0;
            l.y = l.dy.map_or(sy - l.h / 2.0, |dy| sy + dy);
            out.push(Label {
                alpha: l.alpha * f.alpha,
                ..l.clone()
            });
            true
        });
        out.retain(|l| l.alpha > 0.004);
        out
    }

    /// Moves every fade toward its target to `now` (seconds, any steady clock). True while a
    /// label is still fading, so the caller keeps frames coming.
    pub fn advance(&mut self, now: f64) -> bool {
        let last = self.last.replace(now).unwrap_or(now);
        // A stale clock (the first frame after rest) steps one frame, not the whole pause.
        let dt = match now - last {
            dt if dt > 0.1 => 1.0 / 60.0,
            dt => dt.max(0.0),
        };
        let step = (dt / FADE_SECONDS) as f32;
        for f in self.fades.values_mut() {
            f.alpha = if f.target > f.alpha {
                (f.alpha + step).min(f.target)
            } else {
                (f.alpha - step).max(f.target)
            };
        }
        self.fades.retain(|_, f| f.target > 0.0 || f.alpha > 0.0);
        self.fading()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgba;
    use crate::layout::MarkerLayout;
    use crate::scene::{MapPoint, MapRegion};

    fn region(name: &str, kind: RegionKind, x: f64, importance: f64) -> MapRegion {
        MapRegion {
            name: name.into(),
            kind,
            x,
            y: 0.0,
            importance,
        }
    }

    fn frame(scene: &MapScene, camera: &Camera, markers: &MarkerLayout) -> FrameLayout {
        FrameLayout {
            markers: markers.clone(),
            marks: crate::places::place(scene, camera, markers, &[]),
        }
    }

    fn pt(id: u32, x: f64, priority: u8) -> MapPoint {
        MapPoint {
            id,
            x,
            y: 0.0,
            color: Rgba::hex(0xffffff),
            layer: 0,
            priority,
            label: format!("Place {id}").into(),
            glyph: crate::scene::NO_GLYPH,
        }
    }

    fn overlap(a: &Label, b: &Label) -> bool {
        let (ax, ay, bx, by) = (a.x + PAD, a.y + PAD, b.x + PAD, b.y + PAD);
        ax < bx + b.w - 2.0 * PAD
            && bx < ax + a.w - 2.0 * PAD
            && ay < by + b.h - 2.0 * PAD
            && by < ay + a.h - 2.0 * PAD
    }

    /// Registers the app's two faces with Rune (as the app's `font_url` does on the web).
    fn atlas_fonts() -> MapFonts {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../static/fonts");
        for file in ["atlas-text-2.woff2", "atlas-display-2.woff2"] {
            let woff2 = std::fs::read(format!("{dir}/{file}")).expect("font file");
            rune::text::add_font(rune::text::decode_woff2(&woff2).expect("decodes"));
        }
        MapFonts::named("Atlas Text", "Atlas Display")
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
        let labels = layout(
            &scene,
            &index,
            &camera,
            &frame(&scene, &camera, &none),
            None,
        );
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
            let camera = Camera::new(0.0, 0.0, zoom, 400.0, 300.0);
            layout(
                &scene,
                &index,
                &camera,
                &frame(&scene, &camera, &none),
                None,
            )
        };
        assert_eq!((at(12.0).len(), at(14.0).len(), at(18.0).len()), (0, 1, 0));
        assert_eq!(
            &*at(14.0)[0].text,
            "OCEAN BEACH",
            "neighbourhoods set in capitals"
        );
    }

    #[test]
    fn place_names_go_highlights_first_and_stay_on_screen() {
        let camera = Camera::new(0.0, 0.0, 17.0, 400.0, 300.0);
        let k = camera.scale();
        let scene = MapScene {
            points: vec![pt(1, 0.0, 2), pt(2, 4.0 / k, 0), pt(3, 900.0 / k, 0)].into(),
            ..MapScene::default()
        };
        let index = PointIndex::new(&scene.points);
        let none = MarkerLayout::default();
        let labels = layout(
            &scene,
            &index,
            &camera,
            &frame(&scene, &camera, &none),
            None,
        );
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
        let mut p = Placer::new(200.0, 100.0, MapFonts::default(), None);
        let text: Arc<str> = "A rather long result name".into();
        let ask = |forced| Ask {
            key: LabelKey::Result(1),
            text: &text,
            world: [0.0, 0.0],
            at: [2.0, 50.0],
            dy: Some(12.0),
            style: LabelStyle::Result,
            alpha: 1.0,
            forced,
        };
        assert!(p.place(ask(true)));
        assert!(p.placed[0].x >= EDGE - 1e-9);
        assert!(!p.place(ask(false)));
    }

    #[test]
    fn boxes_are_measured_not_estimated() {
        let fonts = MapFonts::default();
        let (narrow, h1) = LabelStyle::Place.size("iiiiiiii", &fonts);
        let (wide, h2) = LabelStyle::Place.size("WWWWWWWW", &fonts);
        assert!(
            wide > narrow * 1.8,
            "same count, real widths: {narrow} {wide}"
        );
        assert_eq!(h1, h2);
        let halo = f64::from(LabelStyle::Place.halo()) * 2.0;
        let (w, _) = rune::text::measure("Bank", &[], LabelStyle::Place.text_style(&fonts), None);
        assert_eq!(
            LabelStyle::Place.size("Bank", &fonts).0,
            (f64::from(w) + halo).ceil()
        );
    }

    #[test]
    fn tracking_widens_the_measured_box() {
        let fonts = MapFonts::default();
        let tracked = LabelStyle::Minor.text_style(&fonts);
        let plain = tracked.tracking(0.0);
        let text = "LITTLE HAITI";
        let (a, _) = rune::text::measure(text, &[], tracked, None);
        let (b, _) = rune::text::measure(text, &[], plain, None);
        assert!(a > b + 8.0, "1.4 px per letter: {a} vs {b}");
    }

    #[test]
    fn city_names_use_the_display_face() {
        let fonts = atlas_fonts();
        let style = LabelStyle::City.text_style(&fonts);
        assert_eq!(style.family, fonts.display);
        assert_eq!(LabelStyle::Place.text_style(&fonts).family, fonts.text);
        // Archivo Condensed sets a name narrower than Rune's default sans at the same size.
        let (condensed, _) = LabelStyle::City.size("Vice City", &fonts);
        let (sans, _) = LabelStyle::City.size("Vice City", &MapFonts::default());
        assert!(condensed < sans * 0.9, "{condensed} vs {sans}");
    }

    /// A dense street view: many places, their names, no two boxes overlapping, in any frame of a
    /// pan; and the labels that showed keep showing over a small pan (no flicker).
    #[test]
    fn a_dense_pan_never_overlaps_and_keeps_its_labels() {
        let camera = Camera::new(0.0, 0.0, 16.5, 800.0, 600.0);
        let k = camera.scale();
        let points: Vec<MapPoint> = (0..600)
            .map(|i| {
                let (gx, gy) = ((i % 30) as f64, (i / 30) as f64);
                MapPoint {
                    y: (gy * 30.0 - 300.0) / k,
                    ..pt(i, (gx * 27.0 - 400.0) / k, (i % 3) as u8)
                }
            })
            .collect();
        let scene = MapScene {
            points: points.into(),
            regions: vec![
                region("Vice City", RegionKind::City, 0.0, 1.0),
                region("Little Haiti", RegionKind::Neighborhood, 40.0 / k, 1.0),
            ]
            .into(),
            ..MapScene::default()
        };
        let index = PointIndex::new(&scene.points);
        let none = MarkerLayout::default();
        let mut fades = LabelFades::default();
        let mut before: Vec<Label> = Vec::new();
        let mut marks = Vec::new();
        for step in 0..30 {
            // Two pixels a frame, as a slow drag.
            let cam = camera.pan_by(2.0 * step as f64, 0.0);
            // The blips keep their room as the model keeps them (`PlaceFades`).
            marks = crate::places::place(&scene, &cam, &none, &marks);
            let frame = FrameLayout {
                markers: none.clone(),
                marks: marks.clone(),
            };
            let placed = layout(&scene, &index, &cam, &frame, Some(&fades));
            for (i, a) in placed.iter().enumerate() {
                for b in &placed[i + 1..] {
                    assert!(!overlap(a, b), "{:?} overlaps {:?}", a.text, b.text);
                }
            }
            // Every label of last frame still well inside the view shows again (a newcomer of a
            // higher tier at the edge may take one or two places).
            let inside: Vec<&Label> = before
                .iter()
                .filter(|l| {
                    let x = cam.project(l.world[0], l.world[1]).unwrap()[0];
                    x - l.w / 2.0 > 40.0 && x + l.w / 2.0 < cam.width - 40.0
                })
                .collect();
            let kept = inside
                .iter()
                .filter(|l| placed.iter().any(|p| p.key == l.key))
                .count();
            assert!(
                kept + 2 >= inside.len(),
                "frame {step}: {kept} of {} kept",
                inside.len()
            );
            before = placed.clone();
            fades.update(placed, &cam);
            fades.advance(step as f64 / 60.0);
        }
        assert!(
            before.len() > 10,
            "a dense view labels plenty: {}",
            before.len()
        );
    }

    #[test]
    fn labels_fade_in_and_out_and_follow_the_map_while_leaving() {
        let scene = MapScene {
            regions: vec![region("Ocean Beach", RegionKind::Neighborhood, 0.0, 1.0)].into(),
            ..MapScene::default()
        };
        let index = PointIndex::new(&scene.points);
        let none = MarkerLayout::default();
        let mut fades = LabelFades::default();
        let near = Camera::new(0.0, 0.0, 14.0, 400.0, 300.0);
        let drawn = fades.update(
            layout(&scene, &index, &near, &frame(&scene, &near, &none), None),
            &near,
        );
        assert_eq!(drawn[0].alpha, 1.0, "the first labels show at once");
        // Zoomed past its band, it fades out over FADE_SECONDS, moving with the map.
        let far = near.with_zoom(18.0).pan_by(30.0, 0.0);
        fades.advance(0.0);
        let drawn = fades.update(
            layout(
                &scene,
                &index,
                &far,
                &frame(&scene, &far, &none),
                Some(&fades),
            ),
            &far,
        );
        assert_eq!(drawn.len(), 1);
        let at = far.project(0.0, 0.0).unwrap();
        assert!((drawn[0].x + drawn[0].w / 2.0 - at[0]).abs() < 1e-6);
        assert!(fades.advance(FADE_SECONDS / 2.0));
        let half = fades.update(Vec::new(), &far)[0].alpha;
        assert!((half - 0.5).abs() < 0.01, "{half}");
        assert!(!fades.advance(FADE_SECONDS * 1.01));
        assert!(fades.update(Vec::new(), &far).is_empty());
        // Back in its band, a new label fades in from nothing.
        let drawn = fades.update(
            layout(
                &scene,
                &index,
                &near,
                &frame(&scene, &near, &none),
                Some(&fades),
            ),
            &near,
        );
        assert!(drawn.is_empty() || drawn[0].alpha == 0.0);
        assert!(fades.advance(FADE_SECONDS * 1.01 + 0.05));
    }
}
