//! Full-text place search: phrase rewriting, category hints, region names
//! in the query, BM25 over the place index, then the same boosts the SQL
//! ranking added (hinted categories, named regions, distance).

use crate::atlas::Atlas;
use crate::fts::FtsQuery;
use crate::geo::distance_sq;
use crate::model::{Category, Point, Region};
use crate::queries::{PlaceHit, check_range, check_text, check_words};
use crate::text::{contained_names, match_token, plain, search_plan, stem, stemmed_tokens, unique};
use serde::{Deserialize, Serialize};

/// `GET /api/search`, MCP `search_places`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct SearchParams {
    /// What to look for, in plain words.
    pub q: String,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub near: Option<Point>,
    #[serde(default)]
    pub limit: Option<f64>,
}

impl SearchParams {
    pub fn validate(&self) -> Result<(), String> {
        check_words("q", Some(&self.q))?;
        check_text("layer", self.layer.as_deref())?;
        check_text("category", self.category.as_deref())?;
        check_range("limit", self.limit, 1.0, 200.0, true)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SearchResult {
    pub query: String,
    /// Every matching place; `hits` is the first `limit` of them.
    pub total: u64,
    pub hits: Vec<PlaceHit>,
    pub categories: Vec<Category>,
    pub regions: Vec<Region>,
}

/// How candidates are scored before the boosts.
enum Base {
    Fts(FtsQuery),
    /// Every place in one of these regions (full area hierarchy).
    InRegions,
    /// Every place in one of these categories.
    InCategories,
}

struct Ranking<'a> {
    boosted: Vec<String>,
    hinted: bool,
    locations: Vec<&'a Region>,
    near: Option<Point>,
    layer: Option<&'a str>,
    category: Option<&'a str>,
}

impl Atlas {
    /// Categories whose names or keywords match the text, best first.
    pub(crate) fn match_categories(&self, text: &str, limit: usize) -> Vec<&Category> {
        let tokens = stemmed_tokens(text);
        if tokens.is_empty() {
            return Vec::new();
        }
        let mut scored: Vec<(&Category, f64)> = self
            .lookup
            .indexed_categories
            .iter()
            .map(|ic| {
                let total = tokens.iter().fold(0.0, |s, t| {
                    s + match_token(&ic.own, t)
                        .max(match_token(&ic.specific, t) * 0.8)
                        .max(match_token(&ic.general, t) * 0.45)
                });
                (
                    &self.data.categories[ic.category],
                    total / tokens.len() as f64,
                )
            })
            .filter(|(c, score)| *score >= 0.5 && c.count.0 > 0.0)
            .collect();
        scored.sort_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then(b.0.count.0.total_cmp(&a.0.count.0))
        });
        scored.into_iter().take(limit).map(|(c, _)| c).collect()
    }

    pub fn search(&self, params: &SearchParams) -> SearchResult {
        let plan = search_plan(&params.q);
        let locations: Vec<&Region> = contained_names(&params.q, &self.data.regions)
            .into_iter()
            .take(3)
            .collect();
        let location_words: Vec<String> = locations
            .iter()
            .flat_map(|r| {
                plain(&r.name)
                    .split(' ')
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .collect();
        let groups: Vec<Vec<String>> = plan
            .groups
            .iter()
            .filter(|g| !location_words.contains(&g[0]))
            .cloned()
            .collect();
        let matched = self.match_categories(&plan.text, 6);
        let hinted: Vec<&Category> = plan
            .categories
            .iter()
            .filter_map(|id| self.category(id))
            .collect();
        let mut categories: Vec<Category> = hinted.iter().map(|c| (*c).clone()).collect();
        categories.extend(
            matched
                .iter()
                .filter(|c| !hinted.iter().any(|h| h.id == c.id))
                .map(|c| (*c).clone()),
        );
        categories.truncate(6);
        let boosted_from = if hinted.is_empty() {
            matched.iter().take(2).copied().collect()
        } else {
            hinted.clone()
        };
        let regions = self.query_regions(&locations, &plan.groups);
        let ranking = Ranking {
            boosted: boosted_from.iter().map(|c| c.id.clone()).collect(),
            hinted: !hinted.is_empty(),
            near: params
                .near
                .or_else(|| locations.first().map(|r| r.position.xy())),
            locations,
            layer: params.layer.as_deref(),
            category: params.category.as_deref(),
        };
        let limit = params.limit.map_or(25, |l| l as usize);
        let (ranked, total) = self.candidates(&groups, &ranking, limit);
        let total = total as u64;
        let hits = ranked
            .into_iter()
            .take(limit)
            .map(|(i, score)| self.hit(i, params.near, Some(score)))
            .collect();
        SearchResult {
            query: params.q.clone(),
            total,
            hits,
            categories,
            regions,
        }
    }

    /// Regions named in the query, or regions whose words every subject matches.
    fn query_regions(&self, locations: &[&Region], groups: &[Vec<String>]) -> Vec<Region> {
        if !locations.is_empty() {
            return locations.iter().map(|r| (*r).clone()).collect();
        }
        let subjects: Vec<String> = groups.iter().map(|g| stem(&g[0])).collect();
        if subjects.is_empty() {
            return Vec::new();
        }
        self.data
            .regions
            .iter()
            .zip(&self.lookup.region_words)
            .filter(|(_, words)| subjects.iter().all(|t| match_token(words, t) > 0.0))
            .take(5)
            .map(|(r, _)| r.clone())
            .collect()
    }

    /// Exact matches first; then the hinted categories; then any word. The best `limit`, in
    /// order, and how many matched.
    fn candidates(
        &self,
        groups: &[Vec<String>],
        ranking: &Ranking,
        limit: usize,
    ) -> (Vec<(u32, f64)>, usize) {
        if groups.is_empty() {
            if ranking.locations.is_empty() {
                return (Vec::new(), 0);
            }
            return self.rank(Base::InRegions, ranking, limit);
        }
        let exact = self.rank(Base::Fts(and_query(groups)), ranking, limit);
        if exact.1 > 0 {
            return exact;
        }
        if !ranking.boosted.is_empty() {
            let by_category = self.rank(Base::InCategories, ranking, limit);
            if by_category.1 > 0 {
                return by_category;
            }
        }
        if groups.len() > 1 {
            return self.rank(Base::Fts(or_query(groups)), ranking, limit);
        }
        (Vec::new(), 0)
    }

    /// Scores every candidate and keeps the best `limit`, best first, ties by place id; with
    /// how many there were. Only the kept ones are sorted: a one-letter query matches thousands.
    fn rank(&self, base: Base, ranking: &Ranking, limit: usize) -> (Vec<(u32, f64)>, usize) {
        let scored: Vec<(u32, f64)> = match base {
            Base::Fts(query) => self.search.query(&query),
            Base::InRegions => self.every_place(|i| {
                ranking
                    .locations
                    .iter()
                    .any(|r| self.place_at(i).area.contains(&r.name))
            }),
            Base::InCategories => {
                self.every_place(|i| ranking.boosted.contains(&self.place_at(i).category))
            }
        };
        let mut ranked: Vec<(u32, f64)> = scored
            .into_iter()
            .filter(|&(i, _)| self.passes_filters(i, ranking))
            .map(|(i, score)| (i, self.boost(i, score, ranking)))
            .collect();
        let total = ranked.len();
        let order = |a: &(u32, f64), b: &(u32, f64)| {
            b.1.total_cmp(&a.1)
                .then_with(|| self.place_at(a.0).id.cmp(&self.place_at(b.0).id))
        };
        // Ids are unique, so the order is total and the best `limit` are the same either way.
        if limit < ranked.len() {
            ranked.select_nth_unstable_by(limit, order);
            ranked.truncate(limit);
        }
        ranked.sort_by(order);
        (ranked, total)
    }

    fn every_place(&self, keep: impl Fn(u32) -> bool) -> Vec<(u32, f64)> {
        (0..self.data.places.len() as u32)
            .filter(|&i| keep(i))
            .map(|i| (i, 0.0))
            .collect()
    }

    fn passes_filters(&self, place: u32, ranking: &Ranking) -> bool {
        ranking
            .layer
            .is_none_or(|l| self.layer_of(place as usize) == l)
            && ranking
                .category
                .is_none_or(|c| self.place_at(place).category == c)
    }

    /// The SQL rank terms, added in the same order.
    fn boost(&self, place: u32, base: f64, ranking: &Ranking) -> f64 {
        let p = self.place_at(place);
        let mut score = base;
        if !ranking.boosted.is_empty() && ranking.boosted.contains(&p.category) {
            score += if ranking.hinted { 16.0 } else { 6.0 };
        }
        for (index, region) in ranking.locations.iter().enumerate() {
            if p.area.contains(&region.name) {
                score += if index == 0 { 6.0 } else { 3.0 };
            }
        }
        if let Some(near) = ranking.near {
            score -= distance_sq(p.position.xy(), near) / 4.0e8;
        }
        score
    }
}

/// Forms that survive the porter stemmer: the token and its naive stem.
fn forms(token: &str) -> [String; 2] {
    [token.to_owned(), stem(token)]
}

/// Every group must match: `("a"* OR "b"*) AND "c"*`.
fn and_query(groups: &[Vec<String>]) -> FtsQuery {
    let groups = groups
        .iter()
        .map(|g| unique(g.iter().flat_map(|t| forms(t))))
        .collect();
    FtsQuery { groups, all: true }
}

/// Any word matches: `"a"* OR "b"* OR "c"*`.
fn or_query(groups: &[Vec<String>]) -> FtsQuery {
    FtsQuery {
        groups: vec![unique(groups.iter().flatten().flat_map(|t| forms(t)))],
        all: false,
    }
}
