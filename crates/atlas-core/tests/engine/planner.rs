//! Ported from test/planner.test.ts.

use crate::planner_atlas as atlas;
use atlas_core::model::Position;
use atlas_core::planner::{Candidate, PlannerParams, PlannerResult, PlayerState, Section};
use atlas_core::wire::{FactValue, Num};

fn plan(goal: &str, state: PlayerState) -> PlannerResult {
    atlas().plan(&PlannerParams {
        goal: goal.into(),
        state: Some(state),
        ..Default::default()
    })
}

fn target(goal: &str, target: &str, state: PlayerState) -> PlannerResult {
    atlas().plan(&PlannerParams {
        goal: goal.into(),
        target: Some(target.into()),
        state: Some(state),
        ..Default::default()
    })
}

fn chapter(n: f64) -> PlayerState {
    PlayerState {
        chapter: Some(n),
        ..Default::default()
    }
}

fn strings(list: &[&str]) -> Option<Vec<String>> {
    Some(list.iter().map(|s| (*s).to_owned()).collect())
}

fn section<'a>(result: &'a PlannerResult, kind: &str) -> &'a Section {
    result
        .sections
        .iter()
        .find(|s| s.kind == kind)
        .unwrap_or_else(|| panic!("section {kind}"))
}

fn first(result: &PlannerResult) -> &Candidate {
    &result.sections[0].candidates[0]
}

fn fact<'a>(c: &'a Candidate, key: &str) -> &'a atlas_core::model::Fact {
    c.facts
        .iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("fact {key}"))
}

fn tags() -> Vec<String> {
    let e = atlas()
        .data()
        .entities
        .iter()
        .find(|e| e.id == "collectible:waink-no-flusher-tags")
        .expect("tags");
    e.relations
        .iter()
        .filter(|r| r.rel == "located-at")
        .map(|r| r.target.clone())
        .collect()
}

#[test]
fn thrax_evaluates_both_gates_on_the_documented_garage_path() {
    let thrax = |n: f64, done: Option<&[&str]>| {
        let state = PlayerState {
            chapter: Some(n),
            completed_missions: done.and_then(strings),
            ..Default::default()
        };
        first(&target("availability", "vehicle:thrax", state)).clone()
    };
    assert_eq!(
        thrax(2.0, Some(&["No Flusher investigation"])).availability,
        "blocked"
    );
    assert_eq!(thrax(3.0, None).availability, "unknown");
    assert_eq!(
        thrax(3.0, Some(&["collectible:waink-no-flusher-tags"])).availability,
        "blocked"
    );
    let done = thrax(3.0, Some(&["No Flusher investigation"]));
    assert_eq!(done.availability, "available");
    assert!(done.scope.contains("garage"));
    assert!(
        done.gates
            .iter()
            .all(|g| g.status == "met" && g.source.as_deref() == Some("gtavimap"))
    );
}

#[test]
fn chapter_plan_distinguishes_slots_passengers_cargo_payouts_and_rewards() {
    let result = plan("chapter-plan", chapter(3.0));
    let top = |kind: &str| section(&result, kind).candidates[0].clone();
    assert_eq!(top("hypercar").id, "vehicle:thrax");
    let truck = top("truck");
    assert_eq!(truck.id, "vehicle:guardiantx2");
    let cargo = fact(&truck, "cargoCapacity");
    assert_eq!(
        (
            cargo.value.as_num(),
            cargo.status.as_str(),
            cargo.source.as_deref()
        ),
        (Some(6.0), "community-reported", Some("gtabase-vi"))
    );
    assert!(
        cargo
            .note
            .as_deref()
            .unwrap_or("")
            .contains("https://www.gtabase.com/gta-6/vehicles/guardian")
    );
    let speed = fact(&top("hypercar"), "speedRating").clone();
    assert_eq!(
        (speed.value.as_num(), speed.unit.as_deref()),
        (Some(8.7), Some("/10"))
    );
    assert_eq!(
        fact(&top("storage"), "vehicleCapacity").value.as_num(),
        Some(1.0)
    );
    let reward = fact(&top("missions"), "cashReward").clone();
    assert_eq!(
        (reward.value.as_num(), reward.source.as_deref()),
        (Some(120000.0), Some("powerpyx-vi"))
    );
    let gross = top("gross-takes");
    assert_eq!(gross.availability, "unknown");
    let from = fact(&gross, "availableFromChapter");
    assert_eq!(
        (from.value.as_num(), from.source.as_deref()),
        (Some(3.0), Some("powerpyx-vi"))
    );
    assert!(
        gross
            .gates
            .iter()
            .any(|g| g.required_id.as_deref() == Some("mission:credit-check"))
    );
    assert!(gross.places[0].url.contains("/places/"));
    assert!(!gross.facts.iter().any(|f| f.key == "code"));
}

#[test]
fn fastest_and_hourly_ranking_explain_the_missing_measurements() {
    let cars = plan("fastest-car", PlayerState::default())
        .sections
        .remove(0);
    assert!(cars.note.contains("proxy"));
    assert!(
        cars.candidates
            .iter()
            .all(|c| fact(c, "topSpeed").value.is_null())
    );
    let money = plan("money-per-hour", PlayerState::default())
        .sections
        .remove(0);
    assert!(money.note.to_lowercase().contains("gross"));
    assert!(money.candidates.iter().all(|c| c.availability == "unknown"));
}

#[test]
fn a_chapter_three_bank_unlock_follows_credit_check_without_inferring_a_vault_unlock() {
    let state = || PlayerState {
        chapter: Some(3.0),
        completed_missions: strings(&["mission:credit-check"]),
        ..Default::default()
    };
    let result = plan("chapter-plan", state());
    let stages = &section(&result, "gross-takes").candidates;
    assert_eq!(stages[0].availability, "available");
    assert_eq!(
        fact(&stages[0], "lootEquipment").source.as_deref(),
        Some("powerpyx-vi")
    );
    let vault = target("availability", "robbery:native_big_bank_4e0ef11d", state());
    assert_eq!(first(&vault).availability, "blocked");
}

#[test]
fn collectibles_use_straight_line_distance_and_skip_both_collected_id_forms() {
    let origin = || PlayerState {
        position: Some(Position {
            x: Num(0.0),
            y: Num(0.0),
            z: None,
        }),
        ..Default::default()
    };
    let sets = plan("collectibles", origin()).sections.remove(0).candidates;
    let distances: Vec<f64> = sets
        .iter()
        .map(|s| s.places[0].straight_line_metres.expect("distance"))
        .collect();
    assert!(distances.windows(2).all(|w| w[0] <= w[1]));
    let set = &sets[0];
    let collected: Vec<String> = set
        .places
        .iter()
        .take(2)
        .enumerate()
        .map(|(i, p)| {
            if i > 0 {
                p.id.clone()
            } else {
                p.id[6..].to_owned()
            }
        })
        .collect();
    let next = target(
        "collectibles",
        &set.id,
        PlayerState {
            collected: Some(collected.clone()),
            ..origin()
        },
    );
    let places = next.sections[0]
        .candidates
        .iter()
        .flat_map(|s| s.places.iter());
    assert!(
        !places
            .clone()
            .any(|p| collected.contains(&p.id) || collected.contains(&p.id[6..].to_owned()))
    );
}

#[test]
fn mapped_completion_counts_distinct_overlapping_ids_including_full_and_empty_sets() {
    let tags = tags();
    let distinct: std::collections::HashSet<&String> = tags.iter().collect();
    let baseline = target(
        "collectibles",
        "collectible:waink-no-flusher-tags",
        PlayerState::default(),
    )
    .collectible_progress
    .expect("progress");
    assert_eq!(baseline.mapped as usize, distinct.len());
    assert_eq!((baseline.found, baseline.remaining), (None, None));
    let mut collected = tags.clone();
    collected.push(tags[0][6..].to_owned());
    collected.push("unknown".into());
    let done = target(
        "collectibles",
        "collectible:waink-no-flusher-tags",
        PlayerState {
            collected: Some(collected),
            ..Default::default()
        },
    );
    assert!(done.sections[0].candidates.is_empty());
    let progress = done.collectible_progress.expect("progress");
    assert_eq!(
        (progress.remaining, progress.found),
        (Some(0), Some(baseline.mapped))
    );
    let none = target(
        "collectibles",
        "nonesuch",
        PlayerState {
            collected: Some(Vec::new()),
            ..Default::default()
        },
    )
    .collectible_progress
    .expect("progress");
    assert_eq!((none.mapped, none.remaining), (0, Some(0)));
}

#[test]
fn collectible_progress_and_next_stop_cover_locations_beyond_the_sampled_links() {
    let data = atlas().data();
    let id = "collectible:scoop-containers";
    let sampled: Vec<String> = data
        .entities
        .iter()
        .find(|e| e.id == id)
        .expect("set")
        .relations
        .iter()
        .map(|r| r.target.clone())
        .collect();
    let places: Vec<_> = data
        .places
        .iter()
        .filter(|p| p.category == "scoop-containers")
        .collect();
    let next = places
        .iter()
        .find(|p| !sampled.contains(&format!("place:{}", p.id)))
        .expect("an unsampled place");
    let result = target(
        "collectibles",
        id,
        PlayerState {
            collected: Some(sampled.clone()),
            position: Some(next.position),
            ..Default::default()
        },
    );
    let progress = result.collectible_progress.as_ref().expect("progress");
    assert_eq!(
        (
            progress.mapped as usize,
            progress.remaining.map(|r| r as usize)
        ),
        (places.len(), Some(places.len() - sampled.len()))
    );
    let stop = &first(&result).places[0];
    assert_eq!(
        (stop.id.clone(), stop.straight_line_metres),
        (format!("place:{}", next.id), Some(0.0))
    );
}

#[test]
fn associated_missions_and_equipment_are_not_guarantees_of_ownership() {
    let state = PlayerState {
        chapter: Some(3.0),
        equipment: strings(&["Key Cloner"]),
        completed_missions: strings(&["mission:steal-the-zorruso-for-randy"]),
        ..Default::default()
    };
    let unknown = first(&target("availability", "vehicle:zorrusso", state)).clone();
    assert_eq!(unknown.availability, "unknown");
    assert_eq!(
        unknown
            .context
            .iter()
            .find(|r| r.relation == "named-in-mission")
            .map(|r| r.verification.as_str()),
        Some("estimated")
    );
    assert_eq!(
        unknown
            .gates
            .iter()
            .find(|g| g.requirement.contains("Key Cloner"))
            .map(|g| g.status.as_str()),
        Some("met")
    );
    let owned = target(
        "availability",
        "vehicle:zorrusso",
        PlayerState {
            owned_vehicles: strings(&["vehicle:zorrusso"]),
            ..Default::default()
        },
    );
    assert_eq!(first(&owned).availability, "available");
    let long = PlannerParams {
        goal: "availability".into(),
        target: Some("x".repeat(257)),
        ..Default::default()
    };
    assert!(long.validate().is_err());
    let many = PlannerParams {
        goal: "availability".into(),
        state: Some(PlayerState {
            completed_missions: Some(vec!["mission:x".into(); 32001]),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert!(many.validate().is_err());
}

#[test]
fn availability_resolves_explicit_chains_stops_at_cycles_and_ignores_narrative_order() {
    let mission = |name: &str, done: Option<&[&str]>| {
        let state = PlayerState {
            completed_missions: done.and_then(strings),
            ..Default::default()
        };
        first(&target(
            "availability",
            &format!("mission:test-{name}"),
            state,
        ))
        .clone()
    };
    let cyclic = mission("a", None);
    assert_eq!(
        cyclic
            .gates
            .iter()
            .find(|g| g.required_id.as_deref() == Some("mission:test-c"))
            .map(|g| g.id.as_str()),
        Some("mission:test-b")
    );
    assert!(
        cyclic
            .gates
            .iter()
            .any(|g| g.requirement.contains("cyclic") && g.status == "unknown")
    );
    assert_eq!(cyclic.availability, "unknown");
    assert_eq!(
        mission("a", Some(&["mission:test-a"])).availability,
        "completed"
    );
    assert!(
        !mission("d", None)
            .gates
            .iter()
            .any(|g| g.requirement.contains("requires"))
    );
    let page = |offset: f64| {
        atlas()
            .plan(&PlannerParams {
                goal: "availability".into(),
                offset: Some(offset),
                limit: Some(1.0),
                ..Default::default()
            })
            .sections
            .remove(0)
    };
    let (one, two) = (page(0.0), page(1.0));
    assert!(one.total > 1000);
    assert_eq!(one.total, two.total);
    assert_ne!(one.candidates[0].id, two.candidates[0].id);
}

#[test]
fn an_access_filter_evaluates_inventory_before_paging_and_ranking() {
    let state = || PlayerState {
        chapter: Some(2.0),
        owned_vehicles: strings(&["vehicle:thrax", "vehicle:mule"]),
        ..Default::default()
    };
    let params = |goal: &str| PlannerParams {
        goal: goal.into(),
        state: Some(state()),
        access: Some("available".into()),
        ..Default::default()
    };
    let available = atlas().plan(&PlannerParams {
        offset: Some(1.0),
        limit: Some(1.0),
        ..params("availability")
    });
    assert_eq!(available.sections[0].total, 2);
    assert_eq!(available.sections[0].candidates.len(), 1);
    let from_chapter = atlas().plan(&params("chapter-plan"));
    let hypercars: Vec<&str> = section(&from_chapter, "hypercar")
        .candidates
        .iter()
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(hypercars, ["vehicle:thrax"]);
    assert!(section(&from_chapter, "gross-takes").candidates.is_empty());
    let blocked = atlas().plan(&PlannerParams {
        goal: "availability".into(),
        target: Some("vehicle:thrax".into()),
        state: Some(chapter(2.0)),
        access: Some("blocked".into()),
        ..Default::default()
    });
    assert!(first(&blocked).gates.iter().any(|g| g.status == "unmet"));
}

#[test]
fn unknown_values_are_null_not_zero() {
    assert!(FactValue::Null.is_null());
}

#[test]
fn a_chapter_plan_leaves_out_cars_sourced_for_a_later_chapter() {
    let ids = |n: f64, kind: &str| -> Vec<String> {
        let result = atlas().plan(&PlannerParams {
            goal: "chapter-plan".into(),
            state: Some(chapter(n)),
            limit: Some(50.0),
            ..Default::default()
        });
        section(&result, kind)
            .candidates
            .iter()
            .map(|c| c.id.clone())
            .collect()
    };
    // The Thrax is sourced as available from chapter 3.
    assert!(!ids(1.0, "hypercar").contains(&"vehicle:thrax".to_owned()));
    assert!(!ids(2.0, "hypercar").contains(&"vehicle:thrax".to_owned()));
    assert_eq!(ids(3.0, "hypercar")[0], "vehicle:thrax");
    // No source gives a truck's chapter: they stay, conditional, rather than vanish.
    let trucks = ids(1.0, "truck");
    assert!(!trucks.is_empty());
}
