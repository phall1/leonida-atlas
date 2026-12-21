//! A player's goal, in their words, turned into options on the map.

use crate::atlas::Atlas;
use crate::model::{Category, Point};
use crate::queries::things::{STOP_VEHICLE, VehicleHit, VehicleParams};
use crate::queries::{PlaceHit, check_range, check_words};
use crate::text::{INTENTS, query_tokens, stem, tokenize};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// `GET /api/suggest`, MCP `suggest`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct SuggestParams {
    /// What the player wants to do: "I want a fast car", "lose the cops".
    pub goal: String,
    #[serde(default)]
    pub near: Option<Point>,
    #[serde(default)]
    pub limit: Option<f64>,
}

impl SuggestParams {
    pub fn validate(&self) -> Result<(), String> {
        check_words("goal", Some(&self.goal))?;
        check_range("limit", self.limit, 1.0, 20.0, true)
    }
}

/// One way to act on the goal: a category and its nearest places.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SuggestOption {
    pub category: Category,
    pub title: String,
    pub why: String,
    pub places: Vec<PlaceHit>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SuggestResult {
    pub goal: String,
    pub options: Vec<SuggestOption>,
    pub vehicles: Vec<VehicleHit>,
}

struct Pick<'a> {
    category: &'a Category,
    title: String,
    why: String,
}

#[derive(Default)]
struct Picks<'a> {
    list: Vec<Pick<'a>>,
    seen: HashSet<&'a str>,
}

impl<'a> Picks<'a> {
    fn add(&mut self, category: Option<&'a Category>, title: &str, why: &str) {
        let Some(category) = category else { return };
        if category.count.0 == 0.0 || !self.seen.insert(category.id.as_str()) {
            return;
        }
        self.list.push(Pick {
            category,
            title: title.to_owned(),
            why: why.to_owned(),
        });
    }
}

const FAST_WORDS: [&str; 8] = [
    "fast",
    "quick",
    "super",
    "exotic",
    "best",
    "nice",
    "expensive",
    "luxury",
];

impl Atlas {
    pub fn suggest(&self, params: &SuggestParams) -> SuggestResult {
        let tokens: HashSet<String> = query_tokens(&params.goal).iter().map(|t| stem(t)).collect();
        let limit = params.limit.map_or(5, |l| l as usize);
        let (picks, wants_vehicles) = self.pick_categories(&params.goal, &tokens);
        let options = picks
            .into_iter()
            .take(8)
            .map(|pick| SuggestOption {
                places: self.nearest_in_category(&pick.category.id, params.near, limit),
                title: pick.title,
                why: pick.why,
                category: pick.category.clone(),
            })
            .collect();
        let vehicles = self.suggested_vehicles(params, &tokens, wants_vehicles);
        SuggestResult {
            goal: params.goal.clone(),
            options,
            vehicles,
        }
    }

    /// Intents by how many of their words the goal uses, then matching categories.
    fn pick_categories(&self, goal: &str, tokens: &HashSet<String>) -> (Vec<Pick<'_>>, bool) {
        let mut intents: Vec<(usize, &crate::text::Intent)> = INTENTS
            .iter()
            .map(|intent| {
                (
                    intent
                        .words
                        .iter()
                        .filter(|w| tokens.contains(&stem(w)))
                        .count(),
                    intent,
                )
            })
            .filter(|(hits, _)| *hits > 0)
            .collect();
        intents.sort_by_key(|&(hits, _)| std::cmp::Reverse(hits));
        let mut picks = Picks::default();
        let mut wants_vehicles = false;
        for (_, intent) in intents {
            wants_vehicles |= intent.vehicles;
            for id in intent.categories {
                picks.add(self.category(id), intent.title, intent.why);
            }
            for layer in intent.layers {
                let in_layer = self
                    .lookup
                    .categories
                    .iter()
                    .map(|&i| &self.data.categories[i])
                    .filter(|c| c.layer == *layer)
                    .take(4);
                for category in in_layer {
                    picks.add(Some(category), intent.title, intent.why);
                }
            }
        }
        if picks.list.len() < 3 {
            for category in self.match_categories(goal, 4) {
                picks.add(Some(category), &category.name, &category.description);
            }
        }
        (picks.list, wants_vehicles)
    }

    /// Vehicles the goal names; else spawnable ones (super cars for "fast").
    fn suggested_vehicles(
        &self,
        params: &SuggestParams,
        tokens: &HashSet<String>,
        wants_vehicles: bool,
    ) -> Vec<VehicleHit> {
        let named = self.vehicles(&VehicleParams {
            q: Some(params.goal.clone()),
            only_spawnable: Some(true),
            limit: Some(3.0),
            near: params.near,
            ..VehicleParams::default()
        });
        let is_named = named.vehicles.iter().any(|v| {
            tokenize(&format!("{} {}", v.vehicle.name, v.vehicle.model))
                .iter()
                .any(|w| {
                    w.len() > 2 && tokens.contains(&stem(w)) && !STOP_VEHICLE.contains(&w.as_str())
                })
        });
        if is_named {
            return named.vehicles;
        }
        if !wants_vehicles {
            return Vec::new();
        }
        let goal = params.goal.to_lowercase();
        let fast = FAST_WORDS.iter().any(|w| goal.contains(w));
        let params = VehicleParams {
            only_spawnable: Some(true),
            limit: Some(5.0),
            vehicle_class: fast.then(|| "super".to_owned()),
            near: params.near,
            ..VehicleParams::default()
        };
        self.vehicles(&params).vehicles
    }
}
