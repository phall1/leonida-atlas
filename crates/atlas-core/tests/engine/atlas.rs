//! Ported from test/atlas.test.ts ("Atlas").

use crate::{atlas, json};
use atlas_core::QueryError;
use atlas_core::model::Point;
use atlas_core::queries::places::NearbyParams;
use atlas_core::queries::route::RouteParams;
use atlas_core::queries::search::SearchParams;
use atlas_core::queries::suggest::SuggestParams;

const VICE_BEACH: Point = Point {
    x: 1400.0,
    y: 2800.0,
};

fn search(q: &str, limit: f64) -> atlas_core::queries::search::SearchResult {
    atlas().search(&SearchParams {
        q: q.into(),
        limit: Some(limit),
        ..Default::default()
    })
}

#[test]
fn search_ranks_the_matching_category_first() {
    let result = search("gun store", 5.0);
    assert!(!result.hits.is_empty());
    assert!(result.hits.iter().all(|h| h.place.category == "gun-stores"));
}

#[test]
fn search_total_counts_every_match_not_just_the_page() {
    for q in ["bank", "gun store", "vice city", "flamingo"] {
        let page = search(q, 5.0);
        let all = search(q, 200.0);
        assert_eq!(page.hits.len(), 5, "{q}");
        assert!(page.total > 5, "{q}");
        assert_eq!(page.total, all.total, "{q}");
        if all.total <= 200 {
            assert_eq!(all.hits.len() as u64, all.total, "{q}");
        }
    }
    assert_eq!(search("zzzzqx", 5.0).total, 0);
}

#[test]
fn suggest_turns_a_goal_into_options_and_vehicles_nearest_first() {
    let result = atlas().suggest(&SuggestParams {
        goal: "I want a fast car".into(),
        near: Some(VICE_BEACH),
        limit: Some(3.0),
    });
    assert_eq!(result.options[0].category.layer, "vehicles");
    assert!(!result.vehicles.is_empty());
    assert!(
        result
            .vehicles
            .iter()
            .all(|v| v.vehicle.vehicle_class.to_lowercase().contains("super"))
    );
    let distances: Vec<f64> = result.options[0]
        .places
        .iter()
        .map(|p| p.distance.unwrap_or(0.0))
        .collect();
    assert!(distances.windows(2).all(|w| w[0] <= w[1]));
}

#[test]
fn robbery_goals_point_at_the_robberies_layer() {
    let result = atlas().suggest(&SuggestParams {
        goal: "I need to do a robbery".into(),
        ..Default::default()
    });
    assert!(
        result
            .options
            .iter()
            .any(|o| o.category.layer == "robberies")
    );
}

#[test]
fn an_unknown_place_fails_with_place_not_found() {
    assert!(matches!(
        atlas().place("nope"),
        Err(QueryError::PlaceNotFound { .. })
    ));
}

#[test]
fn a_route_follows_the_road_network() {
    let route = atlas()
        .route(&RouteParams {
            from: VICE_BEACH,
            to: Point {
                x: -6500.0,
                y: 3967.0,
            },
        })
        .expect("route");
    assert!(route.distance > route.straight);
    assert!((route.distance as f64) < route.straight as f64 * 1.6);
    assert!(route.path.len() > 10);
}

#[test]
fn a_deferred_road_index_routes_the_same() {
    let (data, roads) = crate::load_data();
    let bytes = atlas_core::Bundle::new(data, roads).encode();
    let params = RouteParams {
        from: VICE_BEACH,
        to: Point {
            x: -6500.0,
            y: 3967.0,
        },
    };
    let deferred = atlas_core::Atlas::from_bytes_deferred(&bytes).expect("bundle decodes");
    let first = json(&deferred.route(&params).expect("route"));
    deferred.warm();
    assert_eq!(first, json(&deferred.route(&params).expect("route")));
    assert_eq!(first, json(&atlas().route(&params).expect("route")));
}

#[test]
fn nearby_stays_inside_the_radius() {
    let hits = atlas().nearby(&NearbyParams {
        x: 1400.0,
        y: 2800.0,
        radius: Some(300.0),
        limit: Some(50.0),
        ..Default::default()
    });
    assert!(!hits.is_empty());
    assert!(
        hits.iter()
            .all(|h| h.distance.unwrap_or(f64::INFINITY) <= 300.0)
    );
}
