//! Shortest road tours over a handful of stops (Held–Karp on road
//! distances). A port of `src/atlas/PlannerTour.ts`.

use crate::atlas::Atlas;
use crate::model::{Place, Point, Position};
use crate::queries::{AVERAGE_SPEED, QueryError, num};
use crate::roads::{Roads, RouteResult, simplify};
use crate::wire::js_round;
use serde::{Deserialize, Serialize};

pub const MAX_TOUR_STOPS: usize = 8;

/// `GET`/`POST /api/plan/tour`, MCP `plan_tour`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TourParams {
    pub from: Position,
    /// Up to eight place ids, optionally prefixed with `place:`. Repeats are visited once.
    pub stop_ids: Vec<String>,
    /// Already found place ids to skip.
    #[serde(default)]
    pub found_ids: Option<Vec<String>>,
    /// Return to the starting point (default false).
    #[serde(default)]
    pub round_trip: Option<bool>,
}

fn check_ids(name: &str, ids: &[String], max: usize) -> Result<(), String> {
    if ids.len() > max {
        return Err(format!(
            "{name}: expected at most {max} items, got {}",
            ids.len()
        ));
    }
    if ids
        .iter()
        .any(|id| id.is_empty() || id.chars().count() > 256)
    {
        return Err(format!("{name}: every id must be 1 to 256 characters"));
    }
    Ok(())
}

impl TourParams {
    pub fn validate(&self) -> Result<(), String> {
        crate::queries::check_finite("from.x", self.from.x.0)?;
        crate::queries::check_finite("from.y", self.from.y.0)?;
        check_ids("stopIds", &self.stop_ids, MAX_TOUR_STOPS)?;
        check_ids("foundIds", self.found_ids.as_deref().unwrap_or(&[]), 32000)
    }
}

/// A stop: the place and where to cite it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TourStop {
    pub place: Place,
    pub url: String,
    pub category_name: String,
    pub layer: String,
}

/// A path vertex, `[x, y]` in metres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Vertex(
    #[serde(serialize_with = "num")] pub f64,
    #[serde(serialize_with = "num")] pub f64,
);

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TourLeg {
    /// `None` is the starting point.
    pub from_id: Option<String>,
    pub to_id: Option<String>,
    pub path: Vec<Vertex>,
    #[serde(serialize_with = "num")]
    pub distance: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TourResult {
    pub from: Position,
    pub round_trip: bool,
    pub skipped_found_ids: Vec<String>,
    pub status: &'static str,
    pub road_source: &'static str,
    pub road_source_url: &'static str,
    pub caveat: String,
    pub stops: Vec<TourStop>,
    pub legs: Vec<TourLeg>,
    /// Total modelled road distance including endpoint connectors, metres.
    #[serde(serialize_with = "num")]
    pub distance: f64,
    pub seconds: u64,
}

fn raw_place_id(id: &str) -> &str {
    id.strip_prefix("place:").unwrap_or(id)
}

/// Road routes between every pair of points, each unordered pair once.
struct Pairs {
    size: usize,
    routes: Vec<Option<RouteResult>>,
}

impl Pairs {
    fn compute(roads: &Roads, points: &[Point]) -> Option<Pairs> {
        let size = points.len();
        let mut routes = vec![None; size * size];
        for i in 0..size {
            for j in i + 1..size {
                let (a, b) = (points[i], points[j]);
                let route = if a.x == b.x && a.y == b.y {
                    RouteResult {
                        distance: 0.0,
                        path: vec![[a.x, a.y]],
                        off_road: 0.0,
                    }
                } else {
                    roads.route(a, b)?
                };
                routes[i * size + j] = Some(route);
            }
        }
        Some(Pairs { size, routes })
    }

    fn get(&self, a: usize, b: usize) -> &RouteResult {
        self.routes[a.min(b) * self.size + a.max(b)]
            .as_ref()
            .expect("every pair is routed")
    }
}

/// Held–Karp: each (current stop, remaining set) solved once. Node 0 is the
/// origin; equal-cost alternatives prefer the earlier input stop.
struct Solver<'a> {
    count: usize,
    pairs: &'a Pairs,
    round_trip: bool,
    costs: Vec<f64>,
    choices: Vec<u8>,
}

impl Solver<'_> {
    fn cost(&mut self, at: usize, remaining: usize) -> f64 {
        if remaining == 0 {
            return if self.round_trip {
                self.pairs.get(at, 0).distance
            } else {
                0.0
            };
        }
        let state = at * (1 << self.count) + remaining;
        if !self.costs[state].is_nan() {
            return self.costs[state];
        }
        let mut best = f64::INFINITY;
        for next in 1..=self.count {
            let bit = 1 << (next - 1);
            if remaining & bit == 0 {
                continue;
            }
            let distance = self.pairs.get(at, next).distance + self.cost(next, remaining ^ bit);
            if distance < best {
                best = distance;
                self.choices[state] = next as u8;
            }
        }
        self.costs[state] = best;
        best
    }

    fn order(mut self) -> Vec<usize> {
        let states = 1 << self.count;
        let mut remaining = states - 1;
        self.cost(0, remaining);
        let mut order = Vec::with_capacity(self.count);
        let mut at = 0;
        while remaining != 0 {
            at = self.choices[at * states + remaining] as usize;
            order.push(at);
            remaining ^= 1 << (at - 1);
        }
        order
    }
}

fn optimal_order(count: usize, pairs: &Pairs, round_trip: bool) -> Vec<usize> {
    let size = (count + 1) * (1 << count);
    Solver {
        count,
        pairs,
        round_trip,
        costs: vec![f64::NAN; size],
        choices: vec![0; size],
    }
    .order()
}

fn leg_path(route: &RouteResult, reverse: bool, from: Point, to: Point) -> Vec<Vertex> {
    let mut path = simplify(&route.path, 6.0);
    if reverse {
        path.reverse();
    }
    if path
        .first()
        .is_some_and(|f| f[0] != from.x || f[1] != from.y)
    {
        path.insert(0, [from.x, from.y]);
    }
    if path.last().is_some_and(|l| l[0] != to.x || l[1] != to.y) {
        path.push([to.x, to.y]);
    }
    path.into_iter().map(|[x, y]| Vertex(x, y)).collect()
}

fn no_route(reason: &str) -> QueryError {
    QueryError::NoRoute {
        reason: reason.into(),
    }
}

/// Orders the stops by shortest total road distance. `find` resolves a place id.
pub fn tour_with(
    roads: &Roads,
    params: &TourParams,
    find: impl Fn(&str) -> Result<TourStop, QueryError>,
) -> Result<TourResult, QueryError> {
    if params.stop_ids.len() > MAX_TOUR_STOPS {
        return Err(no_route(&format!(
            "Tours accept at most {MAX_TOUR_STOPS} stops."
        )));
    }
    let requested = crate::text::unique(params.stop_ids.iter().map(|id| raw_place_id(id)));
    let found: Vec<&str> = params
        .found_ids
        .iter()
        .flatten()
        .map(|id| raw_place_id(id))
        .collect();
    let stops: Vec<TourStop> = requested
        .iter()
        .filter(|id| !found.contains(id))
        .map(|id| find(id))
        .collect::<Result<_, _>>()?;
    let round_trip = params.round_trip.unwrap_or(false);
    let mut result = TourResult {
        from: params.from,
        round_trip,
        stops: Vec::new(),
        skipped_found_ids: requested
            .iter()
            .filter(|id| found.contains(id))
            .map(|id| (*id).to_owned())
            .collect(),
        legs: Vec::new(),
        distance: 0.0,
        seconds: 0,
        status: "estimated",
        road_source: "gtavimap",
        road_source_url: "https://jeanropke.github.io/GTAVIMap/",
        caveat: format!(
            "Shortest distance for these stops on the mapped road graph, including straight connectors to roads. Time assumes {} m/s; traffic, terrain and time at stops are not modeled.",
            AVERAGE_SPEED
        ),
    };
    if stops.is_empty() {
        return Ok(result);
    }
    let mut points = vec![params.from.xy()];
    points.extend(stops.iter().map(|s| s.place.position.xy()));
    let pairs = Pairs::compute(roads, &points)
        .ok_or_else(|| no_route("No connected road tour reaches every requested stop."))?;
    let order = optimal_order(stops.len(), &pairs, round_trip);
    let id = |i: usize| (i > 0).then(|| stops[i - 1].place.id.clone());
    let mut previous = 0;
    let visits: Vec<usize> = if round_trip {
        order.iter().copied().chain([0]).collect()
    } else {
        order.clone()
    };
    for next in visits {
        let route = pairs.get(previous, next);
        let path = leg_path(route, previous > next, points[previous], points[next]);
        result.legs.push(TourLeg {
            from_id: id(previous),
            to_id: id(next),
            distance: route.distance,
            path,
        });
        result.distance += route.distance;
        previous = next;
    }
    result.seconds = js_round(result.distance / AVERAGE_SPEED) as u64;
    result.stops = order.iter().map(|&i| stops[i - 1].clone()).collect();
    Ok(result)
}

impl Atlas {
    pub fn tour(&self, params: &TourParams) -> Result<TourResult, QueryError> {
        tour_with(&self.roads, params, |id| {
            let (hit, _, _) = self.find_place(id)?;
            Ok(TourStop {
                place: hit.place,
                url: hit.url,
                category_name: hit.category_name,
                layer: hit.layer,
            })
        })
    }
}
