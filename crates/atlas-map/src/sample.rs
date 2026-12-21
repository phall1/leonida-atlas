//! The demo's places and area names (`sample.bin`), cut from `data/atlas.json` by the
//! `atlas-map-basemap` tool so the standalone example runs without `atlas-core`. The app builds
//! its `MapScene` from `atlas-core` instead.
//!
//! Format (little endian): `b"LSMP"`, `u32` version 1, `u32` point count, then per point `f32`
//! x, y (game metres), 4 sRGB bytes, `u8` layer, `u8` priority, `u16` name length and UTF-8
//! name; `u32` region count, then per region `f32` x, y, `u8` kind (`RegionKind` order), `f32`
//! importance, `u16` name length and name.

use std::sync::Arc;

use crate::color::Rgba;
use crate::scene::{MapPoint, MapRegion, RegionKind};

const MAGIC: &[u8; 4] = b"LSMP";
const KINDS: [RegionKind; 5] = [
    RegionKind::City,
    RegionKind::Island,
    RegionKind::Nature,
    RegionKind::District,
    RegionKind::Neighborhood,
];

/// Places and area names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    pub points: Vec<MapPoint>,
    pub regions: Vec<MapRegion>,
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        if self.0.len() < n {
            return Err("sample: truncated".into());
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().expect("2")))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("4")))
    }
    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().expect("4")))
    }
    fn name(&mut self) -> Result<Arc<str>, String> {
        let n = usize::from(self.u16()?);
        Ok(String::from_utf8_lossy(self.take(n)?).into())
    }
}

impl Sample {
    pub fn from_bytes(bytes: &[u8]) -> Result<Sample, String> {
        let mut r = Reader(bytes);
        if r.take(4)? != MAGIC || r.u32()? != 1 {
            return Err("sample: not a version 1 sample".into());
        }
        let n = r.u32()?;
        let mut points = Vec::with_capacity(n as usize);
        for id in 0..n {
            let (x, y) = (f64::from(r.f32()?), f64::from(r.f32()?));
            let c = r.take(4)?;
            let color = Rgba {
                r: f32::from(c[0]) / 255.0,
                g: f32::from(c[1]) / 255.0,
                b: f32::from(c[2]) / 255.0,
                a: f32::from(c[3]) / 255.0,
            };
            let (layer, priority) = (r.u8()?, r.u8()?);
            points.push(MapPoint {
                id,
                x,
                y,
                color,
                layer,
                priority,
                label: r.name()?,
                // The demo draws one glyph per layer.
                glyph: u16::from(layer),
            });
        }
        let n = r.u32()?;
        let mut regions = Vec::with_capacity(n as usize);
        for _ in 0..n {
            let (x, y) = (f64::from(r.f32()?), f64::from(r.f32()?));
            let kind = *KINDS
                .get(usize::from(r.u8()?))
                .ok_or("sample: bad region kind")?;
            let importance = f64::from(r.f32()?);
            regions.push(MapRegion {
                name: r.name()?,
                kind,
                x,
                y,
                importance,
            });
        }
        Ok(Sample { points, regions })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        let name = |out: &mut Vec<u8>, s: &str| {
            let s = &s.as_bytes()[..s.len().min(u16::MAX as usize)];
            out.extend_from_slice(&(s.len() as u16).to_le_bytes());
            out.extend_from_slice(s);
        };
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&(self.points.len() as u32).to_le_bytes());
        for p in &self.points {
            out.extend_from_slice(&(p.x as f32).to_le_bytes());
            out.extend_from_slice(&(p.y as f32).to_le_bytes());
            out.extend_from_slice(&p.color.bytes());
            out.extend_from_slice(&[p.layer, p.priority]);
            name(&mut out, &p.label);
        }
        out.extend_from_slice(&(self.regions.len() as u32).to_le_bytes());
        for r in &self.regions {
            out.extend_from_slice(&(r.x as f32).to_le_bytes());
            out.extend_from_slice(&(r.y as f32).to_le_bytes());
            out.push(KINDS.iter().position(|k| *k == r.kind).unwrap_or(0) as u8);
            out.extend_from_slice(&(r.importance as f32).to_le_bytes());
            name(&mut out, &r.name);
        }
        out
    }
}

/// The sample from `data/atlas.json`: every place, coloured by its layer's night tone and
/// tiered as `scripts/build-world.ts` tiers them, and the area names the map labels.
#[cfg(feature = "build")]
pub fn from_atlas_json(text: &str) -> Result<Vec<u8>, String> {
    use serde_json::Value;
    let atlas: Value = serde_json::from_str(text).map_err(|e| format!("atlas.json: {e}"))?;
    let list = |k: &str| atlas[k].as_array().cloned().unwrap_or_default();
    let layers = list("layers");
    let layer_of = |id: &str| layers.iter().position(|l| l["id"].as_str() == Some(id));
    let categories: std::collections::HashMap<String, (usize, String)> = list("categories")
        .iter()
        .filter_map(|c| {
            let layer = c["layer"].as_str()?;
            Some((
                c["id"].as_str()?.to_string(),
                (layer_of(layer)?, layer.to_string()),
            ))
        })
        .collect();
    let points = list("places")
        .iter()
        .filter_map(|p| {
            let (layer, layer_id) = categories.get(p["category"].as_str()?)?;
            let tone = layers[*layer]["tone"].as_str().unwrap_or("bone");
            Some(MapPoint {
                id: 0,
                x: p["position"]["x"].as_f64()?,
                y: p["position"]["y"].as_f64()?,
                color: night_tone(tone),
                layer: *layer as u8,
                priority: tier(p["category"].as_str()?, layer_id),
                label: p["name"].as_str().unwrap_or("").into(),
                glyph: *layer as u16,
            })
        })
        .collect();
    let regions = list("regions")
        .iter()
        .filter_map(|r| {
            Some(MapRegion {
                name: r["name"].as_str()?.into(),
                kind: RegionKind::from_name(r["kind"].as_str()?)?,
                x: r["position"]["x"].as_f64()?,
                y: r["position"]["y"].as_f64()?,
                importance: r["importance"].as_f64().unwrap_or(0.0),
            })
        })
        .collect();
    Ok(Sample { points, regions }.to_bytes())
}

/// The night theme's tones (`src/theme/themes/night.json`).
#[cfg(feature = "build")]
fn night_tone(tone: &str) -> Rgba {
    Rgba::hex(match tone {
        "brass" => 0xc4ab7c,
        "clay" => 0xd39c87,
        "sea" => 0x82b4af,
        "slate" => 0x96a9c4,
        "sage" => 0x93b394,
        "dusk" => 0xbf9db6,
        _ => 0xbdb6a8,
    })
}

/// A place's priority tier, as `scripts/build-world.ts` decides it.
#[cfg(feature = "build")]
fn tier(category: &str, layer: &str) -> u8 {
    const TIER_0: &[&str] = &[
        "big-banks",
        "banks",
        "high-end-jewelry-stores",
        "contacts",
        "gun-stores",
        "mod-shops",
        "pay-n-spray",
        "purchasable-garages",
        "standout-vehicles",
        "spawn-hyper",
        "wildlife-legendary",
        "kentons-treasures",
        "landmark-safehouses",
        "landmark-airports",
        "landmark-racetracks",
        "presidential-bunkers",
        "ufo-abduction",
    ];
    const TIER_2_LAYERS: &[&str] = &[
        "food",
        "transit",
        "encounters",
        "amenities",
        "landmarks",
        "wildlife",
        "vehicles",
    ];
    const TIER_3: &[&str] = &[
        "bus-stops",
        "fuel-pumps",
        "electric-chargers",
        "atms",
        "landmark-landmarks-other",
        "wildlife-land-air",
        "wildlife-aquatic",
        "wildlife-pets",
        "spawn-boat",
        "spawn-trailer",
        "spawn-industrial",
        "spawn-pickup",
        "spawn-van",
        "spawn-quad-bike",
        "spawn-bicycle",
        "spawn-sedan",
        "spawn-suv",
        "spawn-utility",
        "spawn-bus",
        "spawn-law-enforcement",
        "spawn-truck",
        "spawn-other",
        "spawn-drone",
        "spawn-compact",
        "spawn-motorcycle",
        "spawn-off-road",
    ];
    if TIER_0.contains(&category) {
        0
    } else if TIER_3.contains(&category) {
        3
    } else if TIER_2_LAYERS.contains(&layer) {
        2
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_survives_the_round_trip() {
        let s = Sample {
            points: vec![MapPoint {
                id: 0,
                x: 1.5,
                y: -2.0,
                color: Rgba::hex(0xc4ab7c),
                layer: 3,
                priority: 1,
                label: "Bank".into(),
                glyph: 3,
            }],
            regions: vec![MapRegion {
                name: "Vice City".into(),
                kind: RegionKind::City,
                x: 10.0,
                y: 20.0,
                importance: 0.5,
            }],
        };
        let back = Sample::from_bytes(&s.to_bytes()).unwrap();
        assert_eq!(back.points[0].label, s.points[0].label);
        assert_eq!(back.points[0].color.bytes(), s.points[0].color.bytes());
        assert_eq!(back.regions, s.regions);
    }
}
