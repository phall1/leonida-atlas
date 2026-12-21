//! The site routes no static file can answer: place pages (`/places/<id>`,
//! rendered by `atlas_site::page`), A2A (`/a2a`) and agent search
//! (`/.well-known/search?q=`). Same shapes as `src/server/Site.ts`.

use crate::api::{self, Step};
use crate::http::{self, Incoming, Reply};
use atlas_core::Atlas;
use atlas_core::catalogue::{SITE, decode_component, place_url};
use atlas_core::queries::entities::{EntityPage, EntityQuery};
use atlas_core::queries::search::{SearchParams, SearchResult};
use serde_json::{Value, json};

const PAGE_CACHE: &str = "public, max-age=300";
const HTML: &str = "text/html; charset=utf-8";

/// True for the paths this module answers.
pub fn owns(path: &str) -> bool {
    path == "/a2a"
        || path == "/.well-known/search"
        || path
            .strip_prefix("/places/")
            .is_some_and(|id| !id.is_empty())
}

/// The first step: answers that need no atlas, or a 304.
pub fn step(request: &Incoming, bundle_sha256: Option<&str>) -> Step {
    match (request.path.as_str(), request.method.as_str()) {
        ("/a2a", "GET" | "HEAD") => Step::Done(agent_card()),
        ("/a2a", "POST") => {
            a2a_query(request).map_or_else(|reply| Step::Done(*reply), |_| Step::Engine)
        }
        ("/a2a", _) => Step::Done(http::method_not_allowed("GET, HEAD, POST")),
        (_, "GET" | "HEAD")
            if search_query(request).is_none() && request.path == "/.well-known/search" =>
        {
            Step::Done(search_usage())
        }
        (_, "GET" | "HEAD") => bundle_sha256
            .and_then(|sha| api::revalidate(request, &variant_tag(request, sha)))
            .map_or(Step::Engine, Step::Done),
        _ => Step::Done(http::method_not_allowed("GET, HEAD")),
    }
}

/// Whether the reply is Markdown: a `.md` path, or `Accept: text/markdown` on a page.
pub fn markdown(request: &Incoming) -> bool {
    request.path.starts_with("/places/")
        && (request.path.ends_with(".md") || http::wants_markdown(request))
}

/// The ETag of this request's representation.
pub fn variant_tag(request: &Incoming, sha: &str) -> String {
    http::etag(sha, markdown(request))
}

/// Answers with the atlas. `nonce` becomes the A2A message id.
pub fn answer(
    atlas: &Atlas,
    request: &Incoming,
    bundle_sha256: Option<&str>,
    nonce: &str,
) -> Reply {
    let reply = match request.path.as_str() {
        "/a2a" => return a2a(atlas, request, nonce),
        "/.well-known/search" => search(atlas, request),
        _ => place(atlas, request),
    };
    match bundle_sha256 {
        Some(sha) if reply.status < 400 => reply.with("etag", &variant_tag(request, sha)),
        _ => reply,
    }
}

fn place(atlas: &Atlas, request: &Incoming) -> Reply {
    let Some(page) = atlas_site::page(atlas, &request.path) else {
        let path = http::percent_decode(&request.path);
        let body = json!({ "_tag": "NotFound", "path": path, "hint": "Place ids come from /api/search or /categories/{id}." });
        return Reply::json(404, atlas_core::wire::to_js_json(&body))
            .with("cache-control", "public, max-age=60");
    };
    let raw = request.path.trim_start_matches("/places/");
    let canonical = place_url(&decode_component(raw.strip_suffix(".md").unwrap_or(raw)));
    let reply = Reply::empty(200)
        .with("cache-control", PAGE_CACHE)
        .with("vary", "Accept");
    if markdown(request) {
        let link = format!("<{canonical}>; rel=\"canonical\"");
        let tokens = token_estimate(&page.markdown).to_string();
        return reply
            .with("content-type", http::MARKDOWN)
            .with("link", &link)
            .with("x-markdown-tokens", &tokens)
            .body(page.markdown);
    }
    let link = format!("<{canonical}.md>; rel=\"alternate\"; type=\"text/markdown\"");
    reply
        .with("content-type", HTML)
        .with("link", &link)
        .body(page.html)
}

/// `Math.ceil(text.length / 4)`, with JavaScript's UTF-16 length.
fn token_estimate(text: &str) -> usize {
    text.encode_utf16().count().div_ceil(4)
}

fn agent_card() -> Reply {
    let body = atlas_site::json::pretty(&atlas_site::discovery::agent_card());
    Reply::json(200, body).with("cache-control", PAGE_CACHE)
}

/// `q` from the query string, trimmed; `None` when empty.
fn search_query(request: &Incoming) -> Option<String> {
    let pairs = http::query_pairs(&request.query);
    let q = pairs
        .into_iter()
        .find(|(k, _)| k == "q")
        .map(|(_, v)| v.trim().to_owned())?;
    (!q.is_empty()).then_some(q)
}

fn search_usage() -> Reply {
    Reply::json(
        400,
        r#"{"_tag":"BadRequest","hint":"Pass ?q=<words>, e.g. /.well-known/search?q=hypercar"}"#
            .into(),
    )
}

fn entities(atlas: &Atlas, q: &str, limit: u32) -> EntityPage {
    let query: EntityQuery =
        serde_json::from_value(json!({ "q": q, "limit": limit })).expect("a valid entity query");
    atlas.entities(&query)
}

fn places(atlas: &Atlas, q: &str, limit: u32) -> SearchResult {
    let query: SearchParams =
        serde_json::from_value(json!({ "q": q, "limit": limit })).expect("a valid search");
    atlas.search(&query)
}

fn search(atlas: &Atlas, request: &Incoming) -> Reply {
    let Some(q) = search_query(request) else {
        return search_usage();
    };
    let (records, found) = (entities(atlas, &q, 15), places(atlas, &q, 10));
    let mut lines = vec![
        format!("# Search results for: \"{}\"", q.replace('"', "'")),
        String::new(),
        format!(
            "{} records and {} places match. Each result links its canonical page; add `.md` for Markdown or use /api/entities?q= for JSON with every fact's status and source.",
            records.total, found.total
        ),
        String::new(),
    ];
    if !records.items.is_empty() {
        lines.extend(["## Records".to_owned(), String::new()]);
        lines.extend(records.items.iter().map(|e| {
            format!(
                "- [{}]({}) ({}, {}): {}",
                e.name, e.url, e.kind, e.verification, e.summary
            )
        }));
        lines.push(String::new());
    }
    if !found.hits.is_empty() {
        lines.extend(["## Places".to_owned(), String::new()]);
        lines.extend(found.hits.iter().map(|h| {
            let area = if h.place.area.is_empty() {
                "Leonida".to_owned()
            } else {
                h.place.area.join(", ")
            };
            format!(
                "- [{}]({}) ({}, {area})",
                h.place.name,
                place_url(&h.place.id),
                h.category_name
            )
        }));
        lines.push(String::new());
    }
    if records.items.is_empty() && found.hits.is_empty() {
        lines.extend([
            "Nothing matches. Try fewer or different words, or see /llms.txt.".to_owned(),
            String::new(),
        ]);
    }
    let body = lines.join("\n");
    let tokens = token_estimate(&body).to_string();
    Reply::empty(200)
        .with("content-type", http::MARKDOWN)
        .with("cache-control", PAGE_CACHE)
        .with("accept-query", "q")
        .with("x-markdown-tokens", &tokens)
        .body(body)
}

/// A2A JSON-RPC: `message/send` (0.3) and `SendMessage` (1.0). Deterministic search, no model.
struct A2a {
    id: Value,
    method: String,
    q: String,
}

fn a2a_reply(id: &Value, payload: (&str, Value)) -> Reply {
    let mut body = json!({ "jsonrpc": "2.0", "id": id });
    body[payload.0] = payload.1;
    Reply::json(200, atlas_core::wire::to_js_json(&body))
}

fn a2a_error(id: &Value, code: i64, message: &str) -> Box<Reply> {
    Box::new(a2a_reply(
        id,
        ("error", json!({ "code": code, "message": message })),
    ))
}

/// The search an A2A request asks for, or the error reply.
fn a2a_query(request: &Incoming) -> Result<A2a, Box<Reply>> {
    let body: Value = serde_json::from_str(&request.body).unwrap_or(Value::Null);
    let id = match body.get("id") {
        Some(id) if !id.is_null() => id.clone(),
        _ => Value::Null,
    };
    let Some(method) = body.get("method").and_then(Value::as_str) else {
        return Err(a2a_error(&id, -32600, "Invalid JSON-RPC request"));
    };
    if method != "message/send" && method != "SendMessage" {
        return Err(a2a_error(
            &id,
            -32601,
            &format!("Method not found: {method}. Supported: message/send, SendMessage."),
        ));
    }
    let parts = body
        .pointer("/params/message/parts")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let words: Vec<&str> = parts
        .iter()
        .map(|p| p.get("text").and_then(Value::as_str).unwrap_or(""))
        .collect();
    let q = words.join(" ").trim().to_owned();
    if q.is_empty() {
        return Err(a2a_error(
            &id,
            -32602,
            "Send a text part with the words to search for.",
        ));
    }
    Ok(A2a {
        id,
        method: method.to_owned(),
        q,
    })
}

fn a2a(atlas: &Atlas, request: &Incoming, nonce: &str) -> Reply {
    let query = match a2a_query(request) {
        Ok(query) => query,
        Err(reply) => return *reply,
    };
    let (records, found) = (entities(atlas, &query.q, 10), places(atlas, &query.q, 5));
    let mut lines: Vec<String> = records
        .items
        .iter()
        .map(|e| format!("{} ({}): {} {}", e.name, e.kind, e.summary, e.url))
        .collect();
    lines.extend(found.hits.iter().map(|h| {
        format!(
            "{} ({}, {}): {}",
            h.place.name,
            h.category_name,
            h.place.area.join(", "),
            place_url(&h.place.id)
        )
    }));
    let text = if lines.is_empty() {
        format!("Nothing matches \"{}\". See {SITE}/llms.txt.", query.q)
    } else {
        lines.join("\n")
    };
    let data = json!({
        "entities": records.items.iter().map(|e| json!({ "id": e.id, "name": e.name, "type": e.kind, "url": e.url, "summary": e.summary, "verification": e.verification })).collect::<Vec<_>>(),
        "places": found.hits.iter().map(|h| json!({ "id": h.place.id, "name": h.place.name, "url": place_url(&h.place.id) })).collect::<Vec<_>>(),
    });
    let message = json!({
        "kind": "message",
        "role": "agent",
        "messageId": nonce,
        "parts": [{ "kind": "text", "text": text }, { "kind": "data", "data": data }],
    });
    let result = if query.method == "SendMessage" {
        json!({ "message": message })
    } else {
        message
    };
    a2a_reply(&query.id, ("result", result))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(method: &str, path: &str, query: &str, body: &str) -> Incoming {
        Incoming {
            method: method.into(),
            path: path.into(),
            query: query.into(),
            body: body.into(),
            ..Incoming::default()
        }
    }

    #[test]
    fn owned_paths() {
        assert!(
            owns("/places/gtadb:L12")
                && owns("/places/x.md")
                && owns("/a2a")
                && owns("/.well-known/search")
        );
        assert!(!owns("/places/") && !owns("/places") && !owns("/.well-known/mcp.json"));
    }

    #[test]
    fn a2a_without_the_atlas() {
        let Step::Done(card) = step(&request("GET", "/a2a", "", ""), None) else {
            panic!("card")
        };
        assert!(
            card.body
                .starts_with("{\n  \"protocolVersion\": \"0.3.0\",")
        );
        let reply = |body: &str| match step(&request("POST", "/a2a", "", body), None) {
            Step::Done(reply) => reply.body,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            reply("{bad"),
            r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Invalid JSON-RPC request"}}"#
        );
        assert_eq!(
            reply(r#"{"jsonrpc":"2.0","id":1,"method":"tasks/get"}"#),
            r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32601,"message":"Method not found: tasks/get. Supported: message/send, SendMessage."}}"#
        );
        assert!(
            reply(r#"{"jsonrpc":"2.0","id":1,"method":"message/send","params":{}}"#)
                .contains("-32602")
        );
        let search = r#"{"jsonrpc":"2.0","id":1,"method":"message/send","params":{"message":{"parts":[{"text":"thrax"}]}}}"#;
        assert_eq!(
            step(&request("POST", "/a2a", "", search), None),
            Step::Engine
        );
    }

    #[test]
    fn search_needs_words() {
        let Step::Done(usage) = step(&request("GET", "/.well-known/search", "q=+", ""), None)
        else {
            panic!("usage")
        };
        assert_eq!(
            (usage.status, usage.body.as_str()),
            (
                400,
                r#"{"_tag":"BadRequest","hint":"Pass ?q=<words>, e.g. /.well-known/search?q=hypercar"}"#
            )
        );
        assert_eq!(
            step(
                &request("GET", "/.well-known/search", "q=hypercar", ""),
                None
            ),
            Step::Engine
        );
    }

    #[test]
    fn pages_revalidate_per_representation() {
        let sha = "0123456789abcdef0123";
        let md = request("GET", "/places/a.md", "", "");
        let html = request("GET", "/places/a", "", "");
        assert_ne!(variant_tag(&md, sha), variant_tag(&html, sha));
        let mut cached = html.clone();
        cached
            .headers
            .push(("if-none-match".into(), variant_tag(&html, sha)));
        assert!(matches!(
            step(&cached, Some(sha)),
            Step::Done(Reply { status: 304, .. })
        ));
        // `*` is not a match: the place may not exist, and only the atlas knows.
        let mut any = request("GET", "/places/nope", "", "");
        any.headers.push(("if-none-match".into(), "*".into()));
        assert_eq!(step(&any, Some(sha)), Step::Engine);
        assert_eq!(token_estimate("abcde"), 2);
    }
}
