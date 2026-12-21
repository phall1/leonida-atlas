//! The Leonida Atlas 3D world on Rune: streamed terrain, water, roads and recorded buildings,
//! rendered with WebGPU into an `El::effect` slot.
//!
//! - [`WorldControls`] lives in the app's state: the camera, the hour, and gesture handlers for
//!   the slot (`on_drag`, `on_wheel`, `on_magnify`, `on_rotate`, `on_key`, `on_key_up`).
//! - [`WorldRenderer`] streams tiles and renders; [`WorldCompositor`] wires both into a Rune
//!   `Compositor` for apps whose state implements [`WorldHost`].
//! - [`Sky`] runs `sky.holo` (HoloRune) for the light at each hour.
//! - [`handoff`] converts views to and from the 2D map's `?at=` and `/3d/#…` links.

pub mod camera;
pub mod controls;
pub mod fetch;
pub mod format;
pub mod gpu;
pub mod ground;
pub mod handoff;
pub mod inflate;
pub mod labels;
pub mod math;
pub mod mesh;
pub mod palette;
pub mod pick;
pub mod prefetch;
pub mod renderer;
pub mod scene;
pub mod shadow;
pub mod sky;
pub mod stream;
pub mod trees;

use rune::compose::{Compositor, Frame};

pub use camera::{DOWNTOWN, MapView, OVERVIEW, PRESETS};
pub use controls::{Mode, Tap, WorldControls};
pub use ground::Ground;
pub use palette::WorldPalette;
pub use prefetch::Prefetch;
pub use renderer::{BuildingPick, WorldConfig, WorldRenderer, WorldStats};
pub use sky::{Sky, SkyState};

/// App state that holds the world's controls.
pub trait WorldHost {
    fn world(&mut self) -> &mut WorldControls;
}

/// A compositor that draws the app's UI with the world painted into its slot.
pub struct WorldCompositor {
    pub renderer: WorldRenderer,
    moving: bool,
}

impl WorldCompositor {
    pub fn new(config: WorldConfig, ground: Ground) -> WorldCompositor {
        WorldCompositor {
            renderer: WorldRenderer::new(config, ground),
            moving: true,
        }
    }
}

impl<S: WorldHost + 'static> Compositor<S> for WorldCompositor {
    fn render(&mut self, f: &mut Frame<'_, S>) {
        let mark = self.renderer.config().mark;
        let slot = f.effect_slot(mark).map(|s| {
            [
                f64::from(s.rect[2] / s.scale),
                f64::from(s.rect[3] / s.scale),
            ]
        });
        let dt = f.dt.min(0.1);
        let controls = f.rt.state.world();
        if let Some(size) = slot {
            controls.viewport = size;
        }
        self.moving = controls.tick(dt);
        let (view, hours) = (controls.rendered, controls.hours);
        self.renderer.prepare(f, &view, hours);
        let (device, queue, clear) = (f.device, f.queue, f.rt.clear_color());
        f.prepare_ui();
        let renderer = &mut self.renderer;
        f.ui.draw_with(f.encoder, f.target, clear, &mut |pass, site| {
            renderer.paint(device, queue, pass, site)
        });
    }

    fn animating(&self) -> bool {
        self.moving || self.renderer.animating()
    }

    fn release_gpu(&mut self) {
        self.renderer.release_gpu();
    }
}
