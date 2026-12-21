//! The hunt and the planner on the map: a collectible set grouped by district with each
//! district's progress, the nearest place still missing (what "Next" routes to), and the
//! planner's places. Tested natively with the real bundle.

use atlas_core::model::Point;
use atlas_core::planner::PlannerResult;
use atlas_core::queries::PlaceHit;
use atlas_map::Marker;

use crate::model::{State, dist};

/// Places a plan marks per candidate (the planner gives at most three).
const PLAN_PLACES: usize = 3;

/// What waits for the player to say where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterMe {
    /// Route to the hunt's nearest place still missing.
    HuntNext,
    /// Route to the nearest spawn of the best car.
    BestCar,
}

/// One district of a hunt: its places (indices into `State::hunt_hits`), missing ones first.
#[derive(Clone, Debug, PartialEq)]
pub struct HuntGroup {
    pub name: String,
    pub found: usize,
    pub rows: Vec<usize>,
    /// The nearest missing place, in metres from the player (when known).
    pub nearest: Option<f64>,
}

impl HuntGroup {
    pub fn total(&self) -> usize {
        self.rows.len()
    }
}

/// The district a place is grouped under: the broadest area it names (city, county or district).
pub fn district(h: &PlaceHit) -> &str {
    h.place
        .area
        .last()
        .map_or("No area on record", String::as_str)
}

/// The number a source gives a collectible (`flamingo_012` is 12), when its id carries one.
pub fn number(h: &PlaceHit) -> Option<u32> {
    let id = h.place.id.as_str();
    let digits: String = id
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse().ok()
}

/// A hunt row's name: "#12 · Balsero", the number and the most specific area on record.
pub fn row_name(h: &PlaceHit) -> String {
    let area = h.place.area.first().map(String::as_str);
    match (number(h), area) {
        (Some(n), Some(a)) => format!("#{n} · {a}"),
        (Some(n), None) => format!("#{n}"),
        (None, Some(a)) => format!("{} · {a}", h.place.name),
        (None, None) => h.place.name.clone(),
    }
}

pub fn xy(h: &PlaceHit) -> Point {
    h.place.position.xy()
}

impl State {
    /// The hunt by district. With a position, the nearest district first and each district's
    /// places nearest first; without one, the biggest districts first and places by number.
    pub fn hunt_groups(&self) -> Vec<HuntGroup> {
        let mut groups: Vec<HuntGroup> = Vec::new();
        for (i, h) in self.hunt_hits.iter().enumerate() {
            let name = district(h);
            let at = match groups.iter().position(|g| g.name == name) {
                Some(at) => at,
                None => {
                    groups.push(HuntGroup {
                        name: name.to_owned(),
                        found: 0,
                        rows: Vec::new(),
                        nearest: None,
                    });
                    groups.len() - 1
                }
            };
            groups[at].rows.push(i);
        }
        for g in &mut groups {
            self.order_group(g);
        }
        self.order_groups(&mut groups);
        groups
    }

    fn order_group(&self, g: &mut HuntGroup) {
        let hits = &self.hunt_hits;
        g.found = g
            .rows
            .iter()
            .filter(|&&i| self.is_found(&hits[i].place.id))
            .count();
        g.rows.sort_by(|&a, &b| {
            let (fa, fb) = (
                self.is_found(&hits[a].place.id),
                self.is_found(&hits[b].place.id),
            );
            fa.cmp(&fb)
                .then_with(|| self.hunt_order(&hits[a], &hits[b]))
        });
        g.nearest = self.me.and_then(|me| {
            g.rows
                .iter()
                .filter(|&&i| !self.is_found(&hits[i].place.id))
                .map(|&i| dist(xy(&hits[i]), me))
                .min_by(f64::total_cmp)
        });
    }

    /// Nearest first with a position; by number (then name) without one.
    fn hunt_order(&self, a: &PlaceHit, b: &PlaceHit) -> std::cmp::Ordering {
        match self.me {
            Some(me) => dist(xy(a), me).total_cmp(&dist(xy(b), me)),
            None => number(a)
                .cmp(&number(b))
                .then_with(|| a.place.name.cmp(&b.place.name)),
        }
    }

    fn order_groups(&self, groups: &mut [HuntGroup]) {
        groups.sort_by(|a, b| {
            let done = |g: &HuntGroup| g.found == g.total();
            done(a).cmp(&done(b)).then_with(|| match self.me {
                Some(_) => a
                    .nearest
                    .unwrap_or(f64::INFINITY)
                    .total_cmp(&b.nearest.unwrap_or(f64::INFINITY)),
                None => b.total().cmp(&a.total()).then_with(|| a.name.cmp(&b.name)),
            })
        });
    }

    /// The hunt's nearest place still missing, measured from the player.
    pub fn hunt_next(&self) -> Option<&PlaceHit> {
        let me = self.me?;
        self.hunt_hits
            .iter()
            .filter(|h| !self.is_found(&h.place.id))
            .min_by(|a, b| dist(xy(a), me).total_cmp(&dist(xy(b), me)))
    }

    /// The place the hunt is routing to.
    pub fn hunt_target_hit(&self) -> Option<&PlaceHit> {
        let id = self.hunt_target.as_deref()?;
        self.hunt_hits.iter().find(|h| h.place.id == id)
    }

    /// The player said where they are: do what was waiting for it.
    pub(crate) fn resume_after_me(&mut self) {
        match self.next_after_me.take() {
            Some(AfterMe::HuntNext) => self.hunt_nearest(),
            Some(AfterMe::BestCar) => self.route_best_car(),
            None => {}
        }
    }

    /// The plan's places on the map: every listed candidate's mapped places (no labels; the
    /// panel names them).
    pub(crate) fn plan_markers(&self, plan: &PlannerResult) -> Vec<Marker> {
        let Some(atlas) = &self.atlas else {
            return Vec::new();
        };
        let places = &atlas.data().places;
        plan.sections
            .iter()
            .flat_map(|s| s.candidates.iter())
            .flat_map(|c| c.places.iter().take(PLAN_PLACES))
            .filter_map(|p| {
                let id = p.id.trim_start_matches("place:");
                let place = places.get(self.index_of(id)? as usize)?;
                let at = place.position.xy();
                self.marker(id, &place.name, at.x, at.y, false)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FLAMINGOS, Panel};
    use crate::route::Route;
    use atlas_core::Atlas;

    fn state(route: Route) -> Option<State> {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/data/atlas.bin");
        let atlas = Atlas::from_bytes(&std::fs::read(path).ok()?).ok()?;
        let mut s = State::new(atlas_theme::Theme::fallback(), route);
        s.land(atlas);
        Some(s)
    }

    #[test]
    fn rows_read_as_number_and_area() {
        let Some(s) = state(Route::parse("/?intent=flamingos")) else {
            return;
        };
        let h = s
            .hunt_hits
            .iter()
            .find(|h| h.place.id.ends_with("_012"))
            .expect("flamingo 12");
        assert!(row_name(h).starts_with("#12 · "), "{}", row_name(h));
    }

    #[test]
    fn a_hunt_groups_by_district_and_counts_each() {
        let Some(mut s) = state(Route::parse("/?intent=flamingos")) else {
            return;
        };
        assert!(matches!(s.panel, Panel::Hunt));
        let groups = s.hunt_groups();
        assert!(groups.len() > 1);
        let rows: usize = groups.iter().map(HuntGroup::total).sum();
        assert_eq!(rows, s.hunt_hits.len(), "every place is in one district");
        for g in &groups {
            assert!(g.rows.iter().all(|&i| district(&s.hunt_hits[i]) == g.name));
        }
        assert!(
            groups.windows(2).all(|w| w[0].total() >= w[1].total()),
            "without a position, the biggest districts first"
        );
        let first = groups[0].rows[0];
        let id = s.hunt_hits[first].place.id.clone();
        s.toggle_found(&id, FLAMINGOS);
        let again = s.hunt_groups();
        let g = again.iter().find(|g| g.name == groups[0].name).unwrap();
        assert_eq!(g.found, 1);
        assert_eq!(
            g.rows.last(),
            Some(&first),
            "a found place sinks to the end"
        );
    }

    #[test]
    fn with_a_position_the_nearest_comes_first() {
        let Some(mut s) = state(Route::parse("/?intent=flamingos")) else {
            return;
        };
        let me = Point {
            x: -1200.0,
            y: 1500.0,
        };
        s.place_me(me);
        let groups = s.hunt_groups();
        let nearest: Vec<f64> = groups.iter().filter_map(|g| g.nearest).collect();
        assert!(nearest.windows(2).all(|w| w[0] <= w[1]), "{nearest:?}");
        for g in &groups {
            let d: Vec<f64> = g
                .rows
                .iter()
                .map(|&i| dist(xy(&s.hunt_hits[i]), me))
                .collect();
            assert!(d.windows(2).all(|w| w[0] <= w[1]), "{}: {d:?}", g.name);
        }
        let next = s.hunt_next().expect("a next place");
        let first = &s.hunt_hits[groups[0].rows[0]];
        assert_eq!(next.place.id, first.place.id, "Next is the first row");
    }

    #[test]
    fn next_waits_for_a_position_then_routes() {
        let Some(mut s) = state(Route::parse("/?intent=flamingos")) else {
            return;
        };
        s.me = None;
        s.hunt_nearest();
        assert!(s.picking_me);
        assert!(s.route.is_none());
        s.place_me(Point {
            x: -1200.0,
            y: 1500.0,
        });
        assert!(s.hunt_target.is_some(), "placing yourself routes on");
        assert!(s.route.is_some());
    }

    #[test]
    fn a_hunt_marks_its_places_without_labels() {
        let Some(s) = state(Route::parse("/?intent=flamingos")) else {
            return;
        };
        let markers = &s.map.scene.markers;
        assert!(!markers.is_empty());
        assert!(markers.iter().all(|m| m.label.is_none()));
    }

    #[test]
    fn a_plan_marks_its_places() {
        let Some(s) = state(Route::parse("/?intent=plan&chapter=3")) else {
            return;
        };
        assert!(matches!(s.panel, Panel::Plan(_)));
        assert!(!s.map.scene.markers.is_empty());
    }
}
