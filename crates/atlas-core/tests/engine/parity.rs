//! Every request in `tests/fixtures/parity.json` serialises to the same
//! bytes the TypeScript engine answered (sha256 of `JSON.stringify`, which
//! `wire::to_js_json` reproduces).
//! The fixture records the retired TypeScript engine's answers, except case #461 (a collectibles
//! plan with straight-line metres): Bun took those from the platform `hypot`, whose last bit
//! differs between macOS, Linux and wasm, so it is pinned to `geo::hypot`, which is the same
//! everywhere.
//! it cannot be regenerated, so the test skips once the data changes.

use crate::{atlas, read};
use atlas_core::{Atlas, QueryError};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn ok<T: Serialize>(value: T) -> Value {
    json!({ "ok": value })
}

fn answer<T: Serialize>(result: Result<T, QueryError>) -> Value {
    match result {
        Ok(value) => ok(value),
        Err(error) => json!({ "err": error }),
    }
}

fn parse<T: serde::de::DeserializeOwned>(params: &Value) -> T {
    serde_json::from_value(params.clone()).expect("fixture params decode")
}

fn run(a: &Atlas, op: &str, p: &Value) -> Value {
    let text = p.as_str();
    match op {
        "overview" => ok(a.overview()),
        "catalog" => ok(a.catalog()),
        "types" => ok(a.types()),
        "search" => ok(a.search(&parse(p))),
        "suggest" => ok(a.suggest(&parse(p))),
        "nearby" => ok(a.nearby(&parse(p))),
        "place" => answer(a.place(text.unwrap_or(""))),
        "vehicles" => ok(a.vehicles(&parse(p))),
        "weapons" => ok(a.weapons(&parse(p))),
        "wildlife" => ok(a.wildlife(&parse(p))),
        "area" => ok(a.area(&parse(p))),
        "regions" => ok(a.regions(text)),
        "route" => answer(a.route(&parse(p))),
        "entities" => ok(a.entities(&parse(p))),
        "entity" => answer(a.entity(text.unwrap_or(""))),
        "layerFeatures" => ok(a.layer_features(text.unwrap_or("")).features),
        "plan" => ok(a.plan(&parse(p))),
        "tour" => answer(a.tour(&parse(p))),
        _ => panic!("unknown op {op}"),
    }
}

#[test]
fn every_answer_matches_the_typescript_engine_byte_for_byte() {
    let fixture: Value =
        serde_json::from_str(include_str!("../fixtures/parity.json")).expect("parity.json");
    let pinned = (
        fixture["data"]["atlas"].as_str(),
        fixture["data"]["roads"].as_str(),
    );
    if pinned
        != (
            Some(sha(&read("atlas.json")).as_str()),
            Some(sha(&read("roads.json")).as_str()),
        )
    {
        eprintln!("parity.json was made from other data; regenerate it to compare (skipped)");
        return;
    }
    let mut failures = Vec::new();
    let cases = fixture["cases"].as_array().expect("cases");
    for (i, case) in cases.iter().enumerate() {
        let op = case["op"].as_str().expect("op");
        let params = case.get("params").cloned().unwrap_or(Value::Null);
        let body = atlas_core::wire::to_js_json(&run(atlas(), op, &params));
        if sha(body.as_bytes()) != case["sha256"] {
            failures.push(format!("#{i} {op} {params}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}
