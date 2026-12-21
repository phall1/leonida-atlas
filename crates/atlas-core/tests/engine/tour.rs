//! Ported from test/planner-tour.test.ts, on small synthetic road graphs.

use atlas_core::QueryError;
use atlas_core::model::{Place, Position, RoadGraphData};
use atlas_core::planner::tour::{TourParams, TourResult, TourStop, tour_with};
use atlas_core::roads::Roads;
use atlas_core::wire::Num;
use serde_json::json;

/// A U-shaped road with an isolated two-node island. The nearest stop by
/// straight line ("end") is the farthest along the road.
fn u_road() -> Roads {
    Roads::new(&RoadGraphData {
        unit: "dm".into(),
        xy: vec![0, 0, 0, 1000, 100, 1000, 100, 0, 4000, 0, 4010, 0],
        offsets: vec![0, 1, 2, 3, 4, 5, 6],
        targets: vec![1, 2, 3, 2, 5, 4],
    })
}

fn stop(id: &str, x: f64, y: f64) -> TourStop {
    let place: Place = serde_json::from_value(json!({
        "id": id, "name": id, "position": { "x": x, "y": y }, "area": [], "category": "cards",
        "attributes": {}, "tags": [], "sources": ["fixture"], "confidence": "community"
    }))
    .expect("place");
    TourStop {
        place,
        url: format!("/places/{id}"),
        category_name: "Cards".into(),
        layer: "collectibles".into(),
    }
}

fn stops(id: &str) -> Result<TourStop, QueryError> {
    [
        stop("bend", 0.0, 100.0),
        stop("corner", 10.0, 100.0),
        stop("end", 10.0, 0.0),
        stop("island", 400.0, 0.0),
    ]
    .into_iter()
    .find(|s| s.place.id == id)
    .ok_or_else(|| QueryError::PlaceNotFound { id: id.into() })
}

fn params(stop_ids: &[&str]) -> TourParams {
    TourParams {
        from: Position {
            x: Num(0.0),
            y: Num(0.0),
            z: None,
        },
        stop_ids: stop_ids.iter().map(|s| (*s).to_owned()).collect(),
        ..Default::default()
    }
}

fn tour(p: &TourParams) -> Result<TourResult, QueryError> {
    tour_with(&u_road(), p, stops)
}

fn ids(result: &TourResult) -> Vec<&str> {
    result.stops.iter().map(|s| s.place.id.as_str()).collect()
}

fn path(result: &TourResult, leg: usize) -> Vec<[f64; 2]> {
    result.legs[leg].path.iter().map(|v| [v.0, v.1]).collect()
}

#[test]
fn optimizes_the_open_tour_on_road_distances_and_reports_provenance() {
    let result = tour(&params(&["end", "corner", "bend", "end"])).expect("tour");
    assert_eq!(ids(&result), ["bend", "corner", "end"]);
    assert_eq!(result.distance, 210.0);
    assert_eq!(result.seconds, (210.0_f64 / 24.0).round() as u64);
    assert_eq!(result.stops[0].place.sources, ["fixture"]);
    assert_eq!(result.status, "estimated");
    assert!(result.caveat.contains("24 m/s"));
    assert_eq!(
        path(&result, result.legs.len() - 1),
        [[10.0, 100.0], [10.0, 0.0]]
    );
}

#[test]
fn includes_the_return_leg_dedupes_found_stops_and_ignores_unrelated_progress() {
    let p = TourParams {
        found_ids: Some(vec!["place:missing".into(), "unrelated".into()]),
        round_trip: Some(true),
        ..params(&["place:end", "missing", "place:missing"])
    };
    let result = tour(&p).expect("tour");
    assert_eq!(result.skipped_found_ids, ["missing"]);
    let legs: Vec<(Option<&str>, Option<&str>)> = result
        .legs
        .iter()
        .map(|l| (l.from_id.as_deref(), l.to_id.as_deref()))
        .collect();
    assert_eq!(legs, [(None, Some("end")), (Some("end"), None)]);
    assert_eq!(result.distance, 420.0);
    let mut back = path(&result, 0);
    back.reverse();
    assert_eq!(path(&result, 1), back);
}

#[test]
fn an_all_found_tour_looks_nothing_up() {
    let p = TourParams {
        found_ids: Some(vec!["old-id".into()]),
        round_trip: Some(true),
        ..params(&["old-id"])
    };
    let result = tour_with(&u_road(), &p, |_| panic!("unexpected place lookup")).expect("tour");
    assert!(result.legs.is_empty() && result.stops.is_empty());
    assert_eq!(result.distance, 0.0);
}

#[test]
fn rejects_missing_or_disconnected_stops_rather_than_dropping_them() {
    assert!(matches!(
        tour(&params(&["end", "missing"])),
        Err(QueryError::PlaceNotFound { .. })
    ));
    assert!(matches!(
        tour(&params(&["bend", "island"])),
        Err(QueryError::NoRoute { .. })
    ));
}

#[test]
fn enforces_the_stop_cap_in_validation_and_the_service() {
    let p = params(&["end"; 9]);
    assert!(p.validate().is_err());
    assert!(matches!(tour(&p), Err(QueryError::NoRoute { .. })));
}

#[test]
fn finds_the_global_optimum_when_the_closest_stop_first_costs_more() {
    let line = Roads::new(&RoadGraphData {
        unit: "dm".into(),
        xy: vec![-300, 0, 0, 0, 100, 0, 500, 0],
        offsets: vec![0, 1, 2, 3, 4],
        targets: vec![1, 2, 3, 2],
    });
    let result = tour_with(&line, &params(&["10", "50", "-30"]), |id| {
        Ok(stop(id, id.parse().expect("number"), 0.0))
    })
    .expect("tour");
    assert_eq!(ids(&result), ["-30", "10", "50"]);
    assert_eq!(result.distance, 110.0);
}

#[test]
fn leg_paths_include_off_road_connectors_at_the_actual_endpoints() {
    let p = TourParams {
        from: Position {
            x: Num(2.0),
            y: Num(1.0),
            z: None,
        },
        round_trip: Some(true),
        ..params(&["bend"])
    };
    let result = tour(&p).expect("tour");
    assert_eq!(path(&result, 0)[0], [2.0, 1.0]);
    assert_eq!(*path(&result, 1).last().expect("a vertex"), [2.0, 1.0]);
    assert!((result.distance - 2.0 * (100.0 + 2.0_f64.hypot(1.0))).abs() < 1e-6);
}
