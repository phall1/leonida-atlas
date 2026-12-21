//! One compositor for the app: the map paints into the 2D slot, the world into the 3D slot, and
//! Rune draws everything else over them. The world's renderer starts (and fetches its manifest)
//! the first time the 3D view opens.

use atlas_map::{MapRenderer, encode_map};
use atlas_world::handoff::MapCamera2D;
use atlas_world::{Prefetch, WorldConfig, WorldRenderer};
use rune::compose::{Compositor, Frame};

use crate::model::{Mode, State};
use crate::ui::{MAP_MARK, WORLD_MARK};

pub struct Atlas {
    map: MapRenderer,
    world: Option<WorldRenderer>,
    /// The theme the world was coloured for.
    world_theme: &'static str,
    moving: bool,
    world_base: String,
    /// Warms the 3D world's files while the 2D map is at rest.
    prefetch: Prefetch,
}

impl Atlas {
    pub fn new(world_base: String) -> Atlas {
        Atlas {
            map: MapRenderer::new(),
            world: None,
            world_theme: "",
            moving: false,
            prefetch: Prefetch::new(world_base.clone()),
            world_base,
        }
    }

    /// The world's renderer, made on first use (it fetches its manifest at once) and recoloured
    /// when the theme changes. Returns whether the controls need the renderer's ground.
    fn ensure_world(&mut self, theme: &'static atlas_theme::Theme) -> bool {
        let fresh = self.world.is_none();
        let base = self.world_base.clone();
        let world = self.world.get_or_insert_with(|| {
            let config = WorldConfig {
                base,
                mark: WORLD_MARK,
                palette: crate::palette::world_palette(theme),
                ..WorldConfig::default()
            };
            WorldRenderer::with_manifest(config, Default::default(), self.prefetch.manifest())
        });
        if self.world_theme != theme.id() {
            world.set_palette(crate::palette::world_palette(theme));
            self.world_theme = theme.id();
        }
        fresh
    }

    fn prepare_world(&mut self, f: &mut Frame<'_, State>) {
        if self.ensure_world(f.rt.state.theme) {
            let ground = self
                .world
                .as_ref()
                .map(WorldRenderer::ground)
                .unwrap_or_default();
            f.rt.state.world.ground = ground;
        }
        let slot = f.effect_slot(WORLD_MARK).map(|s| {
            [
                f64::from(s.rect[2] / s.scale),
                f64::from(s.rect[3] / s.scale),
            ]
        });
        let controls = &mut f.rt.state.world;
        if let Some(size) = slot {
            controls.viewport = size;
        }
        self.moving = controls.tick(f.dt.min(0.1));
        let (view, hours) = (controls.rendered, controls.hours);
        if let Some(renderer) = self.world.as_mut() {
            renderer.prepare(f, &view, hours);
        }
    }
}

impl Compositor<State> for Atlas {
    fn render(&mut self, f: &mut Frame<'_, State>) {
        let mode = f.rt.state.mode;
        match mode {
            Mode::Map => {
                encode_map(&mut self.map, f, MAP_MARK, |s: &State| &s.map);
                if !self.map.animating() {
                    let c = &f.rt.state.map.camera;
                    let (x, y, zoom, pitch, bearing) = (c.x, c.y, c.zoom, c.pitch, c.bearing);
                    let at = MapCamera2D {
                        x,
                        y,
                        zoom,
                        pitch,
                        bearing,
                    };
                    let height = f64::from(f.rt.state.window[1]);
                    self.prefetch.idle(&at, height);
                }
            }
            Mode::World => self.prepare_world(f),
        }
        let (device, queue, clear) = (f.device, f.queue, f.rt.clear_color());
        f.prepare_ui();
        let (map, world) = (&mut self.map, &mut self.world);
        f.ui.draw_with(
            f.encoder,
            f.target,
            clear,
            &mut |pass, site| match site.mark {
                MAP_MARK => map.paint(device, pass, site),
                WORLD_MARK => {
                    if let Some(w) = world.as_mut() {
                        w.paint(device, queue, pass, site);
                    }
                }
                _ => {}
            },
        );
    }

    fn animating(&self) -> bool {
        self.map.animating()
            || self.moving
            || self.world.as_ref().is_some_and(WorldRenderer::animating)
    }

    fn release_gpu(&mut self) {
        self.map.release();
        if let Some(w) = self.world.as_mut() {
            w.release_gpu();
        }
    }
}
