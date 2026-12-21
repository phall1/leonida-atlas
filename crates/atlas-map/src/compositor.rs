//! A compositor for apps whose only GPU piece is the map (the demo, tests). An app with more
//! pieces calls [`MapRenderer::encode`] and [`MapRenderer::paint`] from its own compositor.

use rune::compose::{Compositor, Frame};

use crate::gpu::{MapRenderer, Slot};
use crate::model::MapModel;

/// Paints the map at the effect slot tagged `mark`; Rune draws everything else.
pub struct MapCompositor<S: 'static> {
    pub renderer: MapRenderer,
    mark: u32,
    model: fn(&S) -> &MapModel,
}

impl<S: 'static> MapCompositor<S> {
    pub fn new(mark: u32, model: fn(&S) -> &MapModel) -> MapCompositor<S> {
        MapCompositor {
            renderer: MapRenderer::new(),
            mark,
            model,
        }
    }
}

/// Encodes the map's frame for the slot tagged `mark`, if it is laid out this frame.
pub fn encode_map<S: 'static>(
    renderer: &mut MapRenderer,
    f: &mut Frame<'_, S>,
    mark: u32,
    model: fn(&S) -> &MapModel,
) {
    let Some(slot) = f.effect_slot(mark).map(|s| Slot {
        rect: s.rect,
        scale: s.scale,
    }) else {
        return;
    };
    let key = f.device_key();
    let target = f.size;
    renderer.encode(
        f.device,
        f.queue,
        f.encoder,
        key,
        model(&f.rt.state),
        slot,
        target,
    );
}

impl<S: 'static> Compositor<S> for MapCompositor<S> {
    fn render(&mut self, f: &mut Frame<'_, S>) {
        encode_map(&mut self.renderer, f, self.mark, self.model);
        let (device, clear, mark) = (f.device, f.rt.clear_color(), self.mark);
        let renderer = &mut self.renderer;
        f.prepare_ui();
        f.ui.draw_with(f.encoder, f.target, clear, &mut |pass, site| {
            if site.mark == mark {
                renderer.paint(device, pass, site);
            }
        });
    }

    fn release_gpu(&mut self) {
        self.renderer.release();
    }

    fn animating(&self) -> bool {
        self.renderer.animating()
    }
}
