//! Per-view decisions shared by the GPU, the labels and picking: which highlights give way to
//! each other, where results gather into discs, and what lies under a pointer.

use crate::camera::{Bounds, Camera, Projector};
use crate::cluster::cluster;
use crate::places::PlaceMark;
use crate::scene::{MapScene, PointIndex};
use crate::style::{CLUSTER_PX, CLUSTER_ZOOM, tier_zoom};

/// Whether point `i` can show at this zoom (tier and layer), before collision.
pub fn point_shows(scene: &MapScene, i: usize, zoom: f64) -> bool {
    let p = &scene.points[i];
    scene.shows_layer(p.layer) && zoom >= tier_zoom(p.priority, scene.is_early(p.layer))
}

/// A result shown on its own.
#[derive(Clone, Debug, PartialEq)]
pub struct SingleMarker {
    /// Index into `MapScene::markers`.
    pub index: usize,
    pub at: [f64; 2],
}

/// Results too close to tell apart at this zoom, as one disc with their count.
#[derive(Clone, Debug, PartialEq)]
pub struct Disc {
    /// Indices into `MapScene::markers`.
    pub members: Vec<usize>,
    pub at: [f64; 2],
    /// The members' mean position, game metres.
    pub x: f64,
    pub y: f64,
    pub radius: f64,
}

/// Where the results go this view.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarkerLayout {
    pub singles: Vec<SingleMarker>,
    pub discs: Vec<Disc>,
}

/// A count disc's radius (CSS px) for this many results.
pub fn disc_radius(count: usize) -> f64 {
    (10.5 + (count as f64).log2() * 1.6).min(17.0)
}

/// Results, gathered into discs where they crowd below `CLUSTER_ZOOM`.
pub fn markers(scene: &MapScene, camera: &Camera) -> MarkerLayout {
    let p = camera.projector();
    let screen: Vec<[f64; 2]> = scene
        .markers
        .iter()
        .map(|m| p.project(m.x, m.y, 0.0).unwrap_or([f64::NAN; 2]))
        .collect();
    let gather = camera.zoom < CLUSTER_ZOOM && screen.len() > 1;
    let mut out = MarkerLayout::default();
    for g in cluster(&screen, if gather { CLUSTER_PX } else { 1e-9 }) {
        if g.members.len() == 1 {
            out.singles.push(SingleMarker {
                index: g.members[0],
                at: screen[g.members[0]],
            });
            continue;
        }
        let n = g.members.len() as f64;
        let (x, y) = g.members.iter().fold((0.0, 0.0), |(x, y), &i| {
            (x + scene.markers[i].x / n, y + scene.markers[i].y / n)
        });
        let at = p.project(x, y, 0.0).unwrap_or([g.x, g.y]);
        out.discs.push(Disc {
            radius: disc_radius(g.members.len()),
            members: g.members,
            at,
            x,
            y,
        });
    }
    out
}

/// What a view of the map decides before it draws: results' discs and how each place draws.
#[derive(Clone, Debug, Default)]
pub struct FrameLayout {
    pub markers: MarkerLayout,
    /// Each place's mark this view, by point index (`places::place`).
    pub marks: Vec<PlaceMark>,
}

impl FrameLayout {
    /// How place `i` draws this view.
    pub fn mark(&self, i: usize) -> PlaceMark {
        self.marks.get(i).copied().unwrap_or_default()
    }
}

/// What a pointer is on.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    /// A place, by its `MapPoint::id`.
    Point(u32),
    /// A result, by its `Marker::id`.
    Marker(u32),
    /// A results disc: the box around its members (zoom there to spread them).
    Disc(Bounds),
}

/// The mark under CSS pixel (sx, sy), within `slack` pixels of its edge: a results disc, then a
/// result, then the nearest place that shows.
pub fn pick(
    scene: &MapScene,
    index: &PointIndex,
    camera: &Camera,
    marks: &[PlaceMark],
    results: &MarkerLayout,
    at: [f64; 2],
    slack: f64,
) -> Option<Hit> {
    let dist = |s: [f64; 2]| (s[0] - at[0]).hypot(s[1] - at[1]);
    if let Some(d) = results
        .discs
        .iter()
        .find(|d| dist(d.at) <= d.radius + slack)
    {
        let b = Bounds::around(
            d.members
                .iter()
                .map(|&i| (scene.markers[i].x, scene.markers[i].y)),
        );
        return b.map(Hit::Disc);
    }
    if let Some(s) = results.singles.iter().find(|s| dist(s.at) <= 10.0 + slack) {
        return Some(Hit::Marker(scene.markers[s.index].id));
    }
    nearest_point(scene, index, camera, marks, at, slack).map(|i| Hit::Point(scene.points[i].id))
}

/// The index of the nearest showing place within `slack` px of its mark.
pub fn nearest_point(
    scene: &MapScene,
    index: &PointIndex,
    camera: &Camera,
    marks: &[PlaceMark],
    at: [f64; 2],
    slack: f64,
) -> Option<usize> {
    let p: Projector = camera.projector();
    let [gx, gy] = p.unproject(at[0], at[1]);
    let reach = (slack + 16.0) / camera.scale() * if camera.pitch > 0.05 { 4.0 } else { 1.0 };
    let area = Bounds::new(gx - reach, gy - reach, gx + reach, gy + reach);
    let mut best: Option<(f64, usize)> = None;
    for i in index.within(&area).map(|i| i as usize) {
        let pt = &scene.points[i];
        let mark = marks.get(i).copied().unwrap_or_default();
        if mark == PlaceMark::None {
            continue;
        }
        let Some(s) = p.project(pt.x, pt.y, 0.0) else {
            continue;
        };
        let zoom = crate::places::place_zoom(camera, &p, pt.x, pt.y);
        let r = crate::style::point_radius(pt.priority, zoom, mark == PlaceMark::Blip).max(4.0);
        let d = (s[0] - at[0]).hypot(s[1] - at[1]) - r;
        if d <= slack && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgba;
    use crate::scene::{MapPoint, Marker};
    use std::sync::Arc;

    fn point(id: u32, x: f64, y: f64, priority: u8) -> MapPoint {
        MapPoint {
            id,
            x,
            y,
            color: Rgba::hex(0xffffff),
            layer: 0,
            priority,
            label: Arc::from(format!("p{id}")),
            glyph: crate::scene::NO_GLYPH,
        }
    }

    fn scene(points: Vec<MapPoint>) -> MapScene {
        MapScene {
            points: points.into(),
            ..MapScene::default()
        }
    }

    fn marks(s: &MapScene, c: &Camera) -> Vec<PlaceMark> {
        crate::places::place(s, c, &MarkerLayout::default(), &[])
    }

    fn camera() -> Camera {
        Camera::new(0.0, 0.0, 16.0, 400.0, 400.0)
    }

    #[test]
    fn picking_finds_the_nearest_place_within_the_radius() {
        let c = camera();
        let k = c.scale();
        let s = scene(vec![
            point(7, 0.0, 0.0, 2),
            point(8, 30.0 / k, 0.0, 2),
            point(9, 200.0 / k, 0.0, 2),
        ]);
        let index = PointIndex::new(&s.points);
        let none = MarkerLayout::default();
        assert_eq!(
            pick(&s, &index, &c, &marks(&s, &c), &none, [212.0, 200.0], 6.0),
            Some(Hit::Point(7))
        );
        assert_eq!(
            pick(&s, &index, &c, &marks(&s, &c), &none, [226.0, 200.0], 6.0),
            Some(Hit::Point(8))
        );
        assert_eq!(
            pick(&s, &index, &c, &marks(&s, &c), &none, [320.0, 200.0], 6.0),
            None,
            "nothing within reach"
        );
    }

    #[test]
    fn picking_skips_hidden_layers_and_tiers_not_yet_shown() {
        let c = camera().with_zoom(12.0);
        let mut s = scene(vec![point(1, 0.0, 0.0, 3), point(2, 0.0, 0.0, 0)]);
        let index = PointIndex::new(&s.points);
        let none = MarkerLayout::default();
        // Tier 3 shows from 14.4: at zoom 12 only... nothing; tier 0 shows from 12.2.
        assert_eq!(
            pick(&s, &index, &c, &marks(&s, &c), &none, [200.0, 200.0], 6.0),
            None
        );
        let c = c.with_zoom(13.0);
        assert_eq!(
            pick(&s, &index, &c, &marks(&s, &c), &none, [200.0, 200.0], 6.0),
            Some(Hit::Point(2))
        );
        s.layers = 0;
        assert_eq!(
            pick(&s, &index, &c, &marks(&s, &c), &none, [200.0, 200.0], 6.0),
            None
        );
    }

    #[test]
    fn results_gather_into_discs_when_zoomed_out_and_spread_when_close() {
        let markers: Arc<[Marker]> = (0..3)
            .map(|i| Marker {
                id: i,
                x: f64::from(i) * 5.0,
                y: 0.0,
                label: None,
                color: None,
            })
            .collect();
        let s = MapScene {
            markers,
            ..MapScene::default()
        };
        let far = markers_at(&s, 12.0);
        assert_eq!(far.discs.len(), 1);
        assert_eq!(far.discs[0].members, vec![0, 1, 2]);
        let near = markers_at(&s, 19.0);
        assert_eq!((near.discs.len(), near.singles.len()), (0, 3));
        let index = PointIndex::new(&s.points);
        let c = camera().with_zoom(12.0);
        assert!(matches!(
            pick(&s, &index, &c, &marks(&s, &c), &far, far.discs[0].at, 2.0),
            Some(Hit::Disc(_))
        ));
    }

    fn markers_at(s: &MapScene, zoom: f64) -> MarkerLayout {
        markers(s, &camera().with_zoom(zoom))
    }
}
