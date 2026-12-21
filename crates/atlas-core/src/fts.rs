//! Full-text search over places, equivalent to the old SQLite FTS5 table
//! (`porter unicode61 remove_diacritics 2`, columns name/kind/area/extra)
//! and its `bm25(places_fts, 0, 10, 4, 3, 1)` ranking.
//!
//! The bundle stores the inverted index (stemmed term, then each document
//! with its column-weighted frequency), so a query is a prefix range over
//! the sorted vocabulary and a BM25 sum, with no tokenizing at load time.

use crate::fold::ascii_form;
use crate::model::{AtlasData, Place};
use crate::porter;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::collections::HashMap;

/// Column weights, as `bm25(places_fts, 0, 10, 4, 3, 1)`.
const WEIGHTS: [u32; 4] = [10, 4, 3, 1];
const K1: f64 = 1.2;
const B: f64 = 0.75;

/// The inverted index over every place, in data order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SearchIndex {
    /// Stemmed terms, sorted by bytes.
    terms: Vec<String>,
    /// `postings[offsets[t]..offsets[t + 1]]` belong to term `t`.
    offsets: Vec<u32>,
    /// Document numbers, ascending within each term (delta-encoded in the bundle).
    docs: Vec<u32>,
    /// Column-weighted occurrence count of the term in that document.
    weights: Vec<u32>,
    /// Tokens per document, all columns.
    doc_tokens: Vec<u32>,
}

/// Splits text the way `unicode61 remove_diacritics 2` does, then stems each token.
pub fn index_tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for c in text.chars() {
        if !c.is_alphanumeric() {
            push_token(&mut current, &mut tokens);
            continue;
        }
        for lower in c.to_lowercase() {
            fold_into(lower, &mut current);
        }
    }
    push_token(&mut current, &mut tokens);
    tokens
}

fn fold_into(c: char, out: &mut String) {
    if c.is_ascii() {
        out.push(c);
    } else if let Some(form) = ascii_form(c) {
        out.push_str(form);
    } else if c.is_alphanumeric() {
        out.push(c);
    }
}

fn push_token(current: &mut String, tokens: &mut Vec<String>) {
    if !current.is_empty() {
        tokens.push(porter::stem(current));
        current.clear();
    }
}

/// The four indexed columns of one place.
fn columns(place: &Place, data: &AtlasData, vehicles: &HashMap<&str, usize>) -> [String; 4] {
    let category = data.categories.iter().find(|c| c.id == place.category);
    let layer = category.and_then(|c| data.layers.iter().find(|l| l.id == c.layer));
    let mut kind: Vec<&str> = Vec::new();
    kind.extend(category.map(|c| c.name.as_str()).filter(|s| !s.is_empty()));
    kind.extend(layer.map(|l| l.name.as_str()).filter(|s| !s.is_empty()));
    if let Some(c) = category {
        kind.extend(
            c.keywords
                .iter()
                .map(String::as_str)
                .filter(|s| !s.is_empty()),
        );
    }
    let vehicle = place
        .vehicle
        .as_deref()
        .and_then(|id| vehicles.get(id))
        .map(|&i| &data.vehicles[i]);
    let vehicle_text = vehicle
        .map(|v| {
            format!(
                "{} {} {}",
                v.make.as_deref().unwrap_or(""),
                v.model,
                v.vehicle_class
            )
        })
        .unwrap_or_default();
    let attributes: Vec<String> = place.attributes.values().map(|v| v.js_string()).collect();
    let extra = [
        place.tags.join(" "),
        attributes.join(" "),
        vehicle_text,
        place
            .real_world
            .as_ref()
            .map(|r| r.name.clone())
            .unwrap_or_default(),
        place.hint.clone().unwrap_or_default(),
        place.description.clone().unwrap_or_default(),
    ]
    .join(" ");
    [
        place.name.clone(),
        kind.join(" "),
        place.area.join(" "),
        extra,
    ]
}

impl SearchIndex {
    /// Indexes every place of the dataset.
    pub fn build(data: &AtlasData) -> SearchIndex {
        let vehicles: HashMap<&str, usize> = data
            .vehicles
            .iter()
            .enumerate()
            .map(|(i, v)| (v.id.as_str(), i))
            .collect();
        let mut postings: BTreeMap<String, Vec<(u32, u32)>> = BTreeMap::new();
        let mut doc_tokens = Vec::with_capacity(data.places.len());
        for (doc, place) in data.places.iter().enumerate() {
            let mut counts: HashMap<String, u32> = HashMap::new();
            let mut total = 0u32;
            for (column, text) in columns(place, data, &vehicles).iter().enumerate() {
                for token in index_tokens(text) {
                    *counts.entry(token).or_default() += WEIGHTS[column];
                    total += 1;
                }
            }
            doc_tokens.push(total);
            for (term, weight) in counts {
                postings.entry(term).or_default().push((doc as u32, weight));
            }
        }
        Self::from_postings(postings, doc_tokens)
    }

    fn from_postings(
        postings: BTreeMap<String, Vec<(u32, u32)>>,
        doc_tokens: Vec<u32>,
    ) -> SearchIndex {
        let mut index = SearchIndex {
            doc_tokens,
            offsets: vec![0],
            ..SearchIndex::default()
        };
        for (term, list) in postings {
            for (doc, weight) in list {
                index.docs.push(doc);
                index.weights.push(weight);
            }
            index.terms.push(term);
            index.offsets.push(index.docs.len() as u32);
        }
        index
    }

    /// Restores absolute document numbers and term offsets after decoding.
    pub(crate) fn undelta(&mut self) {
        for i in 1..self.offsets.len() {
            self.offsets[i] += self.offsets[i - 1];
        }
        for t in 0..self.terms.len() {
            let (start, end) = (self.offsets[t] as usize, self.offsets[t + 1] as usize);
            for i in start + 1..end {
                self.docs[i] += self.docs[i - 1];
            }
        }
    }

    /// Re-applies delta encoding before writing: document numbers within each term, and the
    /// term offsets as posting-list lengths.
    pub(crate) fn delta(&mut self) {
        for t in 0..self.terms.len() {
            let (start, end) = (self.offsets[t] as usize, self.offsets[t + 1] as usize);
            for i in (start + 1..end).rev() {
                self.docs[i] -= self.docs[i - 1];
            }
        }
        for i in (1..self.offsets.len()).rev() {
            self.offsets[i] -= self.offsets[i - 1];
        }
    }

    pub fn doc_count(&self) -> usize {
        self.doc_tokens.len()
    }

    fn average_length(&self) -> f64 {
        let total: u64 = self.doc_tokens.iter().map(|&n| u64::from(n)).sum();
        total as f64 / self.doc_tokens.len() as f64
    }

    /// Column-weighted frequency per document of every term starting with `prefix`.
    fn phrase(&self, prefix: &str) -> Phrase {
        let mut freq = vec![0.0f64; self.doc_count()];
        let mut hits = 0usize;
        let start = self.terms.partition_point(|t| t.as_str() < prefix);
        for t in start..self.terms.len() {
            if !self.terms[t].starts_with(prefix) {
                break;
            }
            for i in self.offsets[t] as usize..self.offsets[t + 1] as usize {
                let doc = self.docs[i] as usize;
                if freq[doc] == 0.0 {
                    hits += 1;
                }
                freq[doc] += f64::from(self.weights[i]);
            }
        }
        let rows = self.doc_count() as f64;
        let idf = libm::log((rows - hits as f64 + 0.5) / (hits as f64 + 0.5));
        Phrase {
            freq,
            idf: if idf <= 0.0 { 1e-6 } else { idf },
        }
    }

    /// Runs an FTS query. Each phrase is a prefix term, as `"term"*` is.
    /// Returns every matching document with `-bm25()`, in document order.
    pub fn query(&self, query: &FtsQuery) -> Vec<(u32, f64)> {
        let phrases: Vec<Vec<Phrase>> = query
            .groups
            .iter()
            .map(|group| {
                group
                    .iter()
                    .map(|term| self.phrase(&porter::stem(term)))
                    .collect()
            })
            .collect();
        let all: Vec<&Phrase> = phrases.iter().flatten().collect();
        let avgdl = self.average_length();
        (0..self.doc_count())
            .filter(|&doc| query.matches(&phrases, doc))
            .map(|doc| {
                (
                    doc as u32,
                    bm25(&all, doc, f64::from(self.doc_tokens[doc]), avgdl),
                )
            })
            .collect()
    }
}

struct Phrase {
    freq: Vec<f64>,
    idf: f64,
}

fn bm25(phrases: &[&Phrase], doc: usize, length: f64, avgdl: f64) -> f64 {
    let mut score = 0.0;
    for phrase in phrases {
        let f = phrase.freq[doc];
        score += phrase.idf * ((f * (K1 + 1.0)) / (f + K1 * (1.0 - B + B * length / avgdl)));
    }
    score
}

/// Groups of prefix terms: `All` needs a term from every group, `Any` from one.
#[derive(Clone, Debug, PartialEq)]
pub struct FtsQuery {
    pub groups: Vec<Vec<String>>,
    pub all: bool,
}

impl FtsQuery {
    fn matches(&self, phrases: &[Vec<Phrase>], doc: usize) -> bool {
        let group_hit = |group: &Vec<Phrase>| group.iter().any(|p| p.freq[doc] > 0.0);
        if self.all {
            phrases.iter().all(group_hit)
        } else {
            phrases.iter().any(group_hit)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_like_unicode61() {
        assert_eq!(index_tokens("Pay 'n' Spray"), vec!["pai", "n", "sprai"]);
        // SQLite folds diacritics first, so porter sees "generalites", not "generalities".
        assert_eq!(index_tokens("Café·Généralités"), vec!["cafe", "generalit"]);
        assert_eq!(
            index_tokens("Ammu-Nation 24/7"),
            vec!["ammu", "nation", "24", "7"]
        );
    }
}
