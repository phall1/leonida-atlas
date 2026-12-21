//! The compiled dataset (`data/atlas.json`) and the road graph
//! (`data/roads.json`), field for field. Field order is the API's JSON order.

use crate::wire::{FactValue, Num, OrderedMap, Scalar, skip_none};
use serde::{Deserialize, Serialize};

/// Game world metres: x east, y north, z up.
///
/// JSON keeps `{x, y, z?}`. The bundle (any non-human-readable format) writes whole centimetres
/// as zigzag varints, which is how the data is recorded; anything finer travels as raw `f64`s.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Position {
    pub x: Num,
    pub y: Num,
    pub z: Option<Num>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename = "Position")]
struct PositionJson {
    x: Num,
    y: Num,
    #[serde(default, skip_serializing_if = "skip_none")]
    z: Option<Num>,
}

/// A position in the bundle. Centimetres decode to exactly the `f64` they came from.
#[derive(Serialize, Deserialize)]
enum PositionBin {
    Cm(i64, i64),
    CmZ(i64, i64, i64),
    Raw(f64, f64, Option<f64>),
}

/// `v` in whole centimetres, when `cm / 100.0` gives back the very same bits.
fn centimetres(v: f64) -> Option<i64> {
    let cm = (v * 100.0).round();
    if cm.is_nan() || cm.abs() >= 9.0e15 {
        return None;
    }
    let cm = cm as i64;
    (metres(cm).0.to_bits() == v.to_bits()).then_some(cm)
}

fn metres(cm: i64) -> Num {
    Num(cm as f64 / 100.0)
}

impl From<&Position> for PositionBin {
    fn from(p: &Position) -> Self {
        let (x, y) = (centimetres(p.x.0), centimetres(p.y.0));
        match (x, y, p.z.map(|z| centimetres(z.0))) {
            (Some(x), Some(y), None) => PositionBin::Cm(x, y),
            (Some(x), Some(y), Some(Some(z))) => PositionBin::CmZ(x, y, z),
            _ => PositionBin::Raw(p.x.0, p.y.0, p.z.map(|z| z.0)),
        }
    }
}

impl From<PositionBin> for Position {
    fn from(p: PositionBin) -> Self {
        match p {
            PositionBin::Cm(x, y) => Position {
                x: metres(x),
                y: metres(y),
                z: None,
            },
            PositionBin::CmZ(x, y, z) => Position {
                x: metres(x),
                y: metres(y),
                z: Some(metres(z)),
            },
            PositionBin::Raw(x, y, z) => Position {
                x: Num(x),
                y: Num(y),
                z: z.map(Num),
            },
        }
    }
}

impl Serialize for Position {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if s.is_human_readable() {
            PositionJson {
                x: self.x,
                y: self.y,
                z: self.z,
            }
            .serialize(s)
        } else {
            PositionBin::from(self).serialize(s)
        }
    }
}

impl<'de> Deserialize<'de> for Position {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        if d.is_human_readable() {
            let PositionJson { x, y, z } = PositionJson::deserialize(d)?;
            Ok(Position { x, y, z })
        } else {
            PositionBin::deserialize(d).map(Position::from)
        }
    }
}

impl Position {
    pub fn xy(&self) -> Point {
        Point {
            x: self.x.0,
            y: self.y.0,
        }
    }
}

/// A bare 2D point in game metres.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    #[serde(serialize_with = "ser_f64")]
    pub x: f64,
    #[serde(serialize_with = "ser_f64")]
    pub y: f64,
}

pub(crate) fn ser_f64<S: serde::Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    crate::wire::serialize_js_number(*v, s)
}

/// Where a fact came from, under which terms.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub name: String,
    pub url: String,
    pub license: String,
    pub attribution: String,
    pub description: String,
    pub retrieved_at: String,
}

fn bone() -> String {
    "bone".into()
}

/// What a person toggles on the map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: String,
    pub name: String,
    pub description: String,
    pub color: String,
    #[serde(default = "bone")]
    pub tone: String,
    pub icon: String,
    pub dense: bool,
    pub order: Num,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub layer: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub color: String,
    #[serde(default = "bone")]
    pub tone: String,
    pub collectible: bool,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub total: Option<Num>,
    pub count: Num,
    pub keywords: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RealWorld {
    pub name: String,
    pub lat: Num,
    pub lng: Num,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub id: String,
    pub name: String,
    pub category: String,
    pub position: Position,
    /// Neighbourhood, city, county: most specific first.
    pub area: Vec<String>,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub hint: Option<String>,
    pub tags: Vec<String>,
    pub attributes: OrderedMap<Scalar>,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub vehicle: Option<String>,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub real_world: Option<RealWorld>,
    pub confidence: String,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub position: Position,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub parent: Option<String>,
    pub importance: Num,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vehicle {
    pub id: String,
    pub name: String,
    pub model: String,
    pub hash: String,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub make: Option<String>,
    pub vehicle_class: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub year: Option<Num>,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub swankness: Option<Num>,
    pub flags: Vec<String>,
    pub spawn_count: Num,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Weapon {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub manufacturer: Option<String>,
    pub weapon_class: String,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub slot: Option<String>,
    pub unique: bool,
    pub confidence: String,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Species {
    pub id: String,
    pub name: String,
    pub group: String,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Corroboration {
    pub source: String,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alternative {
    pub value: FactValue,
    pub status: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub note: Option<String>,
}

/// One field of an entity, with its own provenance. Unknown facts are null.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fact {
    pub key: String,
    pub label: String,
    pub value: FactValue,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub unit: Option<String>,
    pub status: String,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub corroborated_by: Option<Vec<Corroboration>>,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub alternatives: Option<Vec<Alternative>>,
}

impl Fact {
    /// A fact some source records.
    pub fn is_known(&self) -> bool {
        self.status != "unknown" && !self.value.is_null()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    pub rel: String,
    /// An entity id (`vehicle:t20`) or a place id (`place:gtavimap:...`).
    pub target: String,
    pub target_name: String,
    pub target_url: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entity {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub url: String,
    pub summary: String,
    pub facts: Vec<Fact>,
    pub relations: Vec<Relation>,
    pub verification: String,
    pub sources: Vec<String>,
    pub game_version: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub position: Option<Position>,
    #[serde(default, skip_serializing_if = "skip_none")]
    pub area: Option<Vec<String>>,
    pub chapter: Option<Num>,
}

impl Entity {
    /// The first fact with this key.
    pub fn fact(&self, key: &str) -> Option<&Fact> {
        self.facts.iter().find(|f| f.key == key)
    }
}

/// The whole compiled dataset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AtlasData {
    pub version: String,
    pub built_at: String,
    pub sources: Vec<Source>,
    pub layers: Vec<Layer>,
    pub categories: Vec<Category>,
    pub regions: Vec<Region>,
    pub places: Vec<Place>,
    pub vehicles: Vec<Vehicle>,
    pub weapons: Vec<Weapon>,
    pub species: Vec<Species>,
    pub entities: Vec<Entity>,
}

/// The road graph from the game files: node positions in decimetres and a
/// directed adjacency list (CSR) that routing follows both ways.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoadGraphData {
    pub unit: String,
    pub xy: Vec<i32>,
    pub offsets: Vec<u32>,
    pub targets: Vec<u32>,
}
