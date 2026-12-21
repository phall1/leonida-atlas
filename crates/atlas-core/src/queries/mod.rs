//! Every question the atlas answers. Each endpoint of the HTTP API has a
//! request type (deserialised from the same JSON the API and MCP accept)
//! and a response type that serialises to the same JSON shape.

pub mod area;
pub mod catalog;
pub mod entities;
pub mod facets;
pub mod places;
pub mod route;
pub mod search;
pub mod suggest;
pub mod things;

use crate::atlas::Atlas;
use crate::catalogue::place_url;
use crate::geo::{bearing, compass_point, distance, distance_sq};
use crate::model::{Place, Point};
use crate::wire::js_round;
use serde::{Deserialize, Serialize};

/// Route time estimates use a fixed speed in game metres per second.
pub const AVERAGE_SPEED: f64 = 24.0;

/// A point in game world metres (x east, y north).
pub type Near = Point;

/// A place in a result list, with the context a reader or a model needs.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceHit {
    pub place: Place,
    /// Canonical page for this place, to cite.
    pub url: String,
    pub category_name: String,
    pub layer: String,
    /// Straight-line metres from the query point, when one was given.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "opt_num")]
    pub distance: Option<f64>,
    /// Compass direction from the query point, e.g. "NE".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "opt_num")]
    pub score: Option<f64>,
}

pub(crate) fn opt_num<S: serde::Serializer>(v: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
    match v {
        Some(v) => crate::wire::serialize_js_number(*v, s),
        None => s.serialize_none(),
    }
}

pub(crate) fn num<S: serde::Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    crate::wire::serialize_js_number(*v, s)
}

/// A failed query, serialised as the API's tagged error body.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "_tag")]
pub enum QueryError {
    PlaceNotFound { id: String },
    NoRoute { reason: String },
    EntityNotFound { id: String, hint: String },
}

impl QueryError {
    /// The HTTP status the API answers with.
    pub fn status(&self) -> u16 {
        match self {
            QueryError::PlaceNotFound { .. } | QueryError::EntityNotFound { .. } => 404,
            QueryError::NoRoute { .. } => 422,
        }
    }
}

impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QueryError::PlaceNotFound { id } => write!(f, "no place {id}"),
            QueryError::NoRoute { reason } => f.write_str(reason),
            QueryError::EntityNotFound { id, hint } => write!(f, "no entity {id}: {hint}"),
        }
    }
}

impl std::error::Error for QueryError {}

/// Turns caller input into a finite number, as the store's `num()` did.
pub(crate) fn finite(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

/// Rounds to two decimals, as `Math.round(score * 100) / 100`.
pub(crate) fn round2(v: f64) -> f64 {
    js_round(v * 100.0) / 100.0
}

impl Atlas {
    /// A place as a result row, with distance and direction from `from`.
    pub(crate) fn hit(&self, index: u32, from: Option<Point>, score: Option<f64>) -> PlaceHit {
        let place = self.place_at(index);
        let category = self.category_of(index as usize);
        let p = place.position.xy();
        PlaceHit {
            place: place.clone(),
            url: place_url(&place.id),
            category_name: category.map_or_else(|| place.category.clone(), |c| c.name.clone()),
            layer: category.map_or_else(|| "unknown".to_owned(), |c| c.layer.clone()),
            distance: from.map(|f| js_round(distance(f, p))),
            direction: from.map(|f| compass_point(bearing(f, p)).to_owned()),
            score: score.map(round2),
        }
    }

    pub(crate) fn hits(&self, places: &[u32], from: Option<Point>) -> Vec<PlaceHit> {
        places.iter().map(|&i| self.hit(i, from, None)).collect()
    }

    /// Sorts places nearest first; equal distances keep their order.
    pub(crate) fn sort_by_distance(&self, places: &mut [u32], from: Point) {
        places.sort_by(|&a, &b| {
            let da = distance_sq(self.place_at(a).position.xy(), from);
            let db = distance_sq(self.place_at(b).position.xy(), from);
            da.total_cmp(&db)
        });
    }

    /// The `limit` places nearest `from`, nearest first, ties by index: the same
    /// as sorting everything by index then stably by distance, without sorting
    /// (or measuring) the whole list. A 20 km radius holds most of the map.
    pub(crate) fn nearest_first(&self, places: Vec<u32>, from: Point, limit: usize) -> Vec<u32> {
        let mut keyed: Vec<(f64, u32)> = places
            .into_iter()
            .map(|i| (distance_sq(self.place_at(i).position.xy(), from), i))
            .collect();
        let order = |a: &(f64, u32), b: &(f64, u32)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
        if limit < keyed.len() {
            keyed.select_nth_unstable_by(limit, order);
            keyed.truncate(limit);
        }
        keyed.sort_unstable_by(order);
        keyed.into_iter().map(|(_, i)| i).collect()
    }

    /// The first `limit` of a list, nearest first when a point is given.
    pub(crate) fn nearest_of(&self, list: &[u32], from: Option<Point>, limit: usize) -> Vec<u32> {
        let mut out = list.to_vec();
        if let Some(from) = from {
            self.sort_by_distance(&mut out, from);
        }
        out.truncate(limit);
        out
    }
}

/// Deserialises a request from JSON, as the API and the MCP tools accept it.
pub fn parse<T: for<'de> Deserialize<'de>>(value: serde_json::Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| e.to_string())
}

/// Checks an optional integer is within bounds.
pub(crate) fn check_range(
    name: &str,
    value: Option<f64>,
    min: f64,
    max: f64,
    integer: bool,
) -> Result<(), String> {
    let Some(v) = value else { return Ok(()) };
    if !v.is_finite() || (integer && v.fract() != 0.0) {
        return Err(format!(
            "{name}: expected {}, got {v}",
            if integer {
                "an integer"
            } else {
                "a finite number"
            }
        ));
    }
    if v < min || v > max {
        return Err(format!(
            "{name}: expected a value between {min} and {max}, got {v}"
        ));
    }
    Ok(())
}

pub(crate) fn check_finite(name: &str, value: f64) -> Result<(), String> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(format!("{name}: expected a finite number"))
    }
}

/// The longest text input. Real queries are under 40 characters; text
/// matching costs grow with the input, so longer ones are refused.
pub const MAX_TEXT: usize = 200;
/// The most meaningful words in a free-text query (`q`, `goal`).
pub const MAX_WORDS: usize = 8;
/// The farthest coordinate accepted, in metres. Leonida spans about ±10 km.
pub const MAX_COORDINATE: f64 = 100_000.0;
/// The largest page offset (the planner's bound too).
pub const MAX_OFFSET: f64 = 1_000_000.0;

/// An optional text input of at most [`MAX_TEXT`] characters.
pub(crate) fn check_text(name: &str, value: Option<&str>) -> Result<(), String> {
    match value {
        Some(text) if text.chars().count() > MAX_TEXT => {
            Err(format!("{name}: expected at most {MAX_TEXT} characters"))
        }
        _ => Ok(()),
    }
}

/// Free text to match: at most [`MAX_TEXT`] characters and [`MAX_WORDS`] meaningful words.
pub(crate) fn check_words(name: &str, value: Option<&str>) -> Result<(), String> {
    check_text(name, value)?;
    match value {
        Some(text) if crate::text::query_tokens(text).len() > MAX_WORDS => {
            Err(format!("{name}: expected at most {MAX_WORDS} words"))
        }
        _ => Ok(()),
    }
}

/// A finite coordinate within [`MAX_COORDINATE`] of the origin.
pub(crate) fn check_coordinate(name: &str, value: f64) -> Result<(), String> {
    check_finite(name, value)?;
    check_range(name, Some(value), -MAX_COORDINATE, MAX_COORDINATE, false)
}

/// Both coordinates of a point; `name` prefixes them (`from` gives `from.x`).
pub(crate) fn check_point(name: &str, point: Point) -> Result<(), String> {
    check_coordinate(&format!("{name}.x"), point.x)?;
    check_coordinate(&format!("{name}.y"), point.y)
}
