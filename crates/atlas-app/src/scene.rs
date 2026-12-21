//! The map's input from the atlas: every place as a `MapPoint` (coloured by its layer's tone in
//! the theme, tiered as the web map tiered them) and the area names. Built once per theme.

use std::collections::HashMap;
use std::sync::Arc;

use atlas_core::Atlas;
use atlas_map::color::Rgba;
use atlas_map::{MapPoint, MapRegion, RegionKind};
use atlas_theme::{Theme, Tone, linear_to_srgb};

/// A place's priority tier (`scripts/build-world.ts`, as atlas-map's sample tiers them): 0 shows
/// first and as a glyph, 3 only up close.
pub fn tier(category: &str, layer: &str) -> u8 {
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

/// A theme tone as atlas-map's sRGB colour.
pub fn tone_rgba(theme: &Theme, tone: &str) -> Rgba {
    let [r, g, b, a] = linear_to_srgb(theme.map().tone(Tone::or_neutral(Some(tone))));
    Rgba { r, g, b, a }
}

/// What the map draws from the atlas, and the lookups between places and map ids (a place's id
/// on the map is its index in `AtlasData::places`).
pub struct MapData {
    pub points: Arc<[MapPoint]>,
    pub regions: Arc<[MapRegion]>,
    /// The category glyphs the points name (`MapScene::glyphs`).
    pub glyphs: Arc<[&'static rune::Icon]>,
    /// Layer id → its bit in `MapScene::layers`.
    pub layer_bits: HashMap<String, u8>,
    /// Place id → its index.
    pub index: HashMap<String, u32>,
}

impl MapData {
    pub fn new(atlas: &Atlas, theme: &Theme) -> MapData {
        let data = atlas.data();
        let layer_bits: HashMap<String, u8> = data
            .layers
            .iter()
            .enumerate()
            .map(|(i, l)| (l.id.clone(), i.min(31) as u8))
            .collect();
        let tones: HashMap<&str, Rgba> = data
            .layers
            .iter()
            .map(|l| (l.id.as_str(), tone_rgba(theme, &l.tone)))
            .collect();
        let layer_of: HashMap<&str, &str> = data
            .categories
            .iter()
            .map(|c| (c.id.as_str(), c.layer.as_str()))
            .collect();
        let mut glyphs: Vec<&'static rune::Icon> = Vec::new();
        let mut glyph_of = |category: &str, layer: &str| -> u16 {
            let icon = crate::icons::glyph_for(category, layer);
            let at = glyphs
                .iter()
                .position(|g| g.name == icon.name)
                .unwrap_or_else(|| {
                    glyphs.push(icon);
                    glyphs.len() - 1
                });
            u16::try_from(at).unwrap_or(atlas_map::NO_GLYPH)
        };
        let points: Vec<MapPoint> = data
            .places
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let layer = *layer_of.get(p.category.as_str())?;
                Some(MapPoint {
                    id: i as u32,
                    x: p.position.x.get(),
                    y: p.position.y.get(),
                    color: tones
                        .get(layer)
                        .copied()
                        .unwrap_or_else(|| tone_rgba(theme, "bone")),
                    layer: *layer_bits.get(layer)?,
                    priority: tier(&p.category, layer),
                    label: Arc::from(p.name.as_str()),
                    glyph: glyph_of(&p.category, layer),
                })
            })
            .collect();
        let regions: Vec<MapRegion> = data
            .regions
            .iter()
            .filter_map(|r| {
                Some(MapRegion {
                    name: Arc::from(r.name.as_str()),
                    kind: RegionKind::from_name(&r.kind)?,
                    x: r.position.x.get(),
                    y: r.position.y.get(),
                    importance: r.importance.get(),
                })
            })
            .collect();
        let index = data
            .places
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id.clone(), i as u32))
            .collect();
        MapData {
            points: points.into(),
            regions: regions.into(),
            glyphs: glyphs.into(),
            layer_bits,
            index,
        }
    }

    /// The `MapScene::layers` mask with these layers hidden.
    pub fn layer_mask(&self, hidden: &[String]) -> u32 {
        self.layer_bits
            .iter()
            .filter(|(id, _)| !hidden.contains(id))
            .fold(0, |mask, (_, &bit)| mask | 1 << bit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_as_the_web_map() {
        assert_eq!(tier("banks", "crime"), 0);
        assert_eq!(tier("atms", "amenities"), 3);
        assert_eq!(tier("diners", "food"), 2);
        assert_eq!(tier("anything", "crime"), 1);
    }
}
