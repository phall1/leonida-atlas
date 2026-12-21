//! The world's GPU resources on one device: pipelines, the frame's uniforms, the offscreen
//! colour and depth target, tile buffers, and the paint pipelines that copy the frame into the
//! effect slot.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use rune::compose::DeviceKey;
use rune_gpu as g;

use crate::mesh::{self, BuildingVertex, RoadVertex, TerrainVertex};
use crate::palette::PALETTE_SLOTS;

/// The offscreen frame's colour format: HDR, tone mapped when painted.
pub const COLOR_FORMAT: g::TextureFormat = g::TextureFormat::Rgba16Float;
pub const DEPTH_FORMAT: g::TextureFormat = g::TextureFormat::Depth32Float;

fn shader(parts: &[&str]) -> String {
    parts.concat()
}

const COMMON: &str = include_str!("shaders/common.wgsl");

/// The frame's uniforms (`Globals` in `common.wgsl`).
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
    pub palette: [[f32; 4]; PALETTE_SLOTS],
}

/// Where the paint pass puts the frame (`Place` in `paint.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Place {
    pub rect: [f32; 4],
    pub viewport: [f32; 4],
}

/// The paint pass's placements live at this stride in one buffer, one per paint in a frame.
pub const PLACE_STRIDE: u64 = 256;
pub const PLACES: u64 = 8;

/// One tile's buffers.
pub struct TileBuffers {
    pub terrain: g::Buffer,
    pub roads: Option<(g::Buffer, g::Buffer, u32)>,
    pub buildings: Option<(g::Buffer, g::Buffer, u32)>,
    /// Bytes on the GPU.
    pub bytes: u64,
}

/// The offscreen frame at one size.
pub struct Target {
    pub size: [u32; 2],
    pub color: g::TextureView,
    /// The single-sample colour the paint pass reads (the multisampled colour resolves into it).
    pub resolve: Option<g::TextureView>,
    pub depth: g::TextureView,
    pub paint_group: g::BindGroup,
}

pub struct Gpu {
    pub key: DeviceKey,
    pub samples: u32,
    pub globals: g::Buffer,
    pub globals_group: g::BindGroup,
    pub sky: g::RenderPipeline,
    pub ocean: g::RenderPipeline,
    pub terrain: g::RenderPipeline,
    pub road: g::RenderPipeline,
    pub building: g::RenderPipeline,
    pub terrain_index: g::Buffer,
    pub terrain_index_count: u32,
    pub place: g::Buffer,
    paint_layout: g::BindGroupLayout,
    paint_module: g::ShaderModule,
    sampler: g::Sampler,
    paint: HashMap<g::TextureFormat, g::RenderPipeline>,
    pub target: Option<Target>,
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

struct Layouts<'a> {
    device: &'a g::Device,
    layout: g::PipelineLayout,
    samples: u32,
}

impl Layouts<'_> {
    fn pipeline(
        &self,
        label: &str,
        module: &g::ShaderModule,
        entry: (&str, &str),
        buffers: &[Option<g::VertexBufferLayout<'_>>],
        depth: g::DepthStencilState,
        topology: g::PrimitiveTopology,
    ) -> g::RenderPipeline {
        self.device
            .create_render_pipeline(&g::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&self.layout),
                vertex: g::VertexState {
                    module,
                    entry_point: Some(entry.0),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: g::PrimitiveState {
                    topology,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(depth),
                multisample: g::MultisampleState {
                    count: self.samples,
                    ..Default::default()
                },
                fragment: Some(g::FragmentState {
                    module,
                    entry_point: Some(entry.1),
                    compilation_options: Default::default(),
                    targets: &[Some(COLOR_FORMAT.into())],
                }),
                multiview_mask: None,
                cache: None,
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

impl Gpu {
    pub fn new(device: &g::Device, queue: &g::Queue, key: DeviceKey, samples: u32) -> Gpu {
        rune::gpu::register_wgsl_compiler();
        let globals = buffer(
            device,
            queue,
            g::BufferUsages::UNIFORM,
            bytemuck::bytes_of(&Globals::zeroed()),
        );
        let globals_layout = device.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("world globals"),
            entries: &[g::BindGroupLayoutEntry {
                binding: 0,
                visibility: g::ShaderStages::VERTEX | g::ShaderStages::FRAGMENT,
                ty: g::BindingType::Buffer {
                    ty: g::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let globals_group = device.create_bind_group(&g::BindGroupDescriptor {
            label: Some("world globals"),
            layout: &globals_layout,
            entries: &[g::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&g::PipelineLayoutDescriptor {
            label: Some("world"),
            bind_group_layouts: &[Some(&globals_layout)],
            immediate_size: 0,
        });
        let module = |label: &str, body: &str| {
            device.create_shader_module(g::ShaderModuleDescriptor {
                label: Some(label),
                source: g::ShaderSource::Wgsl(shader(&[COMMON, body]).into()),
            })
        };
        let sky_module = module("world sky", include_str!("shaders/sky.wgsl"));
        let terrain_module = module("world terrain", include_str!("shaders/terrain.wgsl"));
        let road_module = module("world road", include_str!("shaders/road.wgsl"));
        let building_module = module("world building", include_str!("shaders/building.wgsl"));
        let l = Layouts {
            device,
            layout,
            samples,
        };
        use g::CompareFunction::{Always, GreaterEqual};
        let list = g::PrimitiveTopology::TriangleList;
        let terrain_attrs =
            g::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x2];
        let road_attrs = g::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4];
        let building_attrs =
            g::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32];
        let vb = |stride: usize, attributes| {
            Some(g::VertexBufferLayout {
                array_stride: stride as u64,
                step_mode: g::VertexStepMode::Vertex,
                attributes,
            })
        };
        let sky = l.pipeline(
            "world sky",
            &sky_module,
            ("vs_sky", "fs_sky"),
            &[],
            depth(false, Always),
            list,
        );
        let ocean = l.pipeline(
            "world ocean",
            &sky_module,
            ("vs_ocean", "fs_ocean"),
            &[],
            depth(false, GreaterEqual),
            g::PrimitiveTopology::TriangleStrip,
        );
        let terrain = l.pipeline(
            "world terrain",
            &terrain_module,
            ("vs_terrain", "fs_terrain"),
            &[vb(size_of::<TerrainVertex>(), &terrain_attrs)],
            depth(true, GreaterEqual),
            list,
        );
        let road = l.pipeline(
            "world road",
            &road_module,
            ("vs_road", "fs_road"),
            &[vb(size_of::<RoadVertex>(), &road_attrs)],
            depth(true, GreaterEqual),
            list,
        );
        // `which` (the last float) is for picking on the CPU; the shader reads up to `tint`.
        let building = l.pipeline(
            "world building",
            &building_module,
            ("vs_building", "fs_building"),
            &[vb(size_of::<BuildingVertex>(), &building_attrs)],
            depth(true, GreaterEqual),
            list,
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
        let paint_layout = paint_layout(device);
        let paint_module = device.create_shader_module(g::ShaderModuleDescriptor {
            label: Some("world paint"),
            source: g::ShaderSource::Wgsl(include_str!("shaders/paint.wgsl").into()),
        });
        let sampler = device.create_sampler(&g::SamplerDescriptor {
            mag_filter: g::FilterMode::Linear,
            min_filter: g::FilterMode::Linear,
            ..Default::default()
        });
        Gpu {
            key,
            samples,
            globals,
            globals_group,
            sky,
            ocean,
            terrain,
            road,
            building,
            terrain_index,
            terrain_index_count: indices.len() as u32,
            place,
            paint_layout,
            paint_module,
            sampler,
            paint: HashMap::new(),
            target: None,
        }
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
        let texture = |label, format, samples, usage| {
            device
                .create_texture(&g::TextureDescriptor {
                    label: Some(label),
                    size: g::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: g::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        use g::TextureUsages as U;
        let color = texture(
            "world colour",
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
                "world resolve",
                COLOR_FORMAT,
                1,
                U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
            )
        });
        let depth = texture(
            "world depth",
            DEPTH_FORMAT,
            self.samples,
            U::RENDER_ATTACHMENT,
        );
        let shown = resolve.as_ref().unwrap_or(&color);
        let paint_group = device.create_bind_group(&g::BindGroupDescriptor {
            label: Some("world paint"),
            layout: &self.paint_layout,
            entries: &[
                g::BindGroupEntry {
                    binding: 0,
                    resource: g::BindingResource::Buffer(g::BufferBinding {
                        buffer: &self.place,
                        offset: 0,
                        size: g::BufferSize::new(size_of::<Place>() as u64),
                    }),
                },
                g::BindGroupEntry {
                    binding: 1,
                    resource: g::BindingResource::TextureView(shown),
                },
                g::BindGroupEntry {
                    binding: 2,
                    resource: g::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        Target {
            size,
            color,
            resolve,
            depth,
            paint_group,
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
            + buildings.indices.len() * 4;
        TileBuffers {
            terrain: buffer(device, queue, B::VERTEX, bytemuck::cast_slice(terrain)),
            roads: indexed(bytemuck::cast_slice(&roads.vertices), &roads.indices),
            buildings: indexed(
                bytemuck::cast_slice(&buildings.vertices),
                &buildings.indices,
            ),
            bytes: bytes as u64,
        }
    }
}

fn paint_layout(device: &g::Device) -> g::BindGroupLayout {
    let entry = |binding, visibility, ty| g::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    };
    let both = g::ShaderStages::VERTEX | g::ShaderStages::FRAGMENT;
    device.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
        label: Some("world paint"),
        entries: &[
            entry(
                0,
                both,
                g::BindingType::Buffer {
                    ty: g::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: g::BufferSize::new(size_of::<Place>() as u64),
                },
            ),
            entry(
                1,
                g::ShaderStages::FRAGMENT,
                g::BindingType::Texture {
                    sample_type: g::TextureSampleType::Float { filterable: true },
                    view_dimension: g::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                2,
                g::ShaderStages::FRAGMENT,
                g::BindingType::Sampler(g::SamplerBindingType::Filtering),
            ),
        ],
    })
}
