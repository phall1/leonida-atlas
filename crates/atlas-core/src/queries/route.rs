//! Driving routes over the road graph, with the areas a drive passes.

use crate::atlas::Atlas;
use crate::geo::{bearing, compass_point, distance};
use crate::model::Point;
use crate::queries::{AVERAGE_SPEED, QueryError, check_point, num};
use crate::roads::simplify;
use crate::wire::{js_round, to_fixed1};
use serde::{Deserialize, Serialize};

/// `GET /api/route`, MCP `plan_route`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct RouteParams {
    pub from: Point,
    pub to: Point,
}

impl RouteParams {
    pub fn validate(&self) -> Result<(), String> {
        check_point("from", self.from)?;
        check_point("to", self.to)
    }
}

/// A path vertex, `[x, y]` in metres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Vertex(
    #[serde(serialize_with = "num")] pub f64,
    #[serde(serialize_with = "num")] pub f64,
);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Route {
    /// Driving distance along the road network, in metres.
    pub distance: u64,
    /// Straight-line distance, for comparison.
    pub straight: u64,
    /// Rough drive time at typical in-game speeds, in seconds.
    pub seconds: u64,
    pub path: Vec<Vertex>,
    pub steps: Vec<String>,
}

/// Name the areas a drive passes, sampled about every 700 m.
const SAMPLE_EVERY: f64 = 700.0;
const MAX_SAMPLES: usize = 40;

struct Sample {
    at: Point,
    travelled: f64,
    heading: &'static str,
}

fn samples(path: &[[f64; 2]]) -> Vec<Sample> {
    let mut out = Vec::new();
    let mut travelled = 0.0;
    let mut since = f64::INFINITY;
    for pair in path.windows(2) {
        let (a, b) = (
            Point {
                x: pair[0][0],
                y: pair[0][1],
            },
            Point {
                x: pair[1][0],
                y: pair[1][1],
            },
        );
        let leg = crate::geo::hypot(b.x - a.x, b.y - a.y);
        travelled += leg;
        since += leg;
        if since < SAMPLE_EVERY {
            continue;
        }
        since = 0.0;
        out.push(Sample {
            at: b,
            travelled,
            heading: compass_point(bearing(a, b)),
        });
    }
    out
}

pub(crate) fn round1(v: f64) -> f64 {
    js_round(v * 10.0) / 10.0
}

impl Atlas {
    pub fn route(&self, params: &RouteParams) -> Result<Route, QueryError> {
        let result =
            self.roads
                .route(params.from, params.to)
                .ok_or_else(|| QueryError::NoRoute {
                    reason: "No road connects these points.".into(),
                })?;
        let mut steps = Vec::new();
        let mut last = String::new();
        for sample in samples(&result.path).iter().take(MAX_SAMPLES) {
            let name = self.area_near(sample.at);
            if name.is_empty() || name == last {
                continue;
            }
            let verb = if steps.is_empty() { "Head" } else { "Continue" };
            steps.push(format!(
                "{verb} {} through {name} ({} km)",
                sample.heading,
                to_fixed1(sample.travelled / 1000.0)
            ));
            last = name;
        }
        steps.push(format!(
            "Arrive after {} km",
            to_fixed1(result.distance / 1000.0)
        ));
        Ok(Route {
            distance: js_round(result.distance) as u64,
            straight: js_round(distance(params.from, params.to)) as u64,
            seconds: js_round(result.distance / AVERAGE_SPEED) as u64,
            path: simplify(&result.path, 6.0)
                .iter()
                .map(|[x, y]| Vertex(round1(*x), round1(*y)))
                .collect(),
            steps,
        })
    }

    /// The display area of the nearest place within a 500 m box.
    fn area_near(&self, at: Point) -> String {
        self.nearest_with_area(&self.within_box(at, 500.0), at)
            .unwrap_or_default()
    }
}
