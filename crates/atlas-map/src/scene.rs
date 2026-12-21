//! What the app hands the map: the basemap, places, area names, results and the selection.
//! Plain values; the app builds them from `atlas-core` results.

use std::collections::HashMap;
use std::sync::Arc;

use crate::basemap::Basemap;
use crate::camera::Bounds;
use crate::color::Rgba;
use crate::fonts::MapFonts;
use crate::palette::{MapPalette, RoadPaint};

/// A place on the map.
#[derive(Clone, Debug, PartialEq)]
pub struct MapPoint {
    /// The app's id for it (an index into its own table); picking and selection report it.
    pub id: u32,
    /// Game metres.
    pub x: f64,
    pub y: f64,
    /// Its layer's tone in the current theme.
    pub color: Rgba,
    /// Layer index, for the visibility mask (`MapScene::layers`); below 32.
    pub layer: u8,
    /// 0 is what a player wants first (it shows earliest and labels first); 3 is dense detail.
    pub priority: u8,
    pub label: Arc<str>,
    /// Its category's glyph, an index into `MapScene::glyphs` ([`NO_GLYPH`] for none: the
    /// blip shows a dot of its tone instead).
    pub glyph: u16,
}

/// A point without a glyph.
pub const NO_GLYPH: u16 = u16::MAX;

/// What kind of area a name covers, biggest first; it sets when the name shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RegionKind {
    City,
    Island,
    Nature,
    District,
    Neighborhood,
}

impl RegionKind {
    /// The kind an atlas region's `kind` names; None for kinds the map doesn't label.
    pub fn from_name(name: &str) -> Option<RegionKind> {
        Some(match name {
            "city" => RegionKind::City,
            "island" => RegionKind::Island,
            "nature" => RegionKind::Nature,
            "district" => RegionKind::District,
            "neighborhood" => RegionKind::Neighborhood,
            _ => return None,
        })
    }

    /// The zoom the name shows from (`REGION_ZOOM`), and the zoom it hides past.
    pub fn zoom_range(self) -> (f64, f64) {
        match self {
            RegionKind::City => (0.0, 15.8),
            RegionKind::Island => (11.0, f64::INFINITY),
            RegionKind::Nature => (12.3, f64::INFINITY),
            RegionKind::District => (12.3, 17.0),
            RegionKind::Neighborhood => (13.4, 17.0),
        }
    }
}

/// An area's name, at its label point.
#[derive(Clone, Debug, PartialEq)]
pub struct MapRegion {
    pub name: Arc<str>,
    pub kind: RegionKind,
    pub x: f64,
    pub y: f64,
    /// Bigger areas win ties.
    pub importance: f64,
}

/// A highlighted result: drawn in the signal colour (or its own), gathered into count discs
/// where results crowd, and labelled first.
#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    pub id: u32,
    pub x: f64,
    pub y: f64,
    pub label: Option<Arc<str>>,
    pub color: Option<Rgba>,
}

/// A line drawn over the roads and under the places: a planned route, or a tour's leg.
#[derive(Clone, Debug, PartialEq)]
pub struct MapLine {
    /// Game metres, in travel order.
    pub points: Arc<[[f64; 2]]>,
    /// Its fill and casing; `None` paints it in the palette's route colours.
    pub paint: Option<RoadPaint>,
}

impl MapLine {
    /// A route in the palette's route colours.
    pub fn route(points: impl Into<Arc<[[f64; 2]]>>) -> MapLine {
        MapLine {
            points: points.into(),
            paint: None,
        }
    }

    /// The box around its points; None when it has none.
    pub fn bounds(&self) -> Option<Bounds> {
        Bounds::around(self.points.iter().map(|p| (p[0], p[1])))
    }
}

/// Everything the map draws.
#[derive(Clone, Debug)]
pub struct MapScene {
    pub basemap: Option<Arc<Basemap>>,
    pub points: Arc<[MapPoint]>,
    pub regions: Arc<[MapRegion]>,
    pub markers: Arc<[Marker]>,
    /// Routes, drawn above the roads and below the places, in order (the last on top).
    pub routes: Arc<[MapLine]>,
    /// The opened place's id: it gets a ring.
    pub selected: Option<u32>,
    /// Visible layers, a bit per `MapPoint::layer`.
    pub layers: u32,
    /// Layers whose tier 0 and 1 places show from the island view (the few the player narrowed
    /// the map to).
    pub early: u32,
    /// Places dim behind a sheet or a route.
    pub dim: bool,
    pub palette: MapPalette,
    /// The category glyphs points name by index (`MapPoint::glyph`), drawn on their blips.
    pub glyphs: Arc<[&'static rune::Icon]>,
    /// The faces labels are set in (the theme's typography).
    pub fonts: MapFonts,
}

impl Default for MapScene {
    fn default() -> Self {
        MapScene {
            basemap: None,
            points: Arc::from([]),
            regions: Arc::from([]),
            markers: Arc::from([]),
            routes: Arc::from([]),
            selected: None,
            layers: u32::MAX,
            early: 0,
            dim: false,
            palette: MapPalette::default(),
            glyphs: Arc::from([]),
            fonts: MapFonts::default(),
        }
    }
}

impl MapScene {
    /// Whether a point's layer is on.
    pub fn shows_layer(&self, layer: u8) -> bool {
        layer < 32 && self.layers >> layer & 1 == 1
    }

    pub fn is_early(&self, layer: u8) -> bool {
        layer < 32 && self.early >> layer & 1 == 1
    }

    /// The box around every route's points, for framing them; None when there are none.
    pub fn route_bounds(&self) -> Option<Bounds> {
        Bounds::around(
            self.routes
                .iter()
                .flat_map(|l| l.points.iter().map(|p| (p[0], p[1]))),
        )
    }

    /// The camera's limits: the basemap's island with a margin of sea.
    pub fn limits(&self) -> Option<Bounds> {
        self.basemap.as_ref().map(|b| b.bounds.grow(600.0))
    }
}

/// Points bucketed in a grid on the ground, for picking, placing and labels near the view.
///
/// The occupied cells are kept sorted by column, then row, each with the run of its points in
/// `members`: a query walks the columns it spans and finds its rows by binary search, with no
/// hashing (it runs every frame the map moves).
#[derive(Clone, Debug, Default)]
pub struct PointIndex {
    /// Occupied cells, sorted.
    keys: Vec<(i32, i32)>,
    /// Where each cell's points start in `members` (and, last, where the final cell's end).
    starts: Vec<u32>,
    /// Point indices, cell by cell, in point order within a cell.
    members: Vec<u32>,
    by_id: HashMap<u32, u32>,
    /// The points this index was built from (so a new list rebuilds it).
    source: Arc<[MapPoint]>,
}

/// Grid cell size in metres.
const CELL: f64 = 400.0;

fn cell(v: f64) -> i32 {
    (v / CELL).floor() as i32
}

impl PointIndex {
    pub fn new(points: &Arc<[MapPoint]>) -> PointIndex {
        let mut order: Vec<((i32, i32), u32)> = (0..)
            .zip(points.iter())
            .map(|(i, p)| ((cell(p.x), cell(p.y)), i))
            .collect();
        order.sort_unstable();
        let mut keys: Vec<(i32, i32)> = Vec::new();
        let mut starts = Vec::new();
        for (n, (key, _)) in (0..).zip(&order) {
            if keys.last() != Some(key) {
                keys.push(*key);
                starts.push(n);
            }
        }
        starts.push(order.len() as u32);
        let mut by_id = HashMap::with_capacity(points.len());
        for (i, p) in (0..).zip(points.iter()) {
            by_id.entry(p.id).or_insert(i);
        }
        PointIndex {
            keys,
            starts,
            members: order.into_iter().map(|(_, i)| i).collect(),
            by_id,
            source: Arc::clone(points),
        }
    }

    /// Whether this index was built from `points`.
    pub fn is_for(&self, points: &Arc<[MapPoint]>) -> bool {
        Arc::ptr_eq(&self.source, points)
    }

    /// Whether no two points share an id (so [`PointIndex::of_id`] finds every point by its id).
    pub fn ids_unique(&self) -> bool {
        self.by_id.len() == self.source.len()
    }

    /// The index of the point with this id.
    pub fn of_id(&self, id: u32) -> Option<usize> {
        self.by_id.get(&id).map(|&i| i as usize)
    }

    /// Indices of the points in `b` (and a few just outside it); none when `b` spans too many cells.
    pub fn within(&self, b: &Bounds) -> impl Iterator<Item = u32> + '_ {
        self.try_within(b).into_iter().flatten()
    }

    /// Indices of the points in `b` (and a few just outside it), or None when `b` spans too many
    /// cells to look up one by one (the caller scans every point instead).
    pub fn try_within(&self, b: &Bounds) -> Option<impl Iterator<Item = u32> + use<'_>> {
        let (x0, x1, y0, y1) = (cell(b.min_x), cell(b.max_x), cell(b.min_y), cell(b.max_y));
        let span = i64::from(x1 - x0 + 1) * i64::from(y1 - y0 + 1);
        if span > 4000 {
            return None;
        }
        let cells = (x0..=x1).flat_map(move |x| {
            let from = self.keys.partition_point(|k| *k < (x, y0));
            let to = self.keys.partition_point(|k| *k <= (x, y1));
            from..to
        });
        Some(cells.flat_map(move |c| {
            let (from, to) = (self.starts[c] as usize, self.starts[c + 1] as usize);
            self.members[from..to].iter().copied()
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_bounds_cover_every_route() {
        let mut scene = MapScene::default();
        assert_eq!(scene.route_bounds(), None);
        scene.routes = vec![
            MapLine::route(vec![[0.0, 5.0], [10.0, -2.0]]),
            MapLine::route(vec![[-4.0, 1.0]]),
        ]
        .into();
        assert_eq!(
            scene.route_bounds(),
            Some(Bounds::new(-4.0, -2.0, 10.0, 5.0))
        );
        assert_eq!(
            scene.routes[0].bounds(),
            Some(Bounds::new(0.0, -2.0, 10.0, 5.0))
        );
    }
}
