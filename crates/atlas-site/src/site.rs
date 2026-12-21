//! Every prerendered file, as `(path, bytes)` relative to the output root,
//! and the per-path page lookup a Worker can reuse for pages that are not
//! prerendered (places, by default).

use crate::discovery::{self, sha256_hex};
use crate::downloads::downloads;
use crate::host;
use crate::json::pretty;
use crate::openapi;
use crate::pages::{
    categories_doc, category_doc, entity_doc, entity_index_doc, place_doc, types_doc,
};
use crate::render::{Doc, front_matter, to_html, to_markdown};
use atlas_core::Atlas;
use atlas_core::catalogue::{TYPES, decode_component, type_by_path, type_spec};
use std::collections::BTreeMap;

/// Whether to prerender a page per place. 30,000 places make 60,000 files,
/// three times Cloudflare's free-plan limit of 20,000 files per deploy, so by
/// default the Worker renders them with [`page`] when no file matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Places {
    None,
    All,
}

pub struct Inputs<'a> {
    pub atlas: &'a Atlas,
    /// `data/atlas.json`, exactly as the pipeline wrote it (the download).
    pub atlas_json: &'a [u8],
    /// The MCP registry metadata (`server.json` at the repo root), if any.
    pub server_json: Option<&'a [u8]>,
}

/// One page in both representations.
pub struct Page {
    pub html: String,
    pub markdown: String,
}

impl Page {
    fn of(doc: &Doc) -> Page {
        Page {
            html: to_html(doc),
            markdown: to_markdown(doc),
        }
    }
}

pub type Files = BTreeMap<String, Vec<u8>>;

/// The page at a site path (`/vehicles/thrax`, `/places/gtadb:L12`,
/// `/categories/x`, `/types`), with or without `.md`. `None` is a 404.
pub fn page(atlas: &Atlas, path: &str) -> Option<Page> {
    let raw = decode_component(path);
    let path = raw.strip_suffix(".md").unwrap_or(&raw);
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let doc = match segments.as_slice() {
        ["types"] => types_doc(&atlas.types()),
        ["categories"] => categories_doc(&atlas.catalog()),
        ["categories", id] => {
            let catalog = atlas.catalog();
            let category = catalog.categories.iter().find(|c| c.id == *id)?;
            category_doc(category, &atlas.place_index(Some(id)))
        }
        ["places", id] => place_doc(&atlas.place(id).ok()?),
        [kind] => {
            let spec = type_by_path(kind)?;
            let types = atlas.types();
            entity_index_doc(
                spec,
                &atlas.entity_index(Some(spec.kind)),
                types.types.iter().find(|t| t.kind == spec.kind),
            )
        }
        [kind, key] => {
            let spec = type_by_path(kind)?;
            let detail = atlas.entity(&format!("{}:{key}", spec.kind)).ok()?;
            entity_doc(&detail, type_spec(&detail.entity.kind)?)
        }
        _ => return None,
    };
    Some(Page::of(&doc))
}

fn put(files: &mut Files, path: impl Into<String>, body: impl Into<Vec<u8>>) {
    files.insert(path.into(), body.into());
}

/// `foo.html` serves `/foo` without a redirect (Cloudflare's default
/// `auto-trailing-slash` would send `/foo` to `/foo/` for `foo/index.html`).
fn put_page(files: &mut Files, path: &str, page: Page) {
    put(files, format!("{path}.html"), page.html);
    put(files, format!("{path}.md"), page.markdown);
}

fn put_site_page(files: &mut Files, atlas: &Atlas, path: &str) {
    let page = page(atlas, &format!("/{path}")).unwrap_or_else(|| panic!("/{path} renders"));
    put_page(files, path, page);
}

fn add_pages(files: &mut Files, atlas: &Atlas, places: Places) {
    put_site_page(files, atlas, "types");
    put_site_page(files, atlas, "categories");
    for c in atlas.catalog().categories {
        put_site_page(files, atlas, &format!("categories/{}", c.id));
    }
    for t in TYPES {
        put_site_page(files, atlas, t.path);
    }
    for e in atlas.entity_index(None) {
        let spec = type_spec(&e.kind).expect("indexed entities have a known type");
        put_site_page(
            files,
            atlas,
            &format!("{}/{}", spec.path, &e.id[e.kind.len() + 1..]),
        );
    }
    if places == Places::All {
        for p in atlas.place_index(None) {
            put_site_page(files, atlas, &format!("places/{}", p.id));
        }
    }
}

fn add_discovery(files: &mut Files, atlas: &Atlas) {
    let (overview, types) = (atlas.overview(), atlas.types());
    let llms = discovery::llms_txt(&overview, &types);
    put(files, "index.md", format!("{}{llms}", front_matter()));
    put(files, "llms.txt", llms);
    put(files, "llms-full.txt", discovery::llms_full(atlas));
    put(files, "robots.txt", discovery::robots_txt());
    let sitemaps = discovery::sitemaps(atlas);
    let index: Vec<String> = sitemaps
        .iter()
        .map(|(name, _)| format!("{}/sitemaps/{name}.xml", atlas_core::catalogue::SITE))
        .collect();
    put(
        files,
        "sitemap.xml",
        discovery::sitemap_index(&index, &overview.built_at),
    );
    for (name, urls) in &sitemaps {
        put(
            files,
            format!("sitemaps/{name}.xml"),
            discovery::urlset(urls, &overview.built_at),
        );
    }
    let skill = discovery::skill_md();
    let well_known = [
        ("api-catalog", discovery::api_catalog()),
        ("mcp/server-card.json", discovery::server_card()),
        ("mcp.json", discovery::mcp_manifest()),
        ("agent-card.json", discovery::agent_card()),
        ("ai-catalog.json", discovery::ai_catalog()),
        ("agent-skills/index.json", discovery::agent_skills(&skill)),
    ];
    for (path, doc) in well_known {
        put(files, format!(".well-known/{path}"), pretty(&doc));
    }
    put(files, discovery::SKILL_PATH.trim_start_matches('/'), skill);
}

fn add_api_docs(files: &mut Files) {
    let doc = openapi::document();
    put(files, "openapi.json", pretty(&doc));
    put(files, "api/openapi.json", openapi::compact());
    put_page(files, "api/docs", Page::of(&openapi::docs_page(&doc)));
}

/// `/api/layers/<id>/features` and its `/api/v1` alias, byte for byte what the
/// Worker answers. They are static per data version, and the large ones (3 MB
/// of vehicles) would cost the Worker tens of milliseconds and megabytes of memory.
fn add_layer_features(files: &mut Files, atlas: &Atlas) {
    for layer in &atlas.data().layers {
        let path = format!("/layers/{}/features", layer.id);
        let body = atlas_core::api::handle(atlas, "GET", &path, &[], None).body_text();
        put(files, format!("api/v1{path}"), body.clone());
        put(files, format!("api{path}"), body);
    }
}

/// Every file atlas-site writes. Deterministic: the same inputs give the same bytes.
pub fn build(inputs: &Inputs, places: Places) -> Files {
    let mut files = Files::new();
    add_pages(&mut files, inputs.atlas, places);
    add_discovery(&mut files, inputs.atlas);
    add_api_docs(&mut files);
    add_layer_features(&mut files, inputs.atlas);
    for (name, body) in downloads(inputs.atlas.data(), inputs.atlas_json) {
        put(&mut files, format!("downloads/{name}"), body);
    }
    if let Some(server) = inputs.server_json {
        put(&mut files, "server.json", server);
    }
    let (headers, _) = host::headers(places == Places::All);
    put(&mut files, "_headers", headers);
    put(&mut files, "_redirects", host::redirects());
    files
}

/// A digest of the whole output, for determinism checks.
pub fn digest(files: &Files) -> String {
    let mut all = Vec::new();
    for (path, body) in files {
        all.extend_from_slice(path.as_bytes());
        all.push(0);
        all.extend_from_slice(sha256_hex(body).as_bytes());
    }
    sha256_hex(&all)
}
