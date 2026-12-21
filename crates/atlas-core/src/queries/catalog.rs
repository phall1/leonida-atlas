//! What the atlas holds: overview, catalog, regions and layer features.

use crate::atlas::Atlas;
use crate::geo::to_lng_lat;
use crate::model::{Category, Layer, Region, Source};
use crate::queries::num;
use crate::text::{match_token, stemmed_tokens};
use crate::wire::js_round;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Counts {
    pub places: u64,
    pub categories: u64,
    pub regions: u64,
    pub vehicles: u64,
    pub weapons: u64,
    pub species: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LayerCount {
    pub layer: Layer,
    pub count: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub name: String,
    pub built_at: String,
    pub counts: Counts,
    pub layers: Vec<LayerCount>,
    pub sources: Vec<Source>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Catalog {
    pub layers: Vec<Layer>,
    pub categories: Vec<Category>,
    pub regions: Vec<Region>,
    pub sources: Vec<Source>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Geometry {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub coordinates: [Coord; 2],
}

/// A coordinate that prints like JavaScript.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Coord(#[serde(serialize_with = "num")] pub f64);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FeatureProperties {
    pub id: String,
    pub name: String,
    pub category: String,
    pub layer: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Feature {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub id: String,
    pub geometry: Geometry,
    pub properties: FeatureProperties,
}

/// `GET /api/layers/:layer/features`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FeatureCollection {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub features: Vec<Feature>,
}

/// One place, for sitemaps and index pages.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PlaceIndexEntry {
    pub id: String,
    pub name: String,
    pub category: String,
}

impl Atlas {
    fn ordered_layers(&self) -> Vec<Layer> {
        self.lookup
            .layers
            .iter()
            .map(|&i| self.data.layers[i].clone())
            .collect()
    }

    fn ordered_categories(&self) -> impl Iterator<Item = &Category> {
        self.lookup
            .categories
            .iter()
            .map(|&i| &self.data.categories[i])
    }

    pub fn overview(&self) -> Overview {
        let layer_count = |id: &str| {
            self.ordered_categories()
                .filter(|c| c.layer == id)
                .map(|c| c.count.0 as u64)
                .sum()
        };
        Overview {
            name: "Leonida Atlas".into(),
            built_at: self.data.built_at.clone(),
            counts: Counts {
                places: self.ordered_categories().map(|c| c.count.0 as u64).sum(),
                categories: self.data.categories.len() as u64,
                regions: self.data.regions.len() as u64,
                vehicles: self.data.vehicles.len() as u64,
                weapons: self.data.weapons.len() as u64,
                species: self.data.species.len() as u64,
            },
            layers: self
                .ordered_layers()
                .into_iter()
                .map(|layer| LayerCount {
                    count: layer_count(&layer.id),
                    layer,
                })
                .collect(),
            sources: self.data.sources.clone(),
        }
    }

    pub fn catalog(&self) -> Catalog {
        Catalog {
            layers: self.ordered_layers(),
            categories: self.ordered_categories().cloned().collect(),
            regions: self.data.regions.clone(),
            sources: self.data.sources.clone(),
        }
    }

    /// Every region, or those whose name matches every word of `q`.
    pub fn regions(&self, q: Option<&str>) -> Vec<Region> {
        let Some(q) = q.filter(|q| !q.is_empty()) else {
            return self.data.regions.clone();
        };
        let tokens = stemmed_tokens(q);
        self.data
            .regions
            .iter()
            .zip(&self.lookup.region_words)
            .filter(|(_, words)| tokens.iter().all(|t| match_token(words, t) > 0.0))
            .map(|(r, _)| r.clone())
            .collect()
    }

    /// Every place of a layer as GeoJSON points in map degrees.
    pub fn layer_features(&self, layer: &str) -> FeatureCollection {
        let places = self
            .places
            .by_layer
            .get(layer)
            .map_or(&[][..], Vec::as_slice);
        let features = places
            .iter()
            .map(|&i| {
                let place = self.place_at(i);
                let [lng, lat] = to_lng_lat(place.position.xy());
                Feature {
                    kind: "Feature",
                    id: place.id.clone(),
                    geometry: Geometry {
                        kind: "Point",
                        coordinates: [Coord(round7(lng)), Coord(round7(lat))],
                    },
                    properties: FeatureProperties {
                        id: place.id.clone(),
                        name: place.name.clone(),
                        category: place.category.clone(),
                        layer: layer.to_owned(),
                    },
                }
            })
            .collect();
        FeatureCollection {
            kind: "FeatureCollection",
            features,
        }
    }

    /// Every place id and name (by id), or one category's places (by name).
    pub fn place_index(&self, category: Option<&str>) -> Vec<PlaceIndexEntry> {
        let entry = |i: u32| {
            let p = self.place_at(i);
            PlaceIndexEntry {
                id: p.id.clone(),
                name: p.name.clone(),
                category: p.category.clone(),
            }
        };
        match category {
            None => self.places_by_id.iter().map(|&i| entry(i)).collect(),
            Some(id) => {
                let mut list: Vec<u32> = self
                    .data
                    .places
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.category == id)
                    .map(|(i, _)| i as u32)
                    .collect();
                list.sort_by(|&a, &b| self.place_at(a).name.cmp(&self.place_at(b).name));
                list.into_iter().map(entry).collect()
            }
        }
    }
}

fn round7(v: f64) -> f64 {
    js_round(v * 1e7) / 1e7
}
