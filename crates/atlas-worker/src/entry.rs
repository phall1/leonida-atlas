//! The Workers glue: read the request, load what it needs from the static
//! assets (once per isolate), answer with the pure handlers, and keep GET
//! answers in the colo's cache so a cold isolate rarely decodes the bundle.

use crate::api::{self, Step};
use crate::http::{self, Incoming, Reply};
use crate::mcp;
use crate::route::{self, Target};
use crate::site;
use atlas_core::Atlas;
use futures_util::StreamExt;
use std::sync::OnceLock;
use worker::{
    Cache, Context, EncodeBody, Env, Fetcher, Headers, Request, Response, Result, event, js_sys,
    wasm_bindgen::JsValue,
};

/// The decoded atlas, shared by every request this isolate serves.
static ATLAS: OnceLock<Atlas> = OnceLock::new();
/// The deployed bundle's sha256 (`atlas-version.json`); `None` if that file is missing.
static BUNDLE_SHA: OnceLock<Option<String>> = OnceLock::new();

const ASSET_ORIGIN: &str = "https://assets.local";
/// How long the colo cache keeps an answer. The key holds the ETag, so a new deploy never sees an old answer.
const EDGE_CACHE: &str = "public, max-age=86400";

/// With the `embedded` feature the bundle is compiled into the Worker
/// (`ATLAS_BUNDLE_DIR` holds `atlas.bin` and `atlas-version.json`) and decoded
/// while the isolate starts, which Cloudflare bounds by the 1 s startup limit
/// instead of the per-request CPU limit. Without it, the first request that
/// needs the atlas fetches and decodes it.
#[cfg(feature = "embedded")]
mod embedded {
    pub const BUNDLE: &[u8] = include_bytes!(concat!(env!("ATLAS_BUNDLE_DIR"), "/atlas.bin"));
    pub const VERSION: &str =
        include_str!(concat!(env!("ATLAS_BUNDLE_DIR"), "/atlas-version.json"));
}

#[cfg(feature = "embedded")]
#[event(start)]
fn start() {
    let version: serde_json::Value = serde_json::from_str(embedded::VERSION).unwrap_or_default();
    let _ = BUNDLE_SHA.set(
        version
            .get("sha256")
            .and_then(|s| s.as_str())
            .map(str::to_owned),
    );
    match Atlas::from_bytes(embedded::BUNDLE) {
        Ok(atlas) => drop(ATLAS.set(atlas)),
        Err(error) => worker::console_error!("atlas.embedded_decode_failed {error}"),
    }
}

#[event(fetch)]
async fn fetch(mut req: Request, env: Env, ctx: Context) -> Result<Response> {
    let mut request = incoming(&req)?;
    if route::reads_body(&request) {
        match body(&mut req, &request).await? {
            Ok(body) => request.body = body,
            Err(reply) => return respond(http::finish(&request, reply)),
        }
    }
    let assets = env.assets("ASSETS")?;
    let reply = match route::target(&request) {
        Target::Preflight => http::preflight(),
        Target::Mcp => answer_mcp(&request, &assets).await,
        Target::Api => return answer_api(req, &request, &assets, &ctx).await,
        Target::Site => return answer_site(&request, &assets, &ctx).await,
        Target::Precompressed => return precompressed(req, &request, &assets).await,
        Target::Assets => return assets.fetch_request(req).await,
        Target::WrongMethod => http::method_not_allowed("GET, HEAD, OPTIONS"),
    };
    respond(http::finish(&request, reply))
}

/// The request without its body: only [`route::reads_body`] targets read it.
fn incoming(req: &Request) -> Result<Incoming> {
    let url = req.url()?;
    let headers = req
        .headers()
        .entries()
        .map(|(k, v)| (k.to_ascii_lowercase(), v))
        .collect();
    Ok(Incoming {
        method: req.method().to_string(),
        path: url.path().to_owned(),
        query: url.query().unwrap_or("").to_owned(),
        headers,
        body: String::new(),
    })
}

/// The body as text, or a 413 once it passes [`http::MAX_BODY`] (declared or streamed).
async fn body(req: &mut Request, request: &Incoming) -> Result<std::result::Result<String, Reply>> {
    if let Some(reply) = http::oversized(request) {
        return Ok(Err(reply));
    }
    let Ok(mut stream) = req.stream() else {
        return Ok(Ok(String::new()));
    };
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        bytes.extend_from_slice(&chunk?);
        if bytes.len() > http::MAX_BODY {
            return Ok(Err(http::too_large()));
        }
    }
    Ok(Ok(String::from_utf8_lossy(&bytes).into_owned()))
}

async fn answer_mcp(request: &Incoming, assets: &Fetcher) -> Reply {
    let parsed = mcp::parse(request);
    let atlas = if parsed.needs_atlas() {
        atlas(assets).await.ok()
    } else {
        None
    };
    mcp::handle(request, parsed, atlas, &random_uuid())
}

async fn answer_api(
    req: Request,
    request: &Incoming,
    assets: &Fetcher,
    ctx: &Context,
) -> Result<Response> {
    let sha = bundle_sha(assets).await;
    match api::step(request, sha) {
        Step::Done(reply) => respond(http::finish(request, reply)),
        Step::Assets => from_assets(req, request, assets).await,
        Step::Engine => {
            let key = sha.map(|sha| api::variant_tag(request, sha));
            engine(request, assets, key.as_deref(), ctx, |atlas| {
                api::answer(atlas, request, sha)
            })
            .await
        }
    }
}

async fn answer_site(request: &Incoming, assets: &Fetcher, ctx: &Context) -> Result<Response> {
    let sha = bundle_sha(assets).await;
    match site::step(request, sha) {
        Step::Done(reply) => respond(http::finish(request, reply)),
        Step::Assets => respond(http::finish(request, api::not_found(request))),
        Step::Engine => {
            let key = sha.map(|sha| site::variant_tag(request, sha));
            let nonce = random_uuid();
            engine(request, assets, key.as_deref(), ctx, |atlas| {
                site::answer(atlas, request, sha, &nonce)
            })
            .await
        }
    }
}

/// The `.br` twin `atlas-shell` wrote, passed through untouched (`encodeBody: "manual"`): brotli
/// 11 is 25–30% smaller than what the edge compresses on the fly. Static asset rules
/// (`_headers`) do not apply to a Worker's answer, so the headers are set here. Anything else,
/// or a client without brotli, gets the asset itself.
async fn precompressed(req: Request, request: &Incoming, assets: &Fetcher) -> Result<Response> {
    let accept = client_accept_encoding(&req)
        .or_else(|| request.header("accept-encoding").map(str::to_owned))
        .unwrap_or_default();
    if !route::takes_brotli(&accept) {
        return assets.fetch_request(req).await;
    }
    let twin = assets
        .fetch(format!("{ASSET_ORIGIN}{}.br", request.path), None)
        .await?;
    if twin.status_code() != 200 {
        return assets.fetch_request(req).await;
    }
    let headers = Headers::new();
    let kind = if request.path.ends_with(".wasm") {
        "application/wasm"
    } else {
        "application/x-protobuf"
    };
    headers.set("content-type", kind)?;
    headers.set("content-encoding", "br")?;
    headers.set("vary", "accept-encoding")?;
    headers.set("access-control-allow-origin", "*")?;
    headers.set(
        "cache-control",
        if route::is_hashed(&request.path) {
            "public, max-age=31536000, immutable"
        } else {
            "public, max-age=300"
        },
    )?;
    if let Some(length) = twin.headers().get("content-length")? {
        headers.set("content-length", &length)?;
    }
    let (_, body) = twin.into_parts();
    let builder = Response::builder()
        .with_headers(headers)
        .with_encode_body(EncodeBody::Manual);
    Ok(if request.method == "HEAD" {
        builder.empty()
    } else {
        builder.body(body)
    })
}

/// What the client itself sent as `Accept-Encoding` (`request.cf.clientAcceptEncoding`): the
/// header the Worker sees is rewritten to a canonical value on the way in.
fn client_accept_encoding(req: &Request) -> Option<String> {
    let cf = js_sys::Reflect::get(req.inner(), &JsValue::from_str("cf")).ok()?;
    js_sys::Reflect::get(&cf, &JsValue::from_str("clientAcceptEncoding"))
        .ok()?
        .as_string()
}

/// A prerendered file under `/api` (openapi.json, docs), else the JSON 404.
async fn from_assets(req: Request, request: &Incoming, assets: &Fetcher) -> Result<Response> {
    let response = assets.fetch_request(req).await?;
    if response.status_code() != 404 {
        return Ok(response);
    }
    respond(http::finish(request, api::not_found(request)))
}

/// Answers with the atlas, through the colo cache. `etag` names the representation.
async fn engine(
    request: &Incoming,
    assets: &Fetcher,
    etag: Option<&str>,
    ctx: &Context,
    answer: impl FnOnce(&Atlas) -> Reply,
) -> Result<Response> {
    let key = etag.and_then(|etag| cache_key(request, etag));
    if let Some(hit) = cached(key.as_deref()).await {
        return Ok(hit);
    }
    let reply = match atlas(assets).await {
        Ok(atlas) => http::finish(request, answer(atlas)),
        Err(error) => http::finish(request, unavailable(&error)),
    };
    let key = key.filter(|_| reply.status != 503);
    let client = reply
        .header("cache-control")
        .unwrap_or("no-store")
        .to_owned();
    let mut response = respond(reply)?;
    if let Some(key) = key {
        store(ctx, key, &mut response, &client)?;
    }
    Ok(response)
}

fn unavailable(error: &str) -> Reply {
    worker::console_error!("atlas.load_failed {error}");
    let body =
        r#"{"_tag":"AtlasUnavailable","reason":"The atlas could not be loaded; retry shortly."}"#;
    Reply::json(503, body.into())
        .with("cache-control", "no-store")
        .with("retry-after", "5")
}

/// GET answers are cached per representation (data version, code revision, Markdown variant).
fn cache_key(request: &Incoming, etag: &str) -> Option<String> {
    let tag: String = etag.chars().filter(char::is_ascii_alphanumeric).collect();
    let query = if request.query.is_empty() {
        String::new()
    } else {
        format!("?{}", request.query)
    };
    (request.method == "GET")
        .then(|| format!("https://atlas-cache.invalid/{tag}{}{query}", request.path))
}

async fn cached(key: Option<&str>) -> Option<Response> {
    let hit = Cache::default().get(key?, false).await.ok()??;
    with_client_cache_control(hit).ok()
}

/// The colo cache keeps answers a day; clients still revalidate after 5 minutes.
fn with_client_cache_control(hit: Response) -> Result<Response> {
    let client = hit
        .headers()
        .get("x-atlas-cache-control")?
        .unwrap_or_else(|| "public, max-age=300".into());
    let headers = Headers::new();
    for (name, value) in hit
        .headers()
        .entries()
        .filter(|(name, _)| name != "x-atlas-cache-control")
    {
        headers.set(&name, &value)?;
    }
    headers.set("cache-control", &client)?;
    let status = hit.status_code();
    let (_, body) = hit.into_parts();
    Ok(Response::builder()
        .with_status(status)
        .with_headers(headers)
        .body(body))
}

/// Puts a copy in the colo cache. `cloned` moves the body out of wasm memory into
/// a JS stream that both copies share, so a large answer is never held twice.
fn store(ctx: &Context, key: String, response: &mut Response, client: &str) -> Result<()> {
    let mut stored = response.cloned()?;
    let headers = stored.headers_mut();
    headers.set("x-atlas-cache-control", client)?;
    headers.set("cache-control", EDGE_CACHE)?;
    ctx.wait_until(async move {
        let _ = Cache::default().put(key.as_str(), stored).await;
    });
    Ok(())
}

fn respond(reply: Reply) -> Result<Response> {
    let headers = Headers::new();
    for (name, value) in &reply.headers {
        headers.set(name, value)?;
    }
    let builder = Response::builder()
        .with_status(reply.status)
        .with_headers(headers);
    match reply.status {
        204 | 304 => Ok(builder.empty()),
        _ => Ok(builder.fixed(reply.body.into_bytes())),
    }
}

/// The bundle's sha256 from `/data/atlas-version.json`, read once per isolate.
async fn bundle_sha(assets: &Fetcher) -> Option<&'static str> {
    if let Some(sha) = BUNDLE_SHA.get() {
        return sha.as_deref();
    }
    let sha = read_sha(assets).await;
    BUNDLE_SHA.get_or_init(|| sha).as_deref()
}

async fn read_sha(assets: &Fetcher) -> Option<String> {
    let mut response = assets
        .fetch(format!("{ASSET_ORIGIN}/data/atlas-version.json"), None)
        .await
        .ok()?;
    if response.status_code() != 200 {
        return None;
    }
    let version: serde_json::Value = response.json().await.ok()?;
    version.get("sha256")?.as_str().map(str::to_owned)
}

/// The atlas, decoded on first use. Concurrent first requests each fetch
/// the bytes, but decoding is synchronous, so only one of them decodes.
async fn atlas(assets: &Fetcher) -> std::result::Result<&'static Atlas, String> {
    if let Some(atlas) = ATLAS.get() {
        return Ok(atlas);
    }
    let bytes = fetch_bytes(assets, "/data/atlas.bin").await?;
    if let Some(atlas) = ATLAS.get() {
        return Ok(atlas);
    }
    let decoded = Atlas::from_bytes(&bytes).map_err(|e| e.to_string())?;
    drop(bytes);
    Ok(ATLAS.get_or_init(|| decoded))
}

async fn fetch_bytes(assets: &Fetcher, path: &str) -> std::result::Result<Vec<u8>, String> {
    let mut response = assets
        .fetch(format!("{ASSET_ORIGIN}{path}"), None)
        .await
        .map_err(|e| e.to_string())?;
    if response.status_code() != 200 {
        return Err(format!("{path}: HTTP {}", response.status_code()));
    }
    response.bytes().await.map_err(|e| e.to_string())
}

/// `crypto.randomUUID()`, for session ids.
fn random_uuid() -> String {
    let global = js_sys::global();
    let uuid = js_sys::Reflect::get(&global, &JsValue::from_str("crypto"))
        .and_then(|crypto| {
            let make = js_sys::Reflect::get(&crypto, &JsValue::from_str("randomUUID"))?;
            js_sys::Function::from(make).call0(&crypto)
        })
        .ok()
        .and_then(|value| value.as_string());
    uuid.unwrap_or_else(|| format!("{:x}", (js_sys::Math::random() * 1e15) as u64))
}
