//! Ported from test/atlas.test.ts ("HTTP and MCP"), over `api::handle` and `tools::call`.

use crate::atlas;
use atlas_core::api::{Response, handle};
use atlas_core::tools::{ToolError, call, tools};
use serde_json::{Value, json};

fn get(path: &str, query: &[(&str, &str)]) -> Response {
    let pairs: Vec<(String, String)> = query
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    handle(atlas(), "GET", path, &pairs, None)
}

fn post(path: &str, body: &Value) -> Response {
    handle(atlas(), "POST", path, &[], Some(&body.to_string()))
}

#[test]
fn the_api_serves_typed_json_and_typed_errors() {
    let ok = get("/search", &[("q", "pay n spray"), ("limit", "2")]);
    assert_eq!(ok.status, 200);
    assert_eq!(ok.body["hits"].as_array().map(Vec::len), Some(2));
    let missing = get("/places/nope", &[]);
    assert_eq!(missing.status, 404);
    assert_eq!(missing.body["_tag"], "PlaceNotFound");
    let bad = get("/nearby", &[("x", "abc"), ("y", "1")]);
    assert_eq!(bad.status, 400);
    assert_eq!(bad.body["_tag"], "BadRequest");
    assert_eq!(bad.body["part"], "Query");
    assert_eq!(get("/v1/overview", &[]).status, 200);
    assert_eq!(get("/no/such/path", &[]).status, 404);
}

#[test]
fn a_bad_query_is_a_json_400_naming_the_problem() {
    let bad = get("/entities", &[("limit", "500")]);
    assert_eq!(bad.status, 400);
    assert_eq!(bad.body["_tag"], "BadRequest");
    assert_eq!(bad.body["part"], "Query");
    assert!(bad.body["message"].as_str().unwrap_or("").contains("limit"));
}

fn rejects(path: &str, query: &[(&str, &str)], field: &str) {
    let reply = get(path, query);
    assert_eq!(
        (reply.status, &reply.body["_tag"]),
        (400, &json!("BadRequest")),
        "{path} {field}"
    );
    assert!(
        reply.body["message"]
            .as_str()
            .unwrap_or("")
            .starts_with(field),
        "{path}: {}",
        reply.body["message"]
    );
}

#[test]
fn long_text_is_refused_before_any_matching() {
    let long = "a".repeat(201);
    let wordy = "fast red car boat plane bike gun store bank";
    for (path, field) in [
        ("/search", "q"),
        ("/suggest", "goal"),
        ("/vehicles", "q"),
        ("/weapons", "q"),
        ("/wildlife", "q"),
        ("/regions", "q"),
        ("/entities", "q"),
    ] {
        rejects(path, &[(field, &long)], field);
        rejects(path, &[(field, wordy)], field);
    }
    for field in ["where", "fields", "has", "sort", "completedMission"] {
        rejects("/entities", &[(field, &long)], field);
    }
    assert_eq!(get("/entities", &[("q", &"a".repeat(200))]).status, 200);
    assert_eq!(
        get("/search", &[("q", "where is the bank in vice city")]).status,
        200
    );
    assert!(matches!(
        call(atlas(), "search_places", json!({ "q": long })),
        Err(ToolError::InvalidArguments(_))
    ));
    assert!(matches!(
        call(atlas(), "find_regions", json!({ "q": long })),
        Err(ToolError::InvalidArguments(_))
    ));
}

#[test]
fn offsets_are_bounded_and_never_wrap() {
    rejects("/entities", &[("offset", "1000001")], "offset");
    let page = get("/entities", &[("offset", "1000000"), ("limit", "100")]);
    assert_eq!(page.status, 200);
    assert_eq!(page.body["items"], json!([]));
    assert!(page.body.get("nextOffset").is_none());
}

#[test]
fn coordinates_must_be_finite_and_near_leonida() {
    rejects("/nearby", &[("x", "1e300"), ("y", "0")], "x");
    rejects("/area", &[("x", "0"), ("y", "-100001")], "y");
    rejects(
        "/route",
        &[
            ("fromX", "0"),
            ("fromY", "0"),
            ("toX", "1e300"),
            ("toY", "0"),
        ],
        "to.x",
    );
    let far = json!({ "from": { "x": 0, "y": 0 }, "to": { "x": 1e300, "y": 1e300 } });
    assert!(matches!(
        call(atlas(), "plan_route", far),
        Err(ToolError::InvalidArguments(_))
    ));
    // Inside the bound but off every road: a typed failure, not a panic.
    let off = get(
        "/route",
        &[
            ("fromX", "0"),
            ("fromY", "0"),
            ("toX", "99000"),
            ("toY", "99000"),
        ],
    );
    assert_eq!(off.status, 422);
}

fn sum(plan: &Value, key: &str) -> f64 {
    let activities = plan["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["kind"] == "gross-takes")
        .unwrap()["candidates"]
        .as_array()
        .unwrap();
    plan["campaign"]["stages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|stage| {
            let record = activities.iter().find(|c| c["id"] == stage["id"]).unwrap();
            assert_eq!(stage["url"], record["url"]);
            let payout = record["facts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["key"] == key)
                .unwrap();
            assert!(payout["source"].as_str().is_some_and(|s| !s.is_empty()));
            payout["value"].as_f64().unwrap()
        })
        .sum()
}

#[test]
fn chapter_planning_agrees_over_get_and_post_and_invalid_states_are_client_errors() {
    let plan_post = |chapter: i64| {
        post(
            "/plan",
            &json!({ "goal": "chapter-plan", "state": { "chapter": chapter } }),
        )
    };
    let basic = get("/plan", &[("chapter", "4"), ("goal", "chapter-plan")]);
    let full = plan_post(4);
    assert_eq!(basic.status, 200);
    assert_eq!(full.status, 200);
    assert_eq!(basic.body, full.body);
    let plan = &basic.body;
    let campaign = &plan["campaign"];
    assert!(campaign["stages"].as_array().unwrap().len() > 1);
    assert_eq!(
        campaign["gross"]["minimum"].as_f64(),
        Some(sum(plan, "payoutMin"))
    );
    assert_eq!(
        campaign["gross"]["maximum"].as_f64(),
        Some(sum(plan, "payoutMax"))
    );
    assert!(campaign["net"].is_null());
    assert!(campaign["moneyPerHour"].is_null());
    let three = plan_post(3).body;
    let vaults: Vec<&Value> = campaign["stages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["id"])
        .collect();
    assert!(
        !three["campaign"]["stages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| vaults.contains(&&s["id"]))
    );
    assert_eq!(plan_post(-1).status, 400);
    assert_eq!(
        get("/plan", &[("chapter", "3"), ("goal", "bogus")]).status,
        400
    );
    assert_eq!(
        handle(atlas(), "POST", "/plan", &[], Some("{not json")).body["part"],
        "Payload"
    );
}

#[test]
fn tour_requests_resolve_place_links_over_get_and_post_and_preserve_typed_failures() {
    let stop_ids = json!([
        "place:gtavimap:mural_1010_01",
        "place:gtavimap:mural_1010_02"
    ]);
    let params = json!({ "from": { "x": 1400, "y": 2800 }, "stopIds": stop_ids, "foundIds": ["place:gtavimap:mural_1010_01"] });
    let result = post("/plan/tour", &params);
    assert_eq!(result.status, 200);
    assert_eq!(result.body["status"], "estimated");
    assert_eq!(
        result.body["stops"][0]["url"],
        "https://gta.phall.io/places/gtavimap:mural_1010_02"
    );
    let via_get = get("/plan/tour", &[("request", &params.to_string())]);
    assert_eq!(via_get.body, result.body);
    let mut missing = params.clone();
    missing["stopIds"] = json!(["missing"]);
    assert_eq!(post("/plan/tour", &missing).status, 404);
    let mut too_many = params.clone();
    too_many["stopIds"] = json!(vec!["missing"; 9]);
    assert_eq!(post("/plan/tour", &too_many).status, 400);
}

#[test]
fn mcp_lists_every_tool_and_answers_a_call() {
    let mut names: Vec<&str> = tools().iter().map(|t| t.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "describe_area",
            "find_entities",
            "find_regions",
            "find_vehicles",
            "find_weapons",
            "find_wildlife",
            "get_entity",
            "get_place",
            "list_categories",
            "list_entity_types",
            "nearby",
            "overview",
            "plan_player_state",
            "plan_route",
            "plan_tour",
            "search_places",
            "suggest"
        ]
    );
    let text = |name: &str, args: Value| call(atlas(), name, args).expect(name).to_string();
    assert!(
        text(
            "find_entities",
            json!({ "type": "vehicle", "where": "mapGroups=Hyper", "limit": 5 })
        )
        .contains("Thrax")
    );
    assert!(
        text(
            "plan_player_state",
            json!({ "state": { "chapter": 3 }, "goal": "chapter-plan" })
        )
        .contains("vehicle:thrax")
    );
    let tour = text(
        "plan_tour",
        json!({ "from": { "x": 1400, "y": 2800 }, "stopIds": ["gtavimap:mural_1010_01"] }),
    );
    assert!(tour.contains("https://gta.phall.io/places/gtavimap:mural_1010_01"));
    assert!(text("find_vehicles", json!({ "q": "infernus", "limit": 1 })).contains("Infernus"));
    for tool in tools() {
        if tool.input_schema["required"]
            .as_array()
            .is_none_or(Vec::is_empty)
        {
            assert!(
                call(atlas(), &tool.name, json!({})).is_ok(),
                "{} answers with no arguments",
                tool.name
            );
        }
    }
}

#[test]
fn tool_errors_are_typed() {
    assert_eq!(
        call(atlas(), "nope", json!({})),
        Err(ToolError::UnknownTool("nope".into()))
    );
    assert!(matches!(
        call(atlas(), "find_entities", json!({ "limit": 500 })),
        Err(ToolError::InvalidArguments(_))
    ));
    assert!(matches!(
        call(atlas(), "nearby", json!({ "x": "a" })),
        Err(ToolError::InvalidArguments(_))
    ));
    match call(atlas(), "get_place", json!({ "id": "nope" })) {
        Err(ToolError::Failure(body)) => {
            assert_eq!(body, json!({ "_tag": "PlaceNotFound", "id": "nope" }))
        }
        other => panic!("{other:?}"),
    }
}
