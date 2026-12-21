//! The Leonida Atlas Worker: `/api/*` and `/mcp` over `atlas-core`.
//!
//! Stateless. The bundle (`/data/atlas.bin`) comes from the static assets
//! and is decoded once per isolate, and only when a request needs it.
//! Everything that decides a reply is a pure function over [`http::Incoming`],
//! tested natively; `entry` (wasm only) does the I/O.

pub mod api;
pub mod http;
pub mod mcp;
pub mod route;

#[cfg(target_arch = "wasm32")]
mod entry;
