//! Indexes over the knowledge layer (entities with sourced facts and
//! relations), built once at load. The queries are in `queries::entities`.

use crate::catalogue::{SITE, STATUS_MEANINGS, TYPES};
use crate::model::{Entity, Position};
use crate::wire::{FactValue, skip_none};
use serde::Serialize;
use std::collections::HashMap;

/// An entity in a list of related records.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RelatedEntity {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub url: String,
    pub summary: String,
    pub verification: String,
    #[serde(skip_serializing_if = "skip_none")]
    pub position: Option<Position>,
    #[serde(skip_serializing_if = "skip_none")]
    pub area: Option<Vec<String>>,
}

impl RelatedEntity {
    pub fn of(e: &Entity) -> RelatedEntity {
        RelatedEntity {
            id: e.id.clone(),
            kind: e.kind.clone(),
            name: e.name.clone(),
            url: e.url.clone(),
            summary: e.summary.clone(),
            verification: e.verification.clone(),
            position: e.position,
            area: e.area.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AttributeInfo {
    pub key: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    pub description: String,
    pub known: u32,
    pub unknown: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TypeInfo {
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub description: String,
    pub count: u32,
    pub url: String,
    pub attributes: Vec<AttributeInfo>,
    pub relations: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StatusMeaning {
    pub status: String,
    pub meaning: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TypesResult {
    pub types: Vec<TypeInfo>,
    pub statuses: Vec<StatusMeaning>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Backlink {
    pub rel: String,
    pub from: RelatedEntity,
}

/// At most this many reverse relations are kept per target.
const MAX_BACKLINKS: usize = 200;

pub(crate) struct Knowledge {
    /// Entity positions by type, then name (byte order).
    pub ordered: Vec<u32>,
    pub by_id: HashMap<String, u32>,
    pub by_type: HashMap<String, Vec<u32>>,
    /// Lower-case text that `q` matches against.
    pub search: Vec<String>,
    pub name_lower: Vec<String>,
    pub backlinks: HashMap<String, Vec<Backlink>>,
    pub types: TypesResult,
}

impl Knowledge {
    pub fn new(entities: &[Entity]) -> Knowledge {
        let mut ordered: Vec<u32> = (0..entities.len() as u32).collect();
        ordered.sort_by(|&a, &b| {
            let (ea, eb) = (&entities[a as usize], &entities[b as usize]);
            ea.kind.cmp(&eb.kind).then(ea.name.cmp(&eb.name))
        });
        let mut by_type: HashMap<String, Vec<u32>> = HashMap::new();
        for &i in &ordered {
            by_type
                .entry(entities[i as usize].kind.clone())
                .or_default()
                .push(i);
        }
        let by_id: HashMap<String, u32> = entities
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id.clone(), i as u32))
            .collect();
        let types = types_result(entities, &by_type);
        Knowledge {
            ordered,
            backlinks: backlinks(entities, &by_id),
            by_id,
            by_type,
            search: entities.iter().map(search_text).collect(),
            name_lower: entities.iter().map(|e| e.name.to_lowercase()).collect(),
            types,
        }
    }
}

fn backlinks(entities: &[Entity], by_id: &HashMap<String, u32>) -> HashMap<String, Vec<Backlink>> {
    let mut out: HashMap<String, Vec<Backlink>> = HashMap::new();
    for e in entities {
        if !by_id.contains_key(&e.id) {
            continue;
        }
        let from = RelatedEntity::of(e);
        for r in &e.relations {
            let list = out.entry(r.target.clone()).or_default();
            if list.len() < MAX_BACKLINKS {
                list.push(Backlink {
                    rel: r.rel.clone(),
                    from: from.clone(),
                });
            }
        }
    }
    out
}

fn types_result(entities: &[Entity], by_type: &HashMap<String, Vec<u32>>) -> TypesResult {
    let empty = Vec::new();
    let types = TYPES
        .iter()
        .map(|spec| {
            let list = by_type.get(spec.kind).unwrap_or(&empty);
            let attributes = spec
                .attributes
                .iter()
                .map(|attr| {
                    let known = list
                        .iter()
                        .filter(|&&i| {
                            entities[i as usize]
                                .fact(attr.key)
                                .is_some_and(|f| f.is_known())
                        })
                        .count() as u32;
                    AttributeInfo {
                        key: attr.key.into(),
                        label: attr.label.into(),
                        unit: attr.unit.map(Into::into),
                        description: attr.description.into(),
                        known,
                        unknown: list.len() as u32 - known,
                    }
                })
                .collect();
            TypeInfo {
                kind: spec.kind.into(),
                name: spec.plural.into(),
                description: spec.description.into(),
                count: list.len() as u32,
                url: format!("{SITE}/{}", spec.path),
                attributes,
                relations: spec.relations.iter().map(|r| (*r).into()).collect(),
                gap: spec.gap.map(Into::into),
            }
        })
        .collect();
    let statuses = STATUS_MEANINGS
        .iter()
        .map(|(s, m)| StatusMeaning {
            status: (*s).into(),
            meaning: (*m).into(),
        })
        .collect();
    TypesResult { types, statuses }
}

/// Words people use for a record beyond what its facts say: "hypercar", "heist", "lorry".
fn synonyms(e: &Entity) -> Vec<String> {
    let value = |key: &str| e.fact(key).map(|f| &f.value);
    let groups_have = |name: &str| matches!(value("mapGroups"), Some(FactValue::List(g)) if g.iter().any(|x| x == name));
    let class_is =
        |name: &str| matches!(value("vehicleClass"), Some(FactValue::Str(c)) if c == name);
    let mut words: Vec<String> = vec![e.kind.clone()];
    let mut add = |list: &[&str]| words.extend(list.iter().map(|w| (*w).to_owned()));
    if groups_have("Hyper") {
        add(&["hypercar", "hyper car", "supercar", "fastest", "exotic"]);
    }
    if class_is("Super") {
        add(&["supercar", "super car", "exotic", "sports car"]);
    }
    if groups_have("Truck") {
        add(&["truck", "lorry", "hauler", "cargo"]);
    }
    if class_is("Commercial") || class_is("Industrial") {
        add(&["truck", "cargo"]);
    }
    match e.kind.as_str() {
        "robbery" => add(&["heist", "rob", "robbery", "score", "target", "loot"]),
        "property" => add(&["garage", "storage", "safehouse", "real estate", "buy"]),
        "mission" => {
            add(&["mission", "story"]);
            let chapter = value("chapter")
                .filter(|v| !v.is_null())
                .map(FactValue::js_string)
                .unwrap_or_default();
            words.push(format!("chapter {chapter}"));
        }
        "reward" => add(&["valuable", "loot", "reward"]),
        "weapon" => add(&["gun", "weapon", "equipment", "gear"]),
        _ => {}
    }
    words
}

/// Name, summary, areas, every known fact value and the synonyms, lower case.
fn search_text(e: &Entity) -> String {
    let mut parts: Vec<String> = vec![e.name.clone(), e.summary.clone()];
    parts.extend(e.area.iter().flatten().cloned());
    parts.extend(
        e.facts
            .iter()
            .filter(|f| !f.value.is_null())
            .map(|f| f.value.js_string()),
    );
    parts.extend(synonyms(e));
    parts.join(" ").to_lowercase()
}
