//! The world's GPU resources on one device: the atmosphere's lookup tables, the sun's shadow
//! cascades, the scene pipelines, the frame's uniforms, the offscreen HDR target with its
//! ambient-occlusion and bloom chains, tile buffers, and the paint pipelines that put the frame
//! into the effect slot.
//!
//! A frame: atmosphere tables → shadow cascades → the scene (multisampled HDR, reversed-Z) →
//! ambient occlusion (half resolution) → bloom → paint (tone mapping) in Rune's own pass.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use rune::compose::DeviceKey;
use rune_gpu as g;

use crate::format::TileKey;
use crate::math::{Aabb, Mat4};
use crate::mesh::{self, BuildingVertex, RoadVertex, TerrainVertex};
use crate::palette::PALETTE_SLOTS;
use crate::shadow::Cascades;
use crate::trees::{self, Forest, Shapes, TreeInstance, TreeVertex};

/// The offscreen frame's colour format: HDR, tone mapped when painted. Alpha carries the share
/// of each pixel's light that ambient occlusion may darken.
pub const COLOR_FORMAT: g::TextureFormat = g::TextureFormat::Rgba16Float;
pub const DEPTH_FORMAT: g::TextureFormat = g::TextureFormat::Depth32Float;
const LUT_FORMAT: g::TextureFormat = g::TextureFormat::Rgba16Float;
const AO_FORMAT: g::TextureFormat = g::TextureFormat::Rg16Float;
/// The view depth for ambient occlusion, split in two halves that sum to it (`frag` in
/// `lighting.wgsl`): resolvable where a depth buffer is not, so the multisampled depth need not
/// be stored.
const VIEW_DEPTH_FORMAT: g::TextureFormat = g::TextureFormat::Rg16Float;
/// Texels on a side of each shadow cascade, by default.
pub const SHADOW_SIZE: u32 = 2048;
pub const CASCADES: usize = 3;
/// Bloom's downsample chain: half resolution and four more halvings.
const BLOOM_LEVELS: usize = 5;

const LUT_SIZES: [[u32; 2]; 4] = [[256, 64], [32, 32], [192, 108], [6, 1]];

const GLOBALS: &str = include_str!("shaders/globals.wgsl");
const ATMOSPHERE: &str = include_str!("shaders/atmosphere.wgsl");
const LIGHTING: &str = include_str!("shaders/lighting.wgsl");
const TREE_SHAPE: &str = include_str!("shaders/tree_shape.wgsl");

/// The frame's uniforms (`Globals` in `globals.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Globals {
    pub view_proj: [[f32; 4]; 4],
    pub inv_view_proj: [[f32; 4]; 4],
    pub eye: [f32; 4],
    pub light_dir: [f32; 4],
    pub sun_dir: [f32; 4],
    pub light: [f32; 4],
    pub zenith: [f32; 4],
    pub horizon: [f32; 4],
    pub ambient: [f32; 4],
    pub cascades: [[[f32; 4]; 4]; CASCADES],
    pub splits: [f32; 4],
    pub texel: [f32; 4],
    pub forward: [f32; 4],
    pub screen: [f32; 4],
    pub palette: [[f32; 4]; PALETTE_SLOTS],
}

/// Where the paint pass puts the frame (`Place` in `paint.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Place {
    pub rect: [f32; 4],
    pub viewport: [f32; 4],
    /// Bloom strength, ambient occlusion strength.
    pub grade: [f32; 4],
}

/// The paint pass's placements live at this stride in one buffer, one per paint in a frame.
pub const PLACE_STRIDE: u64 = 256;
pub const PLACES: u64 = 8;

/// Passes a frame may time.
const SPANS: u32 = 32;

/// GPU timestamps round each pass of a frame (native profiling; off unless asked for and the
/// device has `TIMESTAMP_QUERY`).
pub struct Profiler {
    set: g::QuerySet,
    resolve: g::Buffer,
    read: g::Buffer,
    labels: std::cell::RefCell<Vec<&'static str>>,
    /// Nanoseconds per tick (read natively only).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    period: f32,
}

impl Profiler {
    fn new(device: &g::Device, queue: &g::Queue) -> Option<Profiler> {
        if !device.features().contains(g::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let bytes = u64::from(SPANS) * 16;
        let make = |usage| {
            device.create_buffer(&g::BufferDescriptor {
                label: Some("world profile"),
                size: bytes,
                usage,
                mapped_at_creation: false,
            })
        };
        Some(Profiler {
            set: device.create_query_set(&g::QuerySetDescriptor {
                label: Some("world profile"),
                ty: g::QueryType::Timestamp,
                count: SPANS * 2,
            }),
            resolve: make(g::BufferUsages::QUERY_RESOLVE | g::BufferUsages::COPY_SRC),
            read: make(g::BufferUsages::MAP_READ | g::BufferUsages::COPY_DST),
            labels: Default::default(),
            period: queue.get_timestamp_period(),
        })
    }

    /// Timestamps for the next pass, named `label`.
    fn span(&self, label: &'static str) -> Option<g::RenderPassTimestampWrites<'_>> {
        let mut labels = self.labels.borrow_mut();
        let i = labels.len() as u32;
        if i >= SPANS {
            return None;
        }
        labels.push(label);
        Some(g::RenderPassTimestampWrites {
            query_set: &self.set,
            beginning_of_pass_write_index: Some(i * 2),
            end_of_pass_write_index: Some(i * 2 + 1),
        })
    }
}

/// A tile drawn this frame.
#[derive(Clone, Copy, Debug)]
pub struct Drawn {
    pub key: TileKey,
    /// From the eye to the tile's box, metres.
    pub distance: f64,
    /// The shadow cascades it casts into, a bit each.
    pub cascades: u8,
    /// Its trees draw whole (and cast shadows); beyond, crowns only.
    pub near: bool,
}

/// The frame's tiles, nearest first (so near surfaces hide what is behind them before it is
/// shaded), kept from frame to frame so drawing allocates nothing.
#[derive(Default)]
pub struct DrawLists {
    /// Tiles whose terrain (and trees) draw.
    pub ground: Vec<Drawn>,
    /// Tiles whose roads and buildings draw.
    pub features: Vec<Drawn>,
}

impl DrawLists {
    /// Fills the lists from a selection: `bounds` gives a tile's box, `casts` the cascades a box
    /// casts into.
    pub fn fill(
        &mut self,
        draw: &[TileKey],
        features: &[TileKey],
        eye: [f64; 3],
        bounds: &dyn Fn(TileKey) -> Option<Aabb>,
        casts: &dyn Fn(&Aabb) -> u8,
    ) {
        let drawn = |&key: &TileKey| {
            let b = bounds(key);
            let distance = b.map_or(0.0, |b| b.distance(eye));
            Drawn {
                key,
                distance,
                cascades: b.as_ref().map_or(u8::MAX, casts),
                near: key.level >= 3 && b.is_some() && distance < trees::NEAR,
            }
        };
        for (list, keys) in [(&mut self.ground, draw), (&mut self.features, features)] {
            list.clear();
            list.extend(keys.iter().map(drawn));
            list.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        }
    }
}

/// What a shadow cascade's map was drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ShadowMap {
    /// The matrix and the casters (a hash).
    signature: u64,
    matrix: Mat4,
    texel: f32,
}

/// What each shadow cascade's map holds. A map whose matrix and casters have not changed is not
/// drawn again, and while the view moves the two far cascades take turns, each drawn every
/// other frame. A map drawn a frame ago is still a right shadow map (the world holds still),
/// only of a box placed for the last frame's view: lookups use the matrix it was drawn with.
#[derive(Default)]
pub struct ShadowCache {
    maps: [Option<ShadowMap>; CASCADES],
    frame: u64,
}

/// One tile's buffers.
pub struct TileBuffers {
    pub terrain: g::Buffer,
    pub roads: Option<(g::Buffer, g::Buffer, u32)>,
    pub buildings: Option<(g::Buffer, g::Buffer, u32)>,
    /// Trees standing on the tile's terrain.
    pub trees: Option<TreeBuffers>,
    /// Bytes on the GPU.
    pub bytes: u64,
}

/// A tile's tree instances, sorted by kind.
pub struct TreeBuffers {
    pub instances: g::Buffer,
    /// Where each kind's instances end.
    pub ends: [u32; trees::KINDS],
}

/// The offscreen frame at one size, and the passes that read it.
pub struct Target {
    pub size: [u32; 2],
    pub color: g::TextureView,
    /// The single-sample colour the post passes read (the multisampled colour resolves into it).
    pub resolve: Option<g::TextureView>,
    pub depth: g::TextureView,
    /// The view depth ambient occlusion reads, and where it resolves (multisampled).
    pub view_depth: g::TextureView,
    pub view_depth_resolve: Option<g::TextureView>,
    /// Ambient occlusion, raw and blurred (half resolution).
    ao: [g::TextureView; 2],
    ao_groups: [g::BindGroup; 2],
    /// The bloom chain, half resolution down, with the bind groups reading each level.
    bloom: Vec<g::TextureView>,
    bloom_read: Vec<g::BindGroup>,
    /// The bind group reading the frame for bloom's first downsample.
    frame_read: g::BindGroup,
    pub paint_group: g::BindGroup,
}

/// The atmosphere's lookup tables: transmittance, multiple scattering, the sky from the eye, and
/// the light at the ground.
struct Luts {
    views: [g::TextureView; 4],
    groups: [g::BindGroup; 4],
    pipelines: [g::RenderPipeline; 4],
    /// The hour and aerosol the first two (which depend only on the air) were made for.
    made_for: Option<[f32; 2]>,
    /// The hour, aerosol and eye height the other two were made for.
    seen_for: Option<[f32; 3]>,
}

struct Shadows {
    /// One view per cascade, to render into.
    layers: Vec<g::TextureView>,
    buffers: Vec<g::Buffer>,
    groups: Vec<g::BindGroup>,
    road: g::RenderPipeline,
    building: g::RenderPipeline,
    tree: g::RenderPipeline,
}

/// What a [`Gpu`] is made with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    /// Multisampling of the frame: 1 or 4.
    pub samples: u32,
    /// Texels on a side of each shadow cascade.
    pub shadow_size: u32,
    /// Time each pass (see [`Profiler`]).
    pub profile: bool,
}

pub struct Gpu {
    pub key: DeviceKey,
    pub samples: u32,
    pub shadow_size: u32,
    pub globals: g::Buffer,
    pub globals_group: g::BindGroup,
    luts: Luts,
    shadows: Shadows,
    pub sky: g::RenderPipeline,
    pub ocean: g::RenderPipeline,
    pub terrain: g::RenderPipeline,
    pub road: g::RenderPipeline,
    pub building: g::RenderPipeline,
    pub tree: g::RenderPipeline,
    tree_vertices: g::Buffer,
    tree_indices: g::Buffer,
    tree_shapes: Shapes,
    pub terrain_index: g::Buffer,
    pub terrain_index_count: u32,
    pub place: g::Buffer,
    ao: g::RenderPipeline,
    ao_blur: g::RenderPipeline,
    ao_layouts: [g::BindGroupLayout; 2],
    bloom_down_first: g::RenderPipeline,
    bloom_down: g::RenderPipeline,
    bloom_up: g::RenderPipeline,
    bloom_layout: g::BindGroupLayout,
    paint_layout: g::BindGroupLayout,
    paint_module: g::ShaderModule,
    sampler: g::Sampler,
    paint: HashMap<g::TextureFormat, g::RenderPipeline>,
    pub target: Option<Target>,
    profiler: Option<Profiler>,
    /// The frame's tiles, nearest first.
    pub lists: DrawLists,
    /// Dynamic resolution.
    pub scaler: Scaler,
    shadow_cache: ShadowCache,
}

fn buffer(device: &g::Device, queue: &g::Queue, usage: g::BufferUsages, data: &[u8]) -> g::Buffer {
    let size = (data.len() as u64).max(4).next_multiple_of(4);
    let buf = device.create_buffer(&g::BufferDescriptor {
        label: None,
        size,
        usage: usage | g::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    if !data.is_empty() {
        if data.len().is_multiple_of(4) {
            queue.write_buffer(&buf, 0, data);
        } else {
            let mut padded = data.to_vec();
            padded.resize(size as usize, 0);
            queue.write_buffer(&buf, 0, &padded);
        }
    }
    buf
}

/// What a bind group layout entry holds.
#[derive(Clone, Copy)]
enum Slot {
    Uniform,
    UniformDynamic(u64),
    Texture,
    Unfilterable,
    DepthArray,
    Sampler,
    Comparison,
}

fn layout(device: &g::Device, label: &str, slots: &[(u32, Slot)]) -> g::BindGroupLayout {
    let entries: Vec<g::BindGroupLayoutEntry> = slots
        .iter()
        .map(|&(binding, slot)| g::BindGroupLayoutEntry {
            binding,
            visibility: g::ShaderStages::VERTEX | g::ShaderStages::FRAGMENT,
            ty: match slot {
                Slot::Uniform => g::BindingType::Buffer {
                    ty: g::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                Slot::UniformDynamic(size) => g::BindingType::Buffer {
                    ty: g::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: g::BufferSize::new(size),
                },
                Slot::Texture => g::BindingType::Texture {
                    sample_type: g::TextureSampleType::Float { filterable: true },
                    view_dimension: g::TextureViewDimension::D2,
                    multisampled: false,
                },
                Slot::Unfilterable => g::BindingType::Texture {
                    sample_type: g::TextureSampleType::Float { filterable: false },
                    view_dimension: g::TextureViewDimension::D2,
                    multisampled: false,
                },
                Slot::DepthArray => g::BindingType::Texture {
                    sample_type: g::TextureSampleType::Depth,
                    view_dimension: g::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                Slot::Sampler => g::BindingType::Sampler(g::SamplerBindingType::Filtering),
                Slot::Comparison => g::BindingType::Sampler(g::SamplerBindingType::Comparison),
            },
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
    })
}

fn group(
    device: &g::Device,
    label: &str,
    layout: &g::BindGroupLayout,
    entries: &[(u32, g::BindingResource<'_>)],
) -> g::BindGroup {
    let entries: Vec<g::BindGroupEntry> = entries
        .iter()
        .map(|(binding, resource)| g::BindGroupEntry {
            binding: *binding,
            resource: resource.clone(),
        })
        .collect();
    device.create_bind_group(&g::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &entries,
    })
}

/// A 2D texture (or array of `layers`) and its default view.
fn texture(
    device: &g::Device,
    label: &str,
    size: [u32; 2],
    layers: u32,
    format: g::TextureFormat,
    samples: u32,
    usage: g::TextureUsages,
) -> (g::Texture, g::TextureView) {
    let texture = device.create_texture(&g::TextureDescriptor {
        label: Some(label),
        size: g::Extent3d {
            width: size[0].max(1),
            height: size[1].max(1),
            depth_or_array_layers: layers,
        },
        mip_level_count: 1,
        sample_count: samples,
        dimension: g::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    let view = texture.create_view(&g::TextureViewDescriptor {
        dimension: Some(if layers > 1 {
            g::TextureViewDimension::D2Array
        } else {
            g::TextureViewDimension::D2
        }),
        ..Default::default()
    });
    (texture, view)
}

/// A pipeline builder over one layout.
struct Pipes<'a> {
    device: &'a g::Device,
    layout: g::PipelineLayout,
}

struct Pipe<'a> {
    label: &'a str,
    module: &'a g::ShaderModule,
    entry: (&'a str, Option<&'a str>),
    buffers: &'a [Option<g::VertexBufferLayout<'a>>],
    depth: Option<g::DepthStencilState>,
    topology: g::PrimitiveTopology,
    samples: u32,
    targets: &'a [Option<g::ColorTargetState>],
}

impl Pipes<'_> {
    fn new<'a>(device: &'a g::Device, label: &str, groups: &[&g::BindGroupLayout]) -> Pipes<'a> {
        let groups: Vec<Option<&g::BindGroupLayout>> = groups.iter().map(|l| Some(*l)).collect();
        Pipes {
            device,
            layout: device.create_pipeline_layout(&g::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &groups,
                immediate_size: 0,
            }),
        }
    }

    fn make(&self, p: Pipe<'_>) -> g::RenderPipeline {
        self.device
            .create_render_pipeline(&g::RenderPipelineDescriptor {
                label: Some(p.label),
                layout: Some(&self.layout),
                vertex: g::VertexState {
                    module: p.module,
                    entry_point: Some(p.entry.0),
                    compilation_options: Default::default(),
                    buffers: p.buffers,
                },
                primitive: g::PrimitiveState {
                    topology: p.topology,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: p.depth,
                multisample: g::MultisampleState {
                    count: p.samples,
                    ..Default::default()
                },
                fragment: p.entry.1.map(|entry| g::FragmentState {
                    module: p.module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: p.targets,
                }),
                multiview_mask: None,
                cache: None,
            })
    }

    /// A full-screen pass writing `format`.
    fn post(
        &self,
        label: &str,
        module: &g::ShaderModule,
        entry: &str,
        target: g::ColorTargetState,
    ) -> g::RenderPipeline {
        self.make(Pipe {
            label,
            module,
            entry: (
                if label.starts_with("world lut") {
                    "vs_lut"
                } else {
                    "vs_post"
                },
                Some(entry),
            ),
            buffers: &[],
            depth: None,
            topology: g::PrimitiveTopology::TriangleList,
            samples: 1,
            targets: &[Some(target)],
        })
    }
}

/// Reversed-Z: nearer is greater.
fn depth(write: bool, compare: g::CompareFunction) -> g::DepthStencilState {
    g::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(write),
        depth_compare: Some(compare),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

fn module(device: &g::Device, label: &str, parts: &[&str]) -> g::ShaderModule {
    device.create_shader_module(g::ShaderModuleDescriptor {
        label: Some(label),
        source: g::ShaderSource::Wgsl(parts.concat().into()),
    })
}

fn sampler(device: &g::Device, compare: Option<g::CompareFunction>) -> g::Sampler {
    device.create_sampler(&g::SamplerDescriptor {
        mag_filter: g::FilterMode::Linear,
        min_filter: g::FilterMode::Linear,
        address_mode_u: g::AddressMode::ClampToEdge,
        address_mode_v: g::AddressMode::ClampToEdge,
        compare,
        ..Default::default()
    })
}

impl Gpu {
    pub fn new(device: &g::Device, queue: &g::Queue, key: DeviceKey, setup: Setup) -> Gpu {
        let Setup {
            samples,
            shadow_size,
            profile,
        } = setup;
        rune::gpu::register_wgsl_compiler();
        use g::TextureUsages as U;
        let globals = buffer(
            device,
            queue,
            g::BufferUsages::UNIFORM,
            bytemuck::bytes_of(&Globals::zeroed()),
        );
        let linear = sampler(device, None);
        let comparison = sampler(device, Some(g::CompareFunction::LessEqual));

        // The atmosphere's tables.
        let lut_textures: Vec<(g::Texture, g::TextureView)> = LUT_SIZES
            .iter()
            .map(|&size| {
                texture(
                    device,
                    "world lut",
                    size,
                    1,
                    LUT_FORMAT,
                    1,
                    U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
                )
            })
            .collect();
        let lut_view = |i: usize| lut_textures[i].1.clone();
        let lut_module = module(
            device,
            "world lut",
            &[GLOBALS, ATMOSPHERE, include_str!("shaders/lut.wgsl")],
        );
        let lut_slots: [&[(u32, Slot)]; 4] = [
            &[(0, Slot::Uniform)],
            &[(0, Slot::Uniform), (1, Slot::Texture), (6, Slot::Sampler)],
            &[
                (0, Slot::Uniform),
                (1, Slot::Texture),
                (2, Slot::Texture),
                (6, Slot::Sampler),
            ],
            &[
                (0, Slot::Uniform),
                (1, Slot::Texture),
                (3, Slot::Texture),
                (6, Slot::Sampler),
            ],
        ];
        let lut_entries = [
            "fs_transmittance",
            "fs_multiscatter",
            "fs_sky_view",
            "fs_light",
        ];
        let lut_reads: [&[u32]; 4] = [&[], &[1], &[1, 2], &[1, 3]];
        let mut lut_groups = Vec::new();
        let mut lut_pipelines = Vec::new();
        for i in 0..4 {
            let bgl = layout(device, "world lut", lut_slots[i]);
            let mut entries = vec![(0, globals.as_entire_binding())];
            for &b in lut_reads[i] {
                // Binding 1 transmittance, 2 multiple scattering, 3 the sky view.
                entries.push((
                    b,
                    g::BindingResource::TextureView(&lut_textures[b as usize - 1].1),
                ));
            }
            if !lut_reads[i].is_empty() {
                entries.push((6, g::BindingResource::Sampler(&linear)));
            }
            lut_groups.push(group(device, "world lut", &bgl, &entries));
            let pipes = Pipes::new(device, "world lut", &[&bgl]);
            lut_pipelines.push(pipes.post(
                "world lut",
                &lut_module,
                lut_entries[i],
                LUT_FORMAT.into(),
            ));
        }
        let luts = Luts {
            views: std::array::from_fn(lut_view),
            groups: lut_groups
                .try_into()
                .unwrap_or_else(|_| unreachable!("four")),
            pipelines: lut_pipelines
                .try_into()
                .unwrap_or_else(|_| unreachable!("four")),
            made_for: None,
            seen_for: None,
        };

        // The shadow cascades.
        let (shadow_texture, shadow_view) = texture(
            device,
            "world shadow",
            [shadow_size, shadow_size],
            CASCADES as u32,
            DEPTH_FORMAT,
            1,
            U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
        );
        let layers = (0..CASCADES as u32)
            .map(|layer| {
                shadow_texture.create_view(&g::TextureViewDescriptor {
                    dimension: Some(g::TextureViewDimension::D2),
                    base_array_layer: layer,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let cascade_layout = layout(device, "world shadow", &[(0, Slot::Uniform)]);
        let buffers: Vec<g::Buffer> = (0..CASCADES)
            .map(|_| buffer(device, queue, g::BufferUsages::UNIFORM, &[0; 64]))
            .collect();
        let groups = buffers
            .iter()
            .map(|b| {
                group(
                    device,
                    "world shadow",
                    &cascade_layout,
                    &[(0, b.as_entire_binding())],
                )
            })
            .collect();
        let shadow_module = module(
            device,
            "world shadow",
            &[include_str!("shaders/shadow.wgsl")],
        );
        let shadow_pipes = Pipes::new(device, "world shadow", &[&cascade_layout]);
        let position_only = |stride: usize| g::VertexBufferLayout {
            array_stride: stride as u64,
            step_mode: g::VertexStepMode::Vertex,
            attributes: &[g::VertexAttribute {
                format: g::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            }],
        };
        let shadow_depth = g::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(g::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: g::DepthBiasState {
                constant: 2,
                slope_scale: 2.0,
                clamp: 0.0,
            },
        };
        let shadow_pipe = |label, stride| {
            shadow_pipes.make(Pipe {
                label,
                module: &shadow_module,
                entry: ("vs_shadow", None),
                buffers: &[Some(position_only(stride))],
                depth: Some(shadow_depth.clone()),
                topology: g::PrimitiveTopology::TriangleList,
                samples: 1,
                targets: &[],
            })
        };
        let tree_shadow_module = module(
            device,
            "world tree shadow",
            &[TREE_SHAPE, include_str!("shaders/tree_shadow.wgsl")],
        );
        let tree_attrs = tree_attributes();
        let tree_buffers = tree_layouts(&tree_attrs);
        let tree_shadow = shadow_pipes.make(Pipe {
            label: "world shadow tree",
            module: &tree_shadow_module,
            entry: ("vs_tree_shadow", None),
            buffers: &tree_buffers,
            depth: Some(shadow_depth.clone()),
            topology: g::PrimitiveTopology::TriangleList,
            samples: 1,
            targets: &[],
        });
        let shadows = Shadows {
            tree: tree_shadow,
            layers,
            buffers,
            groups,
            road: shadow_pipe("world shadow road", size_of::<RoadVertex>()),
            building: shadow_pipe("world shadow building", size_of::<BuildingVertex>()),
        };

        // The scene.
        let world_layout = layout(
            device,
            "world",
            &[
                (0, Slot::Uniform),
                (1, Slot::Texture),
                (3, Slot::Texture),
                (4, Slot::Unfilterable),
                (5, Slot::DepthArray),
                (6, Slot::Sampler),
                (7, Slot::Comparison),
            ],
        );
        let globals_group = group(
            device,
            "world",
            &world_layout,
            &[
                (0, globals.as_entire_binding()),
                (1, g::BindingResource::TextureView(&luts.views[0])),
                (3, g::BindingResource::TextureView(&luts.views[2])),
                (4, g::BindingResource::TextureView(&luts.views[3])),
                (5, g::BindingResource::TextureView(&shadow_view)),
                (6, g::BindingResource::Sampler(&linear)),
                (7, g::BindingResource::Sampler(&comparison)),
            ],
        );
        let scene =
            |label: &str, body: &str| module(device, label, &[GLOBALS, ATMOSPHERE, LIGHTING, body]);
        let sky_module = scene("world sky", include_str!("shaders/sky.wgsl"));
        let terrain_module = scene("world terrain", include_str!("shaders/terrain.wgsl"));
        let road_module = scene("world road", include_str!("shaders/road.wgsl"));
        let building_module = scene("world building", include_str!("shaders/building.wgsl"));
        let tree_module = module(
            device,
            "world tree",
            &[
                GLOBALS,
                ATMOSPHERE,
                LIGHTING,
                TREE_SHAPE,
                include_str!("shaders/tree.wgsl"),
            ],
        );
        let pipes = Pipes::new(device, "world", &[&world_layout]);
        use g::CompareFunction::GreaterEqual;
        let list = g::PrimitiveTopology::TriangleList;
        let terrain_attrs =
            g::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x2];
        let road_attrs = g::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4];
        let building_attrs =
            g::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x4];
        let vb = |stride: usize, attributes| {
            Some(g::VertexBufferLayout {
                array_stride: stride as u64,
                step_mode: g::VertexStepMode::Vertex,
                attributes,
            })
        };
        // The colour, and the view depth ambient occlusion reads (see `Target::view_depth`).
        let scene_targets = [Some(COLOR_FORMAT.into()), Some(VIEW_DEPTH_FORMAT.into())];
        let scene_pipe =
            |label, module, entry: (&'static str, &'static str), buffers, depth, topology| {
                pipes.make(Pipe {
                    label,
                    module,
                    entry: (entry.0, Some(entry.1)),
                    buffers,
                    depth: Some(depth),
                    topology,
                    samples,
                    targets: &scene_targets,
                })
            };
        let sky = scene_pipe(
            "world sky",
            &sky_module,
            ("vs_sky", "fs_sky"),
            &[],
            // Drawn after the ground: only where nothing else is (depth still cleared to 0).
            depth(false, GreaterEqual),
            list,
        );
        // The ocean leaves the view depth to what lies under it, as it leaves the depth.
        let ocean = pipes.make(Pipe {
            label: "world ocean",
            module: &sky_module,
            entry: ("vs_ocean", Some("fs_ocean")),
            buffers: &[],
            depth: Some(depth(false, GreaterEqual)),
            topology: g::PrimitiveTopology::TriangleStrip,
            samples,
            targets: &[
                Some(COLOR_FORMAT.into()),
                Some(g::ColorTargetState {
                    format: VIEW_DEPTH_FORMAT,
                    blend: None,
                    write_mask: g::ColorWrites::empty(),
                }),
            ],
        });
        let terrain_buffers = [vb(size_of::<TerrainVertex>(), &terrain_attrs[..])];
        let terrain = scene_pipe(
            "world terrain",
            &terrain_module,
            ("vs_terrain", "fs_terrain"),
            &terrain_buffers,
            depth(true, GreaterEqual),
            list,
        );
        let road_buffers = [vb(size_of::<RoadVertex>(), &road_attrs[..])];
        let road = scene_pipe(
            "world road",
            &road_module,
            ("vs_road", "fs_road"),
            &road_buffers,
            depth(true, GreaterEqual),
            list,
        );
        let building_buffers = [vb(size_of::<BuildingVertex>(), &building_attrs[..])];
        let building = scene_pipe(
            "world building",
            &building_module,
            ("vs_building", "fs_building"),
            &building_buffers,
            depth(true, GreaterEqual),
            list,
        );

        let tree = scene_pipe(
            "world tree",
            &tree_module,
            ("vs_tree", "fs_tree"),
            &tree_buffers,
            depth(true, GreaterEqual),
            list,
        );
        let (shape_vertices, shape_indices, tree_shapes) = trees::shapes();
        let tree_vertices = buffer(
            device,
            queue,
            g::BufferUsages::VERTEX,
            bytemuck::cast_slice(&shape_vertices),
        );
        let tree_indices = buffer(
            device,
            queue,
            g::BufferUsages::INDEX,
            bytemuck::cast_slice(&shape_indices),
        );

        // Ambient occlusion and bloom.
        let ao_module = module(device, "world ao", &[include_str!("shaders/ao.wgsl")]);
        let ao_layouts = [
            layout(device, "world ao", &[(1, Slot::Unfilterable)]),
            layout(device, "world ao blur", &[(2, Slot::Unfilterable)]),
        ];
        let ao = Pipes::new(device, "world ao", &[&ao_layouts[0]]).post(
            "world ao",
            &ao_module,
            "fs_ao",
            AO_FORMAT.into(),
        );
        let ao_blur = Pipes::new(device, "world ao blur", &[&ao_layouts[1]]).post(
            "world ao blur",
            &ao_module,
            "fs_ao_blur",
            AO_FORMAT.into(),
        );
        let bloom_layout = layout(
            device,
            "world bloom",
            &[(0, Slot::Texture), (1, Slot::Sampler)],
        );
        let bloom_module = module(device, "world bloom", &[include_str!("shaders/bloom.wgsl")]);
        let bloom_pipes = Pipes::new(device, "world bloom", &[&bloom_layout]);
        let bloom_down_first = bloom_pipes.post(
            "world bloom",
            &bloom_module,
            "fs_down_first",
            COLOR_FORMAT.into(),
        );
        let bloom_down =
            bloom_pipes.post("world bloom", &bloom_module, "fs_down", COLOR_FORMAT.into());
        let bloom_up = bloom_pipes.post(
            "world bloom",
            &bloom_module,
            "fs_up",
            g::ColorTargetState {
                format: COLOR_FORMAT,
                blend: Some(g::BlendState::ADDITIVE),
                write_mask: g::ColorWrites::ALL,
            },
        );

        let indices = mesh::terrain_indices();
        let terrain_index = buffer(
            device,
            queue,
            g::BufferUsages::INDEX,
            bytemuck::cast_slice(&indices),
        );
        let place = buffer(
            device,
            queue,
            g::BufferUsages::UNIFORM,
            &[0; (PLACE_STRIDE * PLACES) as usize],
        );
        let paint_layout = layout(
            device,
            "world paint",
            &[
                (0, Slot::UniformDynamic(size_of::<Place>() as u64)),
                (1, Slot::Texture),
                (2, Slot::Sampler),
                (3, Slot::Texture),
                (4, Slot::Texture),
            ],
        );
        let paint_module = module(device, "world paint", &[include_str!("shaders/paint.wgsl")]);
        Gpu {
            key,
            samples,
            shadow_size,
            globals,
            globals_group,
            luts,
            shadows,
            sky,
            ocean,
            terrain,
            road,
            building,
            tree,
            tree_vertices,
            tree_indices,
            tree_shapes,
            terrain_index,
            terrain_index_count: indices.len() as u32,
            place,
            ao,
            ao_blur,
            ao_layouts,
            bloom_down_first,
            bloom_down,
            bloom_up,
            bloom_layout,
            paint_layout,
            paint_module,
            sampler: linear,
            paint: HashMap::new(),
            target: None,
            profiler: if profile {
                Profiler::new(device, queue)
            } else {
                None
            },
            lists: DrawLists::default(),
            scaler: Scaler::new(1.0, 1.0, 1.0),
            shadow_cache: ShadowCache::default(),
        }
    }

    /// Starts a frame's timestamps.
    pub fn begin_profile(&self) {
        if let Some(p) = &self.profiler {
            p.labels.borrow_mut().clear();
        }
    }

    /// Timestamps for the next pass, when profiling.
    pub fn span(&self, label: &'static str) -> Option<g::RenderPassTimestampWrites<'_>> {
        self.profiler.as_ref()?.span(label)
    }

    /// Resolves the frame's timestamps for [`Self::read_profile`].
    pub fn end_profile(&self, encoder: &mut g::CommandEncoder) {
        let Some(p) = &self.profiler else { return };
        let n = p.labels.borrow().len() as u32;
        if n == 0 {
            return;
        }
        encoder.resolve_query_set(&p.set, 0..n * 2, &p.resolve, 0);
        encoder.copy_buffer_to_buffer(&p.resolve, 0, &p.read, 0, u64::from(n) * 16);
    }

    /// Milliseconds per pass label of the last submitted frame (blocks; native only).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_profile(&self, device: &g::Device) -> Vec<(&'static str, f64)> {
        let Some(p) = &self.profiler else {
            return Vec::new();
        };
        p.read.slice(..).map_async(g::MapMode::Read, |_| {});
        if g::health::poll(device, g::PollType::wait_indefinitely()).is_err() {
            return Vec::new();
        }
        let mut out: Vec<(&'static str, f64)> = Vec::new();
        {
            let Ok(data) = p.read.slice(..).get_mapped_range() else {
                return out;
            };
            let stamps: &[u64] = bytemuck::cast_slice(&data[..]);
            // Tile-based GPUs overlap a pass's vertex work with the previous pass's fragments,
            // so a pass costs the time from the previous pass's end to its own.
            for (i, label) in p.labels.borrow().iter().enumerate() {
                let from = if i == 0 { stamps[0] } else { stamps[i * 2 - 1] };
                let ns = stamps[i * 2 + 1].saturating_sub(from) as f64 * f64::from(p.period);
                match out.iter_mut().find(|(l, _)| l == label) {
                    Some(e) => e.1 += ns / 1e6,
                    None => out.push((label, ns / 1e6)),
                }
            }
            let n = p.labels.borrow().len();
            if n > 0 {
                let ns = stamps[n * 2 - 1].saturating_sub(stamps[0]) as f64 * f64::from(p.period);
                out.push(("total", ns / 1e6));
            }
        }
        p.read.unmap();
        out
    }

    /// The offscreen target at `size` pixels, made again when the size changes.
    pub fn target(&mut self, device: &g::Device, size: [u32; 2]) -> &Target {
        let size = [size[0].max(1), size[1].max(1)];
        if self.target.as_ref().is_none_or(|t| t.size != size) {
            self.target = Some(self.make_target(device, size));
        }
        self.target.as_ref().expect("made above")
    }

    fn make_target(&self, device: &g::Device, size: [u32; 2]) -> Target {
        use g::TextureUsages as U;
        let (_, color) = texture(
            device,
            "world colour",
            size,
            1,
            COLOR_FORMAT,
            self.samples,
            if self.samples > 1 {
                U::RENDER_ATTACHMENT
            } else {
                U::RENDER_ATTACHMENT | U::TEXTURE_BINDING
            },
        );
        let resolve = (self.samples > 1).then(|| {
            texture(
                device,
                "world resolve",
                size,
                1,
                COLOR_FORMAT,
                1,
                U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
            )
            .1
        });
        let (_, depth) = texture(
            device,
            "world depth",
            size,
            1,
            DEPTH_FORMAT,
            self.samples,
            U::RENDER_ATTACHMENT,
        );
        // The view depth: drawn multisampled and resolved like the colour, or drawn single.
        let made = |samples| {
            texture(
                device,
                "world view depth",
                size,
                1,
                VIEW_DEPTH_FORMAT,
                samples,
                if samples > 1 {
                    U::RENDER_ATTACHMENT
                } else {
                    U::RENDER_ATTACHMENT | U::TEXTURE_BINDING
                },
            )
            .1
        };
        let view_depth = made(self.samples);
        let view_depth_resolve = (self.samples > 1).then(|| made(1));
        let depth_read = view_depth_resolve.as_ref().unwrap_or(&view_depth);
        let half = [size[0].div_ceil(2), size[1].div_ceil(2)];
        let ao = [0, 1].map(|_| {
            texture(
                device,
                "world ao",
                half,
                1,
                AO_FORMAT,
                1,
                U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
            )
            .1
        });
        let ao_groups = [
            group(
                device,
                "world ao",
                &self.ao_layouts[0],
                &[(1, g::BindingResource::TextureView(depth_read))],
            ),
            group(
                device,
                "world ao blur",
                &self.ao_layouts[1],
                &[(2, g::BindingResource::TextureView(&ao[0]))],
            ),
        ];
        let bloom: Vec<g::TextureView> = (0..BLOOM_LEVELS)
            .map(|k| {
                texture(
                    device,
                    "world bloom",
                    [(size[0] >> (k + 1)).max(1), (size[1] >> (k + 1)).max(1)],
                    1,
                    COLOR_FORMAT,
                    1,
                    U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
                )
                .1
            })
            .collect();
        let read = |view: &g::TextureView| {
            group(
                device,
                "world bloom",
                &self.bloom_layout,
                &[
                    (0, g::BindingResource::TextureView(view)),
                    (1, g::BindingResource::Sampler(&self.sampler)),
                ],
            )
        };
        let shown = resolve.as_ref().unwrap_or(&color);
        let bloom_read = bloom.iter().map(read).collect();
        let frame_read = read(shown);
        let paint_group = group(
            device,
            "world paint",
            &self.paint_layout,
            &[
                (
                    0,
                    g::BindingResource::Buffer(g::BufferBinding {
                        buffer: &self.place,
                        offset: 0,
                        size: g::BufferSize::new(size_of::<Place>() as u64),
                    }),
                ),
                (1, g::BindingResource::TextureView(shown)),
                (2, g::BindingResource::Sampler(&self.sampler)),
                (3, g::BindingResource::TextureView(&ao[1])),
                (4, g::BindingResource::TextureView(&bloom[0])),
            ],
        );
        Target {
            size,
            color,
            resolve,
            depth,
            view_depth,
            view_depth_resolve,
            ao,
            ao_groups,
            bloom,
            bloom_read,
            frame_read,
            paint_group,
        }
    }

    /// Draws the atmosphere's tables: the air's own (transmittance, multiple scattering) when the
    /// hour changes, and the sky from the eye and the ground's light when the hour or the eye's
    /// height (`eye_y`, metres) does.
    pub fn record_luts(
        &mut self,
        encoder: &mut g::CommandEncoder,
        hours: f32,
        aerosol: f32,
        eye_y: f32,
    ) {
        let fresh = self.luts.made_for != Some([hours, aerosol]);
        let seen = !fresh && self.luts.seen_for == Some([hours, aerosol, eye_y]);
        self.luts.made_for = Some([hours, aerosol]);
        self.luts.seen_for = Some([hours, aerosol, eye_y]);
        let range = match (fresh, seen) {
            (true, _) => 0..4,
            (false, false) => 2..4,
            (false, true) => 4..4,
        };
        for i in range {
            let mut pass = encoder.begin_render_pass(&g::RenderPassDescriptor {
                label: Some("world lut"),
                color_attachments: &[Some(g::RenderPassColorAttachment {
                    view: &self.luts.views[i],
                    depth_slice: None,
                    resolve_target: None,
                    ops: g::Operations {
                        load: g::LoadOp::Clear(g::Color::BLACK),
                        store: g::StoreOp::Store,
                    },
                })],
                timestamp_writes: self.span("luts"),
                ..Default::default()
            });
            pass.set_pipeline(&self.luts.pipelines[i]);
            pass.set_bind_group(0, &self.luts.groups[i], &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Writes the cascades' matrices.
    pub fn write_cascades(&self, queue: &g::Queue, cascades: &[[[f32; 4]; 4]; CASCADES]) {
        for (b, m) in self.shadows.buffers.iter().zip(cascades) {
            queue.write_buffer(b, 0, bytemuck::cast_slice(m));
        }
    }

    /// Chooses the cascades to draw this frame (a bit each), after [`Self::lists`] are filled,
    /// and points `cascades` at what the other maps hold (see [`ShadowCache`]).
    pub fn plan_shadows(&mut self, cascades: &mut Cascades, ready: &dyn Fn(TileKey) -> bool) -> u8 {
        use std::hash::{Hash, Hasher};
        let cache = &mut self.shadow_cache;
        cache.frame += 1;
        let mut draw = 0u8;
        for c in 0..CASCADES {
            let bit = 1u8 << c;
            let mut h = std::hash::DefaultHasher::new();
            for v in cascades.matrices[c].as_flattened() {
                v.to_bits().hash(&mut h);
            }
            for d in self.lists.features.iter().filter(|d| d.cascades & bit != 0) {
                (d.key, ready(d.key)).hash(&mut h);
            }
            if c < 2 {
                for d in self
                    .lists
                    .ground
                    .iter()
                    .filter(|d| d.near && d.cascades & bit != 0)
                {
                    (d.key, ready(d.key)).hash(&mut h);
                }
            }
            let signature = h.finish();
            let held = cache.maps[c].filter(|m| {
                // The far two take turns while the view moves.
                m.signature == signature || (c > 0 && cache.frame % 2 != (c as u64 - 1))
            });
            match held {
                Some(m) => {
                    cascades.matrices[c] = m.matrix;
                    cascades.texel[c] = m.texel;
                }
                None => {
                    draw |= bit;
                    cache.maps[c] = Some(ShadowMap {
                        signature,
                        matrix: cascades.matrices[c],
                        texel: cascades.texel[c],
                    });
                }
            }
        }
        draw
    }

    /// Draws the casters of the cascades in `draw` (a bit each) from [`Self::lists`]: roads and
    /// buildings of the tiles reaching each, and the trees of near tiles into the two nearest.
    pub fn record_shadows<'a>(
        &self,
        encoder: &mut g::CommandEncoder,
        buffers: &dyn Fn(TileKey) -> Option<&'a TileBuffers>,
        draw: u8,
    ) {
        for c in (0..CASCADES).filter(|c| draw & (1 << c) != 0) {
            let mut pass = encoder.begin_render_pass(&g::RenderPassDescriptor {
                label: Some("world shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(g::RenderPassDepthStencilAttachment {
                    view: &self.shadows.layers[c],
                    depth_ops: Some(g::Operations {
                        load: g::LoadOp::Clear(1.0),
                        store: g::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: self.span(["shadow 0", "shadow 1", "shadow 2"][c]),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.shadows.groups[c], &[]);
            let bit = 1u8 << c;
            let casts = |d: &&Drawn| d.cascades & bit != 0;
            let features = || self.lists.features.iter().filter(casts);
            pass.set_pipeline(&self.shadows.building);
            for b in features().filter_map(|d| buffers(d.key)) {
                draw_indexed(&mut pass, b.buildings.as_ref());
            }
            pass.set_pipeline(&self.shadows.road);
            for b in features().filter_map(|d| buffers(d.key)) {
                draw_indexed(&mut pass, b.roads.as_ref());
            }
            if c < 2 {
                pass.set_pipeline(&self.shadows.tree);
                self.bind_trees(&mut pass);
                let near = self.lists.ground.iter().filter(casts).filter(|d| d.near);
                for b in near.filter_map(|d| buffers(d.key)) {
                    self.draw_trees(&mut pass, b, true);
                }
            }
        }
    }

    /// Binds the tree shapes for [`Self::draw_trees`].
    pub fn bind_trees(&self, pass: &mut g::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.tree_vertices.slice(..));
        pass.set_index_buffer(self.tree_indices.slice(..), g::IndexFormat::Uint32);
    }

    /// Draws a tile's trees with the bound pipeline: the full shapes when `near`, crowns only
    /// otherwise. Returns the triangles drawn.
    pub fn draw_trees(&self, pass: &mut g::RenderPass<'_>, tile: &TileBuffers, near: bool) -> u64 {
        let Some(t) = tile.trees.as_ref() else {
            return 0;
        };
        pass.set_vertex_buffer(1, t.instances.slice(..));
        let lod = if near { 0 } else { trees::KINDS };
        let mut start = 0;
        let mut triangles = 0;
        for (kind, &end) in t.ends.iter().enumerate() {
            let range = start..end;
            start = end;
            if range.is_empty() {
                continue;
            }
            let (first, count) = self.tree_shapes.ranges[lod + kind];
            triangles += u64::from(count / 3) * u64::from(range.len() as u32);
            pass.draw_indexed(first..first + count, 0, range);
        }
        triangles
    }

    /// Ambient occlusion and bloom from the frame just drawn.
    pub fn record_post(&self, encoder: &mut g::CommandEncoder) {
        let target = self.target.as_ref().expect("sized before recording");
        let full = |encoder: &mut g::CommandEncoder,
                    view: &g::TextureView,
                    load: bool,
                    pipeline: &g::RenderPipeline,
                    group: &g::BindGroup,
                    label: &'static str| {
            let mut pass = encoder.begin_render_pass(&g::RenderPassDescriptor {
                label: Some("world post"),
                color_attachments: &[Some(g::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: g::Operations {
                        load: if load {
                            g::LoadOp::Load
                        } else {
                            g::LoadOp::Clear(g::Color::BLACK)
                        },
                        store: g::StoreOp::Store,
                    },
                })],
                timestamp_writes: self.span(label),
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        };
        full(
            encoder,
            &target.ao[0],
            false,
            &self.ao,
            &target.ao_groups[0],
            "ao",
        );
        full(
            encoder,
            &target.ao[1],
            false,
            &self.ao_blur,
            &target.ao_groups[1],
            "ao blur",
        );
        full(
            encoder,
            &target.bloom[0],
            false,
            &self.bloom_down_first,
            &target.frame_read,
            "bloom",
        );
        for k in 1..BLOOM_LEVELS {
            full(
                encoder,
                &target.bloom[k],
                false,
                &self.bloom_down,
                &target.bloom_read[k - 1],
                "bloom",
            );
        }
        for k in (0..BLOOM_LEVELS - 1).rev() {
            full(
                encoder,
                &target.bloom[k],
                true,
                &self.bloom_up,
                &target.bloom_read[k + 1],
                "bloom",
            );
        }
    }

    /// The paint pipeline for a pass's format.
    pub fn paint_for(
        &mut self,
        device: &g::Device,
        format: g::TextureFormat,
    ) -> &g::RenderPipeline {
        let (module, bgl) = (&self.paint_module, &self.paint_layout);
        self.paint.entry(format).or_insert_with(|| {
            let layout = device.create_pipeline_layout(&g::PipelineLayoutDescriptor {
                label: Some("world paint"),
                bind_group_layouts: &[Some(bgl)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&g::RenderPipelineDescriptor {
                label: Some("world paint"),
                layout: Some(&layout),
                vertex: g::VertexState {
                    module,
                    entry_point: Some("vs_paint"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(g::FragmentState {
                    module,
                    entry_point: Some("fs_paint"),
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                primitive: g::PrimitiveState {
                    topology: g::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        })
    }

    /// Uploads a tile's meshes.
    pub fn upload(
        &self,
        device: &g::Device,
        queue: &g::Queue,
        terrain: &[TerrainVertex],
        roads: &mesh::Mesh<RoadVertex>,
        buildings: &mesh::Mesh<BuildingVertex>,
        forest: &Forest,
    ) -> TileBuffers {
        use g::BufferUsages as B;
        let indexed = |vertices: &[u8], indices: &[u32]| {
            (!indices.is_empty()).then(|| {
                (
                    buffer(device, queue, B::VERTEX, vertices),
                    buffer(device, queue, B::INDEX, bytemuck::cast_slice(indices)),
                    indices.len() as u32,
                )
            })
        };
        let bytes = size_of_val(terrain)
            + size_of_val(&roads.vertices[..])
            + roads.indices.len() * 4
            + size_of_val(&buildings.vertices[..])
            + buildings.indices.len() * 4
            + size_of_val(&forest.instances[..]);
        TileBuffers {
            terrain: buffer(device, queue, B::VERTEX, bytemuck::cast_slice(terrain)),
            roads: indexed(bytemuck::cast_slice(&roads.vertices), &roads.indices),
            buildings: indexed(
                bytemuck::cast_slice(&buildings.vertices),
                &buildings.indices,
            ),
            trees: (!forest.is_empty()).then(|| TreeBuffers {
                instances: buffer(
                    device,
                    queue,
                    B::VERTEX,
                    bytemuck::cast_slice(&forest.instances),
                ),
                ends: forest.ends.map(|e| e as u32),
            }),
            bytes: bytes as u64,
        }
    }
}

/// Draws an indexed mesh, if there is one. Returns the triangles drawn.
pub fn draw_indexed(
    pass: &mut g::RenderPass<'_>,
    mesh: Option<&(g::Buffer, g::Buffer, u32)>,
) -> u64 {
    let Some((vertices, indices, count)) = mesh else {
        return 0;
    };
    pass.set_vertex_buffer(0, vertices.slice(..));
    pass.set_index_buffer(indices.slice(..), g::IndexFormat::Uint32);
    pass.draw_indexed(0..*count, 0, 0..1);
    u64::from(*count / 3)
}

type TreeAttributes = ([g::VertexAttribute; 3], [g::VertexAttribute; 2]);

fn tree_attributes() -> TreeAttributes {
    (
        g::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2],
        g::vertex_attr_array![3 => Float32x3, 4 => Float32x4],
    )
}

/// The tree shapes (per vertex) and their instances (per instance).
fn tree_layouts(attrs: &TreeAttributes) -> [Option<g::VertexBufferLayout<'_>>; 2] {
    [
        Some(g::VertexBufferLayout {
            array_stride: size_of::<TreeVertex>() as u64,
            step_mode: g::VertexStepMode::Vertex,
            attributes: &attrs.0,
        }),
        Some(g::VertexBufferLayout {
            array_stride: size_of::<TreeInstance>() as u64,
            step_mode: g::VertexStepMode::Instance,
            attributes: &attrs.1,
        }),
    ]
}

/// Dynamic resolution: the share of the slot's pixels (on each side) the frame renders, lowered
/// while frames come slower than the budget and raised again once they keep up for a while.
///
/// It watches the interval between frames, so it sees whatever holds a frame up. A step down
/// that does not speed frames up (they are held by the CPU or a capped display rate, not by the
/// GPU) is taken back and not tried again for a while.
#[derive(Clone, Debug, PartialEq)]
pub struct Scaler {
    pub scale: f32,
    min: f32,
    max: f32,
    /// When the last frame came (ms), and the smoothed interval since (ms; 0 unmeasured).
    last: Option<f64>,
    interval: f64,
    /// Milliseconds since the scale changed, and spent keeping up since.
    settled: f64,
    calm: f64,
    /// How long frames must keep up before the scale rises (doubles after each fall).
    patience: f64,
    /// A step down being judged: the scale before it and the interval then.
    trial: Option<(f32, f64)>,
    /// Until when no step down is tried (ms).
    cooldown: f64,
}

/// Scale steps: about 15% fewer pixels a side each.
const SCALE_STEP: f32 = 0.85;
/// After a change, frames are left to settle (and the new target to be made) before judging.
const SETTLE_MS: f64 = 600.0;
/// Frames further apart than this are pauses (nothing moved), not slow frames.
const PAUSE_MS: f64 = 250.0;

impl Scaler {
    /// Starting at `scale`, within `min` … `max`.
    pub fn new(scale: f32, min: f32, max: f32) -> Scaler {
        Scaler {
            scale: scale.clamp(min, max),
            min,
            max,
            last: None,
            interval: 0.0,
            settled: 0.0,
            calm: 0.0,
            patience: 2000.0,
            trial: None,
            cooldown: 0.0,
        }
    }

    /// A frame at `now` (ms) against `budget` (ms; 0 keeps the scale). Returns whether the scale
    /// changed.
    pub fn frame(&mut self, now: f64, budget: f64) -> bool {
        let last = self.last.replace(now);
        let Some(dt) = last
            .map(|l| now - l)
            .filter(|dt| (0.0..PAUSE_MS).contains(dt))
        else {
            return false;
        };
        if budget <= 0.0 {
            return false;
        }
        self.interval = if self.interval == 0.0 {
            dt
        } else {
            self.interval * 0.9 + dt * 0.1
        };
        self.settled += dt;
        if self.settled < SETTLE_MS {
            return false;
        }
        if let Some((before, then)) = self.trial.take() {
            // The step down did not pay: put it back and leave it be for a while.
            if self.interval > then * 0.92 {
                self.cooldown = now + 20_000.0;
                return self.set(before);
            }
        }
        if self.interval > budget * 1.2 {
            self.calm = 0.0;
            if self.scale <= self.min || now < self.cooldown {
                return false;
            }
            self.trial = Some((self.scale, self.interval));
            self.patience = (self.patience * 2.0).min(30_000.0);
            return self.set(self.scale * SCALE_STEP);
        }
        if self.interval < budget * 1.08 && self.scale < self.max {
            self.calm += dt;
            if self.calm > self.patience {
                return self.set(self.scale / SCALE_STEP);
            }
        } else {
            self.calm = 0.0;
        }
        false
    }

    /// Skips judging until the next frame (one that is slow for reasons of its own).
    pub fn rest(&mut self) {
        self.last = None;
    }

    fn set(&mut self, scale: f32) -> bool {
        // In twentieths, so sizes repeat and targets are not remade for nothing.
        let scale = ((scale * 20.0).round() / 20.0).clamp(self.min, self.max);
        self.settled = 0.0;
        self.calm = 0.0;
        self.interval = 0.0;
        let changed = scale != self.scale;
        self.scale = scale;
        changed
    }

    /// The frame's size for a slot of `size` pixels.
    pub fn size(&self, size: [u32; 2]) -> [u32; 2] {
        size.map(|v| ((v as f32 * self.scale).round() as u32).max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `frames` frames `dt` ms apart through `s` from `t`; returns the time after.
    fn run(s: &mut Scaler, t: f64, dt: f64, frames: usize) -> f64 {
        let mut t = t;
        for _ in 0..frames {
            t += dt;
            s.frame(t, 16.7);
        }
        t
    }

    #[test]
    fn slow_frames_lower_the_scale_and_quick_ones_raise_it_again() {
        let mut s = Scaler::new(1.0, 0.5, 1.0);
        let mut t = 0.0;
        while s.scale == 1.0 && t < 5000.0 {
            t = run(&mut s, t, 30.0, 1);
        }
        assert!(s.scale < 1.0, "{}", s.scale);
        // Faster at the lower scale: the step is kept, then a long run at the budget raises it.
        let low = s.scale;
        let t = run(&mut s, t, 16.7, 60);
        assert_eq!(s.scale, low);
        run(&mut s, t, 16.7, 2000);
        assert_eq!(s.scale, 1.0);
    }

    #[test]
    fn a_step_that_does_not_help_is_taken_back() {
        let mut s = Scaler::new(1.0, 0.5, 1.0);
        // Held at 33 ms whatever the scale (a capped display, or the CPU).
        let t = run(&mut s, 0.0, 33.0, 40);
        let t = run(&mut s, t, 33.0, 40);
        assert_eq!(s.scale, 1.0);
        run(&mut s, t, 33.0, 200);
        assert_eq!(s.scale, 1.0, "not tried again so soon");
    }

    #[test]
    fn pauses_and_a_zero_budget_change_nothing() {
        let mut s = Scaler::new(1.0, 0.5, 1.0);
        run(&mut s, 0.0, 400.0, 100);
        assert_eq!(s.scale, 1.0);
        let mut t = 0.0;
        for _ in 0..200 {
            t += 40.0;
            s.frame(t, 0.0);
        }
        assert_eq!(s.scale, 1.0);
        assert_eq!(s.size([1000, 500]), [1000, 500]);
        assert_eq!(Scaler::new(0.5, 0.5, 1.0).size([1001, 3]), [501, 2]);
    }
}
