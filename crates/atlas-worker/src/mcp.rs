//! MCP over Streamable HTTP, one JSON response per POST (no SSE), the way
//! the TypeScript server (`effect/ai` `McpServer`) answered.
//!
//! - `2026-07-28` is stateless: every request names its protocol in
//!   `params._meta` and the `MCP-Protocol-Version`, `Mcp-Method` and (for
//!   `tools/call`) `Mcp-Name` headers. Methods: `server/discover`,
//!   `tools/list`, `tools/call`.
//! - `2025-11-25`, `2025-06-18` and `2025-03-26` start with `initialize`
//!   and send `MCP-Session-Id` afterwards. The Worker keeps no state, so the
//!   session id carries the negotiated version (`<version>.<random>`) and any
//!   well-formed one is accepted. Every tool only reads, so nothing is lost.
//!
//! Only `tools/call` needs the atlas ([`Parsed::needs_atlas`]); discovery,
//! listing and the handshake never decode the bundle. The body is parsed once
//! ([`parse`]) for both that check and the answer.

use crate::http::{Incoming, Reply};
use atlas_core::Atlas;
use atlas_core::tools::{self, Tool, ToolError};
use serde_json::{Map, Value, json};

pub const MODERN: &str = "2026-07-28";
/// Session protocols, newest first; `initialize` falls back to the first.
pub const LEGACY: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
pub const SUPPORTED: [&str; 4] = [MODERN, LEGACY[0], LEGACY[1], LEGACY[2]];

const NAME: &str = "leonida-atlas";
const VERSION: &str = "1.1.0";
const DESCRIPTION: &str = "Leonida Atlas: Open, read-only GTA VI data for agents: every known place in Leonida plus vehicles, robbery targets, missions, chapters, properties and characters, each fact with its source and verification status. HTTP API, MCP server and plain pages; no key, no JS.";
const INSTRUCTIONS: &str = "Read-only GTA VI data. For facts about vehicles, robberies, missions, chapters, properties and characters: call `list_entity_types` to see what is known, then `find_entities` (filter/sort; read `coverage`) and `get_entity` (relations and citations). Every fact has a status and source; `unknown` means no source has it, so report it as unknown and never guess. Cite each record's `url`. For places: `suggest`, `search_places`, `get_place`, `nearby`, `plan_route`. Coordinates are game-world metres (x east, y north).";

const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const META_CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
const META_SERVER: &str = "io.modelcontextprotocol/serverInfo";

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const INTERNAL_ERROR: i64 = -32603;
const HEADER_MISMATCH: i64 = -32020;
const UNSUPPORTED_VERSION: i64 = -32022;

/// A JSON-RPC error with its HTTP status.
#[derive(Debug)]
struct Failure {
    status: u16,
    code: i64,
    message: String,
    data: Option<Value>,
}

fn fail(status: u16, code: i64, message: impl Into<String>) -> Failure {
    Failure {
        status,
        code,
        message: message.into(),
        data: None,
    }
}

fn unsupported(version: &str) -> Failure {
    let message = format!(
        "Unsupported protocol version '{version}'; supported versions: {}",
        SUPPORTED.join(", ")
    );
    Failure {
        data: Some(json!({ "supported": SUPPORTED, "requested": version })),
        ..fail(400, UNSUPPORTED_VERSION, message)
    }
}

fn mismatch(message: &str) -> Failure {
    fail(400, HEADER_MISMATCH, message)
}

/// How a message is served.
#[derive(Clone, Debug, PartialEq)]
enum Mode {
    /// `2026-07-28`.
    Modern,
    /// A session protocol; `None` before `initialize`.
    Session(Option<&'static str>),
}

/// A POST body parsed as JSON, once; `None` when it is not JSON (or not a POST).
pub struct Parsed(Option<Value>);

pub fn parse(request: &Incoming) -> Parsed {
    let post = request.method == "POST";
    Parsed(
        post.then(|| serde_json::from_str(&request.body).ok())
            .flatten(),
    )
}

impl Parsed {
    /// True for a `tools/call`, the only message that reads the atlas.
    pub fn needs_atlas(&self) -> bool {
        let method = self.0.as_ref().and_then(|message| message.get("method"));
        method.and_then(Value::as_str) == Some("tools/call")
    }
}

/// Answers a request to `/mcp` from its [`parse`]d body. `atlas` is needed
/// only for `tools/call`; `nonce` makes new session ids unique.
pub fn handle(request: &Incoming, parsed: Parsed, atlas: Option<&Atlas>, nonce: &str) -> Reply {
    if request.method != "POST" {
        return crate::http::method_not_allowed("POST");
    }
    post(request, parsed, atlas, nonce).unwrap_or_else(|reply| reply)
}

/// `Err` is an error reply, sent as is.
type Outcome = Result<Reply, Reply>;

fn post(request: &Incoming, parsed: Parsed, atlas: Option<&Atlas>, nonce: &str) -> Outcome {
    transport(request).map_err(|f| error_reply(f, Value::Null))?;
    let Some(message) = parsed.0 else {
        return Err(error_reply(unparsable(request), Value::Null));
    };
    let object = match message {
        Value::Object(object) => object,
        Value::Array(batch) => {
            return Err(error_reply(
                rejected_batch(request, batch.is_empty()),
                Value::Null,
            ));
        }
        _ => {
            return Err(error_reply(
                fail(200, INVALID_REQUEST, "Invalid Request"),
                Value::Null,
            ));
        }
    };
    let id = request_id(&object);
    let mode = select(request, &object).map_err(|f| error_reply(f, id.clone()))?;
    admit(request, &object, &mode).map_err(|f| error_reply(f, id.clone()))?;
    if !is_call(&object) {
        return Ok(accepted(&mode));
    }
    let method = object["method"].as_str().unwrap_or_default();
    let params = object.get("params").cloned().unwrap_or(Value::Null);
    Ok(match dispatch(method, &params, &mode, atlas, nonce) {
        Ok(answer) => result_reply(&mode, &id, answer),
        // A JSON-RPC error inside a session still names the session's protocol.
        Err(failure) if failure.status == 200 => with_version(error_reply(failure, id), &mode),
        Err(failure) => error_reply(failure, id),
    })
}

/// Content-Type and Accept, checked before the body is read.
fn transport(request: &Incoming) -> Result<(), Failure> {
    if media_types(request.header("content-type"))
        .first()
        .map(String::as_str)
        != Some("application/json")
    {
        return Err(fail(
            415,
            INVALID_REQUEST,
            "Content-Type must be application/json",
        ));
    }
    let accepted = media_types(request.header("accept"));
    if !accepted.iter().any(|t| t == "application/json")
        || !accepted.iter().any(|t| t == "text/event-stream")
    {
        return Err(fail(
            406,
            INVALID_REQUEST,
            "Accept header must include both application/json and text/event-stream",
        ));
    }
    Ok(())
}

fn media_types(header: Option<&str>) -> Vec<String> {
    let Some(header) = header else {
        return Vec::new();
    };
    header
        .split(',')
        .map(|part| {
            part.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        })
        .collect()
}

/// A body that is not JSON: header errors win over the parse error.
fn unparsable(request: &Incoming) -> Failure {
    if let Some(version) = request
        .header("mcp-protocol-version")
        .filter(|v| !SUPPORTED.contains(v))
    {
        return unsupported(version);
    }
    if request.header("mcp-protocol-version") != Some(MODERN)
        && let Err(failure) = session(request)
    {
        return failure;
    }
    fail(200, PARSE_ERROR, "Parse error")
}

fn rejected_batch(request: &Incoming, empty: bool) -> Failure {
    if empty {
        return fail(400, INVALID_REQUEST, "Invalid Request");
    }
    if let Err(failure) = session(request).and_then(|s| legacy_version(request, s)) {
        return failure;
    }
    fail(
        400,
        INVALID_REQUEST,
        "JSON-RPC batches are not supported; send each message in its own POST request",
    )
}

fn request_id(object: &Map<String, Value>) -> Value {
    match object.get("id") {
        Some(id @ (Value::String(_) | Value::Number(_))) => id.clone(),
        _ => Value::Null,
    }
}

/// The session's protocol from `MCP-Session-Id`: `Ok(None)` without one, 404 for one this server never issued.
fn session(request: &Incoming) -> Result<Option<&'static str>, Failure> {
    let Some(id) = request.header("mcp-session-id") else {
        return Ok(None);
    };
    let version = id
        .split_once('.')
        .filter(|(_, rest)| !rest.is_empty())
        .and_then(|(v, _)| LEGACY.iter().find(|l| **l == v));
    let unknown = "Unknown or expired MCP-Session-Id; send initialize without an MCP-Session-Id header to start a new session";
    version
        .map(|v| Some(*v))
        .ok_or_else(|| fail(404, INVALID_REQUEST, unknown))
}

/// Checks `MCP-Protocol-Version` against the session, as `selectHttpSession` did.
fn legacy_version(
    request: &Incoming,
    session: Option<&'static str>,
) -> Result<Option<&'static str>, Failure> {
    let Some(header) = request.header("mcp-protocol-version") else {
        return Ok(session);
    };
    if !SUPPORTED.contains(&header) {
        return Err(unsupported(header));
    }
    match session {
        Some(negotiated) if negotiated != header => Err(mismatch(&format!(
            "MCP-Protocol-Version header '{header}' does not match negotiated protocol version '{negotiated}'"
        ))),
        _ => Ok(session),
    }
}

fn str_field<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    object.get(key).and_then(Value::as_str)
}

fn meta(object: &Map<String, Value>) -> Option<&Map<String, Value>> {
    object.get("params")?.get("_meta")?.as_object()
}

/// Picks the protocol for one message (`selectHttpProtocol`).
fn select(request: &Incoming, object: &Map<String, Value>) -> Result<Mode, Failure> {
    let header = request.header("mcp-protocol-version");
    let claim = meta(object).and_then(|m| m.get(META_VERSION));
    let method = str_field(object, "method");
    let is_initialize = method == Some("initialize") && !request_id(object).is_null();
    if claim.is_some() || (!is_initialize && header == Some(MODERN)) {
        return modern(request, object, claim).map(|()| Mode::Modern);
    }
    let session = session(request)?;
    if is_initialize {
        return Ok(Mode::Session(session));
    }
    legacy_version(request, session).map(Mode::Session)
}

fn modern(
    request: &Incoming,
    object: &Map<String, Value>,
    claim: Option<&Value>,
) -> Result<(), Failure> {
    let Some(header) = request.header("mcp-protocol-version") else {
        return Err(mismatch("MCP-Protocol-Version header is required"));
    };
    let method = str_field(object, "method");
    let cancellation = method == Some("notifications/cancelled") && object.get("id").is_none();
    let claimed = claim.is_some();
    let claim = claim.and_then(Value::as_str);
    if !cancellation && claim.is_none() {
        return Err(fail(
            400,
            INVALID_PARAMS,
            "Required request metadata is missing",
        ));
    }
    if (!cancellation || claimed) && claim != Some(header) {
        return Err(mismatch(
            "MCP-Protocol-Version header does not match request metadata",
        ));
    }
    if !cancellation
        && !meta(object)
            .and_then(|m| m.get(META_CAPABILITIES))
            .is_some_and(Value::is_object)
    {
        return Err(fail(
            400,
            INVALID_PARAMS,
            format!("{META_CAPABILITIES} request metadata is required"),
        ));
    }
    if header != MODERN {
        return Err(unsupported(header));
    }
    modern_headers(request, object, method)
}

fn modern_headers(
    request: &Incoming,
    object: &Map<String, Value>,
    method: Option<&str>,
) -> Result<(), Failure> {
    if method.is_none() || request.header("mcp-method") != method {
        return Err(mismatch("Mcp-Method header does not match request method"));
    }
    if method != Some("tools/call") {
        return Ok(());
    }
    let name = object
        .get("params")
        .and_then(|p| p.get("name"))
        .and_then(Value::as_str);
    match (name, request.header("mcp-name")) {
        (Some(name), Some(header)) if name == header => Ok(()),
        _ => Err(mismatch(
            "Mcp-Name header does not match request parameters",
        )),
    }
}

/// A request (method, optional id) or a response (result xor error).
fn is_message(object: &Map<String, Value>) -> bool {
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return false;
    }
    let id = object.get("id");
    let request_id = matches!(id, None | Some(Value::String(_) | Value::Number(_)));
    let response_id = matches!(id, Some(Value::String(_) | Value::Number(_) | Value::Null));
    let is_request = request_id && str_field(object, "method").is_some();
    let is_response = response_id && object.contains_key("result") != object.contains_key("error");
    is_request || is_response
}

/// A request with an id: it gets a result. Notifications and responses get 202.
fn is_call(object: &Map<String, Value>) -> bool {
    str_field(object, "method").is_some() && object.get("id").is_some()
}

const MODERN_METHODS: [&str; 4] = [
    "server/discover",
    "tools/list",
    "tools/call",
    "notifications/cancelled",
];

/// The checks after the protocol is known (`admitHttp`).
fn admit(request: &Incoming, object: &Map<String, Value>, mode: &Mode) -> Result<(), Failure> {
    if !is_message(object) {
        return Err(fail(200, INVALID_REQUEST, "Invalid Request"));
    }
    let method = str_field(object, "method");
    let has_session = request.header("mcp-session-id").is_some();
    if method == Some("initialize") && has_session {
        return Err(fail(
            400,
            INVALID_REQUEST,
            "initialize must not include an MCP-Session-Id header",
        ));
    }
    if method != Some("initialize") && !has_session && *mode != Mode::Modern {
        return Err(fail(
            400,
            INVALID_REQUEST,
            "MCP-Session-Id header is required; send initialize to start a session",
        ));
    }
    match method {
        Some(method) if *mode == Mode::Modern && !MODERN_METHODS.contains(&method) => Err(fail(
            404,
            METHOD_NOT_FOUND,
            format!("Method not found: {method}"),
        )),
        _ => Ok(()),
    }
}

fn accepted(mode: &Mode) -> Reply {
    with_version(Reply::empty(202), mode)
}

fn with_version(reply: Reply, mode: &Mode) -> Reply {
    match mode {
        Mode::Session(Some(version)) => reply.with("mcp-protocol-version", version),
        _ => reply,
    }
}

/// A successful dispatch: the result, plus the session for `initialize`.
struct Answer {
    result: Map<String, Value>,
    session: Option<(String, &'static str)>,
}

fn answer(result: Map<String, Value>) -> Result<Answer, Failure> {
    Ok(Answer {
        result,
        session: None,
    })
}

fn dispatch(
    method: &str,
    params: &Value,
    mode: &Mode,
    atlas: Option<&Atlas>,
    nonce: &str,
) -> Result<Answer, Failure> {
    let version = match mode {
        Mode::Modern => MODERN,
        Mode::Session(session) => session.unwrap_or(LEGACY[0]),
    };
    match method {
        "server/discover" => answer(discover()),
        "initialize" => Ok(initialize(params, nonce)),
        "ping" if *mode != Mode::Modern => answer(Map::new()),
        "tools/list" => answer(list(version)),
        "tools/call" => call(params, version, atlas).and_then(answer),
        _ => Err(fail(
            if *mode == Mode::Modern { 404 } else { 200 },
            METHOD_NOT_FOUND,
            format!("Method not found: {method}"),
        )),
    }
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

fn server_info(version: &str) -> Value {
    if version >= "2025-11-25" {
        json!({ "name": NAME, "version": VERSION, "description": DESCRIPTION })
    } else {
        json!({ "name": NAME, "version": VERSION })
    }
}

fn capabilities() -> Value {
    json!({ "tools": { "listChanged": false } })
}

fn discover() -> Map<String, Value> {
    object(json!({
        "ttlMs": 0,
        "cacheScope": "private",
        "supportedVersions": SUPPORTED,
        "capabilities": capabilities(),
        "instructions": INSTRUCTIONS,
    }))
}

fn initialize(params: &Value, nonce: &str) -> Answer {
    let offered = params.get("protocolVersion").and_then(Value::as_str);
    let version = LEGACY
        .iter()
        .copied()
        .find(|v| Some(*v) == offered)
        .unwrap_or(LEGACY[0]);
    let result = object(json!({
        "protocolVersion": version,
        "capabilities": capabilities(),
        "serverInfo": server_info(version),
        "instructions": INSTRUCTIONS,
    }));
    Answer {
        result,
        session: Some((format!("{version}.{nonce}"), version)),
    }
}

/// The tools as a protocol revision describes them.
fn list(version: &str) -> Map<String, Value> {
    let tools: Vec<Value> = tools::tools()
        .iter()
        .map(|tool| describe(tool, version))
        .collect();
    let mut result = Map::new();
    if version == MODERN {
        result.insert("ttlMs".into(), json!(0));
        result.insert("cacheScope".into(), json!("private"));
    }
    result.insert("tools".into(), Value::Array(tools));
    result
}

fn describe(tool: &Tool, version: &str) -> Value {
    if version < "2025-06-18" {
        let input = legacy_input_schema(&tool.input_schema);
        return json!({ "name": tool.name, "description": tool.description, "inputSchema": input, "annotations": tool.annotations });
    }
    let mut value = object(serde_json::to_value(tool).unwrap_or(Value::Null));
    if version != MODERN && !is_object_schema(&tool.output_schema) {
        value.remove("outputSchema");
    }
    Value::Object(value)
}

/// The 2025-03-26 tool schema has only `type`, `properties` and `required` at its root.
fn legacy_input_schema(schema: &Value) -> Value {
    let keep = ["type", "properties", "required"];
    let root = schema
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(key, _)| keep.contains(&key.as_str()));
    Value::Object(root.map(|(k, v)| (k.clone(), v.clone())).collect())
}

/// Before 2026-07-28, `outputSchema` and `structuredContent` must be objects.
fn is_object_schema(schema: &Value) -> bool {
    schema.get("type").and_then(Value::as_str) == Some("object")
}

fn call(
    params: &Value,
    version: &str,
    atlas: Option<&Atlas>,
) -> Result<Map<String, Value>, Failure> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| fail(200, INVALID_PARAMS, "Invalid params: name is missing"))?;
    if !tools::tools().iter().any(|tool| tool.name == name) {
        return Err(fail(
            200,
            INVALID_PARAMS,
            format!("Tool '{name}' not found"),
        ));
    }
    let atlas = atlas.ok_or_else(|| {
        fail(
            503,
            INTERNAL_ERROR,
            "The atlas is not available; retry shortly",
        )
    })?;
    let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
    match tools::call(atlas, name, arguments) {
        Ok(value) => Ok(success(value, version)),
        Err(ToolError::Failure(body)) => Ok(tool_error(&atlas_core::wire::to_js_json(&body))),
        Err(ToolError::InvalidArguments(message)) => invalid_arguments(name, &message, version),
        Err(ToolError::UnknownTool(_)) => Err(fail(
            200,
            INVALID_PARAMS,
            format!("Tool '{name}' not found"),
        )),
    }
}

fn success(value: Value, version: &str) -> Map<String, Value> {
    let mut result = Map::new();
    result.insert(
        "content".into(),
        json!([{ "type": "text", "text": atlas_core::wire::to_js_json(&value) }]),
    );
    let structured = version == MODERN || (version >= "2025-06-18" && value.is_object());
    if structured {
        result.insert("structuredContent".into(), value);
    }
    result.insert("isError".into(), json!(false));
    result
}

fn tool_error(text: &str) -> Map<String, Value> {
    object(json!({ "content": [{ "type": "text", "text": text }], "isError": true }))
}

/// From 2025-11-25 a bad argument is a tool error the model can read; before, a JSON-RPC error.
fn invalid_arguments(
    name: &str,
    message: &str,
    version: &str,
) -> Result<Map<String, Value>, Failure> {
    let text = format!("Invalid parameters for tool '{name}': {message}");
    if version >= "2025-11-25" {
        Ok(tool_error(&text))
    } else {
        Err(fail(200, INVALID_PARAMS, text))
    }
}

fn result_reply(mode: &Mode, id: &Value, answer: Answer) -> Reply {
    let mut result = Map::new();
    if *mode == Mode::Modern {
        result.insert("_meta".into(), json!({ META_SERVER: server_info(MODERN) }));
        result.insert("resultType".into(), json!("complete"));
    }
    result.extend(answer.result);
    let body = json!({ "jsonrpc": "2.0", "id": id, "result": result });
    let reply = Reply::json(200, atlas_core::wire::to_js_json(&body));
    match answer.session {
        Some((session, version)) => reply
            .with("mcp-session-id", &session)
            .with("mcp-protocol-version", version),
        None => with_version(reply, mode),
    }
}

fn error_reply(failure: Failure, id: Value) -> Reply {
    let mut error = json!({ "code": failure.code, "message": failure.message });
    if let Some(data) = failure.data {
        error["data"] = data;
    }
    Reply::json(
        failure.status,
        atlas_core::wire::to_js_json(&json!({ "jsonrpc": "2.0", "id": id, "error": error })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCEPT: (&str, &str) = ("accept", "application/json, text/event-stream");
    const JSON_BODY: (&str, &str) = ("content-type", "application/json");

    fn post(body: Value, headers: &[(&str, &str)]) -> Reply {
        // Later headers replace earlier ones of the same name.
        let mut all: Vec<(String, String)> = Vec::new();
        for (name, value) in [ACCEPT, JSON_BODY].iter().chain(headers) {
            all.retain(|(k, _)| k != name);
            all.push((name.to_string(), value.to_string()));
        }
        let headers = all;
        let request = Incoming {
            method: "POST".into(),
            path: "/mcp".into(),
            headers,
            body: body.to_string(),
            ..Incoming::default()
        };
        handle(&request, parse(&request), None, "nonce")
    }

    fn modern(id: Value, method: &str, mut params: Value, headers: &[(&str, &str)]) -> Reply {
        params["_meta"] = json!({
            META_VERSION: MODERN,
            "io.modelcontextprotocol/clientInfo": { "name": "test", "version": "1" },
            META_CAPABILITIES: {},
        });
        let mut all = vec![("mcp-protocol-version", MODERN), ("mcp-method", method)];
        all.extend_from_slice(headers);
        post(
            json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }),
            &all,
        )
    }

    fn body(reply: &Reply) -> Value {
        serde_json::from_str(&reply.body).expect("a JSON body")
    }

    fn error_code(reply: &Reply) -> i64 {
        body(reply)["error"]["code"].as_i64().expect("an error")
    }

    #[test]
    fn transport_rules() {
        let get = Incoming {
            method: "GET".into(),
            path: "/mcp".into(),
            ..Incoming::default()
        };
        let reply = handle(&get, parse(&get), None, "n");
        assert_eq!((reply.status, reply.header("allow")), (405, Some("POST")));
        let wrong_accept = post(json!({}), &[("accept", "application/json")]);
        assert_eq!(
            (wrong_accept.status, error_code(&wrong_accept)),
            (406, INVALID_REQUEST)
        );
        let wrong_type = post(json!({}), &[("content-type", "text/plain")]);
        assert_eq!(wrong_type.status, 415);
        let batch = post(
            json!([{ "jsonrpc": "2.0", "id": 1, "method": "ping" }]),
            &[],
        );
        assert_eq!((batch.status, error_code(&batch)), (400, INVALID_REQUEST));
    }

    #[test]
    fn parse_errors_have_a_null_id() {
        let headers = [ACCEPT, JSON_BODY]
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let request = Incoming {
            method: "POST".into(),
            path: "/mcp".into(),
            headers,
            body: "{bad".into(),
            ..Incoming::default()
        };
        let reply = handle(&request, parse(&request), None, "n");
        assert_eq!(reply.status, 200);
        assert_eq!(
            reply.body,
            r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}"#
        );
    }

    #[test]
    fn modern_discovery_is_stateless() {
        let reply = modern(json!("d"), "server/discover", json!({}), &[]);
        assert_eq!(reply.status, 200);
        assert!(reply.header("mcp-session-id").is_none());
        let result = &body(&reply)["result"];
        assert_eq!(result["resultType"], "complete");
        assert_eq!(result["_meta"][META_SERVER]["name"], NAME);
        assert_eq!(result["supportedVersions"], json!(SUPPORTED));
        assert_eq!(
            result["capabilities"],
            json!({ "tools": { "listChanged": false } })
        );
        let list = body(&modern(json!(1), "tools/list", json!({}), &[]));
        let tools = list["result"]["tools"].as_array().expect("tools");
        assert_eq!(tools.len(), 17);
        assert!(
            tools
                .iter()
                .all(|t| t["annotations"]["readOnlyHint"] == true
                    && t["inputSchema"]["type"] == "object")
        );
        assert!(tools.iter().all(|t| t.get("outputSchema").is_some()));
    }

    #[test]
    fn modern_header_and_metadata_checks() {
        let mismatch = modern(
            json!("h"),
            "tools/list",
            json!({}),
            &[("mcp-method", "server/discover")],
        );
        assert_eq!(
            (mismatch.status, error_code(&mismatch)),
            (400, HEADER_MISMATCH)
        );
        let unknown = modern(json!("u"), "conformance/unknown", json!({}), &[]);
        assert_eq!(
            (unknown.status, error_code(&unknown)),
            (404, METHOD_NOT_FOUND)
        );
        let ping = modern(json!("p"), "ping", json!({}), &[]);
        assert_eq!(ping.status, 404);
        let no_name = modern(json!(1), "tools/call", json!({ "name": "nearby" }), &[]);
        assert_eq!(
            (no_name.status, error_code(&no_name)),
            (400, HEADER_MISMATCH)
        );
        let no_meta = post(
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} }),
            &[
                ("mcp-protocol-version", MODERN),
                ("mcp-method", "tools/list"),
            ],
        );
        assert_eq!(
            (no_meta.status, error_code(&no_meta)),
            (400, INVALID_PARAMS)
        );
    }

    #[test]
    fn unknown_tools_are_invalid_params_and_known_ones_wait_for_the_atlas() {
        let unknown = modern(
            json!(5),
            "tools/call",
            json!({ "name": "nope" }),
            &[("mcp-name", "nope")],
        );
        assert_eq!(unknown.status, 200);
        assert_eq!(
            body(&unknown)["error"],
            json!({ "code": INVALID_PARAMS, "message": "Tool 'nope' not found" })
        );
        let pending = modern(
            json!(6),
            "tools/call",
            json!({ "name": "overview" }),
            &[("mcp-name", "overview")],
        );
        assert_eq!(
            (pending.status, error_code(&pending)),
            (503, INTERNAL_ERROR)
        );
    }

    fn initialize(version: &str) -> Reply {
        post(
            json!({ "jsonrpc": "2.0", "id": "init", "method": "initialize", "params": {
            "protocolVersion": version, "clientInfo": { "name": "t", "version": "1" }, "capabilities": {} } }),
            &[],
        )
    }

    #[test]
    fn sessions_carry_the_negotiated_version() {
        for (offered, negotiated) in [
            ("2025-06-18", "2025-06-18"),
            ("2025-03-26", "2025-03-26"),
            ("1999-01-01", "2025-11-25"),
            (MODERN, "2025-11-25"),
        ] {
            let init = initialize(offered);
            assert_eq!(init.status, 200);
            let session = init.header("mcp-session-id").expect("a session").to_owned();
            assert_eq!(session, format!("{negotiated}.nonce"));
            assert_eq!(init.header("mcp-protocol-version"), Some(negotiated));
            let result = &body(&init)["result"];
            assert_eq!(result["protocolVersion"], negotiated);
            assert_eq!(
                result["serverInfo"].get("description").is_some(),
                negotiated == "2025-11-25"
            );
            let ack = post(
                json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
                &[("mcp-session-id", &session)],
            );
            assert_eq!(
                (
                    ack.status,
                    ack.body.as_str(),
                    ack.header("mcp-protocol-version")
                ),
                (202, "", Some(negotiated))
            );
            let ping = post(
                json!({ "jsonrpc": "2.0", "id": "p", "method": "ping" }),
                &[("mcp-session-id", &session)],
            );
            assert_eq!(ping.body, r#"{"jsonrpc":"2.0","id":"p","result":{}}"#);
        }
    }

    #[test]
    fn session_errors() {
        let list = json!({ "jsonrpc": "2.0", "id": "l", "method": "tools/list" });
        let missing = post(list.clone(), &[("mcp-protocol-version", "2025-06-18")]);
        assert_eq!(
            (missing.status, error_code(&missing)),
            (400, INVALID_REQUEST)
        );
        let bogus = post(list.clone(), &[("mcp-session-id", "bogus")]);
        assert_eq!((bogus.status, error_code(&bogus)), (404, INVALID_REQUEST));
        let session = ("mcp-session-id", "2025-06-18.x");
        let mismatch = post(
            list.clone(),
            &[session, ("mcp-protocol-version", "2025-11-25")],
        );
        assert_eq!(
            (mismatch.status, error_code(&mismatch)),
            (400, HEADER_MISMATCH)
        );
        let old = post(
            list.clone(),
            &[session, ("mcp-protocol-version", "1999-01-01")],
        );
        assert_eq!((old.status, error_code(&old)), (400, UNSUPPORTED_VERSION));
        assert_eq!(body(&old)["error"]["data"]["requested"], "1999-01-01");
        let reinit = post(
            json!({ "jsonrpc": "2.0", "id": "i", "method": "initialize", "params": {} }),
            &[session],
        );
        assert_eq!(reinit.status, 400);
        let unknown = post(
            json!({ "jsonrpc": "2.0", "id": "u", "method": "x/y" }),
            &[session],
        );
        assert_eq!(
            (
                unknown.status,
                error_code(&unknown),
                unknown.header("mcp-protocol-version")
            ),
            (200, METHOD_NOT_FOUND, Some("2025-06-18"))
        );
    }

    #[test]
    fn tool_descriptions_follow_the_revision() {
        let list = |session: &str| {
            body(&post(
                json!({ "jsonrpc": "2.0", "id": "l", "method": "tools/list" }),
                &[("mcp-session-id", session)],
            ))
        };
        let old = list("2025-03-26.x");
        let first = old["result"]["tools"][0].as_object().expect("a tool");
        assert_eq!(
            first.keys().collect::<Vec<_>>(),
            ["name", "description", "inputSchema", "annotations"]
        );
        assert!(first["inputSchema"].get("additionalProperties").is_none());
        let june = list("2025-06-18.x");
        let nearby = june["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "nearby")
            .unwrap()
            .clone();
        assert!(
            nearby.get("outputSchema").is_none(),
            "array output schemas are dropped before 2026-07-28"
        );
        assert!(nearby.get("title").is_some());
    }

    #[test]
    fn results_and_tool_errors_by_revision() {
        let place = json!([{ "id": "p" }]);
        assert!(
            success(place.clone(), "2025-06-18")
                .get("structuredContent")
                .is_none()
        );
        assert_eq!(success(place.clone(), MODERN)["structuredContent"], place);
        let object = json!({ "entity": { "id": "vehicle:thrax", "n": 0.0000051 } });
        let result = success(object.clone(), "2025-11-25");
        assert_eq!(
            result["content"][0]["text"],
            r#"{"entity":{"id":"vehicle:thrax","n":0.0000051}}"#
        );
        assert_eq!(result["structuredContent"], object);
        assert!(
            success(object, "2025-03-26")
                .get("structuredContent")
                .is_none()
        );
        assert_eq!(
            invalid_arguments("nearby", "x", "2025-11-25").unwrap()["isError"],
            true
        );
        assert_eq!(
            invalid_arguments("nearby", "x", "2025-06-18")
                .unwrap_err()
                .code,
            INVALID_PARAMS
        );
    }

    #[test]
    fn needs_atlas_only_for_tool_calls() {
        let request = |body: &str| Incoming {
            method: "POST".into(),
            path: "/mcp".into(),
            body: body.into(),
            ..Incoming::default()
        };
        let needs_atlas = |body: &str| parse(&request(body)).needs_atlas();
        assert!(needs_atlas(
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call"}"#
        ));
        assert!(!needs_atlas(
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#
        ));
        assert!(!needs_atlas("{bad"));
    }
}
