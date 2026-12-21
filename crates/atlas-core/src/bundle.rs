//! The compact, versioned binary bundle (`atlas.bin`).
//!
//! Layout: the 4-byte magic `ATLS`, the format version as a little-endian
//! u32, then one postcard-encoded [`Bundle`]. The search index and the
//! id-sorted place order are computed when bundling, so loading only
//! decodes and builds cheap lookups.

use crate::fts::SearchIndex;
use crate::model::{AtlasData, RoadGraphData};
use crate::wire::encoding_binary;
use serde::{Deserialize, Serialize};

pub const MAGIC: &[u8; 4] = b"ATLS";
/// Bump when the encoding of any bundled type changes.
pub const FORMAT_VERSION: u32 = 1;

/// Everything the engine reads, as written to `atlas.bin`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bundle {
    pub data: AtlasData,
    pub roads: RoadGraphData,
    pub search: SearchIndex,
    /// Place positions sorted by id (byte order), for id lookups.
    pub places_by_id: Vec<u32>,
}

/// Why a bundle could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BundleError {
    NotABundle,
    UnsupportedFormat { found: u32, expected: u32 },
    Corrupt(String),
}

impl std::fmt::Display for BundleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BundleError::NotABundle => write!(f, "not an atlas bundle (bad magic)"),
            BundleError::UnsupportedFormat { found, expected } => {
                write!(
                    f,
                    "bundle format {found} is not supported (this engine reads {expected})"
                )
            }
            BundleError::Corrupt(reason) => write!(f, "corrupt bundle: {reason}"),
        }
    }
}

impl std::error::Error for BundleError {}

impl Bundle {
    /// Builds the derived indexes for a dataset and its road graph.
    pub fn new(data: AtlasData, roads: RoadGraphData) -> Bundle {
        let search = SearchIndex::build(&data);
        let mut places_by_id: Vec<u32> = (0..data.places.len() as u32).collect();
        places_by_id.sort_by(|&a, &b| data.places[a as usize].id.cmp(&data.places[b as usize].id));
        Bundle {
            data,
            roads,
            search,
            places_by_id,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut copy = self.clone();
        copy.search.delta();
        let body =
            encoding_binary(|| postcard::to_allocvec(&copy)).expect("a bundle always encodes");
        let mut out = Vec::with_capacity(body.len() + 8);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Bundle, BundleError> {
        if bytes.len() < 8 || &bytes[..4] != MAGIC {
            return Err(BundleError::NotABundle);
        }
        let found = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        if found != FORMAT_VERSION {
            return Err(BundleError::UnsupportedFormat {
                found,
                expected: FORMAT_VERSION,
            });
        }
        let mut bundle: Bundle =
            postcard::from_bytes(&bytes[8..]).map_err(|e| BundleError::Corrupt(e.to_string()))?;
        bundle.search.undelta();
        Ok(bundle)
    }
}
