//! The scene on the GPU: the basemap's meshes and line segments and the places, uploaded when
//! they change (by `Arc` identity: the uploaded `Arc`s are held, so an address is never reused), plus the small per-frame buffers (place state, marks).

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use rune_gpu::BufferUsages as B;

use crate::basemap::{Basemap, Buildings, LineClass, Mesh, Relief};
use crate::camera::Camera;
use crate::layout::{FrameLayout, Hit};
use crate::model::MapModel;
use crate::places::PlaceMark;
use crate::scene::{MapLine, MapPoint};
use crate::shore::{SIZE, ShoreField};

pub struct MeshGpu {
    pub vertices: rune_gpu::Buffer,
    pub indices: rune_gpu::Buffer,
    pub count: u32,
}

pub struct BasemapGpu {
    pub land: MeshGpu,
    pub cover: MeshGpu,
    pub cover_ranges: [(u32, u32); 4],
    /// Every line class's segments, `[ax, ay, bx, by]`, class after class.
    pub segments: rune_gpu::Buffer,
    /// First segment and count per `LineClass`.
    pub lines: [(u32, u32); crate::basemap::LINE_CLASSES],
    pub segment_count: u32,
    /// The shore field (`crate::shore`) and its box: min x, min y, 1 / width, 1 / height.
    pub shore: rune_gpu::TextureView,
    pub shore_box: [f32; 4],
    /// The hillshade and its box, the same way.
    pub relief: rune_gpu::TextureView,
    pub relief_box: [f32; 4],
    pub buildings: Option<BuildingsGpu>,
}

/// Recorded buildings: roofs and walls in one indexed mesh (`map.wgsl`'s `building_vs`), and
/// the footprints' outlines as line segments for the view from straight above.
pub struct BuildingsGpu {
    pub vertices: rune_gpu::Buffer,
    pub indices: rune_gpu::Buffer,
    pub count: u32,
    pub outlines: rune_gpu::Buffer,
    pub outline_count: u32,
}

/// A building vertex: position (metres from the origin), height and a wall's outward normal.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct BuildingVertex {
    pub pos: [f32; 2],
    pub z: f32,
    pub normal: [f32; 2],
}

/// The buildings' mesh: each roof at its height, then a quad per wall from the ground up.
pub fn building_mesh(b: &Buildings) -> (Vec<BuildingVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(b.points.len() * 5);
    let mut indices = Vec::with_capacity(b.roofs.len() + b.points.len() * 6);
    let mut heights = Vec::with_capacity(b.points.len());
    for (ring, h) in b.iter() {
        heights.extend(std::iter::repeat_n(h, ring.len()));
    }
    vertices.extend(
        b.points
            .iter()
            .zip(&heights)
            .map(|(&pos, &z)| BuildingVertex {
                pos,
                z,
                normal: [0.0, 0.0],
            }),
    );
    indices.extend_from_slice(&b.roofs);
    for (ring, h) in b.iter() {
        // Rings are counter-clockwise, so the outward normal is the edge turned clockwise.
        let n = ring.len();
        for i in 0..n {
            let (a, c) = (ring[i], ring[(i + 1) % n]);
            let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
            let len = dx.hypot(dy);
            if len < 1e-3 {
                continue;
            }
            let normal = [dy / len, -dx / len];
            let base = vertices.len() as u32;
            for (pos, z) in [(a, 0.0), (c, 0.0), (a, h), (c, h)] {
                vertices.push(BuildingVertex { pos, z, normal });
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base + 1, base + 3, base + 2]);
        }
    }
    (vertices, indices)
}

/// Every ring's edges as line segments.
pub fn building_outlines(b: &Buildings) -> Vec<[f32; 4]> {
    let mut out = Vec::with_capacity(b.points.len());
    for (ring, _) in b.iter() {
        let n = ring.len();
        out.extend((0..n).map(|i| {
            let (a, c) = (ring[i], ring[(i + 1) % n]);
            [a[0], a[1], c[0], c[1]]
        }));
    }
    out
}

/// The category glyphs, rasterised once into a grid of cells.
pub struct GlyphsGpu {
    pub view: rune_gpu::TextureView,
    pub cols: u32,
    pub rows: u32,
}

/// Device pixels per glyph cell: sharp at the largest blip on a 2x display.
pub const GLYPH_CELL: u32 = 48;
/// The map draws glyphs heavier than the panel (the theme's `glyph.mapStroke` over the icons'
/// own 1.7).
pub const GLYPH_STROKE: f32 = 2.1 / 1.7;

/// The atlas's columns and rows for `n` glyphs.
pub fn glyph_grid(n: usize) -> (u32, u32) {
    let cols = (n as u32).clamp(1, 16);
    (cols, (n as u32).div_ceil(cols).max(1))
}

pub struct PointsGpu {
    /// `[x, y]` f32, sRGB colour bytes, `layer | priority << 8`; densest tier first.
    pub instances: rune_gpu::Buffer,
    /// One `u32` per instance: bits 0-1 the mark (0 none, 1 dot, 2 blip), bit 2 dimmed (a
    /// result marks it), bits 8-15 how far the mark has faded in.
    pub state: rune_gpu::Buffer,
    pub count: u32,
    /// The instance slot of each scene point.
    slot_of: Vec<u32>,
    state_cpu: Vec<u32>,
    /// What `state_cpu` was written from: the places' fade version and the results.
    state_for: Option<(u64, Arc<[crate::scene::Marker]>)>,
    /// The next state, built here so a frame allocates nothing.
    state_next: Vec<u32>,
}

/// The scene's routes as line segments, `[ax, ay, bx, by]` from the origin, route after route.
pub struct RoutesGpu {
    pub segments: rune_gpu::Buffer,
    /// First segment and count per route, in the scene's order.
    pub ranges: Vec<(u32, u32)>,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct PointInstance {
    pos: [f32; 2],
    color: [u8; 4],
    meta: u32,
}

/// `map.wgsl`'s mark instance: position, radius (CSS px), kind (0 disc, 1 ring), premultiplied colour.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct MarkInstance {
    pub pos: [f32; 2],
    pub radius: f32,
    pub kind: u32,
    pub color: [f32; 4],
}

#[derive(Default)]
pub struct SceneGpu {
    basemap: Option<(Arc<Basemap>, BasemapGpu)>,
    glyphs: Option<(Arc<[&'static rune::Icon]>, GlyphsGpu)>,
    glyph_generation: u64,
    /// Results' discs and singles as they move between frames.
    pub motion: super::motion::MarkMotion,
    /// Counts basemap uploads, so the engine rebinds the shore field.
    pub generation: u64,
    origin: (f64, f64),
    points: Option<(Arc<[MapPoint]>, PointsGpu)>,
    routes: Option<(Arc<[MapLine]>, RoutesGpu)>,
    marks: Option<rune_gpu::Buffer>,
    mark_capacity: usize,
    mark_count: u32,
}

/// A buffer holding `bytes` (padded to 4, at least 16 bytes: zero-sized buffers aren't allowed).
fn upload(
    device: &rune_gpu::Device,
    queue: &rune_gpu::Queue,
    label: &str,
    usage: B,
    bytes: &[u8],
) -> rune_gpu::Buffer {
    let size = (bytes.len().div_ceil(4) * 4).max(16) as u64;
    let buffer = device.create_buffer(&rune_gpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: usage | B::COPY_DST,
        mapped_at_creation: false,
    });
    if !bytes.is_empty() {
        let mut padded = bytes.to_vec();
        padded.resize(bytes.len().div_ceil(4) * 4, 0);
        queue.write_buffer(&buffer, 0, &padded);
    }
    buffer
}

fn mesh(device: &rune_gpu::Device, queue: &rune_gpu::Queue, m: &Mesh) -> MeshGpu {
    MeshGpu {
        vertices: upload(
            device,
            queue,
            "atlas-map mesh",
            B::VERTEX,
            bytemuck::cast_slice(&m.positions),
        ),
        indices: upload(
            device,
            queue,
            "atlas-map indices",
            B::INDEX,
            bytemuck::cast_slice(&m.indices),
        ),
        count: m.indices.len() as u32,
    }
}

fn basemap(device: &rune_gpu::Device, queue: &rune_gpu::Queue, map: &Basemap) -> BasemapGpu {
    let mut segments: Vec<[f32; 4]> = Vec::new();
    let mut lines = [(0, 0); crate::basemap::LINE_CLASSES];
    for class in LineClass::ALL {
        let first = segments.len() as u32;
        for run in map.polylines(class) {
            segments.extend(run.windows(2).map(|w| [w[0][0], w[0][1], w[1][0], w[1][1]]));
        }
        lines[class.index()] = (first, segments.len() as u32 - first);
    }
    let field = ShoreField::new(map);
    let shore = texture(
        device,
        queue,
        "atlas-map shore",
        rune_gpu::TextureFormat::Rgba8Unorm,
        [SIZE as u32, SIZE as u32],
        bytemuck::cast_slice(&field.texels),
    );
    let flat = Relief {
        width: 1,
        height: 1,
        cell: 1.0,
        shade: vec![128],
        ..Relief::default()
    };
    let relief = if map.relief.is_empty() {
        &flat
    } else {
        &map.relief
    };
    let relief_view = texture(
        device,
        queue,
        "atlas-map relief",
        rune_gpu::TextureFormat::R8Unorm,
        [relief.width, relief.height],
        &relief.shade,
    );
    let relief_box = if map.relief.is_empty() {
        [0.0; 4]
    } else {
        [
            relief.min[0],
            relief.min[1],
            1.0 / (relief.width as f32 * relief.cell),
            1.0 / (relief.height as f32 * relief.cell),
        ]
    };
    let buildings = (!map.buildings.is_empty()).then(|| {
        let (vertices, indices) = building_mesh(&map.buildings);
        let outlines = building_outlines(&map.buildings);
        BuildingsGpu {
            vertices: upload(
                device,
                queue,
                "atlas-map buildings",
                B::VERTEX,
                bytemuck::cast_slice(&vertices),
            ),
            indices: upload(
                device,
                queue,
                "atlas-map building indices",
                B::INDEX,
                bytemuck::cast_slice(&indices),
            ),
            count: indices.len() as u32,
            outlines: upload(
                device,
                queue,
                "atlas-map outlines",
                B::VERTEX,
                bytemuck::cast_slice(&outlines),
            ),
            outline_count: outlines.len() as u32,
        }
    });
    BasemapGpu {
        relief: relief_view,
        relief_box,
        buildings,
        shore,
        shore_box: [
            field.min[0],
            field.min[1],
            1.0 / field.extent[0],
            1.0 / field.extent[1],
        ],
        land: mesh(device, queue, &map.land),
        cover: mesh(device, queue, &map.cover),
        cover_ranges: map.cover_ranges,
        segments: upload(
            device,
            queue,
            "atlas-map segments",
            B::VERTEX,
            bytemuck::cast_slice(&segments),
        ),
        lines,
        segment_count: segments.len() as u32,
    }
}

/// A sampled texture of `format` holding `texels` (rows from the bottom of the box up).
fn texture(
    device: &rune_gpu::Device,
    queue: &rune_gpu::Queue,
    label: &str,
    format: rune_gpu::TextureFormat,
    [width, height]: [u32; 2],
    texels: &[u8],
) -> rune_gpu::TextureView {
    let size = rune_gpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&rune_gpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: rune_gpu::TextureDimension::D2,
        format,
        usage: rune_gpu::TextureUsages::TEXTURE_BINDING | rune_gpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let bytes = format.block_copy_size(None).unwrap_or(1);
    queue.write_texture(
        rune_gpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: rune_gpu::Origin3d::ZERO,
            aspect: rune_gpu::TextureAspect::All,
        },
        texels,
        rune_gpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * bytes),
            rows_per_image: Some(height),
        },
        size,
    );
    texture.create_view(&Default::default())
}

/// The glyphs' coverage in one texture, `GLYPH_CELL` square cells in rows.
fn glyphs(
    device: &rune_gpu::Device,
    queue: &rune_gpu::Queue,
    icons: &[&'static rune::Icon],
) -> GlyphsGpu {
    let (cols, rows) = glyph_grid(icons.len());
    let (w, h) = (cols * GLYPH_CELL, rows * GLYPH_CELL);
    let mut texels = vec![0u8; (w * h) as usize];
    for (i, icon) in icons.iter().enumerate() {
        let cov = rune::text::icon_coverage_scaled(icon, GLYPH_CELL, GLYPH_STROKE);
        if cov.len() != (GLYPH_CELL * GLYPH_CELL) as usize {
            continue;
        }
        let (cx, cy) = (
            (i as u32 % cols) * GLYPH_CELL,
            (i as u32 / cols) * GLYPH_CELL,
        );
        for row in 0..GLYPH_CELL {
            let from = (row * GLYPH_CELL) as usize;
            let to = ((cy + row) * w + cx) as usize;
            texels[to..to + GLYPH_CELL as usize]
                .copy_from_slice(&cov[from..from + GLYPH_CELL as usize]);
        }
    }
    GlyphsGpu {
        view: texture(
            device,
            queue,
            "atlas-map glyphs",
            rune_gpu::TextureFormat::R8Unorm,
            [w, h],
            &texels,
        ),
        cols,
        rows,
    }
}

/// Every route's segments, in metres from `origin`; a route of one point draws nothing.
pub fn route_segments(routes: &[MapLine], origin: (f64, f64)) -> (Vec<[f32; 4]>, Vec<(u32, u32)>) {
    let local = |p: [f64; 2]| [(p[0] - origin.0) as f32, (p[1] - origin.1) as f32];
    let mut segments = Vec::new();
    let mut ranges = Vec::with_capacity(routes.len());
    for line in routes {
        let first = segments.len() as u32;
        segments.extend(line.points.windows(2).map(|w| {
            let (a, b) = (local(w[0]), local(w[1]));
            [a[0], a[1], b[0], b[1]]
        }));
        ranges.push((first, segments.len() as u32 - first));
    }
    (segments, ranges)
}

fn routes(
    device: &rune_gpu::Device,
    queue: &rune_gpu::Queue,
    lines: &[MapLine],
    origin: (f64, f64),
) -> RoutesGpu {
    let (segments, ranges) = route_segments(lines, origin);
    RoutesGpu {
        segments: upload(
            device,
            queue,
            "atlas-map routes",
            B::VERTEX,
            bytemuck::cast_slice(&segments),
        ),
        ranges,
    }
}

fn points(
    device: &rune_gpu::Device,
    queue: &rune_gpu::Queue,
    model: &MapModel,
    origin: (f64, f64),
) -> PointsGpu {
    let pts = &model.scene.points;
    // Dense tiers first, highlights on top: one draw paints them in order.
    let mut order: Vec<u32> = (0..pts.len() as u32).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(pts[i as usize].priority));
    let mut slot_of = vec![0; pts.len()];
    let instances: Vec<PointInstance> = order
        .iter()
        .enumerate()
        .map(|(slot, &i)| {
            slot_of[i as usize] = slot as u32;
            let p = &pts[i as usize];
            let pos = [(p.x - origin.0) as f32, (p.y - origin.1) as f32];
            PointInstance {
                pos,
                color: p.color.bytes(),
                meta: u32::from(p.layer)
                    | u32::from(p.priority.min(3)) << 8
                    | u32::from(if usize::from(p.glyph) < model.scene.glyphs.len() {
                        p.glyph
                    } else {
                        crate::scene::NO_GLYPH
                    }) << 16,
            }
        })
        .collect();
    let state_cpu = vec![0u32; pts.len()];
    PointsGpu {
        instances: upload(
            device,
            queue,
            "atlas-map points",
            B::VERTEX,
            bytemuck::cast_slice(&instances),
        ),
        state: upload(
            device,
            queue,
            "atlas-map point state",
            B::VERTEX,
            bytemuck::cast_slice(&state_cpu),
        ),
        count: pts.len() as u32,
        slot_of,
        state_cpu,
        state_for: None,
        state_next: Vec::new(),
    }
}

impl SceneGpu {
    pub fn basemap(&self) -> Option<&BasemapGpu> {
        self.basemap.as_ref().map(|(_, b)| b)
    }

    pub fn glyph_view(&self) -> Option<&rune_gpu::TextureView> {
        self.glyphs.as_ref().map(|(_, g)| &g.view)
    }

    /// The glyph atlas's columns and rows (zero before there are glyphs).
    pub fn glyph_grid(&self) -> (u32, u32) {
        self.glyphs
            .as_ref()
            .map_or((0, 0), |(_, g)| (g.cols, g.rows))
    }

    /// Counts glyph uploads, so the engine rebinds the atlas.
    pub fn glyph_generation(&self) -> u64 {
        self.glyph_generation
    }

    pub fn point_buffers(&self) -> Option<&PointsGpu> {
        self.points.as_ref().map(|(_, p)| p).filter(|p| p.count > 0)
    }

    /// The routes' segments, when the scene has a route with at least one segment.
    pub fn route_buffers(&self) -> Option<&RoutesGpu> {
        self.routes
            .as_ref()
            .map(|(_, r)| r)
            .filter(|r| r.ranges.iter().any(|&(_, n)| n > 0))
    }

    pub fn mark_buffer(&self) -> Option<&rune_gpu::Buffer> {
        self.marks.as_ref()
    }

    pub fn segments(&self) -> u32 {
        self.basemap().map_or(0, |b| b.segment_count)
    }

    pub fn points(&self) -> u32 {
        self.point_buffers().map_or(0, |p| p.count)
    }

    pub fn marks(&self) -> u32 {
        self.mark_count
    }

    /// Uploads the basemap and the places when the scene holds new ones.
    pub fn sync(&mut self, device: &rune_gpu::Device, queue: &rune_gpu::Queue, model: &MapModel) {
        let scene = &model.scene;
        let same = |held: &Option<(Arc<Basemap>, BasemapGpu)>| match (held, &scene.basemap) {
            (Some((a, _)), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same(&self.basemap) {
            self.basemap = scene
                .basemap
                .as_ref()
                .map(|m| (Arc::clone(m), basemap(device, queue, m)));
            self.generation += 1;
            self.origin = scene.basemap.as_ref().map_or((0.0, 0.0), |m| m.origin);
            self.points = None;
            self.routes = None;
        }
        if !self
            .glyphs
            .as_ref()
            .is_some_and(|(held, _)| Arc::ptr_eq(held, &scene.glyphs))
        {
            self.glyphs = (!scene.glyphs.is_empty()).then(|| {
                (
                    Arc::clone(&scene.glyphs),
                    glyphs(device, queue, &scene.glyphs),
                )
            });
            self.glyph_generation += 1;
            // Glyph indices are baked into the point instances.
            self.points = None;
        }
        if !self
            .points
            .as_ref()
            .is_some_and(|(held, _)| Arc::ptr_eq(held, &scene.points))
        {
            self.points = Some((
                Arc::clone(&scene.points),
                points(device, queue, model, self.origin),
            ));
        }
        if !self
            .routes
            .as_ref()
            .is_some_and(|(held, _)| Arc::ptr_eq(held, &scene.routes))
        {
            self.routes = Some((
                Arc::clone(&scene.routes),
                routes(device, queue, &scene.routes, self.origin),
            ));
        }
    }

    /// Writes this frame's place state (mark, fade, dimmed by a result) and marks.
    pub fn write_frame(
        &mut self,
        device: &rune_gpu::Device,
        queue: &rune_gpu::Queue,
        model: &MapModel,
        camera: &Camera,
        layout: &FrameLayout,
        now: f64,
    ) {
        self.write_state(queue, model);
        let marks = self.marks_for(model, camera, layout, now);
        self.mark_count = marks.len() as u32;
        if marks.is_empty() {
            return;
        }
        if self.marks.is_none() || self.mark_capacity < marks.len() {
            self.mark_capacity = marks.len().next_power_of_two().max(16);
            let size = (self.mark_capacity * std::mem::size_of::<MarkInstance>()) as u64;
            self.marks = Some(device.create_buffer(&rune_gpu::BufferDescriptor {
                label: Some("atlas-map marks"),
                size,
                usage: B::VERTEX | B::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(buffer) = &self.marks {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(&marks));
        }
    }

    /// Writes each place's state when it may have changed: a pan that leaves every mark as it
    /// was writes nothing.
    fn write_state(&mut self, queue: &rune_gpu::Queue, model: &MapModel) {
        let Some((_, gpu)) = self.points.as_mut() else {
            return;
        };
        let markers = &model.scene.markers;
        let index = model.index();
        model.with_place_states(|version, shown, alpha| {
            if gpu.state_for.as_ref().is_some_and(|(v, held)| {
                *v == version && (Arc::ptr_eq(held, markers) || **held == **markers)
            }) {
                return;
            }
            let mut state = std::mem::take(&mut gpu.state_next);
            state.clear();
            state.resize(gpu.state_cpu.len(), 0);
            for (i, &slot) in gpu.slot_of.iter().enumerate() {
                let mark = shown.get(i).copied().unwrap_or_default();
                let alpha = alpha.get(i).copied().unwrap_or(0.0);
                let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
                if mark != PlaceMark::None && alpha > 0 {
                    state[slot as usize] = mark as u32 | alpha << 8;
                }
            }
            for m in markers.iter() {
                if let Some(slot) = index.of_id(m.id).and_then(|i| gpu.slot_of.get(i)) {
                    state[*slot as usize] |= 4;
                }
            }
            if state != gpu.state_cpu && !state.is_empty() {
                queue.write_buffer(&gpu.state, 0, bytemuck::cast_slice(&state));
                std::mem::swap(&mut gpu.state_cpu, &mut state);
            }
            gpu.state_next = state;
            gpu.state_for = Some((version, Arc::clone(markers)));
        });
    }

    fn marks_for(
        &mut self,
        model: &MapModel,
        camera: &Camera,
        layout: &FrameLayout,
        now: f64,
    ) -> Vec<MarkInstance> {
        let scene = &model.scene;
        let pal = &scene.palette;
        let origin = self.origin;
        let local = |at: [f64; 2]| [(at[0] - origin.0) as f32, (at[1] - origin.1) as f32];
        let mut out = Vec::new();
        let index = model.index();
        let point_at = |id: u32| index.of_id(id).map(|i| &scene.points[i]);
        let radius = |id: u32, p: &MapPoint| {
            let blip = index
                .of_id(id)
                .is_some_and(|i| layout.mark(i) == PlaceMark::Blip);
            let pr = camera.projector();
            let zoom = crate::places::place_zoom(camera, &pr, p.x, p.y);
            crate::style::point_radius(p.priority, zoom, blip)
        };
        if let Some(Hit::Point(id)) = model.hovered
            && Some(id) != scene.selected
            && let Some(p) = point_at(id)
        {
            out.push(MarkInstance {
                pos: local([p.x, p.y]),
                radius: radius(id, p) as f32 + 4.0,
                kind: 1,
                color: p.color.premultiplied(),
            });
        }
        let frame = self.motion.step(&scene.markers, layout, now);
        let color = |i: usize, alpha: f64| {
            let c = scene
                .markers
                .get(i)
                .and_then(|m| m.color)
                .unwrap_or(pal.signal);
            c.with_alpha(c.a * alpha as f32).premultiplied()
        };
        for g in &frame.ghosts {
            out.push(MarkInstance {
                pos: local(g.at),
                radius: g.radius as f32,
                kind: 0,
                color: color(g.marker, g.alpha),
            });
        }
        for s in &frame.singles {
            out.push(MarkInstance {
                pos: local(s.at),
                radius: 6.5,
                kind: 0,
                color: color(s.marker, 1.0),
            });
        }
        for d in &frame.discs {
            out.push(MarkInstance {
                pos: local(d.at),
                radius: d.radius as f32,
                kind: 0,
                color: color(d.marker, 1.0),
            });
        }
        let selected = scene.selected.and_then(|id| point_at(id).map(|p| (id, p)));
        if selected.is_none() {
            self.motion.deselect();
        }
        if let Some((id, p)) = selected
            && let Some((settle, pulse)) = self.motion.selection(Some(id), now)
        {
            let base = radius(id, p).max(6.0) + 5.0;
            if let Some((grow, alpha)) = pulse {
                let c = pal.signal;
                out.push(MarkInstance {
                    pos: local([p.x, p.y]),
                    radius: (base + 18.0 * grow) as f32,
                    kind: 1,
                    color: c.with_alpha(c.a * 0.7 * alpha as f32).premultiplied(),
                });
            }
            out.push(MarkInstance {
                pos: local([p.x, p.y]),
                radius: (base * settle) as f32,
                kind: 1,
                color: pal.selection.premultiplied(),
            });
        }
        out
    }

    /// Whether marks are still moving (a disc splitting, a selection pulsing).
    pub fn marks_moving(&self, now: f64) -> bool {
        self.motion.animating(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instances_match_the_shader_strides() {
        assert_eq!(std::mem::size_of::<PointInstance>(), 16);
        assert_eq!(std::mem::size_of::<MarkInstance>(), 32);
    }

    #[test]
    fn routes_become_segments_from_the_origin_route_after_route() {
        let lines = [
            MapLine::route(vec![[10.0, 20.0], [30.0, 20.0], [30.0, 50.0]]),
            MapLine::route(vec![[0.0, 0.0]]),
            MapLine::route(vec![[5.0, 5.0], [6.0, 7.0]]),
        ];
        let (segments, ranges) = route_segments(&lines, (10.0, 0.0));
        assert_eq!(ranges, vec![(0, 2), (2, 0), (2, 1)]);
        assert_eq!(segments[0], [0.0, 20.0, 20.0, 20.0]);
        assert_eq!(segments[1], [20.0, 20.0, 20.0, 50.0]);
        assert_eq!(segments[2], [-5.0, 5.0, -4.0, 7.0]);
    }
}
