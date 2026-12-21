//! The knowledge layer: filter, sort and page entities, and resolve one
//! entity with everything it points at. A port of `src/atlas/Entities.ts`.

use crate::atlas::Atlas;
use crate::catalogue::{SITE, TYPES, decode_component, parse_entity_id, place_url, type_by_path};
use crate::collate::locale_compare;
use crate::knowledge::{Backlink, RelatedEntity, TypesResult};
use crate::model::{Entity, Fact};
use crate::queries::{MAX_OFFSET, check_range, check_text, check_words};
use crate::text::stemmed_tokens;
use crate::wire::FactValue;
use regex_lite::Regex;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::sync::OnceLock;

/// `GET /api/entities`, MCP `find_entities`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityQuery {
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub q: Option<String>,
    /// Available by this chapter (unknown chapters kept unless `strict_chapter`).
    #[serde(default)]
    pub chapter: Option<f64>,
    #[serde(default)]
    pub strict_chapter: Option<bool>,
    /// Exactly this chapter.
    #[serde(default)]
    pub in_chapter: Option<f64>,
    /// A mission id or name just completed; sets `chapter` to its chapter.
    #[serde(default)]
    pub completed_mission: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub has: Option<String>,
    /// `key=value`, `key!=value`, or a numeric range `key>n`, `key>=n`, `key<n`, `key<=n`.
    #[serde(default, rename = "where")]
    pub where_: Option<String>,
    #[serde(default)]
    pub sort: Option<String>,
    #[serde(default)]
    pub order: Option<String>,
    #[serde(default)]
    pub limit: Option<f64>,
    #[serde(default)]
    pub offset: Option<f64>,
    /// Comma-separated fact keys to return; drops other facts and relations.
    #[serde(default)]
    pub fields: Option<String>,
}

const STATUSES: [&str; 5] = [
    "confirmed",
    "community-reported",
    "estimated",
    "speculative",
    "unknown",
];

/// An optional value must be one of `allowed`.
fn one_of(name: &str, value: Option<&str>, allowed: &[&str]) -> Result<(), String> {
    match value {
        Some(v) if !allowed.contains(&v) => Err(format!(
            "{name}: expected one of {}, got {v:?}",
            allowed.join(", ")
        )),
        _ => Ok(()),
    }
}

impl EntityQuery {
    pub fn validate(&self) -> Result<(), String> {
        one_of(
            "type",
            self.kind.as_deref(),
            &crate::catalogue::ENTITY_TYPES,
        )?;
        one_of("status", self.status.as_deref(), &STATUSES)?;
        one_of("order", self.order.as_deref(), &["asc", "desc"])?;
        check_range("chapter", self.chapter, 1.0, 20.0, true)?;
        check_range("inChapter", self.in_chapter, 1.0, 20.0, true)?;
        check_range("limit", self.limit, 1.0, 100.0, true)?;
        check_range("offset", self.offset, 0.0, MAX_OFFSET, true)?;
        self.check_texts()
    }

    fn check_texts(&self) -> Result<(), String> {
        check_words("q", self.q.as_deref())?;
        let texts = [
            ("completedMission", &self.completed_mission),
            ("has", &self.has),
            ("where", &self.where_),
            ("sort", &self.sort),
            ("fields", &self.fields),
        ];
        texts
            .into_iter()
            .try_for_each(|(name, value)| check_text(name, value.as_deref()))
    }
}

/// How many matching records know a key.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Coverage {
    pub key: String,
    pub known: u64,
    pub unknown: u64,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityPage {
    pub total: u64,
    pub offset: u64,
    pub limit: u64,
    /// Offset of the next page, absent on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_offset: Option<u64>,
    pub coverage: Vec<Coverage>,
    pub items: Vec<Entity>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Citation {
    pub id: String,
    pub name: String,
    pub url: String,
    pub license: String,
    pub retrieved_at: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityDetail {
    pub entity: Entity,
    /// Every relation target resolved.
    pub related: Vec<RelatedEntity>,
    /// Entities that point at this one.
    pub referenced_by: Vec<Backlink>,
    /// Fact keys this type records but this entity has no source for.
    pub unknown: Vec<String>,
    pub citations: Vec<Citation>,
}

/// One entity in an index: id, name and type.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EntityIndexEntry {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
}

/// A comparison a `where` filter makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhereOp {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
}

/// A parsed `where` filter. `value` is lower case.
#[derive(Clone, Debug, PartialEq)]
pub struct Where {
    pub key: String,
    pub op: WhereOp,
    pub value: String,
}

fn where_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"^\s*([A-Za-z][\w.]*)\s*(>=|<=|!=|=|>|<)\s*(.+?)\s*$").expect("where pattern")
    })
}

/// A number as people write one: `1000000`, `1,000,000`, `$50000`, `8.5`.
pub fn to_number(v: &str) -> Option<f64> {
    let cleaned: String = v
        .chars()
        .filter(|c| !matches!(c, '$' | ',' | '_') && !c.is_whitespace())
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    js_number(&cleaned).filter(|n| n.is_finite())
}

/// `Number(text)` for text without whitespace.
fn js_number(text: &str) -> Option<f64> {
    for (prefix, radix) in [
        ("0x", 16),
        ("0X", 16),
        ("0o", 8),
        ("0O", 8),
        ("0b", 2),
        ("0B", 2),
    ] {
        if let Some(digits) = text.strip_prefix(prefix) {
            return u64::from_str_radix(digits, radix).ok().map(|n| n as f64);
        }
    }
    let lower = text.to_ascii_lowercase();
    if lower.trim_start_matches(['+', '-']).starts_with("inf") || lower.contains("nan") {
        return None;
    }
    text.parse::<f64>().ok()
}

/// Reads `key=value`, `key!=value` or a numeric range. `None` when unreadable.
pub fn parse_where(raw: &str) -> Option<Where> {
    let caps = where_pattern().captures(raw)?;
    let op = match &caps[2] {
        "=" => WhereOp::Eq,
        "!=" => WhereOp::Ne,
        ">" => WhereOp::Gt,
        ">=" => WhereOp::Ge,
        "<" => WhereOp::Lt,
        _ => WhereOp::Le,
    };
    let is_range = !matches!(op, WhereOp::Eq | WhereOp::Ne);
    if is_range && to_number(&caps[3]).is_none() {
        return None;
    }
    Some(Where {
        key: caps[1].to_owned(),
        op,
        value: caps[3].to_lowercase(),
    })
}

/// Whether a known fact value passes the filter. Ranges match numbers only.
pub fn matches_where(value: &FactValue, filter: &Where) -> bool {
    let values: Vec<FactValue> = match value {
        FactValue::List(items) => items.iter().map(|s| FactValue::Str(s.clone())).collect(),
        other => vec![other.clone()],
    };
    let equals = |v: &FactValue| match v {
        FactValue::Num(n) => Some(*n) == to_number(&filter.value),
        other => other.js_string().to_lowercase() == filter.value,
    };
    match filter.op {
        WhereOp::Eq => values.iter().any(equals),
        WhereOp::Ne => !values.iter().any(equals),
        op => {
            let Some(bound) = to_number(&filter.value) else {
                return false;
            };
            values
                .iter()
                .any(|v| numeric(v).is_some_and(|n| in_range(n, op, bound)))
        }
    }
}

fn numeric(v: &FactValue) -> Option<f64> {
    match v {
        FactValue::Num(n) => Some(*n),
        FactValue::Str(s) => to_number(s),
        _ => None,
    }
}

fn in_range(n: f64, op: WhereOp, bound: f64) -> bool {
    match op {
        WhereOp::Gt => n > bound,
        WhereOp::Ge => n >= bound,
        WhereOp::Lt => n < bound,
        _ => n <= bound,
    }
}

fn is_known(f: Option<&Fact>) -> bool {
    f.is_some_and(Fact::is_known)
}

/// Numbers by value; anything else by `localeCompare` of its text.
fn compare_values(a: &FactValue, b: &FactValue) -> Ordering {
    match (a, b) {
        (FactValue::Num(x), FactValue::Num(y)) => x.total_cmp(y),
        _ => locale_compare(&a.js_string(), &b.js_string()),
    }
}

/// The filters after `q` and the chapter, and what they need to report.
struct Filtered {
    list: Vec<u32>,
    where_text: Option<String>,
    filter: Option<Where>,
}

impl Atlas {
    pub fn types(&self) -> TypesResult {
        self.knowledge.types.clone()
    }

    fn entity_at(&self, i: u32) -> &Entity {
        &self.data.entities[i as usize]
    }

    /// A mission's chapter, by id or exact (case-insensitive) name.
    fn mission_chapter(&self, reference: &str) -> Option<f64> {
        if reference.starts_with("mission:") {
            let &i = self.knowledge.by_id.get(reference)?;
            return self.entity_at(i).chapter.map(|c| c.0);
        }
        let lower = reference.to_lowercase();
        let missions = self.knowledge.by_type.get("mission")?;
        let &i = missions
            .iter()
            .find(|&&i| self.entity_at(i).name.to_lowercase() == lower)?;
        self.entity_at(i).chapter.map(|c| c.0)
    }

    pub fn entities(&self, params: &EntityQuery) -> EntityPage {
        let tokens: Vec<String> = params
            .q
            .as_deref()
            .map(stemmed_tokens)
            .unwrap_or_default()
            .into_iter()
            .filter(|t| t.len() > 1)
            .collect();
        let mission_chapter = params
            .completed_mission
            .as_deref()
            .and_then(|m| self.mission_chapter(m));
        let chapter = mission_chapter.or(params.chapter);
        let matched = self.match_words(&self.chapter_filtered(params, chapter), &tokens);
        let filtered = self.apply_filters(matched, params);
        let mut list = filtered.list;
        if !tokens.is_empty() && params.sort.is_none() {
            // Name matches before matches deeper in the record (stable, so OR ranking survives).
            list.sort_by_key(|&i| {
                !tokens
                    .iter()
                    .any(|t| self.knowledge.name_lower[i as usize].contains(t.as_str()))
            });
        }
        let mut coverage = self.coverage(&list, params, chapter, filtered.filter.as_ref());
        if let (Some(text), None) = (&filtered.where_text, &filtered.filter) {
            coverage.push(Coverage {
                key: "where".into(),
                known: 0,
                unknown: 0,
                note: format!("Could not read where=\"{text}\", so nothing matched. Write key=value, key!=value, or a numeric range key>n, key>=n, key<n, key<=n (e.g. payoutMax>=100000). Fact keys are listed in /api/types."),
            });
        }
        if let Some(mission) = &params.completed_mission {
            coverage.push(mission_coverage(mission, mission_chapter));
        }
        if let Some(key) = &params.sort {
            self.sort_by_fact(&mut list, key, params.order.as_deref() == Some("asc"));
        }
        self.page(list, params, coverage)
    }

    fn chapter_filtered(&self, params: &EntityQuery, chapter: Option<f64>) -> Vec<u32> {
        let base: &[u32] = match &params.kind {
            Some(kind) => self.knowledge.by_type.get(kind).map_or(&[], Vec::as_slice),
            None => &self.knowledge.ordered,
        };
        let strict = params.strict_chapter == Some(true);
        base.iter()
            .copied()
            .filter(|&i| {
                let ch = self.entity_at(i).chapter.map(|c| c.0);
                if let Some(limit) = chapter {
                    let excluded = if strict {
                        ch.is_none_or(|c| c > limit)
                    } else {
                        ch.is_some_and(|c| c > limit)
                    };
                    if excluded {
                        return false;
                    }
                }
                params.in_chapter.is_none_or(|want| ch == Some(want))
            })
            .collect()
    }

    /// Every word first; if nothing has them all, any word, most words first.
    fn match_words(&self, list: &[u32], tokens: &[String]) -> Vec<u32> {
        if tokens.is_empty() {
            return list.to_vec();
        }
        let hits = |i: u32| {
            tokens
                .iter()
                .filter(|t| self.knowledge.search[i as usize].contains(t.as_str()))
                .count()
        };
        let all: Vec<u32> = list
            .iter()
            .copied()
            .filter(|&i| hits(i) == tokens.len())
            .collect();
        if !all.is_empty() || tokens.len() <= 1 {
            return all;
        }
        let mut scored: Vec<(u32, usize)> = list
            .iter()
            .map(|&i| (i, hits(i)))
            .filter(|(_, h)| *h > 0)
            .collect();
        scored.sort_by_key(|&(_, hits)| std::cmp::Reverse(hits));
        scored.into_iter().map(|(i, _)| i).collect()
    }

    fn apply_filters(&self, matched: Vec<u32>, params: &EntityQuery) -> Filtered {
        let where_text = params
            .where_
            .as_deref()
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(str::to_owned);
        let filter = where_text.as_deref().and_then(parse_where);
        let mut list = if where_text.is_some() && filter.is_none() {
            Vec::new()
        } else {
            matched
        };
        if let Some(status) = &params.status {
            list.retain(|&i| {
                let e = self.entity_at(i);
                e.facts.iter().any(|f| &f.status == status)
                    || e.relations.iter().any(|r| &r.status == status)
            });
        }
        if let Some(key) = &params.has {
            list.retain(|&i| is_known(self.entity_at(i).fact(key)));
        }
        if let Some(filter) = &filter {
            list.retain(|&i| {
                self.entity_at(i)
                    .fact(&filter.key)
                    .is_some_and(|f| f.is_known() && matches_where(&f.value, filter))
            });
        }
        Filtered {
            list,
            where_text,
            filter,
        }
    }

    fn coverage(
        &self,
        list: &[u32],
        params: &EntityQuery,
        chapter: Option<f64>,
        filter: Option<&Where>,
    ) -> Vec<Coverage> {
        let keys: Vec<&str> = crate::text::unique(
            [
                params.sort.as_deref(),
                params.has.as_deref(),
                filter.map(|w| w.key.as_str()),
                chapter.map(|_| "availableFromChapter"),
            ]
            .into_iter()
            .flatten()
            .filter(|k| !k.is_empty()),
        );
        keys.into_iter()
            .map(|key| {
                let known = if key == "availableFromChapter" {
                    list.iter()
                        .filter(|&&i| self.entity_at(i).chapter.is_some())
                        .count()
                } else {
                    list.iter()
                        .filter(|&&i| is_known(self.entity_at(i).fact(key)))
                        .count()
                } as u64;
                let unknown = list.len() as u64 - known;
                Coverage {
                    key: key.to_owned(),
                    known,
                    unknown,
                    note: coverage_note(key, known, unknown, list.len(), params.sort.as_deref()),
                }
            })
            .collect()
    }

    /// Known values first, then by value (largest first unless ascending).
    fn sort_by_fact(&self, list: &mut [u32], key: &str, ascending: bool) {
        list.sort_by(|&a, &b| {
            let (fa, fb) = (self.entity_at(a).fact(key), self.entity_at(b).fact(key));
            let (ka, kb) = (is_known(fa), is_known(fb));
            if !ka || !kb {
                return (!ka).cmp(&!kb);
            }
            let order = compare_values(&fa.expect("known").value, &fb.expect("known").value);
            if ascending { order } else { order.reverse() }
        });
    }

    fn page(&self, list: Vec<u32>, params: &EntityQuery, coverage: Vec<Coverage>) -> EntityPage {
        let offset = params.offset.map_or(0, |o| o as usize);
        let limit = params.limit.map_or(20, |l| l as usize);
        let keep: Option<HashSet<&str>> = params.fields.as_deref().map(|f| {
            f.split(',')
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .collect()
        });
        let items = list
            .iter()
            .skip(offset)
            .take(limit)
            .map(|&i| {
                let mut e = self.entity_at(i).clone();
                if let Some(keep) = &keep {
                    e.facts.retain(|f| keep.contains(f.key.as_str()));
                    e.relations.clear();
                }
                e
            })
            .collect();
        EntityPage {
            total: list.len() as u64,
            offset: offset as u64,
            limit: limit as u64,
            next_offset: next_offset(offset, limit, list.len()),
            coverage,
            items,
        }
    }

    /// Accepts `vehicle:thrax`, or a canonical URL such as https://gta.phall.io/vehicles/thrax.
    fn normalise_id(raw: &str) -> String {
        let path = strip_origin(raw);
        let path = path.strip_prefix('/').unwrap_or(path);
        let mut parts = path.split('/');
        let segment = parts.next().unwrap_or("");
        let rest: Vec<&str> = parts.collect();
        match type_by_path(segment) {
            Some(spec) if !rest.is_empty() => {
                format!("{}:{}", spec.kind, decode_component(&rest.join("/")))
            }
            _ => raw.to_owned(),
        }
    }

    pub fn entity(&self, raw_id: &str) -> Result<EntityDetail, crate::queries::QueryError> {
        let id = Self::normalise_id(raw_id);
        let Some(&index) = self.knowledge.by_id.get(&id) else {
            return Err(not_found(id));
        };
        let entity = self.entity_at(index);
        let targets = crate::text::unique(entity.relations.iter().map(|r| r.target.as_str()));
        Ok(EntityDetail {
            entity: entity.clone(),
            related: self.resolve(&targets),
            referenced_by: self
                .knowledge
                .backlinks
                .get(&id)
                .cloned()
                .unwrap_or_default(),
            unknown: entity
                .facts
                .iter()
                .filter(|f| f.status == "unknown")
                .map(|f| f.key.clone())
                .collect(),
            citations: self
                .data
                .sources
                .iter()
                .filter(|s| entity.sources.contains(&s.id))
                .map(|s| Citation {
                    id: s.id.clone(),
                    name: s.name.clone(),
                    url: s.url.clone(),
                    license: s.license.clone(),
                    retrieved_at: s.retrieved_at.clone(),
                })
                .collect(),
        })
    }

    /// Relation targets as summaries: entities (by id), then places (by id), then categories.
    fn resolve(&self, targets: &[&str]) -> Vec<RelatedEntity> {
        let mut sorted: Vec<&str> = targets.to_vec();
        sorted.sort();
        let mut out: Vec<RelatedEntity> = sorted
            .iter()
            .filter(|t| !t.starts_with("place:") && !t.starts_with("category:"))
            .filter_map(|t| self.knowledge.by_id.get(*t))
            .map(|&i| RelatedEntity::of(self.entity_at(i)))
            .collect();
        let mut places: Vec<usize> = targets
            .iter()
            .filter_map(|t| t.strip_prefix("place:"))
            .filter_map(|id| self.place_by_id(id))
            .collect();
        places.sort_by(|&a, &b| self.data.places[a].id.cmp(&self.data.places[b].id));
        places.dedup();
        out.extend(places.into_iter().map(|i| self.place_summary(i)));
        out.extend(
            targets
                .iter()
                .filter_map(|t| t.strip_prefix("category:"))
                .filter_map(|id| self.category(id))
                .map(|c| RelatedEntity {
                    id: format!("category:{}", c.id),
                    kind: "category".into(),
                    name: c.name.clone(),
                    url: format!("{SITE}/categories/{}", c.id),
                    summary: c.description.clone(),
                    verification: "confirmed".into(),
                    position: None,
                    area: None,
                }),
        );
        out
    }

    fn place_summary(&self, index: usize) -> RelatedEntity {
        let p = &self.data.places[index];
        let category = self
            .category_of(index)
            .map_or(p.category.as_str(), |c| c.name.as_str());
        let area = if p.area.is_empty() {
            "Leonida".to_owned()
        } else {
            p.area.join(", ")
        };
        let description = p
            .description
            .as_deref()
            .map(|d| format!(" {d}"))
            .unwrap_or_default();
        RelatedEntity {
            id: format!("place:{}", p.id),
            kind: "place".into(),
            name: p.name.clone(),
            url: place_url(&p.id),
            summary: format!("{category} in {area}.{description}"),
            verification: match p.confidence.as_str() {
                "game-files" => "confirmed",
                "community" => "community-reported",
                _ => "estimated",
            }
            .into(),
            position: Some(p.position),
            area: Some(p.area.clone()),
        }
    }

    /// Every entity id, name and type (by type, then name), for sitemaps and index pages.
    pub fn entity_index(&self, kind: Option<&str>) -> Vec<EntityIndexEntry> {
        let list: &[u32] = match kind {
            Some(k) => self.knowledge.by_type.get(k).map_or(&[], Vec::as_slice),
            None => &self.knowledge.ordered,
        };
        list.iter()
            .map(|&i| {
                let e = self.entity_at(i);
                EntityIndexEntry {
                    id: e.id.clone(),
                    name: e.name.clone(),
                    kind: e.kind.clone(),
                }
            })
            .collect()
    }
}

fn strip_origin(raw: &str) -> &str {
    for scheme in ["https://", "http://"] {
        let path = raw.strip_prefix(scheme).and_then(|rest| {
            rest.find('/')
                .filter(|&slash| slash > 0)
                .map(|slash| &rest[slash + 1..])
        });
        if let Some(path) = path {
            return path;
        }
    }
    raw
}

fn not_found(id: String) -> crate::queries::QueryError {
    let hint = match parse_entity_id(&id) {
        Some(("place", key)) => format!("Places are served at /api/places/{key}."),
        _ => format!(
            "Ids look like 'vehicle:thrax' or 'robbery:native_big_bank_4e0ef11d'. Search with /api/entities?q=... ; types: {}.",
            TYPES.iter().map(|t| t.kind).collect::<Vec<_>>().join(", ")
        ),
    };
    crate::queries::QueryError::EntityNotFound { id, hint }
}

fn coverage_note(key: &str, known: u64, unknown: u64, total: usize, sort: Option<&str>) -> String {
    if known == 0 {
        return format!(
            "No matching record has a source for \"{key}\". Ranking or filtering on it cannot answer the question; say it is unknown."
        );
    }
    if unknown > 0 {
        let fate = if Some(key) == sort {
            "sorted last"
        } else {
            "kept and flagged"
        };
        return format!(
            "{unknown} of {total} matching records have no source for \"{key}\"; they are {fate}, not treated as zero."
        );
    }
    format!("Every matching record has \"{key}\".")
}

fn mission_coverage(mission: &str, chapter: Option<f64>) -> Coverage {
    match chapter {
        None => Coverage {
            key: "completedMission".into(),
            known: 0,
            unknown: 1,
            note: format!(
                "No mission matches \"{mission}\", so no chapter filter was applied. List missions with type=mission."
            ),
        },
        Some(ch) => {
            let ch = crate::wire::js_number_string(ch);
            Coverage {
                key: "completedMission".into(),
                known: 1,
                unknown: 0,
                note: format!(
                    "\"{mission}\" is in Chapter {ch}: results are limited to what is available by Chapter {ch}."
                ),
            }
        }
    }
}

/// Where the next page starts, or `None` on the last page. Saturates, so no offset wraps.
fn next_offset(offset: usize, limit: usize, total: usize) -> Option<u64> {
    let next = offset.saturating_add(limit);
    (next < total).then_some(next as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(raw: &str) -> Where {
        parse_where(raw).expect("readable")
    }

    #[test]
    fn where_reads_equality_inequality_and_numeric_ranges() {
        assert_eq!(
            parse_where("mapGroups=Hyper"),
            Some(Where {
                key: "mapGroups".into(),
                op: WhereOp::Eq,
                value: "hyper".into()
            })
        );
        assert_eq!(
            parse_where(" payoutMax >= 1,000,000 "),
            Some(Where {
                key: "payoutMax".into(),
                op: WhereOp::Ge,
                value: "1,000,000".into()
            })
        );
        assert_eq!(
            parse_where("securityLevel!=high").map(|w| w.op),
            Some(WhereOp::Ne)
        );
        assert_eq!(parse_where("price<$50000").map(|w| w.op), Some(WhereOp::Lt));
        for bad in ["foo", "price>abc", "=3", ">5", "price>"] {
            assert_eq!(parse_where(bad), None, "{bad}");
        }
        let groups = FactValue::List(vec!["Hyper".into(), "Randy Vehicle".into()]);
        assert!(matches_where(&groups, &w("mapGroups=hyper")));
        assert!(!matches_where(&groups, &w("mapGroups!=hyper")));
        assert!(matches_where(&FactValue::Num(50000.0), &w("price=50,000")));
        assert!(matches_where(&FactValue::Num(50000.0), &w("price<=50000")));
        assert!(!matches_where(&FactValue::Num(50000.0), &w("price<50000")));
        assert!(!matches_where(
            &FactValue::Str("high".into()),
            &w("securityLevel>1")
        ));
        assert!(matches_where(
            &FactValue::Bool(true),
            &w("storyDependent=true")
        ));
    }

    #[test]
    fn numbers_read_as_people_write_them() {
        assert_eq!(to_number("$1,000,000"), Some(1_000_000.0));
        assert_eq!(to_number("8.5"), Some(8.5));
        assert_eq!(to_number("0x10"), Some(16.0));
        assert_eq!(to_number("Infinity"), None);
        assert_eq!(to_number("abc"), None);
        assert_eq!(to_number(""), None);
    }
}
