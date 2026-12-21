//! Ported from test/atlas.test.ts ("Knowledge layer"). Parsing of `where` is
//! unit-tested in `queries::entities`.

use crate::atlas;
use atlas_core::QueryError;
use atlas_core::queries::entities::{EntityPage, EntityQuery};
use atlas_core::wire::FactValue;

fn entities(query: EntityQuery) -> EntityPage {
    atlas().entities(&query)
}

fn q(kind: &str) -> EntityQuery {
    EntityQuery {
        kind: Some(kind.into()),
        ..Default::default()
    }
}

fn fact_num(e: &atlas_core::model::Entity, key: &str) -> Option<f64> {
    e.facts
        .iter()
        .find(|f| f.key == key)
        .and_then(|f| f.value.as_num())
}

#[test]
fn unknown_facts_are_null_with_status_unknown_never_guessed() {
    let page = entities(EntityQuery {
        where_: Some("mapGroups=Hyper".into()),
        sort: Some("topSpeed".into()),
        ..q("vehicle")
    });
    assert!(!page.items.is_empty());
    for e in &page.items {
        let top = e
            .facts
            .iter()
            .find(|f| f.key == "topSpeed")
            .expect("topSpeed fact");
        if top.status == "unknown" {
            assert!(top.value.is_null());
        }
    }
    assert!(page.coverage.iter().any(|c| c.key == "topSpeed"));
}

#[test]
fn a_chapter_filter_keeps_unknown_chapters_flagged_and_drops_later_ones() {
    let page = entities(EntityQuery {
        chapter: Some(2.0),
        strict_chapter: Some(true),
        limit: Some(100.0),
        ..q("mission")
    });
    assert!(page.total > 10);
    assert!(
        page.items
            .iter()
            .all(|e| e.chapter.is_some_and(|c| c.0 <= 2.0))
    );
    let after = entities(EntityQuery {
        completed_mission: Some("mission:credit-check".into()),
        where_: Some("mapGroups=Hyper".into()),
        ..q("vehicle")
    });
    assert!(
        after
            .items
            .iter()
            .all(|e| e.chapter.is_none_or(|c| c.0 <= 3.0))
    );
}

#[test]
fn a_numeric_where_filters_entities_and_an_unreadable_one_matches_nothing_with_a_note() {
    let cheap = entities(EntityQuery {
        where_: Some("price<=500000".into()),
        sort: Some("price".into()),
        order: Some("asc".into()),
        limit: Some(100.0),
        ..q("property")
    });
    assert!(cheap.total > 0);
    let prices: Vec<f64> = cheap
        .items
        .iter()
        .map(|e| fact_num(e, "price").expect("numeric price"))
        .collect();
    assert!(prices.iter().all(|&p| p <= 500000.0));
    assert!(prices.windows(2).all(|w| w[0] <= w[1]));
    let all = entities(EntityQuery {
        has: Some("price".into()),
        limit: Some(100.0),
        ..q("property")
    });
    let rest = entities(EntityQuery {
        where_: Some("price>500000".into()),
        limit: Some(100.0),
        ..q("property")
    });
    assert_eq!(cheap.total + rest.total, all.total);
    for bad in ["price>abc", "foo"] {
        let page = entities(EntityQuery {
            where_: Some(bad.into()),
            ..q("property")
        });
        assert_eq!(page.total, 0);
        let note = &page
            .coverage
            .iter()
            .find(|c| c.key == "where")
            .expect("where note")
            .note;
        assert!(note.contains(&format!("Could not read where=\"{bad}\"")));
    }
    let blank = entities(EntityQuery {
        where_: Some(" ".into()),
        ..q("property")
    });
    assert_eq!(blank.total, entities(q("property")).total);
}

#[test]
fn sorting_puts_known_values_first_largest_first() {
    let page = entities(EntityQuery {
        sort: Some("vehicleCapacity".into()),
        limit: Some(3.0),
        ..q("property")
    });
    let values: Vec<f64> = page
        .items
        .iter()
        .map(|e| fact_num(e, "vehicleCapacity").expect("known"))
        .collect();
    assert!(values.windows(2).all(|w| w[0] >= w[1]));
}

#[test]
fn an_entity_resolves_its_relations_and_cites_its_sources() {
    let detail = atlas()
        .entity("https://gta.phall.io/chapters/3")
        .expect("chapter 3");
    assert_eq!(detail.entity.id, "chapter:3");
    assert!(detail.related.iter().any(|r| r.kind == "mission"));
    assert!(detail.citations.iter().any(|c| c.id == "atlasgta"));
    assert!(matches!(
        atlas().entity("vehicle:nope"),
        Err(QueryError::EntityNotFound { .. })
    ));
}

#[test]
fn list_facts_match_where_case_insensitively() {
    let groups = FactValue::List(vec!["Hyper".into()]);
    let filter = atlas_core::queries::entities::parse_where("mapGroups=HYPER").expect("readable");
    assert!(atlas_core::queries::entities::matches_where(
        &groups, &filter
    ));
}

#[test]
fn facets_cover_a_types_known_keys_and_count_the_unknown() {
    use atlas_core::queries::facets::FacetKind;
    let a = atlas();
    let vehicles = a.entities_of(Some("vehicle"));
    assert!(vehicles.len() > 100);
    assert!(vehicles.iter().all(|e| e.kind == "vehicle"));
    let facets = a.facets("vehicle");
    let speed = facets
        .iter()
        .find(|f| f.key == "speedRating")
        .expect("speedRating facet");
    assert!(matches!(speed.kind, FacetKind::Range { min, max, .. } if min <= max));
    assert_eq!(speed.known + speed.unknown, vehicles.len() as u64);
    assert!(speed.unknown > 0, "most vehicles have no rating on record");
    let class = facets.iter().find(|f| f.key == "vehicleClass");
    assert!(matches!(
        class.map(|f| &f.kind),
        Some(FacetKind::Choice { .. })
    ));
    assert!(facets.iter().all(|f| f.known > 0));
    assert!(a.facets("no-such-type").is_empty());
}
