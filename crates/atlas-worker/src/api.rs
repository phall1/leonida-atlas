//! `/api/*` and its stable alias `/api/v1/*`. Answers come from
//! `atlas_core::api::handle`; this module decides, before the bundle is
//! decoded, whether a request needs it at all: health checks, revalidations
//! (`If-None-Match` → 304) and paths the static site prerenders do not.

use crate::http::{self, Incoming, Reply};
use atlas_core::Atlas;
use serde_json::{Value, json};

/// What an `/api` request needs before it can be answered.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// Answered without the atlas.
    Done(Reply),
    /// Not an engine route: serve the static asset at this path (e.g. a
    /// prerendered `/api/openapi.json` or `/api/docs`), or 404 if there is none.
    Assets,
    /// An engine route: decode the atlas, then call [`answer`].
    Engine,
}

/// The path below `/api` (and `/api/v1`), e.g. `/search`, or `None` outside `/api`.
pub fn sub_path(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/api")?;
    let rest = rest
        .strip_prefix("/v1")
        .filter(|r| r.starts_with('/'))
        .unwrap_or(rest);
    rest.starts_with('/').then_some(rest)
}

/// Every path `atlas_core::api::handle` answers (anything else is its 404).
pub fn is_engine_route(sub: &str) -> bool {
    const EXACT: [&str; 15] = [
        "/overview",
        "/catalog",
        "/types",
        "/search",
        "/nearby",
        "/suggest",
        "/vehicles",
        "/weapons",
        "/wildlife",
        "/area",
        "/regions",
        "/route",
        "/entities",
        "/plan",
        "/plan/tour",
    ];
    if EXACT.contains(&sub) {
        return true;
    }
    let tail = |prefix: &str| {
        sub.strip_prefix(prefix)
            .is_some_and(|rest| !rest.is_empty())
    };
    let layer = sub
        .strip_prefix("/layers/")
        .and_then(|rest| rest.strip_suffix("/features"))
        .is_some_and(|l| !l.is_empty());
    tail("/places/") || tail("/entities/") || layer
}

/// The first step for an `/api` request. `bundle_sha256` is the deployed
/// bundle's hash (from `atlas-version.json`), when known.
pub fn step(request: &Incoming, bundle_sha256: Option<&str>) -> Step {
    let Some(sub) = sub_path(&request.path) else {
        return Step::Assets;
    };
    if sub == "/health" {
        return Step::Done(health());
    }
    if !is_engine_route(sub) {
        return Step::Assets;
    }
    match (request.is_read(), bundle_sha256) {
        (true, Some(sha)) => {
            revalidate(request, &variant_tag(request, sha)).map_or(Step::Engine, Step::Done)
        }
        _ => Step::Engine,
    }
}

fn health() -> Reply {
    Reply::json(200, r#"{"status":"ok"}"#.into()).with("cache-control", "no-store")
}

/// The ETag of this request's representation (errors may be Markdown).
pub fn variant_tag(request: &Incoming, sha: &str) -> String {
    http::etag(sha, http::wants_markdown(request))
}

/// 304 when the client already holds the representation tagged `etag`.
pub fn revalidate(request: &Incoming, etag: &str) -> Option<Reply> {
    http::not_modified(request, etag).then(|| validators(Reply::empty(304), etag, 200))
}

/// Answers an engine route. GET and HEAD answers carry an ETag and may be cached.
pub fn answer(atlas: &Atlas, request: &Incoming, bundle_sha256: Option<&str>) -> Reply {
    let sub = sub_path(&request.path).unwrap_or(&request.path);
    let query = http::query_pairs(&request.query);
    let body = (request.method == "POST").then_some(request.body.as_str());
    let response = atlas_core::api::handle(atlas, &request.method, sub, &query, body);
    if response.status == 404 && response.body == json!({ "_tag": "NotFound" }) {
        return not_found(request);
    }
    let reply = negotiate(request, Reply::json(response.status, response.body_text()));
    match (request.is_read(), bundle_sha256) {
        (true, Some(sha)) => {
            let status = reply.status;
            validators(reply, &variant_tag(request, sha), status)
        }
        _ => reply,
    }
}

fn validators(reply: Reply, etag: &str, status: u16) -> Reply {
    let max_age = if status < 400 {
        "public, max-age=300"
    } else {
        "public, max-age=60"
    };
    reply
        .with("etag", etag)
        .with("cache-control", max_age)
        .with("vary", "Accept")
}

/// The TypeScript site's 404 for anything it did not know.
pub fn not_found(request: &Incoming) -> Reply {
    let path =
        sub_path(&request.path).map_or_else(|| request.path.clone(), |sub| format!("/api{sub}"));
    let body = json!({ "_tag": "NotFound", "path": http::percent_decode(&path), "hint": "See /llms.txt for what exists." });
    negotiate(
        request,
        Reply::json(404, atlas_core::wire::to_js_json(&body)),
    )
    .with("cache-control", "public, max-age=60")
}

/// Errors become Markdown when the client asks for it; answers stay JSON.
pub fn negotiate(request: &Incoming, reply: Reply) -> Reply {
    if reply.status < 400 || !http::wants_markdown(request) {
        return reply;
    }
    let Ok(Value::Object(fields)) = serde_json::from_str::<Value>(&reply.body) else {
        return reply;
    };
    let title = fields
        .get("_tag")
        .and_then(Value::as_str)
        .unwrap_or("Error");
    let mut text = format!("# {title}\n\nHTTP {}.\n\n", reply.status);
    for (key, value) in fields.iter().filter(|(key, _)| key.as_str() != "_tag") {
        let value = value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_owned);
        text.push_str(&format!("- **{key}**: {value}\n"));
    }
    reply.with("content-type", http::MARKDOWN).body(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "8846cf636ecb68dd47b81c64c1336dd5f91c09fad207053ff1cc09ca9b819050";

    fn request(method: &str, path: &str, headers: &[(&str, &str)]) -> Incoming {
        let headers = headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Incoming {
            method: method.into(),
            path: path.into(),
            headers,
            ..Incoming::default()
        }
    }

    #[test]
    fn sub_paths_accept_the_v1_alias() {
        assert_eq!(sub_path("/api/search"), Some("/search"));
        assert_eq!(sub_path("/api/v1/search"), Some("/search"));
        assert_eq!(sub_path("/api/v1"), Some("/v1"));
        assert_eq!(sub_path("/apix"), None);
        assert_eq!(sub_path("/mcp"), None);
    }

    #[test]
    fn engine_routes_match_atlas_core() {
        for sub in [
            "/search",
            "/plan/tour",
            "/places/abc",
            "/entities/vehicle:thrax",
            "/layers/collectibles/features",
            "/entities",
        ] {
            assert!(is_engine_route(sub), "{sub}");
        }
        for sub in [
            "/docs",
            "/openapi.json",
            "/places/",
            "/layers//features",
            "/layers/x",
            "/health",
            "/nope",
        ] {
            assert!(!is_engine_route(sub), "{sub}");
        }
    }

    #[test]
    fn health_and_static_paths_never_need_the_atlas() {
        let Step::Done(reply) = step(&request("GET", "/api/v1/health", &[]), None) else {
            panic!("health")
        };
        assert_eq!(
            (reply.status, reply.body.as_str()),
            (200, r#"{"status":"ok"}"#)
        );
        assert_eq!(
            step(&request("GET", "/api/docs", &[]), Some(SHA)),
            Step::Assets
        );
        assert_eq!(
            step(&request("GET", "/api/openapi.json", &[]), Some(SHA)),
            Step::Assets
        );
        assert_eq!(
            step(&request("GET", "/api/search", &[]), Some(SHA)),
            Step::Engine
        );
    }

    #[test]
    fn a_matching_etag_is_a_304_without_the_atlas() {
        let tag = http::etag(SHA, false);
        let Step::Done(reply) = step(
            &request("GET", "/api/v1/types", &[("if-none-match", &tag)]),
            Some(SHA),
        ) else {
            panic!("304")
        };
        assert_eq!(reply.status, 304);
        assert_eq!(reply.header("etag"), Some(tag.as_str()));
        assert!(reply.body.is_empty());
        assert_eq!(
            step(
                &request("GET", "/api/places/nope", &[("if-none-match", "*")]),
                Some(SHA)
            ),
            Step::Engine
        );
        // The Markdown variant has its own tag; POST never revalidates; unknown data version never matches.
        assert_eq!(
            step(
                &request(
                    "GET",
                    "/api/types",
                    &[("if-none-match", &tag), ("accept", "text/markdown")]
                ),
                Some(SHA)
            ),
            Step::Engine
        );
        assert_eq!(
            step(
                &request("POST", "/api/plan", &[("if-none-match", &tag)]),
                Some(SHA)
            ),
            Step::Engine
        );
        assert_eq!(
            step(
                &request("GET", "/api/types", &[("if-none-match", &tag)]),
                None
            ),
            Step::Engine
        );
    }

    #[test]
    fn not_found_matches_the_typescript_site() {
        let reply = not_found(&request("GET", "/api/v1/n%C3%B6pe", &[]));
        assert_eq!(reply.status, 404);
        assert_eq!(
            reply.body,
            r#"{"_tag":"NotFound","path":"/api/nöpe","hint":"See /llms.txt for what exists."}"#
        );
        assert_eq!(reply.header("cache-control"), Some("public, max-age=60"));
    }

    #[test]
    fn errors_turn_into_markdown_on_request() {
        let md = not_found(&request("GET", "/api/nope", &[("accept", "text/markdown")]));
        assert_eq!(md.header("content-type"), Some(http::MARKDOWN));
        assert!(
            md.body
                .starts_with("# NotFound\n\nHTTP 404.\n\n- **path**: /api/nope\n"),
            "{}",
            md.body
        );
        let ok = negotiate(
            &request("GET", "/api/types", &[("accept", "text/markdown")]),
            Reply::json(200, "{}".into()),
        );
        assert_eq!(ok.header("content-type"), Some(http::JSON));
    }
}
