//! Spike: a Rune app on the web with one effect slot painted by our own pipeline.

use rune::compose::{Compositor, Frame};
use rune::tok::{self, type_};
use rune::{App, AppSpec, Cx, El, col, text};

#[derive(Default)]
pub struct State;

fn view(_: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(true);
    col().w_full().h_full().gap(12.0).fill(t.bg)
        .child(text("Leonida Atlas").font(type_::TITLE).color(t.text))
        .child(rune::effect(1).key("map").w_full().h_full())
}

#[derive(Default)]
struct Map;

impl Compositor<State> for Map {
    fn render(&mut self, frame: &mut Frame<'_, State>) {
        frame.draw_ui();
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen(start))]
pub fn start() {
    App::new(AppSpec::new("Leonida Atlas", (1200.0, 800.0), State::default, view)).compositor(Map).run();
}
