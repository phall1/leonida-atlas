//! The renderer: encodes the map into its own MSAA texture during `Compositor::render`, then
//! paints that texture at the map's effect slot from inside Rune's pass (`f.ui.draw_with`).
//! GPU resources belong to one device and are rebuilt when `f.device_key()` changes.

mod engine;
pub mod motion;
mod plan;
mod upload;

use std::collections::HashMap;

use rune::compose::DeviceKey;

use crate::model::MapModel;
use engine::{DEPTH_FORMAT, Engine, OFFSCREEN_FORMAT, SAMPLES};
use upload::SceneGpu;

/// What the last frame drew, for tests and performance readouts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameStats {
    /// CPU time to plan and encode the map's frame, milliseconds.
    pub encode_ms: f64,
    pub draws: u32,
    pub segments: u32,
    pub points: u32,
    pub marks: u32,
    /// The offscreen frame's size, device pixels.
    pub size: [u32; 2],
}

/// Where the map's slot is this frame: its device-pixel rect and the device pixels per CSS px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub rect: [f32; 4],
    pub scale: f32,
}

/// The offscreen frame: the MSAA target and the texture it resolves into.
struct Target {
    size: [u32; 2],
    msaa: rune_gpu::TextureView,
    depth: rune_gpu::TextureView,
    resolved: rune_gpu::Texture,
    resolved_view: rune_gpu::TextureView,
    paint_group: rune_gpu::BindGroup,
}

/// The map's GPU renderer. Keep one in the app's compositor.
#[derive(Default)]
pub struct MapRenderer {
    key: Option<DeviceKey>,
    engine: Option<Engine>,
    scene: SceneGpu,
    target: Option<Target>,
    /// The slot's visible part in the pass's target (device px), where `paint` draws.
    visible: Option<[f32; 4]>,
    paint_pipelines: HashMap<(rune_gpu::TextureFormat, bool), rune_gpu::RenderPipeline>,
    moving: bool,
    /// What the offscreen frame holds: a frame with the same inputs is not drawn again.
    drawn: Option<Drawn>,
    pub stats: FrameStats,
}

/// Everything the offscreen frame was drawn from. While the map rests (no gesture, flight,
/// fade or mark animation), a frame whose inputs all match the last one reuses its texture:
/// hovering a list row or typing in the search redraws the UI, not the map.
#[derive(Clone, Debug)]
struct Drawn {
    slot: Slot,
    target: (u32, u32),
    camera: crate::camera::Camera,
    basemap: Option<std::sync::Arc<crate::basemap::Basemap>>,
    points: std::sync::Arc<[crate::scene::MapPoint]>,
    glyphs: std::sync::Arc<[&'static rune::Icon]>,
    routes: std::sync::Arc<[crate::scene::MapLine]>,
    markers: std::sync::Arc<[crate::scene::Marker]>,
    selected: Option<u32>,
    layers: u32,
    early: u32,
    dim: bool,
    palette: crate::palette::MapPalette,
    hovered: Option<crate::layout::Hit>,
    layout: std::rc::Rc<crate::layout::FrameLayout>,
}

impl Drawn {
    fn of(
        model: &MapModel,
        camera: crate::camera::Camera,
        slot: Slot,
        target: (u32, u32),
        layout: std::rc::Rc<crate::layout::FrameLayout>,
    ) -> Drawn {
        let s = &model.scene;
        Drawn {
            slot,
            target,
            camera,
            basemap: s.basemap.clone(),
            points: std::sync::Arc::clone(&s.points),
            glyphs: std::sync::Arc::clone(&s.glyphs),
            routes: std::sync::Arc::clone(&s.routes),
            markers: std::sync::Arc::clone(&s.markers),
            selected: s.selected,
            layers: s.layers,
            early: s.early,
            dim: s.dim,
            palette: s.palette,
            hovered: model.hovered.clone(),
            layout,
        }
    }

    fn same(&self, o: &Drawn) -> bool {
        use std::sync::Arc;
        let basemap = match (&self.basemap, &o.basemap) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        basemap
            && self.slot == o.slot
            && self.target == o.target
            && self.camera == o.camera
            && Arc::ptr_eq(&self.points, &o.points)
            && Arc::ptr_eq(&self.glyphs, &o.glyphs)
            && (Arc::ptr_eq(&self.routes, &o.routes) || self.routes == o.routes)
            && (Arc::ptr_eq(&self.markers, &o.markers) || self.markers == o.markers)
            && self.selected == o.selected
            && self.layers == o.layers
            && self.early == o.early
            && self.dim == o.dim
            && self.palette == o.palette
            && self.hovered == o.hovered
            && (std::rc::Rc::ptr_eq(&self.layout, &o.layout)
                || (self.layout.marks == o.layout.marks && self.layout.markers == o.layout.markers))
    }
}

impl MapRenderer {
    pub fn new() -> MapRenderer {
        MapRenderer::default()
    }

    /// Drops every GPU resource (the device went away).
    pub fn release(&mut self) {
        *self = MapRenderer::default();
    }

    /// Whether the camera was moving at the last frame (keep frames coming).
    pub fn animating(&self) -> bool {
        self.moving
    }

    /// The resolved frame (sRGB, device pixels), for tests that read it back.
    pub fn frame_texture(&self) -> Option<&rune_gpu::Texture> {
        self.target.as_ref().map(|t| &t.resolved)
    }

    /// Encodes the map's frame for `slot` into the renderer's own texture. Call it in
    /// `Compositor::render` before Rune's pass, then `paint` at the slot inside `draw_with`.
    /// `target_size` is the pass target's size in device pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn encode(
        &mut self,
        device: &rune_gpu::Device,
        queue: &rune_gpu::Queue,
        encoder: &mut rune_gpu::CommandEncoder,
        key: DeviceKey,
        model: &MapModel,
        slot: Slot,
        target_size: (u32, u32),
    ) {
        let start = now_ms();
        if self.key != Some(key) {
            self.release();
            self.key = Some(key);
        }
        let engine = self.engine.get_or_insert_with(|| Engine::new(device));
        let size = [
            slot.rect[2].round().max(1.0) as u32,
            slot.rect[3].round().max(1.0) as u32,
        ];
        if self.target.as_ref().is_none_or(|t| t.size != size) {
            self.target = Some(make_target(device, engine, size));
            self.drawn = None;
        }
        let target = self.target.as_ref().expect("made above");
        let camera = model.camera.sized(
            f64::from(slot.rect[2] / slot.scale),
            f64::from(slot.rect[3] / slot.scale),
        );
        let layout = model.layout();
        let drawn = Drawn::of(
            model,
            camera,
            slot,
            target_size,
            std::rc::Rc::clone(&layout),
        );
        let resting = !self.moving && !model.is_moving() && model.marks_settled();
        if resting && self.visible.is_some() && self.drawn.as_ref().is_some_and(|d| d.same(&drawn))
        {
            self.stats.encode_ms = now_ms() - start;
            self.stats.draws = 0;
            return;
        }
        self.drawn = Some(drawn);
        self.scene.sync(device, queue, model);
        engine.bind_textures(device, &self.scene);
        let now = start / 1000.0;
        self.scene
            .write_frame(device, queue, model, &camera, &layout, now);
        let plan = plan::Plan::new(model, &camera, f64::from(slot.scale), &self.scene);
        engine.encode(
            queue,
            encoder,
            &target.msaa,
            &target.depth,
            &target.resolved_view,
            &plan,
            &self.scene,
        );
        self.visible = write_place(queue, engine, slot, target_size);
        self.moving = model.is_moving() || self.scene.marks_moving(now);
        self.stats = FrameStats {
            encode_ms: now_ms() - start,
            draws: plan.draws.len() as u32,
            segments: self.scene.segments(),
            points: self.scene.points(),
            marks: self.scene.marks(),
            size,
        };
    }

    /// Paints the encoded frame at the slot. Call from `f.ui.draw_with` when `site.mark` is the
    /// map's mark.
    pub fn paint(
        &mut self,
        device: &rune_gpu::Device,
        pass: &mut rune_gpu::RenderPass<'_>,
        site: &rune::render::EffectSite<'_>,
    ) {
        let (Some(engine), Some(target), Some(v)) =
            (self.engine.as_ref(), self.target.as_ref(), self.visible)
        else {
            return;
        };
        let [x, y, w, h] = [v[0] - site.origin[0], v[1] - site.origin[1], v[2], v[3]];
        if w < 1.0
            || h < 1.0
            || x < 0.0
            || y < 0.0
            || x + w > site.size[0] as f32 + 0.5
            || y + h > site.size[1] as f32 + 0.5
        {
            return;
        }
        let pipeline = self
            .paint_pipelines
            .entry((site.format, site.srgb_blend))
            .or_insert_with(|| engine.paint_pipeline(device, site.format, site.srgb_blend));
        pass.set_viewport(
            x,
            y,
            w.min(site.size[0] as f32 - x),
            h.min(site.size[1] as f32 - y),
            0.0,
            1.0,
        );
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &target.paint_group, &[]);
        pass.draw(0..4, 0..1);
    }
}

fn make_target(device: &rune_gpu::Device, engine: &Engine, size: [u32; 2]) -> Target {
    use rune_gpu::TextureUsages as T;
    let texture = |samples, usage, format| {
        device.create_texture(&rune_gpu::TextureDescriptor {
            label: Some("atlas-map frame"),
            size: rune_gpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: rune_gpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let msaa =
        texture(SAMPLES, T::RENDER_ATTACHMENT, OFFSCREEN_FORMAT).create_view(&Default::default());
    let depth =
        texture(SAMPLES, T::RENDER_ATTACHMENT, DEPTH_FORMAT).create_view(&Default::default());
    let resolved = texture(
        1,
        T::RENDER_ATTACHMENT | T::TEXTURE_BINDING | T::COPY_SRC,
        OFFSCREEN_FORMAT,
    );
    let resolved_view = resolved.create_view(&Default::default());
    let paint_group = engine.paint_group(device, &resolved_view);
    Target {
        size,
        msaa,
        depth,
        resolved,
        resolved_view,
        paint_group,
    }
}

/// Writes where the slot's visible part samples the frame; returns that part (device px).
fn write_place(
    queue: &rune_gpu::Queue,
    engine: &Engine,
    slot: Slot,
    target: (u32, u32),
) -> Option<[f32; 4]> {
    let [x, y, w, h] = slot.rect;
    let (x0, y0) = (x.max(0.0), y.max(0.0));
    let (x1, y1) = ((x + w).min(target.0 as f32), (y + h).min(target.1 as f32));
    if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
        return None;
    }
    let uv = [(x0 - x) / w, (y0 - y) / h, (x1 - x0) / w, (y1 - y0) / h];
    queue.write_buffer(&engine.place, 0, bytemuck::cast_slice(&uv));
    Some([x0, y0, x1 - x0, y1 - y0])
}

#[cfg(not(target_arch = "wasm32"))]
fn now_ms() -> f64 {
    use std::sync::OnceLock;
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
        * 1000.0
}

#[cfg(target_arch = "wasm32")]
fn now_ms() -> f64 {
    js_sys::Date::now()
}
