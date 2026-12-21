//! The chapter scrubber: what the map holds by a chapter. Robberies, properties and businesses
//! whose record names a chapter, and a place, light the map up to the chosen chapter; the ones
//! that chapter opens carry their names. Records without a chapter stay off: unknown is not
//! "always".

use atlas_core::Atlas;
use atlas_core::model::Entity;
use atlas_map::Marker;

use crate::lists::place_ids;
use crate::model::State;

/// The kinds the scrubber shows, with how a count of them reads.
pub const KINDS: [(&str, &str, &str); 3] = [
    ("robbery", "robbery target", "robbery targets"),
    ("property", "property", "properties"),
    ("business", "business", "businesses"),
];

/// How many records of a kind are open by a chapter, and how many of them that chapter opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tally {
    pub kind: &'static str,
    pub open: usize,
    pub new: usize,
}

/// The chapter a record names, when it names one.
fn chapter_of(e: &Entity) -> Option<u8> {
    let c = e.chapter.as_ref()?.get();
    (c.is_finite() && c >= 1.0).then_some(c as u8)
}

/// The located records of the scrubber's kinds open by `chapter`, each with its chapter.
pub fn open_by(atlas: &Atlas, chapter: u8) -> Vec<(&Entity, u8)> {
    KINDS
        .iter()
        .flat_map(|(kind, _, _)| atlas.entities_of(Some(kind)))
        .filter(|e| place_ids(e).next().is_some())
        .filter_map(|e| chapter_of(e).map(|c| (e, c)))
        .filter(|(_, c)| *c <= chapter)
        .collect()
}

/// Per kind: how many are open by `chapter` and how many it opens.
pub fn tally(atlas: &Atlas, chapter: u8) -> Vec<Tally> {
    let open = open_by(atlas, chapter);
    KINDS
        .iter()
        .map(|(kind, _, _)| {
            let of_kind = open.iter().filter(|(e, _)| e.kind == *kind);
            Tally {
                kind,
                open: of_kind.clone().count(),
                new: of_kind.filter(|(_, c)| *c == chapter).count(),
            }
        })
        .filter(|t| t.open > 0)
        .collect()
}

/// "41 robbery targets (9 new)".
pub fn tally_text(t: &Tally) -> String {
    let (_, one, many) = KINDS
        .iter()
        .find(|(k, _, _)| *k == t.kind)
        .copied()
        .unwrap_or((t.kind, t.kind, t.kind));
    let noun = if t.open == 1 { one } else { many };
    if t.new == 0 {
        format!("{} {noun}", t.open)
    } else {
        format!("{} {noun} ({} new)", t.open, t.new)
    }
}

impl State {
    /// The places open by the planner's chapter; the ones this chapter opens are labelled.
    pub(crate) fn unlock_markers(&self) -> Vec<Marker> {
        let Some(atlas) = &self.atlas else {
            return Vec::new();
        };
        let places = &atlas.data().places;
        open_by(atlas, self.chapter)
            .into_iter()
            .flat_map(|(e, c)| place_ids(e).map(move |id| (e, c, id)))
            .filter_map(|(e, c, id)| {
                let place = places.get(self.index_of(id)? as usize)?;
                let at = place.position.xy();
                self.marker(id, &e.name, at.x, at.y, c == self.chapter)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atlas() -> Option<Atlas> {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/data/atlas.bin");
        Atlas::from_bytes(&std::fs::read(path).ok()?).ok()
    }

    #[test]
    fn a_tally_reads_as_counts() {
        let t = Tally {
            kind: "robbery",
            open: 41,
            new: 9,
        };
        assert_eq!(tally_text(&t), "41 robbery targets (9 new)");
        let one = Tally {
            kind: "property",
            open: 1,
            new: 0,
        };
        assert_eq!(tally_text(&one), "1 property");
    }

    #[test]
    fn later_chapters_only_add() {
        let Some(atlas) = atlas() else { return };
        let mut last = 0;
        for chapter in 1..=5 {
            let open = open_by(&atlas, chapter);
            assert!(open.iter().all(|(_, c)| *c <= chapter));
            assert!(open.len() >= last, "chapter {chapter} lost records");
            last = open.len();
        }
        assert!(last > 0, "some located record names a chapter");
        let new_total: usize = (1..=5)
            .map(|c| tally(&atlas, c).iter().map(|t| t.new).sum::<usize>())
            .sum();
        assert_eq!(new_total, last, "each record opens in exactly one chapter");
    }
}
