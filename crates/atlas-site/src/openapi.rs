//! The OpenAPI 3.1 document and a static `/api/docs` page made from it.
//!
//! `assets/openapi.json` is the document the TypeScript server generated
//! from `LeonidaApi` (`OpenApi.fromApi`), served unchanged. Edit it with the
//! routes in `atlas-core::api` when `/api` grows.

use crate::render::{Block, Doc};
use atlas_core::catalogue::SITE;
use serde_json::Value;

const DOCUMENT: &str = include_str!("../assets/openapi.json");

const METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

pub fn document() -> Value {
    serde_json::from_str(DOCUMENT).expect("assets/openapi.json is valid JSON")
}

/// The document as `/api/openapi.json` served it: compact, byte for byte.
pub fn compact() -> &'static str {
    DOCUMENT.trim_end()
}

/// Every published `(METHOD, path)`.
pub fn operations(doc: &Value) -> Vec<(String, String)> {
    let Some(paths) = doc["paths"].as_object() else {
        return vec![];
    };
    paths
        .iter()
        .flat_map(|(path, item)| {
            let methods = item
                .as_object()
                .map(|m| {
                    m.keys()
                        .filter(|k| METHODS.contains(&k.as_str()))
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            methods
                .into_iter()
                .map(move |m| (m.to_uppercase(), path.clone()))
        })
        .collect()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn allowed(schema: &Value) -> String {
    schema["enum"]
        .as_array()
        .map_or_else(String::new, |values| {
            values
                .iter()
                .map(|v| {
                    format!(
                        "`{}`",
                        v.as_str().map_or_else(|| v.to_string(), str::to_owned)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        })
}

fn parameter_row(p: &Value) -> Vec<String> {
    let description = [text(&p["description"]), text(&p["schema"]["description"])]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let required = if p["required"].as_bool() == Some(true) {
        "yes"
    } else {
        "no"
    };
    vec![
        format!("`{}`", text(&p["name"])),
        text(&p["in"]),
        required.into(),
        allowed(&p["schema"]),
        description,
    ]
}

fn operation_blocks(method: &str, path: &str, op: &Value) -> Vec<Block> {
    let mut blocks = vec![Block::H2(format!("{method} {path}"))];
    let about = [text(&op["summary"]), text(&op["description"])]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if !about.is_empty() {
        blocks.push(Block::P(about));
    }
    let params = op["parameters"].as_array().cloned().unwrap_or_default();
    if !params.is_empty() {
        blocks.push(Block::Table {
            head: ["Parameter", "In", "Required", "Allowed", "Description"]
                .map(String::from)
                .to_vec(),
            rows: params.iter().map(parameter_row).collect(),
        });
    }
    if op.get("requestBody").is_some() {
        blocks.push(Block::P(
            "Takes a JSON body; its schema is in [/openapi.json](/openapi.json).".into(),
        ));
    }
    let statuses = op["responses"]
        .as_object()
        .map(|r| {
            r.keys()
                .map(|s| format!("`{s}`"))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    blocks.push(Block::P(format!(
        "Responses: {statuses}. Response schemas are in [/openapi.json](/openapi.json)."
    )));
    blocks
}

/// `/api/docs`: every operation and its parameters, readable without JavaScript.
pub fn docs_page(doc: &Value) -> Doc {
    let mut blocks = vec![Block::P(
        "The machine-readable description is [/openapi.json](/openapi.json) (also at [/api/openapi.json](/api/openapi.json)). The same operations are MCP tools at `/mcp`; see [/llms.txt](/llms.txt).".into(),
    )];
    for (method, path) in operations(doc) {
        blocks.extend(operation_blocks(
            &method,
            &path,
            &doc["paths"][&path][method.to_lowercase()],
        ));
    }
    Doc {
        title: text(&doc["info"]["title"]),
        description: text(&doc["info"]["description"]),
        canonical: format!("{SITE}/api/docs"),
        blocks,
        json_ld: None,
        alternates: vec![(
            "application/openapi+json".into(),
            "/openapi.json".into(),
            "OpenAPI".into(),
        )],
    }
}
