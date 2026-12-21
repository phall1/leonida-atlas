//! Catalog lookups: vehicles (with spawn points), weapons (with where to
//! buy them) and wildlife (with habitats).

use crate::atlas::Atlas;
use crate::model::{Place, Point, Species, Vehicle, Weapon};
use crate::queries::{PlaceHit, check_range, check_text, check_words};
use crate::text::{match_token, stemmed_tokens};
use crate::wire::Scalar;
use serde::{Deserialize, Serialize};

/// `GET /api/vehicles`, MCP `find_vehicles`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VehicleParams {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub vehicle_class: Option<String>,
    #[serde(default)]
    pub min_swankness: Option<f64>,
    #[serde(default)]
    pub only_spawnable: Option<bool>,
    #[serde(default)]
    pub near: Option<Point>,
    #[serde(default)]
    pub limit: Option<f64>,
}

impl VehicleParams {
    pub fn validate(&self) -> Result<(), String> {
        check_words("q", self.q.as_deref())?;
        check_text("vehicleClass", self.vehicle_class.as_deref())?;
        check_range("minSwankness", self.min_swankness, 0.0, 5.0, true)?;
        check_range("limit", self.limit, 1.0, 100.0, true)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AreaCount {
    pub area: String,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VehicleHit {
    pub vehicle: Vehicle,
    /// Where it spawns, nearest first when a point was given.
    pub spawns: Vec<PlaceHit>,
    pub areas: Vec<AreaCount>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VehicleResult {
    pub total: u64,
    pub vehicles: Vec<VehicleHit>,
}

/// `GET /api/weapons`, MCP `find_weapons`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeaponParams {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub weapon_class: Option<String>,
    #[serde(default)]
    pub near: Option<Point>,
}

impl WeaponParams {
    pub fn validate(&self) -> Result<(), String> {
        check_words("q", self.q.as_deref())?;
        check_text("weaponClass", self.weapon_class.as_deref())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeaponResult {
    pub weapons: Vec<Weapon>,
    /// Gun stores and ranges, nearest first when a point was given.
    pub where_to_buy: Vec<PlaceHit>,
}

/// `GET /api/wildlife`, MCP `find_wildlife`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct SpeciesParams {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub near: Option<Point>,
    #[serde(default)]
    pub limit: Option<f64>,
}

impl SpeciesParams {
    pub fn validate(&self) -> Result<(), String> {
        check_words("q", self.q.as_deref())?;
        check_range("limit", self.limit, 1.0, 50.0, true)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SpeciesHit {
    pub species: Species,
    pub habitats: Vec<PlaceHit>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SpeciesResult {
    pub species: Vec<SpeciesHit>,
}

/// SQL `LIKE '%needle%'` on lower-cased text: `%` is any run, `_` any one character.
fn like_contains(text: &str, needle: &str) -> bool {
    let pattern: Vec<char> = format!("%{needle}%").chars().collect();
    let text: Vec<char> = text.chars().collect();
    like(&text, &pattern)
}

/// Wildcard match in O(text × pattern): `reach[i]` says the pattern so far can end at `text[..i]`.
fn like(text: &[char], pattern: &[char]) -> bool {
    let mut reach = vec![false; text.len() + 1];
    reach[0] = true;
    for &p in pattern {
        let mut next = vec![false; text.len() + 1];
        for i in 0..=text.len() {
            next[i] = match p {
                '%' => reach[i] || (i > 0 && next[i - 1]),
                '_' => i > 0 && reach[i - 1],
                c => i > 0 && reach[i - 1] && text[i - 1] == c,
            };
        }
        reach = next;
    }
    reach[text.len()]
}

/// `CAST(json_extract(json, '$.attributes.spawnPositions') AS INTEGER)`.
fn spawn_positions(place: &Place) -> Option<i64> {
    match place.attributes.get("spawnPositions")? {
        Scalar::Num(n) => Some(n.trunc() as i64),
        Scalar::Bool(b) => Some(i64::from(*b)),
        Scalar::Str(s) => Some(leading_integer(s)),
    }
}

fn leading_integer(s: &str) -> i64 {
    let s = s.trim_start();
    let (sign, digits) = match s.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, s.strip_prefix('+').unwrap_or(s)),
    };
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    sign * digits[..end].parse::<i64>().unwrap_or(0)
}

/// Words in vehicle names too generic to mean the player named that vehicle.
pub(crate) const STOP_VEHICLE: &[&str] = &["car", "the", "fast", "van", "bike", "boat", "truck"];

impl Atlas {
    fn vehicle_passes(&self, v: &Vehicle, params: &VehicleParams) -> bool {
        if params.only_spawnable == Some(true) && v.spawn_count.0 <= 0.0 {
            return false;
        }
        if let Some(class) = &params.vehicle_class {
            let needle = class.to_lowercase();
            if !like_contains(&v.vehicle_class.to_lowercase(), &needle)
                && !like_contains(&v.kind.to_lowercase(), &needle)
            {
                return false;
            }
        }
        params
            .min_swankness
            .is_none_or(|min| v.swankness.is_some_and(|s| s.0 >= min))
    }

    pub fn vehicles(&self, params: &VehicleParams) -> VehicleResult {
        let tokens = params.q.as_deref().map(stemmed_tokens).unwrap_or_default();
        let mut ranked: Vec<(&Vehicle, f64)> = self
            .data
            .vehicles
            .iter()
            .zip(&self.lookup.vehicle_words)
            .filter(|(v, _)| self.vehicle_passes(v, params))
            .map(|(v, words)| (v, vehicle_score(v, words, &tokens)))
            .filter(|(_, score)| tokens.is_empty() || *score >= 0.5)
            .collect();
        ranked.sort_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then(b.0.spawn_count.0.total_cmp(&a.0.spawn_count.0))
        });
        let limit = params.limit.map_or(10, |l| l as usize);
        VehicleResult {
            total: ranked.len() as u64,
            vehicles: ranked
                .iter()
                .take(limit)
                .map(|(v, _)| self.vehicle_hit(v, params.near, 5))
                .collect(),
        }
    }

    pub(crate) fn vehicle_hit(
        &self,
        vehicle: &Vehicle,
        near: Option<Point>,
        limit: usize,
    ) -> VehicleHit {
        let areas = self.lookup.vehicle_areas.get(&vehicle.id);
        let spawns = match (areas, self.places.by_vehicle.get(&vehicle.id)) {
            (Some(_), Some(list)) => self.hits(&self.nearest_of(list, near, limit), near),
            _ => Vec::new(),
        };
        VehicleHit {
            vehicle: vehicle.clone(),
            spawns,
            areas: areas
                .into_iter()
                .flatten()
                .map(|(area, count)| AreaCount {
                    area: area.clone(),
                    count: *count,
                })
                .collect(),
        }
    }

    /// The first places of a category, nearest first when a point is given.
    pub(crate) fn nearest_in_category(
        &self,
        category: &str,
        from: Option<Point>,
        limit: usize,
    ) -> Vec<PlaceHit> {
        let Some(&c) = self.lookup.category_by_id.get(category) else {
            return Vec::new();
        };
        self.hits(
            &self.nearest_of(&self.places.by_category[c], from, limit),
            from,
        )
    }

    pub fn weapons(&self, params: &WeaponParams) -> WeaponResult {
        let tokens = params.q.as_deref().map(stemmed_tokens).unwrap_or_default();
        let class = params.weapon_class.as_deref().map(str::to_lowercase);
        let weapons = self
            .lookup
            .weapons
            .iter()
            .filter(|&&i| {
                class
                    .as_deref()
                    .is_none_or(|c| self.data.weapons[i].weapon_class.to_lowercase().contains(c))
            })
            .filter(|&&i| {
                tokens
                    .iter()
                    .all(|t| match_token(&self.lookup.weapon_words[i], t) > 0.0)
            })
            .map(|&i| self.data.weapons[i].clone())
            .collect();
        let mut where_to_buy = self.nearest_in_category("gun-stores", params.near, 5);
        where_to_buy.extend(self.nearest_in_category("shooting-ranges", params.near, 2));
        WeaponResult {
            weapons,
            where_to_buy,
        }
    }

    pub fn wildlife(&self, params: &SpeciesParams) -> SpeciesResult {
        let tokens = params.q.as_deref().map(stemmed_tokens).unwrap_or_default();
        let mut matches: Vec<usize> = self
            .lookup
            .species
            .iter()
            .copied()
            .filter(|&i| {
                tokens
                    .iter()
                    .all(|t| match_token(&self.lookup.species_words[i], t) > 0.0)
            })
            .collect();
        // Whole-word matches ("deer") before prefixes ("deerfly").
        let exact = |i: usize| {
            !tokens
                .iter()
                .all(|t| self.lookup.species_name_words[i].contains(t))
        };
        matches.sort_by_key(|&i| exact(i));
        let limit = params.limit.map_or(10, |l| l as usize);
        let species = matches
            .into_iter()
            .take(limit)
            .map(|i| {
                let s = &self.data.species[i];
                SpeciesHit {
                    species: s.clone(),
                    habitats: self.habitats(&s.id, params.near),
                }
            })
            .collect();
        SpeciesResult { species }
    }

    /// Six habitats: nearest first, or the most spawn positions first.
    fn habitats(&self, species: &str, near: Option<Point>) -> Vec<PlaceHit> {
        let Some(list) = self.places.by_species.get(species) else {
            return Vec::new();
        };
        if near.is_some() {
            return self.hits(&self.nearest_of(list, near, 6), near);
        }
        let mut list = list.clone();
        list.sort_by_key(|&i| std::cmp::Reverse(spawn_positions(self.place_at(i))));
        list.truncate(6);
        self.hits(&list, None)
    }
}

fn vehicle_score(v: &Vehicle, words: &[String], tokens: &[String]) -> f64 {
    if tokens.is_empty() {
        return v.swankness.map_or(0.0, |s| s.0) + v.spawn_count.0.min(20.0) / 20.0;
    }
    let sum = tokens.iter().fold(0.0, |s, t| s + match_token(words, t));
    sum / tokens.len() as f64 + if v.spawn_count.0 > 0.0 { 0.1 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_has_sql_wildcards() {
        assert!(like_contains("super", "sup"));
        assert!(like_contains("super", "s_p"));
        assert!(like_contains("super", "%"));
        assert!(!like_contains("sports", "super"));
        assert_eq!(leading_integer("12abc"), 12);
    }
}
