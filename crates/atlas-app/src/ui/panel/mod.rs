//! What the panel shows: suggestions, results, place and entity cards, rankings, the planner and
//! the hunt. Each takes the state and returns elements; handlers call `State` methods.

mod answers;
mod cards;
mod home;
mod results;

use atlas_core::model::Point;
use atlas_core::queries::PlaceHit;
use atlas_theme::{Theme, Weight};
use rune::{El, col, el, row, text};

use super::kit::{
    self, K, button, glyph, icon_button, press_row, progress, section_head, status_dot, tag,
    trailing, two_lines,
};
use crate::format::{
    self, chapter_of, fact_lines, linked, places_of, ratings, type_name, unknown_labels,
};
use crate::icons::{self, glyph_for, layer_glyph};
use crate::model::{FLAMINGOS, Live, Panel, PlaceSheet, Ranking, SETS_SHOWN, State, distance_from};
use crate::route::Intent;

pub fn body(s: &State) -> El {
    let k = K::of(s);
    match &s.panel {
        Panel::Home => home(s, k),
        Panel::Results => s
            .live
            .as_ref()
            .map_or_else(|| home(s, k), |live| results(s, k, live)),
        Panel::Place(p) => place_card(s, k, p),
        Panel::Entity(e) => entity_card(s, k, e),
        Panel::Ranking(r) => ranking(s, k, r),
        Panel::Plan(p) => planner(s, k, p),
        Panel::Hunt => hunt(s, k),
        Panel::List(_) => el(),
        Panel::Compare(c) => crate::ui::compare::compare(s, k, c),
    }
}

fn place_xy(h: &PlaceHit) -> Point {
    Point {
        x: h.place.position.x.get(),
        y: h.place.position.y.get(),
    }
}

pub use answers::*;
pub use cards::*;
pub use home::intent_label;
use home::*;
use results::*;
