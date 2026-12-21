//! The loaded atlas: the dataset plus the in-memory indexes every query
//! uses, built once at load. This replaces the SQLite store and its indexes.

use crate::bundle::{Bundle, BundleError};
use crate::fts::SearchIndex;
use crate::knowledge::Knowledge;
use crate::model::{AtlasData, Category, Place, Point, RoadGraphData};
use crate::roads::Roads;
use crate::text::{stem, tokenize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Spatial grid cell size in metres.
const GRID: f64 = 500.0;

/// Category matching words, split by how specific they are.
pub(crate) struct IndexedCategory {
    pub category: usize,
    pub own: Vec<String>,
    pub specific: Vec<String>,
    pub general: Vec<String>,
}

/// Lookups over the small tables, as the TypeScript `Lookup` held them.
pub(crate) struct Lookup {
    /// Categories by layer id, then count, largest first.
    pub categories: Vec<usize>,
    pub category_by_id: HashMap<String, usize>,
    pub indexed_categories: Vec<IndexedCategory>,
    /// Layers in display order.
    pub layers: Vec<usize>,
    pub region_words: Vec<Vec<String>>,
    pub vehicle_words: Vec<Vec<String>>,
    pub vehicle_by_id: HashMap<String, usize>,
    /// The six areas with the most spawns of each vehicle.
    pub vehicle_areas: HashMap<String, Vec<(String, u32)>>,
    /// Weapons by class, then name.
    pub weapons: Vec<usize>,
    pub weapon_words: Vec<Vec<String>>,
    /// Species by name.
    pub species: Vec<usize>,
    pub species_name_words: Vec<Vec<String>>,
    pub species_words: Vec<Vec<String>>,
}

/// Place indexes: by category, vehicle, species, layer and position.
pub(crate) struct PlaceIndex {
    /// Each place's category, if the catalogue has it.
    pub category: Vec<Option<usize>>,
    pub by_category: Vec<Vec<u32>>,
    pub by_layer: HashMap<String, Vec<u32>>,
    pub by_vehicle: HashMap<String, Vec<u32>>,
    pub by_species: HashMap<String, Vec<u32>>,
    pub grid: HashMap<(i32, i32), Vec<u32>>,
}

/// The atlas, ready to answer every query.
pub struct Atlas {
    pub(crate) data: AtlasData,
    pub(crate) roads: RoadIndex,
    pub(crate) search: SearchIndex,
    pub(crate) places_by_id: Vec<u32>,
    pub(crate) lookup: Lookup,
    pub(crate) places: PlaceIndex,
    pub(crate) knowledge: Knowledge,
}

/// The road index routes and tours read: built at load, or from the graph on first use for an
/// atlas loaded with [`Atlas::from_bytes_deferred`].
pub(crate) struct RoadIndex {
    graph: Mutex<Option<RoadGraphData>>,
    built: OnceLock<Roads>,
}

impl RoadIndex {
    fn new(graph: RoadGraphData, defer: bool) -> RoadIndex {
        let index = RoadIndex {
            graph: Mutex::new(Some(graph)),
            built: OnceLock::new(),
        };
        if !defer {
            index.get();
        }
        index
    }

    pub(crate) fn get(&self) -> &Roads {
        self.built.get_or_init(|| {
            let graph = self
                .graph
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take()
                .unwrap_or_default();
            Roads::new(&graph)
        })
    }
}

impl std::ops::Deref for RoadIndex {
    type Target = Roads;
    fn deref(&self) -> &Roads {
        self.get()
    }
}

impl Atlas {
    /// Decodes an `atlas.bin` bundle and builds the lookups.
    pub fn from_bytes(bytes: &[u8]) -> Result<Atlas, BundleError> {
        Ok(Atlas::from_bundle(Bundle::decode(bytes)?))
    }

    /// [`Atlas::from_bytes`] for a page waiting on it: the road index, which only routes and
    /// tours read, is built on their first call (or by [`Atlas::warm`]) instead of now.
    pub fn from_bytes_deferred(bytes: &[u8]) -> Result<Atlas, BundleError> {
        Ok(Atlas::from_bundle_deferred(Bundle::decode(bytes)?))
    }

    /// [`Atlas::from_bundle`], leaving the road index for later as [`Atlas::from_bytes_deferred`]
    /// does.
    pub fn from_bundle_deferred(bundle: Bundle) -> Atlas {
        Atlas::build(bundle, true)
    }

    /// Builds whatever [`Atlas::from_bytes_deferred`] left for later.
    pub fn warm(&self) {
        self.roads.get();
    }

    /// Builds an atlas straight from the JSON data (bundling on the fly).
    pub fn from_data(data: AtlasData, roads: RoadGraphData) -> Atlas {
        Atlas::from_bundle(Bundle::new(data, roads))
    }

    pub fn from_bundle(bundle: Bundle) -> Atlas {
        Atlas::build(bundle, false)
    }

    fn build(bundle: Bundle, defer: bool) -> Atlas {
        let Bundle {
            data,
            roads,
            search,
            places_by_id,
        } = bundle;
        let lookup = build_lookup(&data);
        let places = build_place_index(&data, &lookup);
        let knowledge = Knowledge::new(&data.entities);
        let roads = RoadIndex::new(roads, defer);
        Atlas {
            data,
            roads,
            search,
            places_by_id,
            lookup,
            places,
            knowledge,
        }
    }

    /// The dataset as loaded.
    pub fn data(&self) -> &AtlasData {
        &self.data
    }

    pub(crate) fn place_by_id(&self, id: &str) -> Option<usize> {
        let at = self
            .places_by_id
            .partition_point(|&i| self.data.places[i as usize].id.as_str() < id);
        let index = *self.places_by_id.get(at)? as usize;
        (self.data.places[index].id == id).then_some(index)
    }

    pub(crate) fn category_of(&self, place: usize) -> Option<&Category> {
        self.places.category[place].map(|c| &self.data.categories[c])
    }

    /// The store's `layer` column: the category's layer, or empty.
    pub(crate) fn layer_of(&self, place: usize) -> &str {
        self.category_of(place).map_or("", |c| c.layer.as_str())
    }

    pub(crate) fn category(&self, id: &str) -> Option<&Category> {
        self.lookup
            .category_by_id
            .get(id)
            .map(|&i| &self.data.categories[i])
    }

    pub(crate) fn place_at(&self, index: u32) -> &Place {
        &self.data.places[index as usize]
    }

    /// Every place inside the circle, in no particular order.
    pub(crate) fn within(&self, center: Point, radius: f64) -> Vec<u32> {
        let mut out = self.within_box(center, radius);
        out.retain(|&i| {
            crate::geo::distance_sq(self.place_at(i).position.xy(), center) <= radius * radius
        });
        out
    }

    /// Every place inside the square `center ± half`, in no particular order.
    pub(crate) fn within_box(&self, center: Point, half: f64) -> Vec<u32> {
        let mut out = Vec::new();
        if half.is_nan() || half < 0.0 {
            return out;
        }
        let (x0, x1) = (cell(center.x - half), cell(center.x + half));
        let (y0, y1) = (cell(center.y - half), cell(center.y + half));
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                let Some(list) = self.places.grid.get(&(cx, cy)) else {
                    continue;
                };
                out.extend(
                    list.iter()
                        .copied()
                        .filter(|&i| in_box(self.place_at(i), center, half)),
                );
            }
        }
        out
    }
}

/// `x BETWEEN cx - r AND cx + r AND y BETWEEN cy - r AND cy + r`.
fn in_box(place: &Place, center: Point, half: f64) -> bool {
    let p = place.position.xy();
    p.x >= center.x - half
        && p.x <= center.x + half
        && p.y >= center.y - half
        && p.y <= center.y + half
}

fn cell(v: f64) -> i32 {
    (v / GRID).floor().clamp(-1e6, 1e6) as i32
}

fn build_lookup(data: &AtlasData) -> Lookup {
    let mut categories: Vec<usize> = (0..data.categories.len()).collect();
    categories.sort_by(|&a, &b| {
        let (ca, cb) = (&data.categories[a], &data.categories[b]);
        ca.layer
            .cmp(&cb.layer)
            .then(cb.count.0.total_cmp(&ca.count.0))
    });
    let mut layers: Vec<usize> = (0..data.layers.len()).collect();
    layers.sort_by(|&a, &b| data.layers[a].order.0.total_cmp(&data.layers[b].order.0));
    let indexed_categories = index_categories(data, &categories, &layers);
    let words = |text: String| tokenize(&text).iter().map(|t| stem(t)).collect::<Vec<_>>();
    let mut weapons: Vec<usize> = (0..data.weapons.len()).collect();
    weapons.sort_by(|&a, &b| {
        let (wa, wb) = (&data.weapons[a], &data.weapons[b]);
        wa.weapon_class
            .cmp(&wb.weapon_class)
            .then(wa.name.cmp(&wb.name))
    });
    let mut species: Vec<usize> = (0..data.species.len()).collect();
    species.sort_by(|&a, &b| data.species[a].name.cmp(&data.species[b].name));
    Lookup {
        category_by_id: data
            .categories
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id.clone(), i))
            .collect(),
        indexed_categories,
        region_words: data.regions.iter().map(|r| words(r.name.clone())).collect(),
        vehicle_words: data
            .vehicles
            .iter()
            .map(|v| {
                words(format!(
                    "{} {} {} {} {}",
                    v.name,
                    v.make.as_deref().unwrap_or(""),
                    v.model,
                    v.vehicle_class,
                    v.kind
                ))
            })
            .collect(),
        vehicle_by_id: data
            .vehicles
            .iter()
            .enumerate()
            .map(|(i, v)| (v.id.clone(), i))
            .collect(),
        vehicle_areas: vehicle_areas(&data.places),
        weapon_words: data
            .weapons
            .iter()
            .map(|w| {
                words(format!(
                    "{} {} {} {}",
                    w.name,
                    w.manufacturer.as_deref().unwrap_or(""),
                    w.weapon_class,
                    w.slot.as_deref().unwrap_or("")
                ))
            })
            .collect(),
        species_name_words: data.species.iter().map(|s| words(s.name.clone())).collect(),
        species_words: data
            .species
            .iter()
            .map(|s| words(format!("{} {} {}", s.name, s.id.replace('-', " "), s.group)))
            .collect(),
        categories,
        layers,
        weapons,
        species,
    }
}

/// Keywords shared by every category of a layer are general; the rest are specific.
fn index_categories(data: &AtlasData, ordered: &[usize], layers: &[usize]) -> Vec<IndexedCategory> {
    let words = |text: &str| tokenize(text).iter().map(|t| stem(t)).collect::<Vec<_>>();
    let mut shared: HashMap<&str, Vec<&str>> = HashMap::new();
    for &l in layers {
        let layer = &data.layers[l];
        let lists: Vec<&Category> = ordered
            .iter()
            .map(|&c| &data.categories[c])
            .filter(|c| c.layer == layer.id)
            .collect();
        let common = lists.first().map_or_else(Vec::new, |first| {
            let kept = first
                .keywords
                .iter()
                .filter(|k| lists.iter().all(|c| c.keywords.contains(k)));
            crate::text::unique(kept.map(String::as_str))
        });
        shared.insert(layer.id.as_str(), common);
    }
    ordered
        .iter()
        .map(|&i| {
            let category = &data.categories[i];
            let common = shared
                .get(category.layer.as_str())
                .cloned()
                .unwrap_or_default();
            let specific: Vec<&str> = category
                .keywords
                .iter()
                .map(String::as_str)
                .filter(|k| !common.contains(k))
                .collect();
            let layer_name = data
                .layers
                .iter()
                .find(|l| l.id == category.layer)
                .map_or("", |l| l.name.as_str());
            IndexedCategory {
                category: i,
                own: words(&format!(
                    "{} {}",
                    category.name,
                    category.id.replace('-', " ")
                )),
                specific: words(&specific.join(" ")),
                general: words(&format!("{} {}", common.join(" "), layer_name)),
            }
        })
        .collect()
}

/// The display area: the first two levels of the hierarchy.
pub(crate) fn display_area(place: &Place) -> String {
    place
        .area
        .iter()
        .take(2)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ")
}

/// Spawn counts per vehicle and display area, most first, then area descending; six per vehicle.
fn vehicle_areas(places: &[Place]) -> HashMap<String, Vec<(String, u32)>> {
    let mut counts: HashMap<(&str, String), u32> = HashMap::new();
    for place in places {
        if let Some(vehicle) = place.vehicle.as_deref() {
            *counts.entry((vehicle, display_area(place))).or_default() += 1;
        }
    }
    let mut grouped: HashMap<String, Vec<(String, u32)>> = HashMap::new();
    for ((vehicle, area), n) in counts {
        grouped
            .entry(vehicle.to_owned())
            .or_default()
            .push((area, n));
    }
    for list in grouped.values_mut() {
        list.sort_by(|a, b| b.1.cmp(&a.1).then(b.0.cmp(&a.0)));
        list.truncate(6);
        for (area, _) in list.iter_mut() {
            if area.is_empty() {
                *area = "Unknown area".into();
            }
        }
    }
    grouped
}

fn build_place_index(data: &AtlasData, lookup: &Lookup) -> PlaceIndex {
    let mut index = PlaceIndex {
        category: Vec::with_capacity(data.places.len()),
        by_category: vec![Vec::new(); data.categories.len()],
        by_layer: HashMap::new(),
        by_vehicle: HashMap::new(),
        by_species: HashMap::new(),
        grid: HashMap::new(),
    };
    for (i, place) in data.places.iter().enumerate() {
        let i = i as u32;
        let category = lookup.category_by_id.get(&place.category).copied();
        index.category.push(category);
        if let Some(c) = category {
            index.by_category[c].push(i);
        }
        let layer = category.map_or("", |c| data.categories[c].layer.as_str());
        index.by_layer.entry(layer.to_owned()).or_default().push(i);
        if let Some(vehicle) = &place.vehicle {
            index.by_vehicle.entry(vehicle.clone()).or_default().push(i);
        }
        if let Some(crate::wire::Scalar::Str(species)) = place.attributes.get("speciesId") {
            index.by_species.entry(species.clone()).or_default().push(i);
        }
        let p = place.position.xy();
        index
            .grid
            .entry((cell(p.x), cell(p.y)))
            .or_default()
            .push(i);
    }
    index
}
