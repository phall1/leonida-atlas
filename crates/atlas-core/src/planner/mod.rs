//! The planner: evaluate a player's goal against their progress and the
//! sourced requirements, without inventing what no source says.
//! A port of `src/atlas/Planner.ts`, `PlannerCampaign.ts` and
//! `PlannerCollectibles.ts`. Tours are in [`tour`].

pub(crate) mod gates;
pub mod tour;

use crate::atlas::Atlas;
use crate::catalogue::place_url;
use crate::collate::locale_compare;
use crate::geo::distance;
use crate::model::{Entity, Fact, Position, Relation};
use crate::queries::check_range;
use crate::wire::FactValue;
use gates::{
    State, access_gates, chapter_fact, credible, in_group, numeric, recorded,
    single_mission_unlock, verdict,
};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

pub const GOALS: [&str; 5] = [
    "fastest-car",
    "money-per-hour",
    "collectibles",
    "availability",
    "chapter-plan",
];
const ACCESS: [&str; 4] = ["available", "completed", "blocked", "unknown"];

/// What the player has done and holds. Omitted lists mean unknown.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    #[serde(default)]
    pub chapter: Option<f64>,
    #[serde(default)]
    pub completed_missions: Option<Vec<String>>,
    #[serde(default)]
    pub equipment: Option<Vec<String>>,
    #[serde(default)]
    pub owned_vehicles: Option<Vec<String>>,
    #[serde(default)]
    pub owned_properties: Option<Vec<String>>,
    /// Collected place ids, with or without the `place:` prefix.
    #[serde(default)]
    pub collected: Option<Vec<String>>,
    #[serde(default)]
    pub position: Option<Position>,
    #[serde(default)]
    pub cash: Option<f64>,
}

/// `GET`/`POST /api/plan`, MCP `plan_player_state`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct PlannerParams {
    pub goal: String,
    #[serde(default)]
    pub state: Option<PlayerState>,
    /// Only candidates with this access verdict.
    #[serde(default)]
    pub access: Option<String>,
    /// Exact entity id or name.
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub offset: Option<f64>,
    #[serde(default)]
    pub limit: Option<f64>,
}

fn check_ids(name: &str, ids: &Option<Vec<String>>) -> Result<(), String> {
    let Some(ids) = ids else { return Ok(()) };
    if ids.len() > 32000 {
        return Err(format!("{name}: expected at most 32000 items"));
    }
    if ids
        .iter()
        .any(|id| id.is_empty() || id.chars().count() > 256)
    {
        return Err(format!("{name}: every id must be 1 to 256 characters"));
    }
    Ok(())
}

impl PlannerParams {
    pub fn validate(&self) -> Result<(), String> {
        if !GOALS.contains(&self.goal.as_str()) {
            return Err(format!(
                "goal: expected one of {}, got {:?}",
                GOALS.join(", "),
                self.goal
            ));
        }
        if let Some(access) = self
            .access
            .as_ref()
            .filter(|a| !ACCESS.contains(&a.as_str()))
        {
            return Err(format!(
                "access: expected one of {}, got {access:?}",
                ACCESS.join(", ")
            ));
        }
        if self
            .target
            .as_ref()
            .is_some_and(|t| t.is_empty() || t.chars().count() > 256)
        {
            return Err("target: expected 1 to 256 characters".into());
        }
        check_range("offset", self.offset, 0.0, crate::queries::MAX_OFFSET, true)?;
        check_range("limit", self.limit, 1.0, 20.0, true)?;
        let Some(state) = &self.state else {
            return Ok(());
        };
        check_range("chapter", state.chapter, 1.0, 5.0, true)?;
        check_range("cash", state.cash, 0.0, f64::MAX, false)?;
        check_ids("completedMissions", &state.completed_missions)?;
        check_ids("equipment", &state.equipment)?;
        check_ids("ownedVehicles", &state.owned_vehicles)?;
        check_ids("ownedProperties", &state.owned_properties)?;
        check_ids("collected", &state.collected)
    }
}

/// A requirement and whether the supplied state meets it.
#[derive(Clone, Debug, PartialEq)]
pub struct Gate {
    /// Record cited for this requirement.
    pub id: String,
    pub required_id: Option<String>,
    pub required_url: Option<String>,
    pub requirement: String,
    pub status: String,
    pub verification: String,
    pub source: Option<String>,
    pub url: String,
    /// The JSON key order the TypeScript engine wrote for this kind of gate.
    pub shape: GateShape,
}

/// Where a gate came from, which fixes its JSON key order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateShape {
    /// A fact of the entity itself.
    Fact,
    /// A prerequisite edge.
    Edge,
    /// A route requirement cited on the spawn place.
    Route,
    /// Owned or completed, per the player.
    Listed,
}

impl Serialize for Gate {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let id = ("id", Some(&self.id));
        let url = ("url", Some(&self.url));
        let requirement = ("requirement", Some(&self.requirement));
        let status = ("status", Some(&self.status));
        let verification = ("verification", Some(&self.verification));
        let source = ("source", self.source.as_ref());
        let fields = match self.shape {
            GateShape::Fact => vec![id, requirement, status, verification, url, source],
            GateShape::Edge => vec![
                id,
                url,
                ("requiredId", self.required_id.as_ref()),
                ("requiredUrl", self.required_url.as_ref()),
                verification,
                source,
                requirement,
                status,
            ],
            GateShape::Route => vec![requirement, status, id, url, verification, source],
            GateShape::Listed => vec![id, requirement, status, verification, source, url],
        };
        let mut map = s.serialize_map(None)?;
        for (key, value) in fields {
            if let Some(value) = value {
                map.serialize_entry(key, value)?;
            }
        }
        map.end()
    }
}

/// Related mission or character evidence; not a prerequisite or a guarantee.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ContextLink {
    pub relation: String,
    pub id: String,
    pub name: String,
    pub url: String,
    pub verification: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidatePlace {
    pub id: String,
    pub name: String,
    pub url: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "crate::queries::opt_num"
    )]
    pub straight_line_metres: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub url: String,
    pub gates: Vec<Gate>,
    pub availability: String,
    pub scope: String,
    pub context: Vec<ContextLink>,
    pub facts: Vec<Fact>,
    pub places: Vec<CandidatePlace>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Section {
    pub kind: String,
    pub note: String,
    pub total: u64,
    pub candidates: Vec<Candidate>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Stage {
    pub id: String,
    pub url: String,
    pub access: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Gross {
    #[serde(serialize_with = "crate::queries::num")]
    pub minimum: f64,
    #[serde(serialize_with = "crate::queries::num")]
    pub maximum: f64,
    pub unit: &'static str,
    pub status: &'static str,
}

/// Scenario arithmetic, not a payout forecast.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Campaign {
    pub stages: Vec<Stage>,
    pub gross: Option<Gross>,
    pub net: Option<()>,
    pub money_per_hour: Option<()>,
    pub assumptions: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CollectibleProgress {
    pub mapped: u64,
    pub found: Option<u64>,
    pub remaining: Option<u64>,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannerResult {
    pub goal: String,
    pub sections: Vec<Section>,
    pub unknowns: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub campaign: Option<Campaign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collectible_progress: Option<CollectibleProgress>,
}

const GROSS_KEYS: [&str; 6] = [
    "payoutMin",
    "payoutMax",
    "availableFromChapter",
    "prerequisites",
    "requiredEquipment",
    "lootEquipment",
];
const GROSS_NOTE: &str = "Gross in-game takes, highest reported maximum first. With a chapter, only records with a sourced chapter at or below it and no known unmet gates are shortlisted. Unknown progress is conditional. Equipment used for loot is not necessarily an entry prerequisite.";
const CAR_KEYS: [&str; 10] = [
    "topSpeed",
    "speedRating",
    "accelerationRating",
    "mapGroups",
    "storyDependent",
    "price",
    "listedStoryPrice",
    "theftSecurity",
    "tracker",
    "availableFromChapter",
];

fn unknowns(goal: &str) -> Vec<String> {
    let list: &[&str] = match goal {
        "fastest-car" => &[
            "Speed ratings are not measured top speeds. Missing speeds prevent a definitive fastest-car ranking.",
        ],
        "money-per-hour" => &[
            "No sourced activity cycle times, costs or repeatability establish net money per hour.",
        ],
        "chapter-plan" => &[
            "Cargo capacity is GTABase's published trunk storage value where known (unit not stated) and is unknown for some trucks, so the truck ranking is not definitive. Speed ratings are 0-10 in-game ratings, not measured top speeds.",
            "Gross takes and story rewards do not establish net profit or income per hour.",
            "Vehicle bays measure storage slots, not cargo volume or guaranteed free space.",
        ],
        "collectibles" => &[
            "Mapped places may cover only part of a set; a location is not proof of chapter access.",
        ],
        _ => &[
            "Missing access evidence is unknown. Published mission order is not a prerequisite chain.",
        ],
    };
    list.iter().map(|s| (*s).to_owned()).collect()
}

/// Highest value first (unknown last), then id.
fn descending(key: &str) -> impl Fn(&Entity, &Entity) -> Ordering + '_ {
    move |a, b| {
        let diff = numeric(b, key).unwrap_or(f64::NEG_INFINITY)
            - numeric(a, key).unwrap_or(f64::NEG_INFINITY);
        js_order(diff).then_with(|| locale_compare(&a.id, &b.id))
    }
}

/// A JavaScript comparator result as an ordering; NaN counts as equal.
fn js_order(diff: f64) -> Ordering {
    diff.partial_cmp(&0.0).unwrap_or(Ordering::Equal)
}

/// Everything the section builders share.
struct Planning<'a> {
    params: &'a PlannerParams,
    state: State<'a>,
    linked: &'a gates::Linked<'a>,
    distances: HashMap<String, f64>,
    found: HashSet<String>,
    locations: HashMap<String, Vec<CandidatePlace>>,
    sections: Vec<Section>,
}

impl Planning<'_> {
    fn places(&self, e: &Entity) -> Vec<CandidatePlace> {
        self.locations
            .get(&e.id)
            .cloned()
            .unwrap_or_else(|| mapped_places(e, &self.found, &self.distances))
    }

    fn add(
        &mut self,
        kind: &str,
        note: &str,
        rows: &[&Entity],
        keys: &[&str],
        total: Option<usize>,
    ) {
        let limit = self.params.limit.map_or(3, |l| l as usize);
        let candidates = rows
            .iter()
            .take(limit)
            .map(|e| self.candidate(e, keys))
            .collect();
        let total = total.unwrap_or(rows.len()) as u64;
        self.sections.push(Section {
            kind: kind.into(),
            note: note.into(),
            total,
            candidates,
        });
    }

    fn candidate(&self, e: &Entity, keys: &[&str]) -> Candidate {
        let gates = access_gates(e, &self.state, self.linked);
        let scope = if self.state.listed(e) {
            "Player-reported ownership or completion"
        } else if single_mission_unlock(e) {
            "Documented chapter and mission unlock only; equipment and rewards are separate."
        } else {
            match e.id.as_str() {
                "vehicle:thrax" => {
                    "Andrew Node garage acquisition only; other spawns are unverified."
                }
                "vehicle:zorrusso" => "Randy job spawn only; other spawns are unverified.",
                _ => "Entity",
            }
        };
        Candidate {
            id: e.id.clone(),
            name: e.name.clone(),
            url: e.url.clone(),
            availability: verdict(e, &self.state, &gates).into(),
            scope: scope.into(),
            gates,
            context: e
                .relations
                .iter()
                .filter(|r| r.rel == "named-in-mission" || r.rel == "offered-by")
                .map(|r| ContextLink {
                    relation: r.rel.clone(),
                    id: r.target.clone(),
                    name: r.target_name.clone(),
                    url: r.target_url.clone(),
                    verification: r.status.clone(),
                    source: r.source.clone().filter(|s| !s.is_empty()),
                })
                .collect(),
            facts: e
                .facts
                .iter()
                .filter(|f| keys.contains(&f.key.as_str()))
                .cloned()
                .collect(),
            places: self.places(e),
        }
    }

    /// Owned, or (with a chapter) sourced as available by it with no unmet gate.
    fn usable_by_chapter(&self, e: &Entity) -> bool {
        if self.state.listed(e) {
            return true;
        }
        let Some(chapter) = self.state.raw.chapter else {
            return true;
        };
        let f = chapter_fact(e);
        let Some(FactValue::Num(value)) = f.map(|f| &f.value) else {
            return false;
        };
        if !credible(f) || *value > chapter {
            return false;
        }
        !access_gates(e, &self.state, self.linked)
            .iter()
            .any(|g| g.status == "unmet")
    }
}

impl Planning<'_> {
    /// A source puts it in a later chapter than the player's. Owned records never are; a record
    /// whose chapter no source gives stays in, conditional (its verdict says so), and one with an
    /// unmet gate stays in as blocked.
    fn ruled_out_by_chapter(&self, e: &Entity) -> bool {
        if self.state.listed(e) {
            return false;
        }
        let Some(chapter) = self.state.raw.chapter else {
            return false;
        };
        recorded(chapter_fact(e))
            .and_then(FactValue::as_num)
            .is_some_and(|from| from > chapter)
    }
}

/// Spawn and location relations not yet found, nearest first, at most three.
fn mapped_places(
    e: &Entity,
    found: &HashSet<String>,
    distances: &HashMap<String, f64>,
) -> Vec<CandidatePlace> {
    let mut locations: Vec<&Relation> = e
        .relations
        .iter()
        .filter(|r| (r.rel == "spawns-at" || r.rel == "located-at") && !found.contains(&r.target))
        .collect();
    if !distances.is_empty() {
        let d = |r: &Relation| distances.get(&r.target).copied().unwrap_or(f64::INFINITY);
        locations.sort_by(|a, b| js_order(d(a) - d(b)));
    }
    if e.id == "vehicle:thrax" {
        let flusher = |r: &Relation| r.note.as_deref().is_some_and(|n| n.contains("No Flusher"));
        locations.sort_by_key(|r| !flusher(r));
    }
    locations
        .into_iter()
        .take(3)
        .map(|r| CandidatePlace {
            id: r.target.clone(),
            name: r.target_name.clone(),
            url: r.target_url.clone(),
            status: r.status.clone(),
            source: r.source.clone().filter(|s| !s.is_empty()),
            straight_line_metres: distances.get(&r.target).copied(),
        })
        .collect()
}

fn collectible_progress(
    sets: &[&Entity],
    found: &HashSet<String>,
    supplied: bool,
) -> CollectibleProgress {
    let mapped: HashSet<&str> = sets
        .iter()
        .flat_map(|e| e.relations.iter())
        .filter(|r| r.rel == "located-at" && r.target.starts_with("place:"))
        .map(|r| r.target.as_str())
        .collect();
    let matched = mapped.iter().filter(|id| found.contains(**id)).count() as u64;
    let size = mapped.len() as u64;
    CollectibleProgress {
        mapped: size,
        found: supplied.then_some(matched),
        remaining: supplied.then_some(size - matched),
        note: "Counts distinct Atlas place IDs in the selected sets. Clearing every mapped place does not establish 100% in-game completion.".into(),
    }
}

/// Entity types each goal considers.
fn scope(goal: &str) -> &'static [&'static str] {
    match goal {
        "fastest-car" => &["vehicle"],
        "collectibles" => &["collectible"],
        "money-per-hour" => &["robbery"],
        "chapter-plan" => &["vehicle", "property", "robbery", "mission"],
        _ => &[],
    }
}

impl Atlas {
    pub fn plan(&self, params: &PlannerParams) -> PlannerResult {
        let default_state = PlayerState::default();
        let raw_state = params.state.as_ref().unwrap_or(&default_state);
        let target = params
            .target
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty());
        let selected = self.planner_entities(scope(&params.goal), target);
        let page_in_query = params.goal == "availability" && params.access.is_none();
        let offset = params.offset.map_or(0, |o| o as usize);
        let limit = params.limit.map_or(3, |l| l as usize);
        let selected: Vec<Entity> = if page_in_query {
            selected
                .into_iter()
                .skip(offset)
                .take(limit)
                .cloned()
                .collect()
        } else {
            selected.into_iter().cloned().collect()
        };
        let (entities, distances) = if params.goal == "collectibles" {
            self.collectible_locations(selected, raw_state.position.map(|p| p.xy()))
        } else {
            (selected, HashMap::new())
        };
        let any_prerequisite = entities
            .iter()
            .any(|e| e.relations.iter().any(|r| gates::is_prerequisite(&r.rel)));
        let by_id: HashMap<&str, &Entity> = entities.iter().map(|e| (e.id.as_str(), e)).collect();
        let linked = |id: &str| -> Option<&Entity> {
            let global = any_prerequisite
                .then(|| {
                    self.knowledge
                        .by_id
                        .get(id)
                        .map(|&i| &self.data.entities[i as usize])
                })
                .flatten();
            global.or_else(|| by_id.get(id).copied())
        };
        let state = State::new(raw_state);
        let matching: Vec<&Entity> = match &params.access {
            Some(access) => entities
                .iter()
                .filter(|e| verdict(e, &state, &access_gates(e, &state, &linked)) == access)
                .collect(),
            None => entities.iter().collect(),
        };
        let availability_total = if page_in_query {
            self.availability_count(target)
        } else {
            matching.len()
        };
        let page: Vec<&Entity> = if params.goal == "availability" && !page_in_query {
            matching.into_iter().skip(offset).collect()
        } else {
            matching
        };
        let mut planning = Planning {
            params,
            state,
            linked: &linked,
            distances,
            found: found_places(raw_state),
            locations: HashMap::new(),
            sections: Vec::new(),
        };
        let progress = planning.build_sections(&page, availability_total);
        let mut result = PlannerResult {
            goal: params.goal.clone(),
            campaign: None,
            collectible_progress: progress,
            sections: planning.sections,
            unknowns: unknowns(&params.goal),
        };
        if params.goal == "chapter-plan" {
            result.campaign = Some(campaign(&result));
        }
        result
    }

    /// Entities of these types matching the target, by chapter (unknown last), then id.
    fn planner_entities(&self, types: &[&str], target: Option<&str>) -> Vec<&Entity> {
        let mut list: Vec<&Entity> = self
            .data
            .entities
            .iter()
            .filter(|e| types.is_empty() || types.contains(&e.kind.as_str()))
            .filter(|e| target.is_none_or(|t| matches_target(e, t)))
            .collect();
        list.sort_by(|a, b| {
            let (ca, cb) = (a.chapter.map(|c| c.0), b.chapter.map(|c| c.0));
            ca.is_none()
                .cmp(&cb.is_none())
                .then(ca.unwrap_or(0.0).total_cmp(&cb.unwrap_or(0.0)))
                .then(a.id.cmp(&b.id))
        });
        list
    }

    fn availability_count(&self, target: Option<&str>) -> usize {
        self.data
            .entities
            .iter()
            .filter(|e| target.is_none_or(|t| matches_target(e, t)))
            .count()
    }

    /// Every mapped place of each collectible set (not just the sampled relations).
    fn collectible_locations(
        &self,
        sets: Vec<Entity>,
        position: Option<crate::model::Point>,
    ) -> (Vec<Entity>, HashMap<String, f64>) {
        let mut distances = HashMap::new();
        let entities = sets
            .into_iter()
            .map(|mut set| {
                let category = set
                    .id
                    .strip_prefix("collectible:")
                    .unwrap_or(&set.id)
                    .to_owned();
                set.relations = self.located_at(&category, position, &mut distances);
                set
            })
            .collect();
        (entities, distances)
    }

    fn located_at(
        &self,
        category: &str,
        position: Option<crate::model::Point>,
        distances: &mut HashMap<String, f64>,
    ) -> Vec<Relation> {
        let Some(&c) = self.lookup.category_by_id.get(category) else {
            return Vec::new();
        };
        let mut places: Vec<u32> = self.places.by_category[c].clone();
        places.sort_by(|&a, &b| self.place_at(a).id.cmp(&self.place_at(b).id));
        places
            .into_iter()
            .map(|i| {
                let p = self.place_at(i);
                let target = format!("place:{}", p.id);
                if let Some(from) = position {
                    distances.insert(target.clone(), distance(p.position.xy(), from));
                }
                let source = p.sources.first().cloned();
                let status = match (&source, p.confidence.as_str()) {
                    (None, _) => "unknown",
                    (Some(_), "game-files") => "confirmed",
                    (Some(_), "community") => "community-reported",
                    _ => "estimated",
                };
                Relation {
                    rel: "located-at".into(),
                    target,
                    target_name: p.name.clone(),
                    target_url: place_url(&p.id),
                    status: status.into(),
                    source,
                    note: None,
                }
            })
            .collect()
    }
}

/// `id = target OR lower(name) = lower(target)`.
fn matches_target(e: &Entity, target: &str) -> bool {
    e.id == target || e.name.to_ascii_lowercase() == target.to_lowercase()
}

fn found_places(state: &PlayerState) -> HashSet<String> {
    state
        .collected
        .iter()
        .flatten()
        .map(|id| format!("place:{}", id.strip_prefix("place:").unwrap_or(id)))
        .collect()
}

impl Planning<'_> {
    /// Adds the goal's sections; returns collectible progress for that goal.
    fn build_sections(
        &mut self,
        es: &[&Entity],
        availability_total: usize,
    ) -> Option<CollectibleProgress> {
        let of_type = |kind: &str| -> Vec<&Entity> {
            es.iter().copied().filter(|e| e.kind == kind).collect()
        };
        let goal = self.params.goal.as_str();
        if goal == "chapter-plan" {
            self.chapter_sections(
                &of_type("vehicle"),
                &of_type("property"),
                &of_type("mission"),
            );
        }
        if goal == "chapter-plan" || goal == "money-per-hour" {
            let mut takes: Vec<&Entity> = of_type("robbery")
                .into_iter()
                .filter(|e| {
                    numeric(e, "payoutMin").is_some()
                        && numeric(e, "payoutMax").is_some()
                        && self.usable_by_chapter(e)
                })
                .collect();
            takes.sort_by(|a, b| descending("payoutMax")(a, b));
            self.add("gross-takes", GROSS_NOTE, &takes, &GROSS_KEYS, None);
        }
        if goal == "fastest-car" {
            self.fastest_cars(&of_type("vehicle"));
        }
        if goal == "collectibles" {
            return Some(self.collectible_section(&of_type("collectible")));
        }
        if goal == "availability" {
            let note = format!(
                "Page offset {}. Check each documented gate against supplied state.",
                self.params.offset.map_or(0, |o| o as u64)
            );
            self.add(
                "availability",
                &note,
                es,
                &[
                    "availableFromChapter",
                    "chapter",
                    "prerequisites",
                    "unlockRequirement",
                ],
                Some(availability_total),
            );
        }
        None
    }

    fn chapter_sections(
        &mut self,
        vehicles: &[&Entity],
        properties: &[&Entity],
        missions: &[&Entity],
    ) {
        let mut hypercars: Vec<&Entity> = vehicles
            .iter()
            .copied()
            .filter(|e| in_group(e, "Hyper") && !self.ruled_out_by_chapter(e))
            .collect();
        let sourced = |e: &Entity| recorded(chapter_fact(e)).is_some_and(FactValue::truthy);
        hypercars.sort_by(|a, b| {
            sourced(b)
                .cmp(&sourced(a))
                .then_with(|| descending("speedRating")(a, b))
        });
        self.add("hypercar", "Documented chapter gates first, then the highest 0-10 speed rating. Hyper is a map group; ratings are not measured speeds.", &hypercars, &CAR_KEYS, None);
        let mut trucks: Vec<&Entity> = vehicles
            .iter()
            .copied()
            .filter(|e| in_group(e, "Truck") && !self.ruled_out_by_chapter(e))
            .collect();
        trucks.sort_by(|a, b| {
            let cargo = |e: &Entity| numeric(e, "cargoCapacity").unwrap_or(f64::NEG_INFINITY);
            js_order(cargo(b) - cargo(a)).then_with(|| descending("seats")(a, b))
        });
        self.add("truck", "Mapped Truck group, highest published cargo capacity first; unknown capacity sorts last. Ties use passenger seats, which are not cargo.", &trucks, &["mapGroups", "cargoCapacity", "seats", "price", "listedStoryPrice", "tracker"], None);
        let mut storage: Vec<&Entity> = properties
            .iter()
            .copied()
            .filter(|e| numeric(e, "vehicleCapacity").is_some() && self.usable_by_chapter(e))
            .collect();
        storage.sort_by(|a, b| descending("vehicleCapacity")(a, b));
        self.add("storage", "Known vehicle bay counts, limited to owned or chapter-compatible properties when a chapter is supplied.", &storage, &["vehicleCapacity", "price", "unlockRequirement", "availableFromChapter"], None);
        let chapter = self.state.raw.chapter;
        let mut in_chapter: Vec<&Entity> = missions
            .iter()
            .copied()
            .filter(|e| chapter.is_some() && e.chapter.map(|c| c.0) == chapter)
            .collect();
        in_chapter.sort_by(|a, b| descending("cashReward")(a, b));
        self.add("missions", "Missions in this chapter, highest documented cash reward first. Rewards are conditional; story order does not prove access.", &in_chapter, &["chapter", "prerequisites", "rewards", "cashReward", "requiredEquipment", "crew"], None);
    }

    fn fastest_cars(&mut self, vehicles: &[&Entity]) {
        let cars: Vec<&Entity> = vehicles
            .iter()
            .copied()
            .filter(|e| matches!(recorded(e.fact("type")), Some(FactValue::Str(t)) if t == "car"))
            .collect();
        let key = if cars.iter().any(|e| numeric(e, "topSpeed").is_some()) {
            "topSpeed"
        } else {
            "speedRating"
        };
        let mut ranked: Vec<&Entity> = cars
            .into_iter()
            .filter(|e| numeric(e, key).is_some())
            .collect();
        ranked.sort_by(|a, b| descending(key)(a, b));
        let note = if key == "speedRating" {
            "Top speeds are unknown. Showing sourced speed ratings as a proxy."
        } else {
            "Highest sourced top speeds first."
        };
        self.add("cars", note, &ranked, &CAR_KEYS, None);
    }

    fn collectible_section(&mut self, collectibles: &[&Entity]) -> CollectibleProgress {
        let progress = collectible_progress(
            collectibles,
            &self.found,
            self.state.raw.collected.is_some(),
        );
        let mut sets: Vec<&Entity> = Vec::new();
        for e in collectibles {
            let remaining = mapped_places(e, &self.found, &self.distances);
            let keep = !remaining.is_empty();
            self.locations.insert(e.id.clone(), remaining);
            if keep {
                sets.push(e);
            }
        }
        if self.state.raw.position.is_some() {
            let nearest = |e: &Entity| {
                self.places(e)
                    .first()
                    .and_then(|p| p.straight_line_metres)
                    .unwrap_or(f64::INFINITY)
            };
            sets.sort_by(|a, b| js_order(nearest(a) - nearest(b)));
        }
        self.add("collectibles", "Remaining mapped places. With a position, nearest first by straight-line metres, not road distance.", &sets, &["total", "mapped", "access", "reward"], None);
        progress
    }
}

/// A fact as dollars, when sourced, known, in `$` and not negative.
fn dollars(candidate: &Candidate, key: &str) -> Option<f64> {
    let f = candidate.facts.iter().find(|f| f.key == key)?;
    if f.source.as_deref().is_none_or(str::is_empty)
        || f.status == "unknown"
        || f.unit.as_deref() != Some("$")
    {
        return None;
    }
    f.value.as_num().filter(|v| *v >= 0.0)
}

/// One visit to each distinct activity, without treating unknown access as
/// permission, gross as net, or travel time as cycle time.
fn campaign(plan: &PlannerResult) -> Campaign {
    let candidates = plan
        .sections
        .iter()
        .find(|s| s.kind == "gross-takes")
        .map_or(&[][..], |s| s.candidates.as_slice());
    let mut stages = Vec::new();
    let (mut minimum, mut maximum) = (0.0, 0.0);
    for candidate in candidates {
        if candidate.availability != "unknown" && candidate.availability != "available" {
            continue;
        }
        let (Some(low), Some(high)) = (
            dollars(candidate, "payoutMin"),
            dollars(candidate, "payoutMax"),
        ) else {
            continue;
        };
        if low > high {
            continue;
        }
        stages.push(Stage {
            id: candidate.id.clone(),
            url: candidate.url.clone(),
            access: candidate.availability.clone(),
        });
        minimum += low;
        maximum += high;
    }
    Campaign {
        gross: (!stages.is_empty()).then_some(Gross { minimum, maximum, unit: "$", status: "estimated" }),
        stages,
        net: None,
        money_per_hour: None,
        assumptions: "One visit per listed GTA activity, in descending reported maximum take. Gross is the sum of the cited payoutMin and payoutMax facts, conditional on every stage being accessible and yielding its reported take. Costs, completion times and net profit are not established. This does not require or assume advancing the story.".into(),
    }
}
