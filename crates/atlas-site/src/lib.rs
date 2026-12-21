//! Leonida Atlas build-time prerender.
//!
//! Everything the TypeScript Worker generated on request for people,
//! crawlers and agents, as static files: HTML and Markdown pages for every
//! entity, category and type; llms.txt, robots.txt, sitemaps, openapi.json
//! and the `/.well-known` documents; the bulk downloads; and the host's
//! `_headers` and `_redirects`. [`site::build`] returns them in memory; the
//! `atlas-site` binary writes them. The library does no I/O, so a Worker can
//! render a page that was not prerendered with [`site::page`].

pub mod discovery;
pub mod downloads;
pub mod host;
pub mod json;
pub mod openapi;
pub mod pages;
pub mod render;
pub mod site;
pub mod text;

pub use site::{Files, Inputs, Page, Places, build, page};
