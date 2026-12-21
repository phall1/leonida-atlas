//! Access evaluation: which sourced requirements stand between a player and
//! an entity, and whether the supplied state meets them. Missing evidence
//! is `unknown`, never assumed. A port of the gate logic in `Planner.ts`.

use crate::model::{Entity, Fact, Relation};
use crate::planner::{Gate, GateShape, PlayerState};
use crate::wire::FactValue;
use std::collections::HashSet;

const PREREQUISITE_RELS: [&str; 5] = [
    "requires",
    "prerequisite",
    "requires-mission",
    "requires-equipment",
    "unlocked-by",
];

pub(crate) fn is_prerequisite(rel: &str) -> bool {
    PREREQUISITE_RELS.contains(&rel)
}

/// The player's state with inventories as lower-case reference sets.
pub(crate) struct State<'a> {
    pub raw: &'a PlayerState,
    vehicles: Option<HashSet<String>>,
    properties: Option<HashSet<String>>,
    missions: Option<HashSet<String>>,
    equipment: Option<HashSet<String>>,
}

fn reference_set(refs: &Option<Vec<String>>) -> Option<HashSet<String>> {
    refs.as_ref()
        .map(|r| r.iter().map(|x| x.trim().to_lowercase()).collect())
}

impl<'a> State<'a> {
    pub fn new(raw: &'a PlayerState) -> State<'a> {
        State {
            raw,
            vehicles: reference_set(&raw.owned_vehicles),
            properties: reference_set(&raw.owned_properties),
            missions: reference_set(&raw.completed_missions),
            equipment: reference_set(&raw.equipment),
        }
    }

    fn inventory(&self, kind: &str) -> Option<&HashSet<String>> {
        match kind {
            "vehicle" => self.vehicles.as_ref(),
            "property" => self.properties.as_ref(),
            "mission" => self.missions.as_ref(),
            "equipment" => self.equipment.as_ref(),
            _ => None,
        }
    }

    /// Whether the player listed this entity as owned or completed.
    pub fn listed(&self, e: &Entity) -> bool {
        self.inventory(&e.kind)
            .is_some_and(|refs| listed_in(e, refs))
    }

    pub fn completed_mission(&self, e: &Entity) -> bool {
        e.kind == "mission"
            && self
                .missions
                .as_ref()
                .is_some_and(|refs| listed_in(e, refs))
    }
}

fn listed_in(e: &Entity, refs: &HashSet<String>) -> bool {
    refs.contains(&e.id) || refs.contains(&e.name.to_lowercase())
}

/// A fact's value when a source records it.
pub(crate) fn recorded(f: Option<&Fact>) -> Option<&FactValue> {
    let f = f?;
    let sourced = f.source.as_deref().is_some_and(|s| !s.is_empty());
    (sourced && f.status != "unknown").then_some(&f.value)
}

pub(crate) fn numeric(e: &Entity, key: &str) -> Option<f64> {
    recorded(e.fact(key)).and_then(FactValue::as_num)
}

pub(crate) fn in_group(e: &Entity, name: &str) -> bool {
    matches!(recorded(e.fact("mapGroups")), Some(FactValue::List(groups)) if groups.iter().any(|g| g == name))
}

pub(crate) fn chapter_fact(e: &Entity) -> Option<&Fact> {
    e.fact(if e.kind == "mission" {
        "chapter"
    } else {
        "availableFromChapter"
    })
}

fn credible_parts(source: Option<&str>, status: &str) -> bool {
    source.is_some_and(|s| !s.is_empty())
        && (status == "confirmed" || status == "community-reported")
}

pub(crate) fn credible(f: Option<&Fact>) -> bool {
    f.is_some_and(|f| credible_parts(f.source.as_deref(), &f.status))
}

fn credible_relation(r: &Relation) -> bool {
    credible_parts(r.source.as_deref(), &r.status)
}

pub(crate) fn check(met: Option<bool>) -> &'static str {
    match met {
        None => "unknown",
        Some(true) => "met",
        Some(false) => "unmet",
    }
}

/// A gate citing the entity itself, with the fact's status and source.
pub(crate) fn gate(e: &Entity, requirement: String, status: &str, f: Option<&Fact>) -> Gate {
    Gate {
        id: e.id.clone(),
        required_id: None,
        required_url: None,
        requirement,
        status: status.into(),
        verification: f.map_or_else(|| "unknown".into(), |f| f.status.clone()),
        source: f.and_then(|f| f.source.clone()).filter(|s| !s.is_empty()),
        url: e.url.clone(),
        shape: GateShape::Fact,
    }
}

fn chapter_gate(e: &Entity, state: &State) -> Gate {
    let f = chapter_fact(e);
    let Some(FactValue::Num(number)) = recorded(f) else {
        return gate(
            e,
            "Earliest chapter is not sourced.".into(),
            "unknown",
            None,
        );
    };
    let number = *number;
    let shown = crate::wire::js_number_string(number);
    if !credible(f) {
        return gate(e, format!("Chapter {shown} is not verified."), "unknown", f);
    }
    let met = state.raw.chapter.map(|c| c >= number);
    gate(e, format!("Chapter {shown} or later"), check(met), f)
}

/// Looks up the entity a prerequisite edge points at.
pub(crate) type Linked<'a> = dyn Fn(&str) -> Option<&'a Entity> + 'a;

fn dependency_gates(e: &Entity, state: &State, linked: &Linked, path: &[String]) -> Vec<Gate> {
    e.relations
        .iter()
        .filter(|r| is_prerequisite(&r.rel))
        .flat_map(|edge| edge_gates(e, edge, state, linked, path))
        .collect()
}

fn edge_gates(
    e: &Entity,
    edge: &Relation,
    state: &State,
    linked: &Linked,
    path: &[String],
) -> Vec<Gate> {
    let label = format!("{} requires {}", e.name, edge.target_name);
    let evidence = |requirement: String, status: &str| Gate {
        id: e.id.clone(),
        required_id: Some(edge.target.clone()),
        required_url: Some(edge.target_url.clone()),
        requirement,
        status: status.into(),
        verification: edge.status.clone(),
        source: edge.source.clone().filter(|s| !s.is_empty()),
        url: e.url.clone(),
        shape: GateShape::Edge,
    };
    let dep = linked(&edge.target);
    let Some(dep) = dep.filter(|_| credible_relation(edge)) else {
        return vec![evidence(
            format!("{label}: unverified prerequisite"),
            "unknown",
        )];
    };
    if path.contains(&dep.id) {
        return vec![evidence(format!("{label}: cyclic prerequisite"), "unknown")];
    }
    let status = check(state.inventory(&dep.kind).map(|refs| listed_in(dep, refs)));
    let current = evidence(label, status);
    if status == "met" {
        return vec![current];
    }
    let mut deeper = path.to_vec();
    deeper.push(dep.id.clone());
    let mut out = vec![current, chapter_gate(dep, state)];
    out.extend(dependency_gates(dep, state, linked, &deeper));
    out
}

fn randy_equipment(e: &Entity, state: &State) -> Vec<Gate> {
    let route = e.relations.iter().find(|r| {
        r.rel == "spawns-at"
            && r.note
                .as_deref()
                .is_some_and(|n| n.contains("Requires the Key Cloner"))
    });
    let Some(route) = route
        .filter(|r| r.source.as_deref().is_some_and(|s| !s.is_empty()) && credible_relation(r))
    else {
        return Vec::new();
    };
    let has = state.raw.equipment.as_ref().map(|items| {
        items
            .iter()
            .any(|id| ["key cloner", "equipment:key-cloner"].contains(&id.to_lowercase().as_str()))
    });
    vec![Gate {
        id: route.target.clone(),
        required_id: None,
        required_url: None,
        requirement: "Key Cloner for the documented Randy job spawn".into(),
        status: check(has).into(),
        verification: route.status.clone(),
        source: route.source.clone(),
        url: route.target_url.clone(),
        shape: GateShape::Route,
    }]
}

fn route_requirements(e: &Entity, state: &State) -> Vec<Gate> {
    let f = chapter_fact(e);
    let note = f.and_then(|f| f.note.as_deref()).unwrap_or("");
    if e.id == "vehicle:furia" && note.contains("moving into the Y Hotel") {
        return vec![gate(
            e,
            "Story move into the Y Hotel is unverified.".into(),
            "unknown",
            f,
        )];
    }
    if e.id == "vehicle:kayak" && note.contains("Ultimate Edition") {
        return vec![gate(
            e,
            "Ultimate Edition entitlement is unverified.".into(),
            "unknown",
            f,
        )];
    }
    if e.id == "vehicle:zorrusso" {
        randy_equipment(e, state)
    } else {
        Vec::new()
    }
}

fn garage_gate(e: &Entity, state: &State) -> Option<Gate> {
    let f = chapter_fact(e);
    let note = f
        .and_then(|f| f.note.as_deref())
        .unwrap_or("")
        .to_lowercase();
    if e.id != "vehicle:thrax"
        || !credible(f)
        || !note.contains("complete the no flusher investigation")
    {
        return None;
    }
    let done = state.raw.completed_missions.as_ref().map(|refs| {
        refs.iter().any(|r| {
            [
                "no flusher investigation",
                "activity:no-flusher-investigation",
            ]
            .contains(&r.trim().to_lowercase().as_str())
        })
    });
    Some(gate(
        e,
        "Complete the No Flusher investigation".into(),
        check(done),
        f,
    ))
}

/// Collapse a prose prerequisite only when one verified edge accounts for all of it.
pub(crate) fn single_mission_unlock(e: &Entity) -> bool {
    if e.kind != "mission" && e.kind != "robbery" {
        return false;
    }
    let requirement = e.fact("prerequisites");
    let Some(FactValue::List(claims)) = requirement.map(|f| &f.value) else {
        return false;
    };
    if !credible(requirement) || claims.len() != 1 {
        return false;
    }
    e.relations.iter().any(|r| {
        r.rel == "requires-mission"
            && credible_relation(r)
            && claims[0] == format!("Finish {}.", r.target_name)
    })
}

/// Every gate between the player and this entity.
pub(crate) fn access_gates(e: &Entity, state: &State, linked: &Linked) -> Vec<Gate> {
    if state.listed(e) {
        let requirement = if e.kind == "mission" {
            "Already completed"
        } else {
            "Already owned"
        };
        return vec![Gate {
            id: e.id.clone(),
            required_id: None,
            required_url: None,
            requirement: requirement.into(),
            status: "met".into(),
            verification: "confirmed".into(),
            source: Some("player-state".into()),
            url: e.url.clone(),
            shape: GateShape::Listed,
        }];
    }
    let mut gates = vec![chapter_gate(e, state)];
    gates.extend(dependency_gates(
        e,
        state,
        linked,
        std::slice::from_ref(&e.id),
    ));
    if let Some(garage) = garage_gate(e, state) {
        gates.push(garage);
        return gates;
    }
    if single_mission_unlock(e) {
        return gates;
    }
    if let Some(price) = numeric(e, "price").filter(|_| e.kind == "property") {
        let met = state.raw.cash.map(|cash| cash >= price);
        gates.push(gate(
            e,
            format!("Purchase price: ${}", crate::wire::js_number_string(price)),
            check(met),
            e.fact("price"),
        ));
    }
    gates.extend(route_requirements(e, state));
    gates.push(gate(e, "The available evidence does not establish all conditions for this activity or acquisition.".into(), "unknown", None));
    gates
}

/// `completed`, `blocked`, `available` or `unknown`.
pub(crate) fn verdict(e: &Entity, state: &State, gates: &[Gate]) -> &'static str {
    if state.completed_mission(e) {
        return "completed";
    }
    if gates.iter().any(|g| g.status == "unmet") {
        return "blocked";
    }
    if gates.iter().all(|g| g.status == "met") {
        "available"
    } else {
        "unknown"
    }
}
