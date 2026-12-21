//! Facets: for one entity type, every fact key a list can filter on, with what the records
//! know about it. A numeric key is a range (its known minimum and maximum), a yes/no key a
//! toggle, and a key with few distinct values a choice (each value with its count). Every facet
//! says how many records know it and how many do not, so a client shows unknown as unknown,
//! never as zero.
//!
//! Also the records of a type in name order ([`Atlas::entities_of`]) and the value a record has
//! for a key ([`fact_of`]), so a client filters and sorts with the same reading as the facets.

use crate::atlas::Atlas;
use crate::catalogue::type_spec;
use crate::collate::locale_compare;
use crate::model::Entity;
use crate::wire::FactValue;
use serde::Serialize;
use std::collections::HashMap;

/// A key with more distinct values than this is free text, not a choice.
pub const MAX_CHOICES: usize = 40;
/// A choice's typical value is a word or a short phrase, not a sentence.
pub const MAX_CHOICE_LEN: usize = 48;
/// The key the chapter lives under; its value comes from the record's `chapter`.
pub const CHAPTER_KEY: &str = "availableFromChapter";

/// One value of a choice facet and how many records have it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FacetValue {
    pub value: String,
    pub count: u64,
}

/// What kind of control a facet is.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FacetKind {
    /// Numbers: the known minimum and maximum, and whether every value is whole.
    Range { min: f64, max: f64, whole: bool },
    /// Yes or no: how many records say each.
    Toggle { yes: u64, no: u64 },
    /// A few distinct values (lists count each item), most common first.
    Choice { values: Vec<FacetValue> },
}

/// A fact key a list filters on.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Facet {
    pub key: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(flatten)]
    pub kind: FacetKind,
    /// Records with a sourced value for this key.
    pub known: u64,
    /// Records without one: unknown, not zero.
    pub unknown: u64,
}

/// A record's known value for a key: the fact when a source records it, the chapter for
/// [`CHAPTER_KEY`] when the fact is absent. `None` is unknown.
pub fn fact_of<'a>(e: &'a Entity, key: &str) -> Option<std::borrow::Cow<'a, FactValue>> {
    if let Some(f) = e.fact(key).filter(|f| f.is_known()) {
        return Some(std::borrow::Cow::Borrowed(&f.value));
    }
    if key == CHAPTER_KEY {
        return e
            .chapter
            .map(|c| std::borrow::Cow::Owned(FactValue::Num(c.0)));
    }
    None
}

/// The number a value reads as, for ranges and sorting.
pub fn number_of(v: &FactValue) -> Option<f64> {
    match v {
        FactValue::Num(n) => Some(*n),
        FactValue::Str(s) => crate::queries::entities::to_number(s),
        _ => None,
    }
}

/// What the known values of one key look like.
#[derive(Default)]
struct Tally {
    known: u64,
    numbers: Vec<f64>,
    others: u64,
    yes: u64,
    no: u64,
    values: HashMap<String, u64>,
}

impl Tally {
    fn add(&mut self, v: &FactValue) {
        self.known += 1;
        match v {
            FactValue::Num(n) => self.numbers.push(*n),
            FactValue::Bool(b) => {
                if *b {
                    self.yes += 1;
                } else {
                    self.no += 1;
                }
            }
            FactValue::Str(s) => {
                self.others += 1;
                *self.values.entry(s.clone()).or_default() += 1;
            }
            FactValue::List(items) => {
                self.others += 1;
                for item in items {
                    *self.values.entry(item.clone()).or_default() += 1;
                }
            }
            FactValue::Null => {}
        }
    }

    /// A handful of short values that records share: not one-off sentences or codes.
    fn is_choice(&self) -> bool {
        let shared = self.values.values().any(|&n| n >= 2);
        let mut lengths: Vec<usize> = self.values.keys().map(|v| v.chars().count()).collect();
        lengths.sort_unstable();
        let median = lengths.get(lengths.len() / 2).copied().unwrap_or(0);
        (2..=MAX_CHOICES).contains(&self.values.len()) && shared && median <= MAX_CHOICE_LEN
    }

    /// The control these values make, if any.
    fn kind(self) -> Option<FacetKind> {
        let numbers = self.numbers.len() as u64;
        if numbers == self.known {
            let min = self.numbers.iter().copied().fold(f64::INFINITY, f64::min);
            let max = self
                .numbers
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max);
            let whole = self.numbers.iter().all(|n| n.fract() == 0.0);
            return Some(FacetKind::Range { min, max, whole });
        }
        if self.yes + self.no == self.known {
            return Some(FacetKind::Toggle {
                yes: self.yes,
                no: self.no,
            });
        }
        if self.others != self.known || !self.is_choice() {
            return None;
        }
        let mut values: Vec<FacetValue> = self
            .values
            .into_iter()
            .map(|(value, count)| FacetValue { value, count })
            .collect();
        values.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| locale_compare(&a.value, &b.value))
        });
        Some(FacetKind::Choice { values })
    }
}

impl Atlas {
    /// The records of a type (every record without one), in name order.
    pub fn entities_of(&self, kind: Option<&str>) -> Vec<&Entity> {
        let list: &[u32] = match kind {
            Some(kind) => self.knowledge.by_type.get(kind).map_or(&[], Vec::as_slice),
            None => &self.knowledge.ordered,
        };
        list.iter()
            .map(|&i| &self.data.entities[i as usize])
            .collect()
    }

    /// Every key of a type that some record knows and a list can filter on, in the
    /// catalogue's order. Keys no record knows, and free text, are left out.
    pub fn facets(&self, kind: &str) -> Vec<Facet> {
        let Some(spec) = type_spec(kind) else {
            return Vec::new();
        };
        let records = self.entities_of(Some(kind));
        let mut out = Vec::new();
        for attr in spec.attributes {
            let mut tally = Tally::default();
            for e in &records {
                if let Some(v) = fact_of(e, attr.key) {
                    tally.add(&v);
                }
            }
            let known = tally.known;
            if known == 0 {
                continue;
            }
            let Some(facet_kind) = tally.kind() else {
                continue;
            };
            let unit = records
                .iter()
                .find_map(|e| e.fact(attr.key).and_then(|f| f.unit.clone()))
                .or_else(|| attr.unit.map(str::to_owned));
            out.push(Facet {
                key: attr.key.to_owned(),
                label: attr.label.to_owned(),
                unit,
                kind: facet_kind,
                known,
                unknown: records.len() as u64 - known,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tally(values: &[FactValue]) -> Option<FacetKind> {
        let mut t = Tally::default();
        for v in values {
            t.add(v);
        }
        t.kind()
    }

    #[test]
    fn numbers_make_a_range() {
        let kind = tally(&[FactValue::Num(3.0), FactValue::Num(8.5)]);
        assert_eq!(
            kind,
            Some(FacetKind::Range {
                min: 3.0,
                max: 8.5,
                whole: false
            })
        );
    }

    #[test]
    fn yes_and_no_make_a_toggle() {
        let kind = tally(&[
            FactValue::Bool(true),
            FactValue::Bool(false),
            FactValue::Bool(true),
        ]);
        assert_eq!(kind, Some(FacetKind::Toggle { yes: 2, no: 1 }));
    }

    #[test]
    fn few_words_make_a_choice_most_common_first_and_lists_count_each_item() {
        let kind = tally(&[
            FactValue::Str("Super".into()),
            FactValue::List(vec!["Sports".into(), "Super".into()]),
            FactValue::Str("Muscle".into()),
        ]);
        let Some(FacetKind::Choice { values }) = kind else {
            panic!("not a choice: {kind:?}")
        };
        assert_eq!(values[0].value, "Super");
        assert_eq!(values[0].count, 2);
        assert_eq!(values.len(), 3);
    }

    #[test]
    fn free_text_and_mixed_values_are_not_facets() {
        let many: Vec<FactValue> = (0..=MAX_CHOICES)
            .map(|i| FactValue::Str(format!("value {i}")))
            .collect();
        assert_eq!(tally(&many), None);
        assert_eq!(
            tally(&[FactValue::Str("a".into()), FactValue::Num(1.0)]),
            None
        );
        assert_eq!(tally(&[FactValue::Str("only".into())]), None);
        let one_offs = [FactValue::Str("0072".into()), FactValue::Str("0135".into())];
        assert_eq!(
            tally(&one_offs),
            None,
            "codes nobody shares are not a choice"
        );
    }
}
