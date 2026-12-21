//! Leonida Atlas query engine.
//!
//! Pure Rust, no I/O, wasm-safe: decode a bundle with [`Atlas::from_bytes`]
//! (or build one from the JSON data with [`Atlas::from_data`]) and ask it
//! anything the HTTP API and the MCP tools answer. Every response
//! serialises to the same JSON the TypeScript engine served.

pub mod api;
pub mod atlas;
pub mod bundle;
pub mod catalogue;
pub mod collate;
pub mod fold;
pub mod fts;
pub mod geo;
pub mod knowledge;
pub mod model;
pub mod planner;
pub mod porter;
pub mod queries;
pub mod roads;
pub mod text;
pub mod tools;
pub mod wire;

pub use atlas::Atlas;
pub use bundle::{Bundle, BundleError, FORMAT_VERSION};
pub use queries::QueryError;
pub use tools::{ToolError, call, tools};
