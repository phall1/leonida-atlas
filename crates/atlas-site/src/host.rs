//! `_headers` and `_redirects` for Cloudflare static assets.
//!
//! Static assets cannot negotiate on `Accept`, so every page's Markdown
//! lives at `<canonical>.md`. HTML pages advertise it with a `Link` header
//! (and a `<link rel="alternate">` in the page); Markdown pages point back
//! to the canonical HTML. A path placeholder (`:id`) matches any one
//! segment, so `/vehicles/:id` also matches `/vehicles/thrax.md`: the later
//! `/vehicles/:id.md` rule removes that `Link` (`! Link`) before setting
//! its own. Cloudflare applies rules in pattern order, and `/x/:id` sorts
//! before `/x/:id.md`, so this holds whatever the file order.

use atlas_core::catalogue::{SITE, TYPES};

/// Cloudflare reads at most this many rules from `_headers`.
pub const MAX_HEADER_RULES: usize = 100;

const PAGE_CACHE: &str = "public, max-age=300";
const MARKDOWN: &str = "text/markdown; charset=utf-8";

struct Rule {
    pattern: String,
    headers: Vec<String>,
}

fn rule(pattern: impl Into<String>, headers: &[&str]) -> Rule {
    Rule {
        pattern: pattern.into(),
        headers: headers.iter().map(|h| (*h).to_owned()).collect(),
    }
}

fn alternate(markdown: &str) -> String {
    format!("Link: <{markdown}>; rel=\"alternate\"; type=\"text/markdown\"")
}

fn canonical(url: &str) -> String {
    format!("Link: <{url}>; rel=\"canonical\"")
}

/// An HTML page at `pattern` (may end in a placeholder) with its Markdown at `pattern.md`.
fn page_rules(pattern: &str) -> Vec<Rule> {
    let cache = format!("Cache-Control: {PAGE_CACHE}");
    let markdown_type = format!("Content-Type: {MARKDOWN}");
    let html = rule(
        pattern,
        &[&cache, &alternate(&format!("{SITE}{pattern}.md"))],
    );
    let mut md = rule(
        format!("{pattern}.md"),
        &[
            "! Link",
            &canonical(&format!("{SITE}{pattern}")),
            &markdown_type,
        ],
    );
    if !pattern.contains(':') {
        // A fixed path does not match its `.md` twin, so that rule needs its own cache header.
        md.headers.insert(0, cache.clone());
    }
    vec![html, md]
}

const IMMUTABLE: &str = "Cache-Control: public, max-age=31536000, immutable";

fn asset_rules() -> Vec<Rule> {
    let stable = ["Cache-Control: public, max-age=300"];
    vec![
        rule("/assets/*", &[IMMUTABLE]),
        rule("/fonts/*", &[IMMUTABLE]),
        // The app's JS snippets live in content-addressed folders (`snippets/<crate>-<hash>/`),
        // and atlas-shell names the app's entry points by their hash (`app.<hash>.js`,
        // `app_bg.<hash>.wasm`), so a new build has new paths. The Worker serves the wasm's
        // brotli-11 twin with the same header (`atlas-worker` `precompressed`).
        rule("/app/snippets/*", &[IMMUTABLE]),
        rule("/app/app.*.js", &[IMMUTABLE]),
        rule("/app/app_bg.*.wasm", &[IMMUTABLE]),
        rule("/icons/*", &["Cache-Control: public, max-age=86400"]),
        // The app's service worker (atlas-shell): browsers check it for updates on every visit.
        rule("/sw.js", &["Cache-Control: no-cache"]),
        rule(
            "/manifest.webmanifest",
            &[
                "Cache-Control: public, max-age=3600",
                "Content-Type: application/manifest+json",
            ],
        ),
        rule("/*.wasm", &["Content-Type: application/wasm"]),
        rule("/data/*", &["Access-Control-Allow-Origin: *"]),
        // The stable data URLs revalidate after five minutes; the hashed copies the app loads
        // (`atlas.<hash>.bin`, `basemap.<hash>.bin`; only they have two dots) never change.
        rule("/data/atlas.bin", &stable),
        rule("/data/basemap.bin", &stable),
        rule("/data/atlas-version.json", &stable),
        rule("/data/*.*.bin", &[IMMUTABLE]),
        // Binary packs: Cloudflare compresses only listed types, not
        // application/octet-stream; served as protobuf they travel brotli-compressed.
        rule("/data/*.bin", &["Content-Type: application/x-protobuf"]),
        // The 3D world: tile packs are named by a hash of their bytes (`k/<pack>.<hash>.bin`,
        // gzipped already); the manifest that names them revalidates on every visit.
        rule("/3d/k/*", &[IMMUTABLE]),
        rule("/3d/world.json", &["Cache-Control: no-cache"]),
    ]
}

fn discovery_rules() -> Vec<Rule> {
    let open = [
        "Cache-Control: public, max-age=300",
        "Access-Control-Allow-Origin: *",
    ];
    let typed = |pattern: &str, kind: &str| {
        let content_type = format!("Content-Type: {kind}");
        rule(pattern, &[open[0], open[1], &content_type])
    };
    vec![
        typed("/llms.txt", "text/plain; charset=utf-8"),
        typed("/llms-full.txt", "text/plain; charset=utf-8"),
        typed("/robots.txt", "text/plain; charset=utf-8"),
        typed("/sitemap.xml", "application/xml; charset=utf-8"),
        typed("/sitemaps/*", "application/xml; charset=utf-8"),
        typed("/openapi.json", "application/json"),
        typed("/api/openapi.json", "application/json"),
        // Prerendered layer features (atlas-site `add_layer_features`), as the Worker answered them.
        typed("/api/layers/*", "application/json"),
        typed("/api/v1/layers/*", "application/json"),
        rule("/.well-known/*", &open),
        rule(
            "/.well-known/api-catalog",
            &["Content-Type: application/linkset+json"],
        ),
        rule(
            "/.well-known/agent-skills/*.md",
            &[&format!("Content-Type: {MARKDOWN}")],
        ),
        rule(
            "/downloads/*",
            &[
                "Cache-Control: public, max-age=3600",
                "Access-Control-Allow-Origin: *",
            ],
        ),
        rule(
            "/downloads/*.ndjson",
            &["Content-Type: application/x-ndjson"],
        ),
        rule(
            "/downloads/*.geojson",
            &["Content-Type: application/geo+json"],
        ),
    ]
}

fn page_rule_set(places: bool) -> Vec<Rule> {
    let mut rules = vec![
        // Every single-segment Markdown page (`/types.md`, `/vehicles.md`, ...).
        rule(
            "/:page.md",
            &[
                &format!("Cache-Control: {PAGE_CACHE}"),
                "! Link",
                &canonical(&format!("{SITE}/:page")),
                &format!("Content-Type: {MARKDOWN}"),
            ],
        ),
        rule("/index.md", &["! Link", &canonical(&format!("{SITE}/"))]),
    ];
    let html_only = |pattern: &str| {
        rule(
            pattern,
            &[
                &format!("Cache-Control: {PAGE_CACHE}"),
                &alternate(&format!("{SITE}{pattern}.md")),
            ],
        )
    };
    rules.extend(["/types", "/categories"].map(html_only));
    rules.extend(TYPES.iter().map(|t| html_only(&format!("/{}", t.path))));
    rules.extend(page_rules("/categories/:id"));
    rules.extend(page_rules("/api/docs"));
    for t in TYPES {
        rules.extend(page_rules(&format!("/{}/:id", t.path)));
    }
    if places {
        rules.extend(page_rules("/places/:id"));
    }
    rules
}

fn render(rules: &[Rule]) -> String {
    let mut out = String::from(
        "# Generated by atlas-site. Edit crates/atlas-site/src/host.rs, not this file.\n",
    );
    for r in rules {
        out.push('\n');
        out.push_str(&r.pattern);
        out.push('\n');
        for h in &r.headers {
            out.push_str("  ");
            out.push_str(h);
            out.push('\n');
        }
    }
    out
}

/// The `_headers` file and how many rules it holds.
pub fn headers(places: bool) -> (String, usize) {
    let mut rules = asset_rules();
    rules.extend(discovery_rules());
    rules.extend(page_rule_set(places));
    (render(&rules), rules.len())
}

/// `_redirects`: aliases the TypeScript router answered on the same URL.
pub fn redirects() -> String {
    [
        "# Generated by atlas-site. 200 = rewrite (the URL stays).",
        "/.well-known/mcp /.well-known/mcp.json 200",
        "/.well-known/agent.json /.well-known/agent-card.json 200",
        "/index / 301",
        "",
    ]
    .join("\n")
}
