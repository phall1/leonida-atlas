//! The 17 MCP tools: their descriptions and schemas (as `tools/list`
//! serves them today) and one dispatcher, so a host serves MCP with no
//! logic of its own.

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
use crate::queries::{QueryError, parse};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;

/// One tool as `tools/list` describes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    pub name: String,
    pub title: String,
    pub description: String,
    pub input_schema: Value,
    pub output_schema: Value,
    pub annotations: Value,
}

/// Every tool, in the order `tools/list` lists them.
pub fn tools() -> &'static [Tool] {
    static TOOLS: OnceLock<Vec<Tool>> = OnceLock::new();
    TOOLS.get_or_init(|| {
        serde_json::from_str(include_str!("tools.json")).expect("tools.json is valid")
    })
}

/// Why a tool call failed.
#[derive(Clone, Debug, PartialEq)]
pub enum ToolError {
    UnknownTool(String),
    /// The arguments did not match the input schema.
    InvalidArguments(String),
    /// The query failed; the value is the API's tagged error body.
    Failure(Value),
}

impl std::fmt::Display for ToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ToolError::UnknownTool(name) => write!(f, "unknown tool {name}"),
            ToolError::InvalidArguments(message) => write!(f, "invalid arguments: {message}"),
            ToolError::Failure(body) => write!(f, "{body}"),
        }
    }
}

impl std::error::Error for ToolError {}

impl From<QueryError> for ToolError {
    fn from(error: QueryError) -> ToolError {
        ToolError::Failure(serde_json::to_value(error).unwrap_or(Value::Null))
    }
}

fn args<T: DeserializeOwned>(value: Value) -> Result<T, ToolError> {
    let value = if value.is_null() {
        Value::Object(Default::default())
    } else {
        value
    };
    parse(value).map_err(ToolError::InvalidArguments)
}

fn checked<T: DeserializeOwned>(
    value: Value,
    validate: impl Fn(&T) -> Result<(), String>,
) -> Result<T, ToolError> {
    let parsed = args(value)?;
    validate(&parsed).map_err(ToolError::InvalidArguments)?;
    Ok(parsed)
}

fn json<T: Serialize>(value: T) -> Result<Value, ToolError> {
    serde_json::to_value(value).map_err(|e| ToolError::Failure(Value::String(e.to_string())))
}

#[derive(Deserialize)]
struct Id {
    id: String,
}

#[derive(Deserialize)]
struct Query {
    #[serde(default)]
    q: Option<String>,
}

impl Query {
    fn validate(&self) -> Result<(), String> {
        crate::queries::check_words("q", self.q.as_deref())
    }
}

/// Runs a tool. The result is the tool's structured content.
pub fn call(atlas: &Atlas, name: &str, arguments: Value) -> Result<Value, ToolError> {
    match name {
        "plan_player_state" => json(atlas.plan(&checked(arguments, PlannerParams::validate)?)),
        "plan_tour" => json(atlas.tour(&checked(arguments, TourParams::validate)?)?),
        "list_entity_types" => json(atlas.types()),
        "find_entities" => json(atlas.entities(&checked(arguments, EntityQuery::validate)?)),
        "get_entity" => json(atlas.entity(&args::<Id>(arguments)?.id)?),
        "suggest" => json(atlas.suggest(&checked(arguments, SuggestParams::validate)?)),
        "search_places" => json(atlas.search(&checked(arguments, SearchParams::validate)?)),
        "nearby" => json(atlas.nearby(&checked(arguments, NearbyParams::validate)?)),
        "get_place" => json(atlas.place(&args::<Id>(arguments)?.id)?),
        "find_vehicles" => json(atlas.vehicles(&checked(arguments, VehicleParams::validate)?)),
        "find_weapons" => json(atlas.weapons(&checked(arguments, WeaponParams::validate)?)),
        "find_wildlife" => json(atlas.wildlife(&checked(arguments, SpeciesParams::validate)?)),
        "describe_area" => json(atlas.area(&checked(arguments, AreaParams::validate)?)),
        "find_regions" => json(atlas.regions(checked(arguments, Query::validate)?.q.as_deref())),
        "plan_route" => json(atlas.route(&checked(arguments, RouteParams::validate)?)?),
        "overview" => json(atlas.overview()),
        "list_categories" => json(atlas.catalog()),
        _ => Err(ToolError::UnknownTool(name.to_owned())),
    }
}
