//! Engine tests against the real dataset in `data/`.

mod atlas;
mod http;
mod knowledge;
mod parity;
mod planner;
mod search_golden;
mod tour;

use atlas_core::Atlas;
use atlas_core::model::{AtlasData, Entity, Relation, RoadGraphData};
use std::path::PathBuf;
use std::sync::OnceLock;

pub fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

pub fn read(name: &str) -> Vec<u8> {
    std::fs::read(data_dir().join(name)).unwrap_or_else(|e| panic!("data/{name}: {e}"))
}

pub fn load_data() -> (AtlasData, RoadGraphData) {
    let data = serde_json::from_slice(&read("atlas.json")).expect("atlas.json");
    let roads = serde_json::from_slice(&read("roads.json")).expect("roads.json");
    (data, roads)
}

/// A mission chain fixture (a → b → c → b, and d follows a) for the planner tests.
fn chain(original: &Entity, name: &str, next: &str, rel: &str) -> Entity {
    let mut e = original.clone();
    e.id = format!("mission:test-{name}");
    e.name = name.to_owned();
    e.relations = vec![Relation {
        rel: rel.to_owned(),
        target: format!("mission:test-{next}"),
        target_name: next.to_owned(),
        target_url: original.url.clone(),
        status: "confirmed".into(),
        source: Some("fixture".into()),
        note: None,
    }];
    e
}

/// The real dataset (through a bundle round trip) plus the planner's chain fixture.
pub fn planner_atlas() -> &'static Atlas {
    static ATLAS: OnceLock<Atlas> = OnceLock::new();
    ATLAS.get_or_init(|| {
        let (mut data, roads) = load_data();
        let mission = data
            .entities
            .iter()
            .find(|e| e.kind == "mission")
            .expect("a mission")
            .clone();
        for (name, next, rel) in [
            ("a", "b", "requires"),
            ("b", "c", "requires"),
            ("c", "b", "requires"),
            ("d", "a", "follows"),
        ] {
            data.entities.push(chain(&mission, name, next, rel));
        }
        let bytes = atlas_core::Bundle::new(data, roads).encode();
        Atlas::from_bytes(&bytes).expect("bundle decodes")
    })
}

/// The real dataset, unmodified, through a bundle round trip.
pub fn atlas() -> &'static Atlas {
    static ATLAS: OnceLock<Atlas> = OnceLock::new();
    ATLAS.get_or_init(|| {
        let (data, roads) = load_data();
        Atlas::from_bytes(&atlas_core::Bundle::new(data, roads).encode()).expect("bundle decodes")
    })
}

pub fn json<T: serde::Serialize>(value: &T) -> serde_json::Value {
    serde_json::to_value(value).expect("serialises")
}
