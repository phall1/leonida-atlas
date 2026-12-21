//! Runs the generator on the real `data/` into a temp directory and checks
//! what it wrote. Ported from `test/agent-readiness.test.ts`
//! (`scripts/check-agent-readiness.ts`), the document-level half of
//! `test/openapi-contract.test.ts`, and the page parts of `atlas.test.ts`.

use atlas_core::Atlas;
use atlas_core::model::{AtlasData, RoadGraphData};
use atlas_site::discovery::sha256_hex;
use atlas_site::{Inputs, Places, build, host, openapi, page};
use regex_lite::Regex;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const SITE: &str = "https://gta.phall.io";
const ENTITY: &str = "/vehicles/thrax";
/// Cloudflare's free plan: files per Worker version (static assets included).
const FREE_PLAN_FILES: usize = 20_000;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn atlas_json() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| std::fs::read(root().join("data/atlas.json")).expect("data/atlas.json"))
}

fn atlas() -> &'static Atlas {
    static ATLAS: OnceLock<Atlas> = OnceLock::new();
    ATLAS.get_or_init(|| {
        let data: AtlasData = serde_json::from_slice(atlas_json()).expect("atlas.json");
        let roads: RoadGraphData = serde_json::from_slice(
            &std::fs::read(root().join("data/roads.json")).expect("roads.json"),
        )
        .expect("roads.json");
        Atlas::from_data(data, roads)
    })
}

/// The generator's output, written once per run to a fresh directory under Cargo's test temp dir.
fn dist() -> &'static Path {
    static DIST: OnceLock<PathBuf> = OnceLock::new();
    DIST.get_or_init(|| {
        let server = std::fs::read(root().join("server.json")).ok();
        let files = build(
            &Inputs {
                atlas: atlas(),
                atlas_json: atlas_json(),
                server_json: server.as_deref(),
            },
            Places::None,
        );
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("atlas-site-dist");
        let _ = std::fs::remove_dir_all(&out);
        for (path, body) in &files {
            let target = out.join(path);
            std::fs::create_dir_all(target.parent().expect("a parent")).expect("mkdir");
            std::fs::write(target, body).expect("write");
        }
        out
    })
}

fn read(path: &str) -> String {
    let file = dist().join(path.trim_start_matches('/'));
    std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
}

fn json(path: &str) -> Value {
    serde_json::from_str(&read(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read_dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            all_files(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn files() -> &'static Vec<PathBuf> {
    static FILES: OnceLock<Vec<PathBuf>> = OnceLock::new();
    FILES.get_or_init(|| {
        let mut out = vec![];
        all_files(dist(), &mut out);
        out.sort();
        out
    })
}

/// Paths the Worker answers (or the app shell owns), so no file is expected.
fn served_dynamically(path: &str) -> bool {
    path == "/"
        || path == "/mcp"
        || path == "/a2a"
        || path.starts_with("/api/")
            && !path.starts_with("/api/docs")
            && path != "/api/openapi.json"
        || path.starts_with("/places/")
}

/// The file a static host serves for a site path, as Cloudflare's `auto-trailing-slash` resolves it.
fn file_for(path: &str) -> Option<PathBuf> {
    let rel = atlas_core::catalogue::decode_component(path.trim_start_matches('/'));
    let candidates = if rel.ends_with('/') || rel.is_empty() {
        vec![format!("{rel}index.html")]
    } else {
        vec![
            rel.clone(),
            format!("{rel}.html"),
            format!("{rel}/index.html"),
        ]
    };
    candidates
        .into_iter()
        .map(|c| dist().join(c))
        .find(|p| p.is_file())
}

fn rewritten(path: &str) -> bool {
    host::redirects()
        .lines()
        .any(|line| line.split_whitespace().next() == Some(path))
}

// ---- agent readiness (scripts/check-agent-readiness.ts) ----

#[test]
fn robots_and_llms_txt() {
    let robots = read("robots.txt");
    assert!(
        robots.contains("User-agent: *")
            && robots.contains(&format!("Sitemap: {SITE}/sitemap.xml"))
    );
    let llms = read("llms.txt");
    for marker in [
        "# Leonida Atlas",
        &format!("{SITE}/mcp"),
        &format!("{SITE}/openapi.json"),
        "unknown",
    ] {
        assert!(llms.contains(marker), "llms.txt misses {marker}");
    }
    for section in [
        "## Start here",
        "## Player-state planner",
        "## Entity pages (HTML, cite these)",
        "## Example requests",
        "## MCP tools",
        "## Data",
    ] {
        assert!(
            llms.contains(&format!("\n{section}\n")),
            "llms.txt misses {section}"
        );
    }
    for tool in atlas_core::tools() {
        assert!(
            llms.contains(&format!("- `{}`: ", tool.name)),
            "llms.txt misses tool {}",
            tool.name
        );
    }
    let full = read("llms-full.txt");
    assert!(
        full.starts_with(llms.trim())
            && full.contains("# Full reference")
            && full.contains(&format!("{SITE}{ENTITY}"))
    );
    assert_eq!(
        read("index.md"),
        format!("{}{llms}", atlas_site::render::front_matter())
    );
}

#[test]
fn sitemaps_list_entities_and_every_url_has_a_page() {
    let index = read("sitemap.xml");
    assert!(
        index.contains("<sitemapindex")
            && index.contains(&format!("<loc>{SITE}/sitemaps/entities.xml</loc>"))
    );
    let loc = Regex::new("<loc>([^<]+)</loc>").expect("pattern");
    let sitemaps: Vec<String> = loc.captures_iter(&index).map(|c| c[1].to_owned()).collect();
    assert!(
        sitemaps.len() >= 3,
        "pages, entities and at least one place sitemap"
    );
    let entities = read("sitemaps/entities.xml");
    assert!(
        entities.contains("<urlset") && entities.contains(&format!("<loc>{SITE}{ENTITY}</loc>"))
    );
    let mut urls = 0;
    for sitemap in sitemaps {
        let path = sitemap.strip_prefix(SITE).expect("absolute");
        for url in loc.captures_iter(&read(path)) {
            let page = url[1].strip_prefix(SITE).expect("absolute").to_owned();
            urls += 1;
            assert!(
                served_dynamically(&page) || file_for(&page).is_some(),
                "{page} in {path} has no file"
            );
        }
    }
    assert!(urls > 30_000, "every place and entity is listed ({urls})");
}

#[test]
fn openapi_describes_the_api() {
    let doc = json("openapi.json");
    assert!(doc["openapi"].as_str().is_some_and(|v| v.starts_with("3.")));
    assert!(
        doc["paths"]["/api/entities/{id}"]["get"].is_object(),
        "missing entity lookup"
    );
    assert_eq!(
        json("api/openapi.json"),
        doc,
        "both OpenAPI paths serve one document"
    );
}

#[test]
fn well_known_documents() {
    let catalog = json(".well-known/api-catalog");
    assert!(
        catalog["linkset"]
            .as_array()
            .expect("linkset")
            .iter()
            .any(|e| e["anchor"] == format!("{SITE}/api")
                && e["service-desc"].as_array().is_some_and(|l| l
                    .iter()
                    .any(|link| link["href"] == format!("{SITE}/openapi.json"))))
    );
    let manifest = json(".well-known/mcp.json");
    assert_eq!(manifest["url"], format!("{SITE}/mcp"));
    assert_eq!(
        manifest["serverCard"],
        format!("{SITE}/.well-known/mcp/server-card.json")
    );
    let agent = json(".well-known/agent-card.json");
    assert_eq!(agent["url"], format!("{SITE}/a2a"));
    assert!(
        agent["skills"]
            .as_array()
            .expect("skills")
            .iter()
            .any(|s| s["id"] == "search-atlas")
    );
    let ai = json(".well-known/ai-catalog.json");
    for path in [
        "/.well-known/mcp/server-card.json",
        "/.well-known/agent-card.json",
        "/openapi.json",
        "/.well-known/agent-skills/leonida-atlas/SKILL.md",
    ] {
        assert!(
            ai["entries"]
                .as_array()
                .expect("entries")
                .iter()
                .any(|e| e["url"] == format!("{SITE}{path}")),
            "ai-catalog misses {path}"
        );
        assert!(file_for(path).is_some(), "{path} is not written");
    }
    for alias in ["/.well-known/mcp", "/.well-known/agent.json"] {
        assert!(rewritten(alias), "{alias} has no rewrite");
    }
}

#[test]
fn server_card_lists_every_tool() {
    let card = json(".well-known/mcp/server-card.json");
    assert_eq!(card["transport"]["endpoint"], format!("{SITE}/mcp"));
    assert_eq!(card["transport"]["type"], "streamable-http");
    assert_eq!(card["serverInfo"]["name"], "leonida-atlas");
    let names: Vec<&str> = card["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|t| t["name"].as_str().expect("name"))
        .collect();
    let expected: Vec<&str> = atlas_core::tools()
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(names, expected);
    assert!(names.contains(&"get_entity"));
    for tool in card["tools"].as_array().expect("tools") {
        assert!(
            tool["description"].as_str().is_some_and(|d| !d.is_empty())
                && tool["inputSchema"].is_object(),
            "{tool}"
        );
    }
}

#[test]
fn skill_index_describes_the_exact_skill() {
    let index = json(".well-known/agent-skills/index.json");
    let entry = index["skills"]
        .as_array()
        .expect("skills")
        .iter()
        .find(|s| s["url"] == "/.well-known/agent-skills/leonida-atlas/SKILL.md")
        .expect("skill entry")
        .clone();
    let skill = read(".well-known/agent-skills/leonida-atlas/SKILL.md");
    assert!(
        skill.contains("name: leonida-atlas")
            && skill.contains("/api/entities")
            && skill.contains("unknown")
    );
    assert_eq!(
        entry["digest"],
        format!("sha256:{}", sha256_hex(skill.as_bytes())),
        "skill digest mismatch"
    );
}

#[test]
fn entity_pages_in_html_and_markdown() {
    let html = read("vehicles/thrax.html");
    for marker in [
        format!("<link rel=\"canonical\" href=\"{SITE}{ENTITY}\">"),
        "<h1>".into(),
        "Thrax".into(),
        format!("<link rel=\"alternate\" type=\"text/markdown\" href=\"{SITE}{ENTITY}.md\""),
    ] {
        assert!(html.contains(&marker), "thrax.html misses {marker}");
    }
    assert!(html.contains("<script type=\"application/ld+json\">{\"@context\":\"https://schema.org\",\"@type\":\"Vehicle\""));
    let md = read("vehicles/thrax.md");
    assert!(
        md.contains(&format!("Canonical: {SITE}{ENTITY}"))
            && md.contains("Thrax")
            && md.contains("## Facts")
    );
    assert!(
        md.starts_with("---\nagent:\n"),
        "Markdown carries the agent front matter"
    );
}

// ---- static host ----

#[test]
fn every_site_link_resolves() {
    let href = Regex::new(r#"href="(/[^"]*)""#).expect("pattern");
    let mut checked = BTreeSet::new();
    for file in files()
        .iter()
        .filter(|f| f.extension().is_some_and(|e| e == "html"))
    {
        let html = std::fs::read_to_string(file).expect("html");
        for link in href.captures_iter(&html) {
            let path = link[1]
                .split(['?', '#'])
                .next()
                .unwrap_or_default()
                .to_owned();
            if !checked.insert(path.clone()) || served_dynamically(&path) || rewritten(&path) {
                continue;
            }
            assert!(
                file_for(&path).is_some(),
                "{} links {path}, which has no file",
                file.display()
            );
        }
    }
    assert!(checked.len() > 2000, "links were found ({})", checked.len());
}

#[test]
fn every_html_page_has_its_markdown_twin() {
    for file in files()
        .iter()
        .filter(|f| f.extension().is_some_and(|e| e == "html"))
    {
        let rel = file.strip_prefix(dist()).expect("inside dist");
        if rel.starts_with("downloads") {
            continue;
        }
        let html = std::fs::read_to_string(file).expect("html");
        let canonical = Regex::new(r#"<link rel="canonical" href="([^"]+)">"#)
            .expect("pattern")
            .captures(&html)
            .map(|c| c[1].to_owned())
            .expect("canonical");
        let md = file.with_extension("md");
        let text = std::fs::read_to_string(&md)
            .unwrap_or_else(|_| panic!("{} has no Markdown", rel.display()));
        assert!(
            text.contains(&format!("Canonical: {canonical}\n")),
            "{}",
            md.display()
        );
        assert!(
            html.contains(&format!("href=\"{canonical}.md\"")),
            "{} does not advertise its Markdown",
            rel.display()
        );
    }
}

#[test]
fn fits_the_free_plan_and_cloudflare_limits() {
    assert!(
        files().len() < FREE_PLAN_FILES / 2,
        "{} files leaves too little room for the app",
        files().len()
    );
    for file in files() {
        let bytes = std::fs::metadata(file).expect("metadata").len();
        assert!(
            bytes < 25 * 1024 * 1024,
            "{} is over Cloudflare's 25 MiB asset limit",
            file.display()
        );
    }
    let (text, rules) = host::headers(true);
    assert!(rules <= host::MAX_HEADER_RULES, "{rules} header rules");
    assert_eq!(text.lines().filter(|l| l.starts_with('/')).count(), rules);
    assert!(
        text.contains("/app/snippets/*\n  Cache-Control: public, max-age=31536000, immutable\n"),
        "content-addressed app snippets are cached for good"
    );
    for hashed in ["/app/app.*.js", "/app/app_bg.*.wasm", "/data/*.*.bin"] {
        assert!(
            text.contains(&format!(
                "{hashed}\n  Cache-Control: public, max-age=31536000, immutable\n"
            )),
            "{hashed} is cached for good"
        );
    }
    // Only the stable data URLs revalidate: a rule on `/data/*` would also match the hashed
    // packs, and Cloudflare joins the values of a header set twice.
    assert!(text.contains("/data/*\n  Access-Control-Allow-Origin: *\n\n"));
    for line in text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('/'))
    {
        assert!(
            line.starts_with("  ") && (line.contains(": ") || line.starts_with("  ! ")),
            "bad _headers line {line:?}"
        );
    }
}

#[test]
fn layer_features_are_static_files_the_worker_never_runs_for() {
    for layer in &atlas().data().layers {
        let path = format!("api/layers/{}/features", layer.id);
        let body = read(&path);
        assert_eq!(
            body,
            read(&format!("api/v1/layers/{}/features", layer.id)),
            "{path}"
        );
        let want = atlas_core::api::handle(
            atlas(),
            "GET",
            &format!("/layers/{}/features", layer.id),
            &[],
            None,
        )
        .body_text();
        assert!(body == want, "{path} differs from the API answer");
    }
    let (headers, _) = host::headers(false);
    for pattern in ["/api/layers/*", "/api/v1/layers/*"] {
        assert!(headers.contains(&format!("{pattern}\n  Cache-Control: public, max-age=300\n  Access-Control-Allow-Origin: *\n  Content-Type: application/json\n")), "{pattern}");
    }
    // Static files under /api are only served if the Worker does not run first for them.
    let wrangler = std::fs::read_to_string(root().join("wrangler.jsonc")).expect("wrangler.jsonc");
    for excluded in [
        "!/api/docs",
        "!/api/docs.md",
        "!/api/openapi.json",
        "!/api/layers/*",
        "!/api/v1/layers/*",
    ] {
        assert!(
            wrangler.contains(&format!("\"{excluded}\"")),
            "run_worker_first lacks {excluded}"
        );
    }
}

#[test]
fn downloads_have_checksums() {
    let manifest = json("downloads/manifest.json");
    for file in manifest["files"].as_array().expect("files") {
        let name = file["name"].as_str().expect("name");
        let body = std::fs::read(dist().join("downloads").join(name)).expect("download");
        assert_eq!(file["bytes"], body.len());
        assert_eq!(file["sha256"], sha256_hex(&body), "{name}");
    }
    assert_eq!(
        std::fs::read(dist().join("downloads/atlas.json")).expect("atlas.json"),
        atlas_json()
    );
    assert!(read("downloads/index.html").contains("manifest.json"));
}

#[test]
fn output_is_deterministic() {
    let once = build(
        &Inputs {
            atlas: atlas(),
            atlas_json: atlas_json(),
            server_json: None,
        },
        Places::None,
    );
    let twice = build(
        &Inputs {
            atlas: atlas(),
            atlas_json: atlas_json(),
            server_json: None,
        },
        Places::None,
    );
    assert_eq!(
        atlas_site::site::digest(&once),
        atlas_site::site::digest(&twice)
    );
}

// ---- the Worker's page lookup ----

#[test]
fn page_lookup_renders_places_on_request() {
    let id = &atlas().place_index(None)[0].id;
    let page = page(atlas(), &format!("/places/{id}")).expect("a place page");
    assert!(page.html.contains(&format!(
        "<link rel=\"canonical\" href=\"{}\">",
        atlas_core::catalogue::place_url(id)
    )));
    assert!(page.markdown.contains("## Nearby"));
    assert!(atlas_site::page(atlas(), &format!("/places/{id}.md")).is_some());
    for missing in [
        "/places/nope",
        "/vehicles/nope",
        "/nope",
        "/categories/nope",
        "/a/b/c",
    ] {
        assert!(atlas_site::page(atlas(), missing).is_none(), "{missing}");
    }
}

// ---- OpenAPI (test/openapi-contract.test.ts, document level) ----

/// One input for a published operation: `(method path, path, query, body)`.
type OperationInput = (
    &'static str,
    String,
    Vec<(&'static str, String)>,
    Option<String>,
);

/// One input per published operation.
fn operation_inputs() -> Vec<OperationInput> {
    let tour =
        r#"{"from":{"x":1400,"y":2800},"stopIds":["gtavimap:mural_1010_01"],"roundTrip":true}"#;
    vec![
        (
            "GET /api/plan",
            "/plan".into(),
            vec![
                ("goal", "chapter-plan".into()),
                ("chapter", "3".into()),
                ("limit", "3".into()),
            ],
            None,
        ),
        (
            "POST /api/plan",
            "/plan".into(),
            vec![],
            Some(r#"{"goal":"chapter-plan","state":{"chapter":3},"limit":3}"#.into()),
        ),
        (
            "GET /api/plan/tour",
            "/plan/tour".into(),
            vec![("request", tour.into())],
            None,
        ),
        (
            "POST /api/plan/tour",
            "/plan/tour".into(),
            vec![],
            Some(tour.into()),
        ),
        ("GET /api/overview", "/overview".into(), vec![], None),
        ("GET /api/catalog", "/catalog".into(), vec![], None),
        (
            "GET /api/search",
            "/search".into(),
            vec![
                ("q", "bank".into()),
                ("limit", "3".into()),
                ("x", "1400".into()),
                ("y", "2800".into()),
            ],
            None,
        ),
        (
            "GET /api/nearby",
            "/nearby".into(),
            vec![
                ("x", "1400".into()),
                ("y", "2800".into()),
                ("radius", "300".into()),
                ("limit", "3".into()),
            ],
            None,
        ),
        (
            "GET /api/places/{id}",
            "/places/gtavimap%3Amural_1010_01".into(),
            vec![],
            None,
        ),
        (
            "GET /api/suggest",
            "/suggest".into(),
            vec![("goal", "bank".into()), ("limit", "3".into())],
            None,
        ),
        (
            "GET /api/vehicles",
            "/vehicles".into(),
            vec![
                ("onlySpawnable", "true".into()),
                ("minSwankness", "3".into()),
                ("limit", "3".into()),
            ],
            None,
        ),
        (
            "GET /api/weapons",
            "/weapons".into(),
            vec![
                ("x", "1400".into()),
                ("y", "2800".into()),
                ("q", "pistol".into()),
            ],
            None,
        ),
        (
            "GET /api/wildlife",
            "/wildlife".into(),
            vec![
                ("x", "1400".into()),
                ("y", "2800".into()),
                ("limit", "3".into()),
            ],
            None,
        ),
        (
            "GET /api/area",
            "/area".into(),
            vec![
                ("x", "1400".into()),
                ("y", "2800".into()),
                ("radius", "300".into()),
            ],
            None,
        ),
        (
            "GET /api/regions",
            "/regions".into(),
            vec![("q", "Vice".into())],
            None,
        ),
        (
            "GET /api/route",
            "/route".into(),
            vec![
                ("fromX", "1400".into()),
                ("fromY", "2800".into()),
                ("toX", "-6500".into()),
                ("toY", "3967".into()),
            ],
            None,
        ),
        ("GET /api/types", "/types".into(), vec![], None),
        (
            "GET /api/entities",
            "/entities".into(),
            vec![
                ("type", "mission".into()),
                ("chapter", "3".into()),
                ("limit", "3".into()),
            ],
            None,
        ),
        (
            "GET /api/entities/{id}",
            "/entities/chapter%3A3".into(),
            vec![],
            None,
        ),
        (
            "GET /api/layers/{layer}/features",
            "/layers/collectibles/features".into(),
            vec![],
            None,
        ),
    ]
}

#[test]
fn every_published_operation_has_an_input_and_answers() {
    let doc = openapi::document();
    let mut published: Vec<String> = openapi::operations(&doc)
        .into_iter()
        .map(|(m, p)| format!("{m} {p}"))
        .collect();
    let inputs = operation_inputs();
    let mut covered: Vec<String> = inputs.iter().map(|(op, ..)| (*op).to_owned()).collect();
    published.sort();
    covered.sort();
    assert_eq!(covered, published);
    for (op, path, query, body) in inputs {
        let method = op.split(' ').next().expect("method");
        let query: Vec<(String, String)> =
            query.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
        let response = atlas_core::api::handle(atlas(), method, &path, &query, body.as_deref());
        assert_eq!(response.status, 200, "{op}: {}", response.body_text());
        let template = op.split(' ').nth(1).expect("path");
        assert!(doc["paths"][template][method.to_lowercase()]["responses"]["200"]["content"]["application/json"]["schema"].is_object(), "{op} documents its 200 body");
    }
}

#[test]
fn documented_errors_cover_missing_records_and_unreachable_routes() {
    let doc = openapi::document();
    for (path, method, status) in [
        ("/api/places/{id}", "get", "404"),
        ("/api/entities/{id}", "get", "404"),
        ("/api/plan/tour", "get", "404"),
        ("/api/plan/tour", "post", "404"),
        ("/api/route", "get", "422"),
        ("/api/plan/tour", "post", "422"),
    ] {
        assert!(doc["paths"][path][method]["responses"][status]["content"]["application/json"]["schema"].is_object(), "{method} {path} {status}");
    }
    let docs = read("api/docs.md");
    for (method, path) in openapi::operations(&doc) {
        assert!(
            docs.contains(&format!("## {method} {path}\n")),
            "/api/docs misses {method} {path}"
        );
    }
}

// ---- byte parity with the TypeScript server ----

/// `tests/golden` holds pages and documents the TypeScript server returned for
/// this data (`DATA_SHA256`). Once the data changes, they no longer apply.
/// The pages diverge from the TypeScript output on purpose since the themed
/// redesign (December 2026: atlas theme CSS, "See on the map", values written
/// as the app writes them); those pages and `llms-full.txt` were re-recorded
/// from this generator then. The other documents are still the TypeScript
/// server's.
#[test]
fn matches_the_typescript_output_byte_for_byte() {
    let golden = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let pinned = std::fs::read_to_string(golden.join("DATA_SHA256")).expect("DATA_SHA256");
    if pinned.trim() != sha256_hex(atlas_json()) {
        eprintln!("skipped: data/atlas.json changed since the golden files were recorded");
        return;
    }
    let mut expected = vec![];
    all_files(&golden, &mut expected);
    let mut compared = 0;
    for file in expected
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| n != "DATA_SHA256"))
    {
        let rel = atlas_core::catalogue::decode_component(
            &file
                .strip_prefix(&golden)
                .expect("inside")
                .to_string_lossy(),
        );
        let want = std::fs::read_to_string(file).expect("golden");
        let got = match rel.strip_prefix("places/") {
            Some(name) => {
                let page = page(
                    atlas(),
                    &format!(
                        "/places/{}",
                        name.trim_end_matches(".html").trim_end_matches(".md")
                    ),
                )
                .expect("place");
                if rel.ends_with(".md") {
                    page.markdown
                } else {
                    page.html
                }
            }
            None => read(&rel),
        };
        assert!(got == want, "{rel} differs from the TypeScript output");
        compared += 1;
    }
    assert!(compared >= 20);
}
