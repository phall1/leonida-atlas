//! Canonical pages for every entity, place, category and type, so a plain
//! fetcher (no JS) can read and cite them. A port of `src/server/Pages.ts`.

use crate::render::{Block, Doc, FactRow};
use crate::text::{
    capitalise, encode_uri_component, format_value, humanise_key, link, locale_number, number_text,
    status_text,
};
use atlas_core::catalogue::{SITE, STATUS_MEANINGS, TypeSpec, entity_url, place_url};
use atlas_core::knowledge::{RelatedEntity, TypeInfo, TypesResult};
use atlas_core::model::{Category, Entity, Fact};
use atlas_core::queries::catalog::{Catalog, PlaceIndexEntry};
use atlas_core::queries::entities::{EntityDetail, EntityIndexEntry};
use atlas_core::queries::places::PlaceDetail;
use atlas_core::wire::{FactValue, js_number_string};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

fn schema_type(kind: &str) -> &'static str {
    match kind {
        "vehicle" => "Vehicle",
        "robbery" | "region" => "Place",
        "property" => "Accommodation",
        "character" => "Person",
        "chapter" | "mission" => "CreativeWork",
        "collectible" => "Collection",
        "business" => "Organization",
        _ => "Thing",
    }
}

fn dataset() -> Value {
    json!({ "@type": "Dataset", "name": "Leonida Atlas", "url": SITE })
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn table(head: &[&str], rows: Vec<Vec<String>>) -> Block {
    Block::Table {
        head: strings(head),
        rows,
    }
}

fn json_alternate(href: String) -> Vec<(String, String, String)> {
    vec![("application/json".into(), href, "JSON".into())]
}

fn code_list(items: &[String]) -> String {
    items
        .iter()
        .map(|s| format!("`{s}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn position_text(x: f64, y: f64, z: Option<f64>) -> String {
    let z = z.map_or_else(String::new, |z| format!(", z {}", js_number_string(z)));
    format!(
        "x {}, y {}{z} (game metres)",
        js_number_string(x),
        js_number_string(y)
    )
}

fn position_row(e: &Entity) -> Option<(String, String)> {
    let p = e.position?;
    let area = e
        .area
        .as_ref()
        .map_or_else(String::new, |a| format!(", in {}", a.join(", ")));
    Some((
        "Position".into(),
        format!("{}{area}", position_text(p.x.0, p.y.0, None)),
    ))
}

/// The record types the app lists (`atlas-app` `browse::LISTS`): a list link
/// with the record selected opens its card and frames its places.
const LISTED: &[&str] = &[
    "vehicle",
    "weapon",
    "robbery",
    "mission",
    "property",
    "business",
    "character",
    "collectible",
    "species",
    "reward",
];

/// Where "See on the map" goes for an entity: its card over the map
/// (`/?list=<type>&sel=<id>`), else its first place, else a search for it.
/// The page's own path is this static page, so the app needs a query link.
fn entity_map_link(e: &Entity, spec: &TypeSpec) -> String {
    if LISTED.contains(&e.kind.as_str()) {
        return format!("/?list={}&sel={}", spec.path, encode_uri_component(&e.id));
    }
    if let Some(place) = e
        .relations
        .iter()
        .find_map(|r| r.target.strip_prefix("place:"))
    {
        return format!("/?place={}", encode_uri_component(place));
    }
    format!("/?q={}", encode_uri_component(&e.name))
}

fn map_action(href: String) -> Block {
    Block::Action {
        label: "See on the map".into(),
        href,
    }
}

/// The JSON and Markdown twins of a page, as one row.
fn data_links(json: &str, canonical: &str) -> String {
    format!(
        "[JSON]({json}) · [Markdown]({}.md)",
        canonical.replacen(SITE, "", 1)
    )
}

fn entity_summary(e: &Entity, spec: &TypeSpec) -> Block {
    let sources = code_list(&e.sources);
    let chapter = e.chapter.map_or_else(
        || "Unknown (no source says)".to_owned(),
        |c| js_number_string(c.0),
    );
    let mut rows = vec![
        (
            "Type".to_owned(),
            format!("[{}](/{})", spec.name, spec.path),
        ),
        ("Verification".into(), status_text(&e.verification)),
        ("Available from chapter".into(), chapter),
    ];
    rows.extend(position_row(e));
    rows.extend([
        (
            "Sources".into(),
            if sources.is_empty() {
                "None".into()
            } else {
                sources
            },
        ),
        (
            "Updated".into(),
            if e.updated_at.is_empty() {
                "Unknown".into()
            } else {
                e.updated_at.clone()
            },
        ),
        ("Game version".into(), capitalise(&e.game_version)),
        ("Id".into(), format!("`{}`", e.id)),
        (
            "Data".into(),
            data_links(
                &format!("/api/entities/{}", encode_uri_component(&e.id)),
                &e.url,
            ),
        ),
    ]);
    Block::Dl(rows)
}

fn fact_row(f: &Fact) -> FactRow {
    FactRow {
        label: f.label.clone(),
        value: format_value(f),
        status: f.status.clone(),
        source: f.source.clone().unwrap_or_default(),
        note: f.note.clone().unwrap_or_default(),
    }
}

fn unknown_text(detail: &EntityDetail) -> String {
    if detail.unknown.is_empty() {
        return "Every fact this type can carry is known for this entity.".into();
    }
    let labels: Vec<&str> = detail
        .entity
        .facts
        .iter()
        .filter(|f| f.status == "unknown")
        .map(|f| f.label.as_str())
        .collect();
    format!(
        "No source this atlas uses records: {}. These are unknown, not zero or false.",
        labels.join(", ")
    )
}

fn relations_table(detail: &EntityDetail) -> Block {
    let by_target: HashMap<&str, &RelatedEntity> =
        detail.related.iter().map(|r| (r.id.as_str(), r)).collect();
    let rows = detail
        .entity
        .relations
        .iter()
        .map(|r| {
            let area = by_target
                .get(r.target.as_str())
                .and_then(|t| t.area.as_ref())
                .map_or_else(String::new, |a| format!(" ({})", a.join(", ")));
            FactRow {
                label: capitalise(&r.rel.replace('-', " ")),
                value: format!("{}{area}", link(&r.target_name, &r.target_url)),
                status: r.status.clone(),
                source: String::new(),
                note: r.note.clone().unwrap_or_default(),
            }
        })
        .collect();
    Block::Facts {
        head: &["Relation", "Target", "Status", "Note"],
        rows,
    }
}

fn fact_json_value(value: &FactValue) -> Value {
    match value {
        FactValue::List(items) => Value::String(items.join("; ")),
        other => serde_json::to_value(other).unwrap_or(Value::Null),
    }
}

fn entity_json_ld(e: &Entity, known: &[&Fact]) -> Value {
    let mut ld = Map::new();
    ld.insert("@context".into(), "https://schema.org".into());
    ld.insert("@type".into(), schema_type(&e.kind).into());
    ld.insert("@id".into(), e.url.clone().into());
    ld.insert("name".into(), e.name.clone().into());
    ld.insert("url".into(), e.url.clone().into());
    ld.insert("description".into(), e.summary.clone().into());
    ld.insert("identifier".into(), e.id.clone().into());
    ld.insert("isPartOf".into(), dataset());
    if !e.updated_at.is_empty() {
        ld.insert("dateModified".into(), e.updated_at.clone().into());
    }
    let properties = known
        .iter()
        .map(|f| {
            let mut p = json!({ "@type": "PropertyValue", "propertyID": f.key, "name": f.label, "value": fact_json_value(&f.value) });
            if let Some(unit) = f.unit.as_deref().filter(|u| !u.is_empty()) {
                p["unitText"] = unit.into();
            }
            p
        })
        .collect();
    ld.insert("additionalProperty".into(), Value::Array(properties));
    Value::Object(ld)
}

pub fn entity_doc(detail: &EntityDetail, spec: &TypeSpec) -> Doc {
    let e = &detail.entity;
    let known: Vec<&Fact> = e.facts.iter().filter(|f| f.status != "unknown").collect();
    let mut blocks = vec![
        map_action(entity_map_link(e, spec)),
        Block::H2("Facts".into()),
        if known.is_empty() {
            Block::P("No source records any fact for this entity beyond its name.".into())
        } else {
            Block::Facts {
                head: &["Fact", "Value", "Status", "Source", "Note"],
                rows: known.iter().map(|f| fact_row(f)).collect(),
            }
        },
        Block::H2("Unknown".into()),
        Block::P(unknown_text(detail)),
    ];
    if !e.relations.is_empty() {
        blocks.extend([Block::H2("Relations".into()), relations_table(detail)]);
    }
    if !detail.referenced_by.is_empty() {
        let items = detail
            .referenced_by
            .iter()
            .map(|r| {
                format!(
                    "{} ({}) {} this",
                    link(&r.from.name, &r.from.url),
                    r.from.kind,
                    r.rel.replace('-', " ")
                )
            })
            .collect();
        blocks.extend([Block::H2("Referenced by".into()), Block::Ul(items)]);
    }
    let citations = detail
        .citations
        .iter()
        .map(|c| {
            format!(
                "[{}]({}), {}, retrieved {}",
                c.name, c.url, c.license, c.retrieved_at
            )
        })
        .collect();
    blocks.extend([
        Block::H2("Record".into()),
        entity_summary(e, spec),
        Block::H2("Citations".into()),
        Block::Ul(citations),
    ]);
    Doc {
        title: e.name.clone(),
        description: capitalise(&e.summary),
        canonical: e.url.clone(),
        blocks,
        alternates: json_alternate(format!("/api/entities/{}", encode_uri_component(&e.id))),
        json_ld: Some(entity_json_ld(e, &known)),
    }
}

fn coverage_blocks(info: Option<&TypeInfo>) -> Vec<Block> {
    let Some(info) = info.filter(|i| !i.attributes.is_empty()) else {
        return vec![];
    };
    let rows = info
        .attributes
        .iter()
        .map(|a| {
            vec![
                a.label.clone(),
                a.known.to_string(),
                a.unknown.to_string(),
                a.description.clone(),
            ]
        })
        .collect();
    vec![
        Block::H2("Coverage".into()),
        table(&["Fact", "Known", "Unknown", "Meaning"], rows),
    ]
}

pub fn entity_index_doc(
    spec: &TypeSpec,
    items: &[EntityIndexEntry],
    info: Option<&TypeInfo>,
) -> Doc {
    let mut blocks: Vec<Block> = spec
        .gap
        .map(|gap| Block::P(format!("**Gap:** {gap}")))
        .into_iter()
        .collect();
    blocks.extend(coverage_blocks(info));
    blocks.push(Block::H2("Records".into()));
    blocks.push(if items.is_empty() {
        Block::P("No records yet.".into())
    } else {
        Block::Ul(
            items
                .iter()
                .map(|i| {
                    link(
                        &i.name,
                        &entity_url(spec.kind, &i.id[spec.kind.len() + 1..]),
                    )
                })
                .collect(),
        )
    });
    blocks.push(Block::P(format!("Filter and sort these with [/api/entities?type={t}](/api/entities?type={t}) (see [/api/docs](/api/docs)).", t = spec.kind)));
    Doc {
        title: spec.plural.into(),
        description: format!("{} {} records.", spec.description, items.len()),
        canonical: format!("{SITE}/{}", spec.path),
        blocks,
        alternates: json_alternate(format!("/api/entities?type={}&limit=100", spec.kind)),
        json_ld: None,
    }
}

fn type_blocks(t: &TypeInfo) -> Vec<Block> {
    let gap = t
        .gap
        .as_ref()
        .map_or_else(String::new, |g| format!(" · **Gap:** {g}"));
    let mut blocks = vec![
        Block::H2(format!("{} ({})", t.name, t.count)),
        Block::P(format!(
            "{} [Browse](/{}) · [JSON](/api/entities?type={}){gap}",
            t.description,
            t.url.replacen(&format!("{SITE}/"), "", 1),
            t.kind
        )),
    ];
    if !t.attributes.is_empty() {
        let rows = t
            .attributes
            .iter()
            .map(|a| {
                let unit = a
                    .unit
                    .as_ref()
                    .filter(|u| !u.is_empty())
                    .map_or_else(String::new, |u| format!(" ({u})"));
                vec![
                    format!("`{}`{unit}", a.key),
                    a.known.to_string(),
                    a.unknown.to_string(),
                ]
            })
            .collect();
        blocks.push(table(&["Fact key", "Known", "Unknown"], rows));
    }
    blocks
}

pub fn types_doc(types: &TypesResult) -> Doc {
    let statuses = STATUS_MEANINGS
        .iter()
        .map(|(s, m)| vec![format!("`{s}`"), (*m).to_owned()])
        .collect();
    let mut blocks = vec![
        Block::H2("Verification statuses".into()),
        table(&["Status", "Meaning"], statuses),
    ];
    blocks.extend(types.types.iter().flat_map(type_blocks));
    Doc {
        title: "Data types and coverage".into(),
        description: "Every entity type in the knowledge layer, the facts it can carry, and how many records actually know each fact. Unknown means no source records it.".into(),
        canonical: format!("{SITE}/types"),
        blocks,
        alternates: json_alternate("/api/types".into()),
        json_ld: None,
    }
}

fn place_status(confidence: &str) -> &'static str {
    match confidence {
        "game-files" => "confirmed",
        "community" => "community-reported",
        _ => "estimated",
    }
}

fn place_summary(d: &PlaceDetail) -> Block {
    let p = &d.hit.place;
    let mut rows = vec![(
        "Category".to_owned(),
        format!("[{}](/categories/{})", d.category.name, d.category.id),
    )];
    rows.extend(d.vehicle.as_ref().map(|v| {
        (
            "Vehicle".into(),
            link(&v.name, &entity_url("vehicle", &v.id)),
        )
    }));
    rows.extend(
        p.hint
            .as_ref()
            .filter(|h| !h.is_empty())
            .map(|h| ("Hint".into(), h.clone())),
    );
    rows.push((
        "Position".into(),
        position_text(p.position.x.0, p.position.y.0, p.position.z.map(|z| z.0)),
    ));
    rows.extend(p.real_world.as_ref().map(|r| {
        (
            "Real-world counterpart".into(),
            format!(
                "{} ({}, {})",
                r.name,
                js_number_string(r.lat.0),
                js_number_string(r.lng.0)
            ),
        )
    }));
    rows.extend([
        (
            "Verification".into(),
            format!(
                "{} (confidence `{}`)",
                status_text(place_status(&p.confidence)),
                p.confidence
            ),
        ),
        ("Sources".into(), code_list(&p.sources)),
        ("Layer".into(), format!("`{}`", d.hit.layer)),
        ("Id".into(), format!("`{}`", p.id)),
        (
            "Data".into(),
            data_links(
                &format!("/api/places/{}", encode_uri_component(&p.id)),
                &place_url(&p.id),
            ),
        ),
    ]);
    Block::Dl(rows)
}

/// Attribute keys whose text values are identifiers, kept as written.
const RAW_ATTRIBUTES: &[&str] = &["model", "speciesId", "code", "doorCode"];

fn attribute_value(key: &str, value: &atlas_core::wire::Scalar) -> String {
    use atlas_core::wire::Scalar;
    match value {
        Scalar::Num(n) if key.starts_with("payout") => format!("${}", locale_number(*n)),
        Scalar::Num(n) => number_text(key, *n),
        Scalar::Bool(b) => (if *b { "Yes" } else { "No" }).into(),
        Scalar::Str(s) if RAW_ATTRIBUTES.contains(&key) => s.clone(),
        Scalar::Str(s) => capitalise(s),
    }
}

fn place_json_ld(d: &PlaceDetail) -> Value {
    let p = &d.hit.place;
    let mut ld = Map::new();
    ld.insert("@context".into(), "https://schema.org".into());
    ld.insert("@type".into(), "Place".into());
    ld.insert("@id".into(), place_url(&p.id).into());
    ld.insert("name".into(), p.name.clone().into());
    if let Some(description) = &p.description {
        ld.insert("description".into(), description.clone().into());
    }
    ld.insert("isPartOf".into(), dataset());
    if !p.area.is_empty() {
        ld.insert(
            "containedInPlace".into(),
            json!({ "@type": "Place", "name": p.area.join(", ") }),
        );
    }
    Value::Object(ld)
}

pub fn place_doc(d: &PlaceDetail) -> Doc {
    let p = &d.hit.place;
    let area = if p.area.is_empty() {
        "Leonida".to_owned()
    } else {
        p.area.join(", ")
    };
    let description = p
        .description
        .as_ref()
        .filter(|s| !s.is_empty())
        .map_or_else(String::new, |s| format!(" {s}"));
    let mut blocks = vec![
        map_action(format!("/?place={}", encode_uri_component(&p.id))),
        place_summary(d),
    ];
    if !p.attributes.0.is_empty() {
        let rows = p
            .attributes
            .0
            .iter()
            .map(|(k, v)| (humanise_key(k), attribute_value(k, v)))
            .collect();
        blocks.extend([Block::H2("Attributes".into()), Block::Dl(rows)]);
    }
    let nearby = d
        .nearby
        .iter()
        .map(|h| {
            let distance = h.distance.map_or_else(|| "?".to_owned(), js_number_string);
            format!(
                "{}: {}, {distance} m {}",
                link(&h.place.name, &place_url(&h.place.id)),
                h.category_name,
                h.direction.as_deref().unwrap_or("")
            )
            .trim_end()
            .to_owned()
        })
        .collect();
    let citations = d
        .sources
        .iter()
        .map(|s| {
            format!(
                "[{}]({}), {}, retrieved {}",
                s.name, s.url, s.license, s.retrieved_at
            )
        })
        .collect();
    blocks.extend([
        Block::H2("Nearby".into()),
        Block::Ul(nearby),
        Block::H2("Citations".into()),
        Block::Ul(citations),
    ]);
    Doc {
        title: p.name.clone(),
        description: format!("{} in {area}.{description}", d.category.name),
        canonical: place_url(&p.id),
        blocks,
        alternates: json_alternate(format!("/api/places/{}", encode_uri_component(&p.id))),
        json_ld: Some(place_json_ld(d)),
    }
}

/// One category with every place in it. The TypeScript page split lists
/// into pages of 500 by `?page=N`; a static host ignores the query, so the
/// prerendered page lists them all (identical to page 1 up to 500 places).
pub fn category_doc(c: &Category, places: &[PlaceIndexEntry]) -> Doc {
    let total = c
        .total
        .filter(|t| t.0 != 0.0)
        .map_or_else(String::new, |t| format!(" of {}", js_number_string(t.0)));
    let set = if c.collectible {
        format!(" · collectible set{total}")
    } else {
        String::new()
    };
    Doc {
        title: c.name.clone(),
        description: format!("{} {} places.", c.description, places.len()),
        canonical: format!("{SITE}/categories/{}", c.id),
        blocks: vec![
            Block::P(format!("Layer `{}`{set}.", c.layer)),
            Block::Ul(
                places
                    .iter()
                    .map(|p| link(&p.name, &place_url(&p.id)))
                    .collect(),
            ),
        ],
        alternates: json_alternate(format!(
            "/api/search?q={}&category={}&limit=200",
            encode_uri_component(&c.name),
            c.id
        )),
        json_ld: None,
    }
}

pub fn categories_doc(catalog: &Catalog) -> Doc {
    let blocks = catalog
        .layers
        .iter()
        .flat_map(|l| {
            let items = catalog
                .categories
                .iter()
                .filter(|c| c.layer == l.id)
                .map(|c| {
                    format!(
                        "{} ({})",
                        link(&c.name, &format!("/categories/{}", c.id)),
                        js_number_string(c.count.0)
                    )
                })
                .collect();
            [
                Block::H2(l.name.clone()),
                Block::P(l.description.clone()),
                Block::Ul(items),
            ]
        })
        .collect();
    Doc {
        title: "Place categories".into(),
        description: format!(
            "All {} categories of places, by layer.",
            catalog.categories.len()
        ),
        canonical: format!("{SITE}/categories"),
        blocks,
        alternates: json_alternate("/api/catalog".into()),
        json_ld: None,
    }
}
