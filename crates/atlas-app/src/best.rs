//! "Best car for your chapter": the fastest car the player can get by their chapter, from
//! sourced facts only. A car a source puts in a later chapter is left out; a car no source dates
//! stays in, after those that are dated, and unknown ratings rank last, never as zero. The answer
//! routes to the nearest mapped spawn of the pick.

use std::cmp::Ordering;

use atlas_core::Atlas;
use atlas_core::model::{Entity, Fact, Point};
use atlas_core::queries::entities::EntityPage;
use atlas_core::wire::FactValue;

use crate::format::places_of;
use crate::hunt::AfterMe;
use crate::model::{Panel, Ranking, State, dist};
use crate::route::Intent;

/// Rows the answer lists.
const SHOWN: usize = 12;
/// How many load in full, for their spawns on the map.
const LEADERS: usize = 5;

/// How sure the atlas is that the player can get a car by their chapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reach {
    /// A source dates it at or before the chapter.
    Dated,
    /// No source dates it, but its spawns are mapped: go and find one.
    Spawns,
    /// No source dates it and no spawn is mapped.
    Unknown,
}

/// What the answer weighs for one car, each from a sourced fact or `None`.
#[derive(Clone, Debug, PartialEq)]
pub struct Assessment {
    pub reach: Reach,
    pub chapter: Option<f64>,
    pub speed: Option<f64>,
    pub acceleration: Option<f64>,
    pub spawns: usize,
    /// "None", "Standard" or "Advanced", as sourced.
    pub tracker: Option<String>,
    pub price: Option<f64>,
}

/// A fact with a source and a known value; anything else is unknown.
fn sourced<'a>(e: &'a Entity, key: &str) -> Option<&'a Fact> {
    e.fact(key).filter(|f| {
        f.source.as_deref().is_some_and(|s| !s.is_empty())
            && f.status != "unknown"
            && !f.value.is_null()
    })
}

fn sourced_num(e: &Entity, key: &str) -> Option<f64> {
    sourced(e, key).and_then(|f| f.value.as_num())
}

fn sourced_text(e: &Entity, key: &str) -> Option<String> {
    match &sourced(e, key)?.value {
        FactValue::Str(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

fn is_car(e: &Entity) -> bool {
    e.kind == "vehicle" && sourced_text(e, "type").as_deref() == Some("car")
}

fn spawn_count(e: &Entity) -> usize {
    e.relations
        .iter()
        .filter(|r| r.rel == "spawns-at" && r.target.starts_with("place:"))
        .count()
}

/// Weighs a car for a chapter; `None` when a source puts it in a later chapter.
pub fn assess(e: &Entity, chapter: u8) -> Option<Assessment> {
    let dated = sourced_num(e, "availableFromChapter");
    if dated.is_some_and(|c| c > f64::from(chapter)) {
        return None;
    }
    let spawns = spawn_count(e);
    let reach = match (dated, spawns) {
        (Some(_), _) => Reach::Dated,
        (None, 0) => Reach::Unknown,
        (None, _) => Reach::Spawns,
    };
    Some(Assessment {
        reach,
        chapter: dated,
        speed: sourced_num(e, "speedRating"),
        acceleration: sourced_num(e, "accelerationRating"),
        spawns,
        tracker: sourced_text(e, "tracker"),
        price: sourced_num(e, "listedStoryPrice").or_else(|| sourced_num(e, "price")),
    })
}

/// Highest first, unknown last.
fn high_first(a: Option<f64>, b: Option<f64>) -> Ordering {
    match (a, b) {
        (Some(x), Some(y)) => y.total_cmp(&x),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// No tracker beats a standard one beats an advanced one; unknown last.
fn tracker_rank(t: Option<&str>) -> u8 {
    match t {
        Some("None") => 0,
        Some("Standard") => 1,
        Some("Advanced") => 2,
        _ => 3,
    }
}

/// Dated first, then mapped spawns; within each, speed, then acceleration, then the lighter
/// tracker, then name.
fn better(a: (&Entity, &Assessment), b: (&Entity, &Assessment)) -> Ordering {
    let (ea, x) = a;
    let (eb, y) = b;
    x.reach
        .cmp(&y.reach)
        .then_with(|| high_first(x.speed, y.speed))
        .then_with(|| high_first(x.acceleration, y.acceleration))
        .then_with(|| tracker_rank(x.tracker.as_deref()).cmp(&tracker_rank(y.tracker.as_deref())))
        .then_with(|| ea.name.cmp(&eb.name))
}

/// The cars the player can get by a chapter, best first, with how each was weighed.
pub fn rank(atlas: &Atlas, chapter: u8) -> Vec<(Entity, Assessment)> {
    let mut cars: Vec<(&Entity, Assessment)> = atlas
        .entities_of(Some("vehicle"))
        .into_iter()
        .filter(|e| is_car(e))
        .filter_map(|e| assess(e, chapter).map(|a| (e, a)))
        .collect();
    cars.sort_by(|a, b| better((a.0, &a.1), (b.0, &b.1)));
    let mut seen = std::collections::HashSet::new();
    cars.into_iter()
        .filter(|(e, _)| seen.insert(e.name.to_lowercase()))
        .map(|(e, a)| (e.clone(), a))
        .collect()
}

/// The answer as a ranking: its rows and the leaders in full (their spawns light the map).
pub fn ranking(atlas: &Atlas, chapter: u8) -> Ranking {
    let all = rank(atlas, chapter);
    let total = all.len() as u64;
    let items: Vec<Entity> = all.into_iter().take(SHOWN).map(|(e, _)| e).collect();
    let leaders = items
        .iter()
        .take(LEADERS)
        .filter_map(|e| atlas.entity(&e.id).ok())
        .collect();
    Ranking {
        intent: Intent::BestCar,
        page: EntityPage {
            total,
            offset: 0,
            limit: SHOWN as u64,
            next_offset: None,
            coverage: Vec::new(),
            items,
        },
        leaders,
    }
}

impl State {
    /// The pick's nearest mapped spawn from the player, as (place id, where).
    pub fn best_car_spawn(&self) -> Option<(String, Point)> {
        let Panel::Ranking(r) = &self.panel else {
            return None;
        };
        let me = self.me?;
        let pick = r.leaders.iter().find(|d| !places_of(d).is_empty())?;
        places_of(pick)
            .into_iter()
            .map(|p| (p.id, Point { x: p.x, y: p.y }))
            .min_by(|a, b| dist(a.1, me).total_cmp(&dist(b.1, me)))
    }

    /// Routes to the nearest spawn of the best car. Asks where the player is first.
    pub fn route_best_car(&mut self) {
        if self.me.is_none() {
            self.next_after_me = Some(AfterMe::BestCar);
            self.picking_me = true;
            self.toast("Tap the map where you are".to_owned());
            return;
        }
        if let Some((_, to)) = self.best_car_spawn() {
            self.route_to(to);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_core::wire::Num;

    fn fact(key: &str, value: FactValue, source: Option<&str>) -> Fact {
        Fact {
            key: key.into(),
            label: key.into(),
            value,
            unit: None,
            status: if source.is_some() {
                "community-reported".into()
            } else {
                "unknown".into()
            },
            source: source.map(str::to_owned),
            note: None,
            corroborated_by: None,
            alternatives: None,
        }
    }

    fn car(id: &str, speed: Option<f64>, chapter: Option<f64>, spawns: usize) -> Entity {
        let mut facts = vec![fact("type", FactValue::Str("car".into()), Some("s"))];
        facts.push(match speed {
            Some(s) => fact("speedRating", FactValue::Num(s), Some("s")),
            None => fact("speedRating", FactValue::Null, None),
        });
        if let Some(c) = chapter {
            facts.push(fact("availableFromChapter", FactValue::Num(c), Some("s")));
        }
        let relations = (0..spawns)
            .map(|i| atlas_core::model::Relation {
                rel: "spawns-at".into(),
                target: format!("place:{id}-{i}"),
                target_name: "Spawn".into(),
                target_url: String::new(),
                status: "confirmed".into(),
                source: Some("s".into()),
                note: None,
            })
            .collect();
        let json = serde_json::json!({
            "id": format!("vehicle:{id}"), "type": "vehicle", "name": id, "url": "",
            "summary": "", "facts": [], "relations": [], "verification": "confirmed",
            "sources": [], "gameVersion": "", "updatedAt": "",
        });
        let mut e: Entity = serde_json::from_value(json).expect("entity");
        e.facts = facts;
        e.relations = relations;
        let _ = Num(0.0);
        e
    }

    fn order(cars: &[Entity], chapter: u8) -> Vec<String> {
        let mut weighed: Vec<(&Entity, Assessment)> = cars
            .iter()
            .filter_map(|e| assess(e, chapter).map(|a| (e, a)))
            .collect();
        weighed.sort_by(|a, b| better((a.0, &a.1), (b.0, &b.1)));
        weighed.into_iter().map(|(e, _)| e.name.clone()).collect()
    }

    #[test]
    fn a_later_chapter_is_out_dated_cars_lead_and_unknown_speed_is_last() {
        let cars = [
            car("later", Some(9.5), Some(3.0), 2),
            car("dated", Some(6.0), Some(1.0), 0),
            car("fast", Some(8.0), None, 3),
            car("quick", Some(7.0), None, 1),
            car("unrated", None, None, 4),
            car("nowhere", Some(9.0), None, 0),
        ];
        assert_eq!(
            order(&cars, 1),
            ["dated", "fast", "quick", "unrated", "nowhere"],
            "chapter 1"
        );
        assert_eq!(order(&cars, 3)[0], "later", "by chapter 3 it is in, dated");
    }

    #[test]
    fn unsourced_facts_count_as_unknown() {
        let mut e = car("rumour", Some(9.9), None, 1);
        e.facts[1].source = None;
        let a = assess(&e, 1).unwrap();
        assert_eq!(a.speed, None);
    }

    #[test]
    fn the_real_answer_respects_the_chapter() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/data/atlas.bin");
        let Some(atlas) = std::fs::read(path)
            .ok()
            .and_then(|b| Atlas::from_bytes(&b).ok())
        else {
            return;
        };
        let one: Vec<String> = rank(&atlas, 1).into_iter().map(|(e, _)| e.id).collect();
        assert!(
            !one.contains(&"vehicle:thrax".to_owned()),
            "the Thrax is chapter 3"
        );
        let three = rank(&atlas, 3);
        assert_eq!(three[0].0.id, "vehicle:thrax");
        assert_eq!(three[0].1.reach, Reach::Dated);
    }
}
