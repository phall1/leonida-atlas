//! The `/api` routes over [`Atlas`]: a method, a path, query pairs and an
//! optional body in; a status and a JSON body out. Request decoding follows
//! `src/api/Api.ts` and `src/server/Http.ts`, so a host only does I/O.

use crate::atlas::Atlas;
use crate::planner::PlannerParams;
use crate::planner::tour::TourParams;
use crate::queries::area::AreaParams;
use crate::queries::entities::EntityQuery;
use crate::queries::places::NearbyParams;
use crate::queries::route::RouteParams;
use crate::queries::search::SearchParams;
use crate::queries::suggest::SuggestParams;
use crate::queries::things::{SpeciesParams, VehicleParams, WeaponParams};
use crate::queries::{QueryError, check_words, parse};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

/// A JSON response.
#[derive(Clone, Debug, PartialEq)]
pub struct Response {
    pub status: u16,
    pub body: Value,
}

impl Response {
    /// The body as `JSON.stringify` would write it (what the TS server sent).
    pub fn body_text(&self) -> String {
        crate::wire::to_js_json(&self.body)
    }
}

const HINT: &str = "See /openapi.json for every parameter and its allowed values.";

fn bad_request(part: &str, message: impl Into<String>) -> Response {
    Response {
        status: 400,
        body: json!({ "_tag": "BadRequest", "part": part, "message": message.into(), "hint": HINT }),
    }
}

fn not_found() -> Response {
    Response {
        status: 404,
        body: json!({ "_tag": "NotFound" }),
    }
}

fn ok<T: Serialize>(value: T) -> Response {
    Response {
        status: 200,
        body: serde_json::to_value(value).unwrap_or(Value::Null),
    }
}

fn answer<T: Serialize>(result: Result<T, QueryError>) -> Response {
    match result {
        Ok(value) => ok(value),
        Err(error) => Response {
            status: error.status(),
            body: serde_json::to_value(&error).unwrap_or(Value::Null),
        },
    }
}

/// How a query parameter decodes: text, a number or `true`/`false`.
#[derive(Clone, Copy)]
enum Kind {
    Text,
    Number,
    Bool,
}

/// Query pairs as an object, decoding each named field. Unknown keys are dropped.
fn query_object(
    query: &[(String, String)],
    fields: &[(&str, Kind)],
) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    for (key, raw) in query {
        let Some(&(name, kind)) = fields.iter().find(|(name, _)| name == key) else {
            continue;
        };
        let value = match kind {
            Kind::Text => Value::String(raw.clone()),
            Kind::Number => {
                number(raw).ok_or_else(|| format!("{name}: expected a number, got {raw:?}"))?
            }
            Kind::Bool => match raw.as_str() {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                _ => {
                    return Err(format!(
                        "{name}: expected \"true\" or \"false\", got {raw:?}"
                    ));
                }
            },
        };
        out.insert(name.to_owned(), value);
    }
    Ok(out)
}

/// `Schema.NumberFromString` with a finite check.
fn number(raw: &str) -> Option<Value> {
    let n: f64 = raw.trim().parse().ok().filter(|n: &f64| n.is_finite())?;
    serde_json::Number::from_f64(n).map(Value::Number)
}

/// Moves `x` and `y` into `near` when both are given.
fn nest_near(mut object: Map<String, Value>) -> Map<String, Value> {
    let (x, y) = (object.remove("x"), object.remove("y"));
    if let (Some(x), Some(y)) = (x, y) {
        object.insert("near".into(), json!({ "x": x, "y": y }));
    }
    object
}

fn require(object: &Map<String, Value>, names: &[&str]) -> Result<(), String> {
    match names.iter().find(|n| !object.contains_key(**n)) {
        Some(missing) => Err(format!("{missing}: is missing")),
        None => Ok(()),
    }
}

/// Decodes and validates a request; a failure is the `BadRequest` body.
fn decode<T: DeserializeOwned>(
    part: &str,
    value: Value,
    validate: impl Fn(&T) -> Result<(), String>,
) -> Result<T, Response> {
    let parsed: T = parse(value).map_err(|m| bad_request(part, m))?;
    validate(&parsed).map_err(|m| bad_request(part, m))?;
    Ok(parsed)
}

fn from_query<T: DeserializeOwned>(
    query: &[(String, String)],
    fields: &[(&str, Kind)],
    required: &[&str],
    shape: impl Fn(Map<String, Value>) -> Map<String, Value>,
    validate: impl Fn(&T) -> Result<(), String>,
) -> Result<T, Response> {
    let object = query_object(query, fields).map_err(|m| bad_request("Query", m))?;
    require(&object, required).map_err(|m| bad_request("Query", m))?;
    decode("Query", Value::Object(shape(object)), validate)
}

fn same(object: Map<String, Value>) -> Map<String, Value> {
    object
}

use Kind::{Bool, Number, Text};

const SEARCH: &[(&str, Kind)] = &[
    ("q", Text),
    ("layer", Text),
    ("category", Text),
    ("limit", Number),
    ("x", Number),
    ("y", Number),
];
const NEARBY: &[(&str, Kind)] = &[
    ("x", Number),
    ("y", Number),
    ("radius", Number),
    ("layer", Text),
    ("category", Text),
    ("limit", Number),
];
const SUGGEST: &[(&str, Kind)] = &[
    ("goal", Text),
    ("limit", Number),
    ("x", Number),
    ("y", Number),
];
const VEHICLES: &[(&str, Kind)] = &[
    ("q", Text),
    ("vehicleClass", Text),
    ("minSwankness", Number),
    ("onlySpawnable", Bool),
    ("limit", Number),
    ("x", Number),
    ("y", Number),
];
const WEAPONS: &[(&str, Kind)] = &[
    ("q", Text),
    ("weaponClass", Text),
    ("x", Number),
    ("y", Number),
];
const WILDLIFE: &[(&str, Kind)] = &[("q", Text), ("limit", Number), ("x", Number), ("y", Number)];
const AREA: &[(&str, Kind)] = &[("x", Number), ("y", Number), ("radius", Number)];
const ROUTE: &[(&str, Kind)] = &[
    ("fromX", Number),
    ("fromY", Number),
    ("toX", Number),
    ("toY", Number),
];
const PLAN: &[(&str, Kind)] = &[
    ("goal", Text),
    ("access", Text),
    ("chapter", Number),
    ("target", Text),
    ("offset", Number),
    ("limit", Number),
];
const ENTITIES: &[(&str, Kind)] = &[
    ("type", Text),
    ("q", Text),
    ("chapter", Number),
    ("strictChapter", Bool),
    ("inChapter", Number),
    ("completedMission", Text),
    ("status", Text),
    ("has", Text),
    ("where", Text),
    ("sort", Text),
    ("order", Text),
    ("limit", Number),
    ("offset", Number),
    ("fields", Text),
];

fn route_shape(o: Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("from".into(), json!({ "x": o["fromX"], "y": o["fromY"] }));
    out.insert("to".into(), json!({ "x": o["toX"], "y": o["toY"] }));
    out
}

fn plan_shape(mut o: Map<String, Value>) -> Map<String, Value> {
    let mut state = Map::new();
    if let Some(chapter) = o.remove("chapter") {
        state.insert("chapter".into(), chapter);
    }
    o.insert("state".into(), Value::Object(state));
    o
}

fn body_json(body: Option<&str>) -> Result<Value, Response> {
    serde_json::from_str(body.unwrap_or("")).map_err(|e| bad_request("Payload", e.to_string()))
}

/// `q` for `/regions`, checked like every other text input.
fn regions_query(query: &[(String, String)]) -> Result<Option<&str>, Response> {
    let q = query
        .iter()
        .find(|(k, _)| k == "q")
        .map(|(_, v)| v.as_str());
    check_words("q", q).map_err(|m| bad_request("Query", m))?;
    Ok(q)
}

fn tour_query(query: &[(String, String)]) -> Result<TourParams, Response> {
    let raw = query
        .iter()
        .find(|(k, _)| k == "request")
        .map(|(_, v)| v.as_str());
    let raw = raw.ok_or_else(|| bad_request("Query", "request: is missing"))?;
    let value: Value =
        serde_json::from_str(raw).map_err(|e| bad_request("Query", e.to_string()))?;
    decode("Query", value, TourParams::validate)
}

/// Answers one request. `path` is below `/api` (or `/api/v1`), e.g. `/search`.
pub fn handle(
    atlas: &Atlas,
    method: &str,
    path: &str,
    query: &[(String, String)],
    body: Option<&str>,
) -> Response {
    let path = path.strip_prefix("/v1").unwrap_or(path);
    let result = match method {
        "GET" | "HEAD" => get(atlas, path, query),
        "POST" => post(atlas, path, body),
        _ => Ok(not_found()),
    };
    result.unwrap_or_else(|response| response)
}

fn post(atlas: &Atlas, path: &str, body: Option<&str>) -> Result<Response, Response> {
    match path {
        "/plan" => Ok(ok(atlas.plan(&decode(
            "Payload",
            body_json(body)?,
            PlannerParams::validate,
        )?))),
        "/plan/tour" => Ok(answer(atlas.tour(&decode(
            "Payload",
            body_json(body)?,
            TourParams::validate,
        )?))),
        _ => Ok(not_found()),
    }
}

fn get(atlas: &Atlas, path: &str, q: &[(String, String)]) -> Result<Response, Response> {
    if let Some(id) = path.strip_prefix("/places/") {
        return Ok(answer(atlas.place(&crate::catalogue::decode_component(id))));
    }
    if let Some(id) = path.strip_prefix("/entities/") {
        return Ok(answer(
            atlas.entity(&crate::catalogue::decode_component(id)),
        ));
    }
    if let Some(layer) = path
        .strip_prefix("/layers/")
        .and_then(|rest| rest.strip_suffix("/features"))
    {
        return Ok(ok(
            atlas.layer_features(&crate::catalogue::decode_component(layer))
        ));
    }
    let response = match path {
        "/overview" => ok(atlas.overview()),
        "/catalog" => ok(atlas.catalog()),
        "/types" => ok(atlas.types()),
        "/search" => ok(atlas.search(&from_query::<SearchParams>(
            q,
            SEARCH,
            &["q"],
            nest_near,
            SearchParams::validate,
        )?)),
        "/nearby" => ok(atlas.nearby(&from_query::<NearbyParams>(
            q,
            NEARBY,
            &["x", "y"],
            same,
            NearbyParams::validate,
        )?)),
        "/suggest" => ok(atlas.suggest(&from_query::<SuggestParams>(
            q,
            SUGGEST,
            &["goal"],
            nest_near,
            SuggestParams::validate,
        )?)),
        "/vehicles" => ok(atlas.vehicles(&from_query::<VehicleParams>(
            q,
            VEHICLES,
            &[],
            nest_near,
            VehicleParams::validate,
        )?)),
        "/weapons" => ok(atlas.weapons(&from_query::<WeaponParams>(
            q,
            WEAPONS,
            &[],
            nest_near,
            WeaponParams::validate,
        )?)),
        "/wildlife" => ok(atlas.wildlife(&from_query::<SpeciesParams>(
            q,
            WILDLIFE,
            &[],
            nest_near,
            SpeciesParams::validate,
        )?)),
        "/area" => ok(atlas.area(&from_query::<AreaParams>(
            q,
            AREA,
            &["x", "y"],
            same,
            AreaParams::validate,
        )?)),
        "/regions" => ok(atlas.regions(regions_query(q)?)),
        "/route" => answer(atlas.route(&from_query::<RouteParams>(
            q,
            ROUTE,
            &["fromX", "fromY", "toX", "toY"],
            route_shape,
            RouteParams::validate,
        )?)),
        "/entities" => ok(atlas.entities(&from_query::<EntityQuery>(
            q,
            ENTITIES,
            &[],
            same,
            EntityQuery::validate,
        )?)),
        "/plan" => ok(atlas.plan(&from_query::<PlannerParams>(
            q,
            PLAN,
            &["goal"],
            plan_shape,
            PlannerParams::validate,
        )?)),
        "/plan/tour" => answer(atlas.tour(&tour_query(q)?)),
        _ => not_found(),
    };
    Ok(response)
}
