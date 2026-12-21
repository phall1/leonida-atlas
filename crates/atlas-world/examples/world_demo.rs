//! The world on its own: Vice City and the rest of Leonida streamed from real tiles over fetch,
//! with the orbit and drone controls on the slot.
//!
//! Web: `web-build.sh atlas-world --example world_demo --out <dir>`, copy the world's files
//! (`data/world/3d`) to `<dir>/3d`, and open `<dir>` at `#x,z,distance,heading,pitch,hours` (the 3D
//! page's hash) to start there. Natively the files are read from `$ATLAS_WORLD` or `data/world/3d`.

use atlas_world::{DOWNTOWN, WorldCompositor, WorldConfig, WorldControls, WorldHost};
use rune::compose::{Compositor, Frame};
use rune::tok::{self, type_};
use rune::{App, AppSpec, Cx, Drag, El, PointerButton, col, text};

const MARK: u32 = 0x3D;

struct State {
    world: WorldControls,
}

impl WorldHost for State {
    fn world(&mut self) -> &mut WorldControls {
        &mut self.world
    }
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(true);
    let mode = if s.world.drone() {
        "Drone: WASD fly, Space/C up/down, drag to look, V for orbit"
    } else {
        "Drag to move, right-drag to turn, wheel to zoom, V for drone"
    };
    let world = rune::effect(MARK)
        .key("world")
        .w_full()
        .h_full()
        .pointer_buttons([PointerButton::Secondary])
        .on_drag(|s: &mut State, d: &mut Drag, tx| {
            s.world.on_drag(d, tx.button() == PointerButton::Secondary)
        })
        .on_wheel(|s: &mut State, e, _| s.world.on_wheel(&e))
        .on_magnify(|s: &mut State, e, _| s.world.on_magnify(&e))
        .on_rotate(|s: &mut State, e, _| s.world.on_rotate(&e));
    col()
        .w_full()
        .h_full()
        .fill(t.bg)
        .on_key(|s: &mut State, e, _| s.world.on_key(e))
        .on_key_up(|s: &mut State, e, _| s.world.on_key_up(e))
        .child(
            text(mode)
                .font(type_::LABEL)
                .color(t.text_secondary)
                .padding(8.0),
        )
        .child(world)
}

/// The world compositor, logging its numbers every few seconds.
struct Demo {
    world: WorldCompositor,
    frames: u64,
}

impl Compositor<State> for Demo {
    fn render(&mut self, f: &mut Frame<'_, State>) {
        self.world.render(f);
        self.frames += 1;
        if self.frames.is_multiple_of(180) {
            log(&format!("{:?}", self.world.renderer.stats()));
        }
        if let Some(e) = self
            .world
            .renderer
            .error()
            .filter(|_| self.frames % 180 == 1)
        {
            log(e);
        }
    }

    fn animating(&self) -> bool {
        // Keep frames coming for frame-time numbers while the page is open.
        true
    }

    fn release_gpu(&mut self) {
        Compositor::<State>::release_gpu(&mut self.world);
    }
}

fn log(line: &str) {
    #[cfg(target_arch = "wasm32")]
    web_sys::console::log_1(&line.into());
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{line}");
}

fn hash() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.location().hash().ok())
            .unwrap_or_default()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var("ATLAS_WORLD_HASH").unwrap_or_default()
    }
}

fn base() -> String {
    if cfg!(target_arch = "wasm32") {
        return "./3d".into();
    }
    std::env::var("ATLAS_WORLD").unwrap_or_else(|_| "data/world/3d".into())
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen(start))]
pub fn start() {
    let config = WorldConfig {
        base: base(),
        mark: MARK,
        ..WorldConfig::default()
    };
    let world = WorldCompositor::new(config, Default::default());
    let ground = world.renderer.ground();
    let controls = WorldControls::from_hash(&hash(), DOWNTOWN, 18.2, ground);
    let fallback = || State {
        world: WorldControls::new(DOWNTOWN, 18.2, Default::default()),
    };
    let spec = AppSpec::new("Leonida world", (1280.0, 800.0), fallback, view);
    App::new_with(spec, move || State { world: controls })
        .compositor(Demo { world, frames: 0 })
        .run();
}
