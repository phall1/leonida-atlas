//! What is around a point: its area name, nearby regions, counts per
//! category and the notable places.

use crate::atlas::{Atlas, display_area};
use crate::geo::{distance, distance_sq};
use crate::model::{Point, Region};
use crate::queries::{PlaceHit, check_coordinate, check_range, finite};
use crate::wire::js_round;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// `GET /api/area`, MCP `describe_area`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct AreaParams {
    pub x: f64,
    pub y: f64,
    /// Metres (default 800, at most 10000).
    #[serde(default)]
    pub radius: Option<f64>,
}

impl AreaParams {
    pub fn validate(&self) -> Result<(), String> {
        check_coordinate("x", self.x)?;
        check_coordinate("y", self.y)?;
        check_range("radius", self.radius, f64::MIN, f64::MAX, false)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RegionDistance {
    pub region: Region,
    pub distance: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CategoryCount {
    pub category: String,
    pub name: String,
    pub layer: String,
    pub count: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaReport {
    pub area: Vec<String>,
    pub nearest_regions: Vec<RegionDistance>,
    pub counts: Vec<CategoryCount>,
    pub highlights: Vec<PlaceHit>,
}

const HIGHLIGHTS: usize = 12;
const INNER: f64 = 800.0;

impl Atlas {
    pub fn area(&self, params: &AreaParams) -> AreaReport {
        let radius = params.radius.unwrap_or(800.0).min(10000.0);
        let center = Point {
            x: finite(params.x),
            y: finite(params.y),
        };
        let area = self.nearest_area(center);
        AreaReport {
            area: area
                .split(", ")
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
            nearest_regions: self.nearest_regions(center),
            counts: self.category_counts(center, radius),
            highlights: self.hits(&self.highlights(center, radius), Some(center)),
        }
    }

    fn nearest_regions(&self, center: Point) -> Vec<RegionDistance> {
        let mut list: Vec<RegionDistance> = self
            .data
            .regions
            .iter()
            .map(|region| RegionDistance {
                distance: js_round(distance(center, region.position.xy())) as u64,
                region: region.clone(),
            })
            .collect();
        list.sort_by_key(|r| r.distance);
        list.truncate(4);
        list
    }

    fn category_counts(&self, center: Point, radius: f64) -> Vec<CategoryCount> {
        let mut list = self.count_by_category(&self.within(center, radius));
        // SQLite's GROUP BY then ORDER BY n DESC leaves ties in descending category order.
        list.sort_by(|a, b| b.1.cmp(&a.1).then(b.0.cmp(a.0)));
        list.into_iter()
            .map(|(id, count)| {
                let category = self.category(id);
                CategoryCount {
                    category: id.to_owned(),
                    name: category.map_or_else(|| id.to_owned(), |c| c.name.clone()),
                    layer: category.map_or_else(String::new, |c| c.layer.clone()),
                    count,
                }
            })
            .collect()
    }

    /// Places per category id. Counted by category index, not by name: a 10 km
    /// radius holds most of the map. Ids with no category are counted by name.
    fn count_by_category(&self, places: &[u32]) -> Vec<(&str, u64)> {
        let mut known = vec![0u64; self.data.categories.len()];
        let mut unknown: BTreeMap<&str, u64> = BTreeMap::new();
        for &i in places {
            match self.places.category[i as usize] {
                Some(c) => known[c] += 1,
                None => {
                    *unknown
                        .entry(self.place_at(i).category.as_str())
                        .or_default() += 1
                }
            }
        }
        let known = known
            .into_iter()
            .enumerate()
            .filter(|&(_, n)| n > 0)
            .map(|(c, n)| (self.data.categories[c].id.as_str(), n));
        known.chain(unknown).collect()
    }

    /// Named places outside the dense layers, nearest first, one per name.
    /// Large radii probe the inner ring first.
    fn highlights(&self, center: Point, radius: f64) -> Vec<u32> {
        if radius > 1000.0 {
            let close = self.notable(center, INNER);
            if close.len() >= HIGHLIGHTS {
                return close;
            }
        }
        self.notable(center, radius)
    }

    fn notable(&self, center: Point, radius: f64) -> Vec<u32> {
        let mut found: Vec<u32> = self
            .within(center, radius)
            .into_iter()
            .filter(|&i| !matches!(self.layer_of(i as usize), "vehicles" | "wildlife"))
            .filter(|&i| {
                !self
                    .place_at(i)
                    .name
                    .to_ascii_lowercase()
                    .starts_with("unnamed ")
            })
            .collect();
        found.sort_unstable();
        self.sort_by_distance(&mut found, center);
        found.truncate(40);
        let mut names: Vec<&str> = Vec::new();
        found.retain(|&i| {
            let name = self.place_at(i).name.as_str();
            let first = !names.contains(&name);
            names.push(name);
            first
        });
        found.truncate(HIGHLIGHTS);
        found
    }

    /// The display area of the nearest place that has one.
    fn nearest_area(&self, center: Point) -> String {
        for r in [600.0, 2500.0] {
            if let Some(area) = self.nearest_with_area(&self.within(center, r), center) {
                return area;
            }
        }
        let all: Vec<u32> = (0..self.data.places.len() as u32).collect();
        self.nearest_with_area(&all, center).unwrap_or_default()
    }

    pub(crate) fn nearest_with_area(&self, candidates: &[u32], center: Point) -> Option<String> {
        candidates
            .iter()
            .copied()
            .filter(|&i| !display_area(self.place_at(i)).is_empty())
            .min_by(|&a, &b| {
                let da = distance_sq(self.place_at(a).position.xy(), center);
                let db = distance_sq(self.place_at(b).position.xy(), center);
                da.total_cmp(&db).then(a.cmp(&b))
            })
            .map(|i| display_area(self.place_at(i)))
    }
}
