//! Ported from test/search-golden.test.ts with test/search-queries.ts
//! (as `tests/fixtures/search-queries.json`).

use crate::atlas;
use atlas_core::model::Point;
use atlas_core::queries::PlaceHit;
use atlas_core::queries::search::SearchParams;
use regex_lite::RegexBuilder;
use serde::Deserialize;

#[derive(Deserialize)]
struct Golden {
    q: String,
    k: Option<usize>,
    min: Option<usize>,
    category: Option<Vec<String>>,
    prefix: Option<String>,
    layer: Option<String>,
    area: Option<String>,
    name: Option<String>,
    #[serde(rename = "nameNot")]
    name_not: Option<String>,
}

fn matches(pattern: &str, text: &str) -> bool {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .expect("pattern")
        .is_match(text)
}

fn accepts(hit: &PlaceHit, spec: &Golden) -> bool {
    let place = &hit.place;
    spec.category
        .as_ref()
        .is_none_or(|c| c.contains(&place.category))
        && spec
            .prefix
            .as_ref()
            .is_none_or(|p| place.category.starts_with(p.as_str()))
        && spec.layer.as_ref().is_none_or(|l| &hit.layer == l)
        && spec.area.as_ref().is_none_or(|a| {
            place
                .area
                .iter()
                .any(|x| x.to_lowercase().contains(&a.to_lowercase()))
        })
        && spec.name.as_ref().is_none_or(|n| matches(n, &place.name))
        && spec
            .name_not
            .as_ref()
            .is_none_or(|n| !matches(n, &place.name))
}

#[test]
fn area_searches_include_ancestors_beyond_the_two_level_display_label() {
    let result = atlas().search(&SearchParams {
        q: "Vice Beach".into(),
        category: Some("landmark-residential".into()),
        near: Some(Point {
            x: 1439.09,
            y: 1662.26,
        }),
        limit: Some(1.0),
        ..Default::default()
    });
    assert_eq!(result.hits[0].place.id, "gtadb:L102");
    assert!(
        result.hits[0].place.area[2..]
            .iter()
            .any(|a| a == "Vice Beach")
    );
}

#[test]
fn a_named_region_does_not_fabricate_the_players_distance() {
    let result = atlas().search(&SearchParams {
        q: "bank in vice city".into(),
        ..Default::default()
    });
    assert!(!result.hits.is_empty());
    assert!(result.hits.iter().all(|h| h.distance.is_none()));
}

#[test]
fn player_queries_rank_a_relevant_place_in_the_top_hits() {
    let queries: Vec<Golden> =
        serde_json::from_str(include_str!("../fixtures/search-queries.json")).expect("queries");
    assert!(queries.len() >= 100);
    let mut failures = Vec::new();
    for spec in &queries {
        let k = spec.k.unwrap_or(5);
        let need = spec.min.unwrap_or(1);
        let result = atlas().search(&SearchParams {
            q: spec.q.clone(),
            limit: Some(k as f64),
            ..Default::default()
        });
        let matched = result
            .hits
            .iter()
            .take(k)
            .filter(|h| accepts(h, spec))
            .count();
        if matched < need {
            let shown: Vec<String> = result
                .hits
                .iter()
                .take(3)
                .map(|h| format!("{} | {}", h.place.category, h.place.name))
                .collect();
            failures.push(format!(
                "{} ({matched}/{need}): {}",
                spec.q,
                shown.join(" || ")
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
