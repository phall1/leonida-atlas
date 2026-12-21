//! The compact, versioned binary bundle (`atlas.bin`).
//!
//! Layout: the 4-byte magic `ATLS`, the format version as a little-endian
//! u32, then one postcard-encoded [`Wire`]. The search index and the
//! id-sorted place order are computed when bundling, so loading only
//! decodes and builds cheap lookups.
//!
//! Format 2 codes for the transfer (brotli on the wire): positions in whole
//! centimetres ([`crate::model::Position`]), road nodes as coordinate deltas
//! with per-node degrees and edge targets relative to their source, and the
//! search index's term offsets as posting-list lengths. About 30% smaller
//! than format 1 after brotli for the same data.

use crate::fts::SearchIndex;
use crate::model::{AtlasData, RoadGraphData};
use crate::wire::encoding_binary;
use serde::{Deserialize, Serialize};

pub const MAGIC: &[u8; 4] = b"ATLS";
/// Bump when the encoding of any bundled type changes.
pub const FORMAT_VERSION: u32 = 2;

/// Everything the engine reads, as written to `atlas.bin`.
#[derive(Clone, Debug, PartialEq)]
pub struct Bundle {
    pub data: AtlasData,
    pub roads: RoadGraphData,
    pub search: SearchIndex,
    /// Place positions sorted by id (byte order), for id lookups.
    pub places_by_id: Vec<u32>,
}

/// The bundle as encoded.
#[derive(Serialize, Deserialize)]
struct Wire {
    data: AtlasData,
    roads: RoadsWire,
    search: SearchIndex,
    places_by_id: Vec<u32>,
}

/// The road graph for the wire: node coordinates as deltas from the previous node (they are
/// written in road order, so neighbours are close), each node's degree instead of CSR offsets,
/// and every edge target relative to its source node.
#[derive(Serialize, Deserialize)]
struct RoadsWire {
    unit: String,
    xy: Vec<i32>,
    degrees: Vec<u32>,
    targets: Vec<i64>,
}

impl RoadsWire {
    fn new(roads: &RoadGraphData) -> RoadsWire {
        let mut previous = [0i32; 2];
        let xy = roads
            .xy
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let d = v.wrapping_sub(previous[i % 2]);
                previous[i % 2] = v;
                d
            })
            .collect();
        let degrees = roads.offsets.windows(2).map(|w| w[1] - w[0]).collect();
        let mut targets = Vec::with_capacity(roads.targets.len());
        for (node, w) in roads.offsets.windows(2).enumerate() {
            let edges = roads
                .targets
                .get(w[0] as usize..w[1] as usize)
                .unwrap_or(&[]);
            targets.extend(edges.iter().map(|&t| i64::from(t) - node as i64));
        }
        RoadsWire {
            unit: roads.unit.clone(),
            xy,
            degrees,
            targets,
        }
    }

    fn graph(self) -> Result<RoadGraphData, BundleError> {
        let corrupt = |what: &str| BundleError::Corrupt(format!("road graph: {what}"));
        let mut previous = [0i32; 2];
        let xy = self
            .xy
            .iter()
            .enumerate()
            .map(|(i, &d)| {
                previous[i % 2] = previous[i % 2].wrapping_add(d);
                previous[i % 2]
            })
            .collect();
        let mut offsets = Vec::with_capacity(self.degrees.len() + 1);
        offsets.push(0u32);
        let mut targets = Vec::with_capacity(self.targets.len());
        let mut edges = self.targets.iter();
        for (node, &degree) in self.degrees.iter().enumerate() {
            for _ in 0..degree {
                let relative = edges.next().ok_or_else(|| corrupt("too few edges"))?;
                let target = u32::try_from(node as i64 + relative)
                    .map_err(|_| corrupt("edge target out of range"))?;
                targets.push(target);
            }
            offsets.push(targets.len() as u32);
        }
        if edges.next().is_some() {
            return Err(corrupt("too many edges"));
        }
        Ok(RoadGraphData {
            unit: self.unit,
            xy,
            offsets,
            targets,
        })
    }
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
        let mut search = self.search.clone();
        search.delta();
        let wire = Wire {
            data: self.data.clone(),
            roads: RoadsWire::new(&self.roads),
            search,
            places_by_id: self.places_by_id.clone(),
        };
        let body =
            encoding_binary(|| postcard::to_allocvec(&wire)).expect("a bundle always encodes");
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
        let wire: Wire =
            postcard::from_bytes(&bytes[8..]).map_err(|e| BundleError::Corrupt(e.to_string()))?;
        let mut search = wire.search;
        search.undelta();
        Ok(Bundle {
            data: wire.data,
            roads: wire.roads.graph()?,
            search,
            places_by_id: wire.places_by_id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn road_graphs_survive_the_wire() {
        let roads = RoadGraphData {
            unit: "dm".into(),
            xy: vec![100, -200, 105, -190, i32::MAX, i32::MIN, 0, 0],
            offsets: vec![0, 2, 3, 3, 4],
            targets: vec![1, 3, 0, 2],
        };
        let back = RoadsWire::new(&roads).graph().expect("decodes");
        assert_eq!(back, roads);
    }

    #[test]
    fn positions_come_back_bit_for_bit() {
        use crate::model::Position;
        use crate::wire::Num;
        let cases = [
            (292.75, 3804.33, None),
            (-2586.1, 858.3, Some(2.38)),
            (-1114.0, 1554.0, Some(-0.0)),
            (0.1 + 0.2, 1e-9, None),
            (-0.0, 12_345_678.91, Some(f64::MAX)),
        ];
        for (x, y, z) in cases {
            let p = Position {
                x: Num(x),
                y: Num(y),
                z: z.map(Num),
            };
            let bytes = postcard::to_allocvec(&p).expect("encodes");
            let back: Position = postcard::from_bytes(&bytes).expect("decodes");
            let bits =
                |p: &Position| (p.x.0.to_bits(), p.y.0.to_bits(), p.z.map(|z| z.0.to_bits()));
            assert_eq!(bits(&back), bits(&p), "{x} {y} {z:?}");
        }
        let json = serde_json::to_string(&Position {
            x: Num(292.75),
            y: Num(-3.0),
            z: None,
        })
        .expect("json");
        assert_eq!(json, r#"{"x":292.75,"y":-3}"#);
    }

    #[test]
    fn a_short_edge_list_is_corrupt() {
        let mut wire = RoadsWire::new(&RoadGraphData {
            unit: "dm".into(),
            xy: vec![0, 0, 1, 1],
            offsets: vec![0, 1, 2],
            targets: vec![1, 0],
        });
        wire.targets.pop();
        assert!(matches!(wire.graph(), Err(BundleError::Corrupt(_))));
    }
}
