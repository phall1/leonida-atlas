//! Places near a point, and one place in full.

use crate::atlas::Atlas;
use crate::model::{Category, Point, Source, Vehicle};
use crate::queries::{PlaceHit, QueryError, check_coordinate, check_range, finite};
use serde::{Deserialize, Serialize};

/// `GET /api/nearby`, MCP `nearby`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct NearbyParams {
    pub x: f64,
    pub y: f64,
    /// Search radius in metres (default 1500, at most 20000).
    #[serde(default)]
    pub radius: Option<f64>,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub limit: Option<f64>,
}

impl NearbyParams {
    pub fn validate(&self) -> Result<(), String> {
        check_coordinate("x", self.x)?;
        check_coordinate("y", self.y)?;
        check_range("radius", self.radius, f64::MIN, f64::MAX, false)?;
        check_range("limit", self.limit, 1.0, 200.0, true)
    }
}

/// `GET /api/places/:id`, MCP `get_place`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PlaceDetail {
    pub hit: PlaceHit,
    pub category: Category,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vehicle: Option<Vehicle>,
    pub sources: Vec<Source>,
    pub nearby: Vec<PlaceHit>,
}

impl Atlas {
    pub fn nearby(&self, params: &NearbyParams) -> Vec<PlaceHit> {
        let radius = params.radius.unwrap_or(1500.0).min(20000.0);
        let center = Point {
            x: finite(params.x),
            y: finite(params.y),
        };
        let found: Vec<u32> = self
            .within(center, radius)
            .into_iter()
            .filter(|&i| {
                params
                    .layer
                    .as_deref()
                    .is_none_or(|l| self.layer_of(i as usize) == l)
            })
            .filter(|&i| {
                params
                    .category
                    .as_deref()
                    .is_none_or(|c| self.place_at(i).category == c)
            })
            .collect();
        let nearest = self.nearest_first(found, center, params.limit.map_or(25, |l| l as usize));
        self.hits(&nearest, Some(center))
    }

    /// The place, its category and sources, without the nearby list.
    pub(crate) fn find_place(
        &self,
        id: &str,
    ) -> Result<(PlaceHit, &Category, Vec<Source>), QueryError> {
        let not_found = || QueryError::PlaceNotFound { id: id.to_owned() };
        let index = self.place_by_id(id).ok_or_else(not_found)?;
        let category = self.category_of(index).ok_or_else(not_found)?;
        let place = &self.data.places[index];
        let sources = self
            .data
            .sources
            .iter()
            .filter(|s| place.sources.contains(&s.id))
            .cloned()
            .collect();
        Ok((self.hit(index as u32, None, None), category, sources))
    }

    pub fn place(&self, id: &str) -> Result<PlaceDetail, QueryError> {
        let (hit, category, sources) = self.find_place(id)?;
        let p = &hit.place;
        let vehicle = p
            .vehicle
            .as_deref()
            .and_then(|v| self.lookup.vehicle_by_id.get(v))
            .map(|&i| self.data.vehicles[i].clone());
        let around = NearbyParams {
            x: p.position.x.0,
            y: p.position.y.0,
            radius: Some(600.0),
            limit: Some(40.0),
            ..NearbyParams::default()
        };
        let nearby = self
            .nearby(&around)
            .into_iter()
            .filter(|h| !h.place.name.starts_with("Unnamed "))
            .filter(|h| h.place.id != id)
            .take(8)
            .collect();
        Ok(PlaceDetail {
            hit,
            category: category.clone(),
            vehicle,
            nearby,
            sources,
        })
    }
}
