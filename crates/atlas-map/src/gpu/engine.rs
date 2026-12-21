//! Pipelines, uniforms and the pass that draws a [`Plan`] into the offscreen frame.

use rune_gpu::{BufferUsages as B, ShaderStages as Stage};

use super::plan::{Cmd, MAX_DRAWS, Plan};
use super::upload::SceneGpu;

/// The offscreen frame: sRGB, so blending happens in linear light and samples come back linear.
pub const OFFSCREEN_FORMAT: rune_gpu::TextureFormat = rune_gpu::TextureFormat::Rgba8UnormSrgb;
/// Polygon edges are antialiased by multisampling; lines and points antialias themselves.
pub const SAMPLES: u32 = 4;
/// The depth buffer: buildings hide what stands behind them when the map is tilted.
pub const DEPTH_FORMAT: rune_gpu::TextureFormat = rune_gpu::TextureFormat::Depth32Float;
/// Dynamic uniform offsets are aligned to this.
pub const DRAW_STRIDE: u64 = 256;

const MAP_WGSL: &str = include_str!("map.wgsl");
const PAINT_WGSL: &str = include_str!("paint.wgsl");

pub struct Engine {
    fill: rune_gpu::RenderPipeline,
    water: rune_gpu::RenderPipeline,
    building: rune_gpu::RenderPipeline,
    line: rune_gpu::RenderPipeline,
    point: rune_gpu::RenderPipeline,
    mark: rune_gpu::RenderPipeline,
    frame_buf: rune_gpu::Buffer,
    draw_buf: rune_gpu::Buffer,
    frame_layout: rune_gpu::BindGroupLayout,
    frame_group: rune_gpu::BindGroup,
    /// The basemap and glyph generations whose textures the frame group binds, and the
    /// blank texture bound before they arrive.
    frame_bound: (u64, u64),
    blank: rune_gpu::TextureView,
    shore_sampler: rune_gpu::Sampler,
    draw_group: rune_gpu::BindGroup,
    paint_module: rune_gpu::ShaderModule,
    paint_layout: rune_gpu::BindGroupLayout,
    sampler: rune_gpu::Sampler,
    /// The slot's visible part in texture coordinates (`paint.wgsl`'s `Place`).
    pub place: rune_gpu::Buffer,
}

fn uniform_entry(binding: u32, dynamic: bool, visibility: Stage) -> rune_gpu::BindGroupLayoutEntry {
    rune_gpu::BindGroupLayoutEntry {
        binding,
        visibility,
        count: None,
        ty: rune_gpu::BindingType::Buffer {
            ty: rune_gpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: None,
        },
    }
}

fn buffer(device: &rune_gpu::Device, label: &str, size: u64, usage: B) -> rune_gpu::Buffer {
    device.create_buffer(&rune_gpu::BufferDescriptor {
        label: Some(label),
        size,
        usage,
        mapped_at_creation: false,
    })
}

/// Premultiplied alpha: every colour the map writes is premultiplied.
const PREMULTIPLIED: rune_gpu::BlendState = rune_gpu::BlendState {
    color: rune_gpu::BlendComponent {
        src_factor: rune_gpu::BlendFactor::One,
        dst_factor: rune_gpu::BlendFactor::OneMinusSrcAlpha,
        operation: rune_gpu::BlendOperation::Add,
    },
    alpha: rune_gpu::BlendComponent {
        src_factor: rune_gpu::BlendFactor::One,
        dst_factor: rune_gpu::BlendFactor::OneMinusSrcAlpha,
        operation: rune_gpu::BlendOperation::Add,
    },
};

fn attr(
    format: rune_gpu::VertexFormat,
    offset: u64,
    shader_location: u32,
) -> rune_gpu::VertexAttribute {
    rune_gpu::VertexAttribute {
        format,
        offset,
        shader_location,
    }
}

impl Engine {
    pub fn new(device: &rune_gpu::Device) -> Engine {
        rune::gpu::register_wgsl_compiler();
        let module = device.create_shader_module(rune_gpu::ShaderModuleDescriptor {
            label: Some("atlas-map"),
            source: rune_gpu::ShaderSource::Wgsl(MAP_WGSL.into()),
        });
        let both = Stage::VERTEX | Stage::FRAGMENT;
        let frame_layout = device.create_bind_group_layout(&rune_gpu::BindGroupLayoutDescriptor {
            label: Some("atlas-map frame"),
            entries: &[
                uniform_entry(0, false, both),
                rune_gpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: Stage::FRAGMENT,
                    count: None,
                    ty: rune_gpu::BindingType::Texture {
                        sample_type: rune_gpu::TextureSampleType::Float { filterable: true },
                        view_dimension: rune_gpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                },
                rune_gpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: Stage::FRAGMENT,
                    count: None,
                    ty: rune_gpu::BindingType::Sampler(rune_gpu::SamplerBindingType::Filtering),
                },
                texture_entry(3),
                texture_entry(4),
            ],
        });
        let draw_layout = device.create_bind_group_layout(&rune_gpu::BindGroupLayoutDescriptor {
            label: Some("atlas-map draw"),
            entries: &[uniform_entry(0, true, both)],
        });
        let layout = device.create_pipeline_layout(&rune_gpu::PipelineLayoutDescriptor {
            label: Some("atlas-map"),
            bind_group_layouts: &[Some(&frame_layout), Some(&draw_layout)],
            immediate_size: 0,
        });
        let pipeline =
            |entry: &str, buffers: &[Option<rune_gpu::VertexBufferLayout<'_>>], depth: bool| {
                let (vs, fs) = (format!("{entry}_vs"), format!("{entry}_fs"));
                device.create_render_pipeline(&rune_gpu::RenderPipelineDescriptor {
                    label: Some(entry),
                    layout: Some(&layout),
                    vertex: rune_gpu::VertexState {
                        module: &module,
                        entry_point: Some(&vs),
                        compilation_options: Default::default(),
                        buffers,
                    },
                    fragment: Some(rune_gpu::FragmentState {
                        module: &module,
                        entry_point: Some(&fs),
                        compilation_options: Default::default(),
                        targets: &[Some(rune_gpu::ColorTargetState {
                            format: OFFSCREEN_FORMAT,
                            blend: Some(PREMULTIPLIED),
                            write_mask: rune_gpu::ColorWrites::ALL,
                        })],
                    }),
                    primitive: rune_gpu::PrimitiveState::default(),
                    depth_stencil: Some(rune_gpu::DepthStencilState {
                        format: DEPTH_FORMAT,
                        depth_write_enabled: Some(depth),
                        depth_compare: Some(if depth {
                            rune_gpu::CompareFunction::LessEqual
                        } else {
                            rune_gpu::CompareFunction::Always
                        }),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: rune_gpu::MultisampleState {
                        count: SAMPLES,
                        ..Default::default()
                    },
                    multiview_mask: None,
                    cache: None,
                })
            };
        use rune_gpu::VertexFormat as F;
        let instance = rune_gpu::VertexStepMode::Instance;
        let fill_attrs = [attr(F::Float32x2, 0, 0)];
        let building_attrs = [
            attr(F::Float32x2, 0, 0),
            attr(F::Float32, 8, 1),
            attr(F::Float32x2, 12, 2),
        ];
        let line_attrs = [attr(F::Float32x2, 0, 0), attr(F::Float32x2, 8, 1)];
        let point_attrs = [
            attr(F::Float32x2, 0, 0),
            attr(F::Unorm8x4, 8, 1),
            attr(F::Uint32, 12, 2),
        ];
        let state_attrs = [attr(F::Uint32, 0, 3)];
        let mark_attrs = [
            attr(F::Float32x2, 0, 0),
            attr(F::Float32, 8, 1),
            attr(F::Uint32, 12, 2),
            attr(F::Float32x4, 16, 3),
        ];
        let vb = |stride, step_mode, attributes| {
            Some(rune_gpu::VertexBufferLayout {
                array_stride: stride,
                step_mode,
                attributes,
            })
        };
        let fill = pipeline(
            "fill",
            &[vb(8, rune_gpu::VertexStepMode::Vertex, &fill_attrs)],
            false,
        );
        let water = pipeline("water", &[], false);
        let building = pipeline(
            "building",
            &[vb(20, rune_gpu::VertexStepMode::Vertex, &building_attrs)],
            true,
        );
        let line = pipeline("line", &[vb(16, instance, &line_attrs)], false);
        let point = pipeline(
            "point",
            &[
                vb(16, instance, &point_attrs),
                vb(4, instance, &state_attrs),
            ],
            false,
        );
        let mark = pipeline("mark", &[vb(32, instance, &mark_attrs)], false);
        let frame_buf = buffer(device, "atlas-map frame", 256, B::UNIFORM | B::COPY_DST);
        let draw_buf = buffer(
            device,
            "atlas-map draws",
            DRAW_STRIDE * MAX_DRAWS as u64,
            B::UNIFORM | B::COPY_DST,
        );
        let group = |layout: &rune_gpu::BindGroupLayout, buf: &rune_gpu::Buffer, size: u64| {
            device.create_bind_group(&rune_gpu::BindGroupDescriptor {
                label: None,
                layout,
                entries: &[rune_gpu::BindGroupEntry {
                    binding: 0,
                    resource: rune_gpu::BindingResource::Buffer(rune_gpu::BufferBinding {
                        buffer: buf,
                        offset: 0,
                        size: rune_gpu::BufferSize::new(size),
                    }),
                }],
            })
        };
        let draw_group = group(&draw_layout, &draw_buf, 64);
        let blank = device
            .create_texture(&rune_gpu::TextureDescriptor {
                label: Some("atlas-map blank"),
                size: rune_gpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: rune_gpu::TextureDimension::D2,
                format: rune_gpu::TextureFormat::Rgba8Unorm,
                usage: rune_gpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let shore_sampler = device.create_sampler(&rune_gpu::SamplerDescriptor {
            mag_filter: rune_gpu::FilterMode::Linear,
            min_filter: rune_gpu::FilterMode::Linear,
            address_mode_u: rune_gpu::AddressMode::ClampToEdge,
            address_mode_v: rune_gpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let frame_group = frame_bind_group(
            device,
            &frame_layout,
            &frame_buf,
            [&blank, &blank, &blank],
            &shore_sampler,
        );
        let paint_module = device.create_shader_module(rune_gpu::ShaderModuleDescriptor {
            label: Some("atlas-map paint"),
            source: rune_gpu::ShaderSource::Wgsl(PAINT_WGSL.into()),
        });
        let paint_layout = paint_bind_layout(device);
        let sampler = device.create_sampler(&rune_gpu::SamplerDescriptor {
            mag_filter: rune_gpu::FilterMode::Linear,
            min_filter: rune_gpu::FilterMode::Linear,
            ..Default::default()
        });
        let place = buffer(device, "atlas-map place", 16, B::UNIFORM | B::COPY_DST);
        Engine {
            fill,
            water,
            building,
            line,
            point,
            mark,
            frame_buf,
            draw_buf,
            frame_layout,
            frame_group,
            frame_bound: (0, 0),
            blank,
            shore_sampler,
            draw_group,
            paint_module,
            paint_layout,
            sampler,
            place,
        }
    }

    /// Binds the basemap's shore field and relief and the glyph atlas (when they change).
    pub fn bind_textures(&mut self, device: &rune_gpu::Device, scene: &SceneGpu) {
        let now = (scene.generation, scene.glyph_generation());
        if now != self.frame_bound {
            let map = scene.basemap();
            let shore = map.map_or(&self.blank, |b| &b.shore);
            let relief = map.map_or(&self.blank, |b| &b.relief);
            let glyphs = scene.glyph_view().unwrap_or(&self.blank);
            self.frame_group = frame_bind_group(
                device,
                &self.frame_layout,
                &self.frame_buf,
                [shore, relief, glyphs],
                &self.shore_sampler,
            );
            self.frame_bound = now;
        }
    }

    /// The paint pipeline for a pass's format; `encoded` for targets that blend in sRGB space.
    pub fn paint_pipeline(
        &self,
        device: &rune_gpu::Device,
        format: rune_gpu::TextureFormat,
        encoded: bool,
    ) -> rune_gpu::RenderPipeline {
        let layout = device.create_pipeline_layout(&rune_gpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&self.paint_layout)],
            immediate_size: 0,
        });
        let module = &self.paint_module;
        device.create_render_pipeline(&rune_gpu::RenderPipelineDescriptor {
            label: Some("atlas-map paint"),
            layout: Some(&layout),
            vertex: rune_gpu::VertexState {
                module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(rune_gpu::FragmentState {
                module,
                entry_point: Some(if encoded { "fs_encoded" } else { "fs_linear" }),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: rune_gpu::PrimitiveState {
                topology: rune_gpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        })
    }

    pub fn paint_group(
        &self,
        device: &rune_gpu::Device,
        view: &rune_gpu::TextureView,
    ) -> rune_gpu::BindGroup {
        device.create_bind_group(&rune_gpu::BindGroupDescriptor {
            label: Some("atlas-map paint"),
            layout: &self.paint_layout,
            entries: &[
                rune_gpu::BindGroupEntry {
                    binding: 0,
                    resource: rune_gpu::BindingResource::TextureView(view),
                },
                rune_gpu::BindGroupEntry {
                    binding: 1,
                    resource: rune_gpu::BindingResource::Sampler(&self.sampler),
                },
                rune_gpu::BindGroupEntry {
                    binding: 2,
                    resource: self.place.as_entire_binding(),
                },
            ],
        })
    }

    /// Writes the plan's uniforms and draws it into `msaa`, resolving into `resolved`.
    #[allow(clippy::too_many_arguments)]
    pub fn encode(
        &self,
        queue: &rune_gpu::Queue,
        encoder: &mut rune_gpu::CommandEncoder,
        msaa: &rune_gpu::TextureView,
        depth: &rune_gpu::TextureView,
        resolved: &rune_gpu::TextureView,
        plan: &Plan,
        scene: &SceneGpu,
    ) {
        queue.write_buffer(&self.frame_buf, 0, bytemuck::bytes_of(&plan.frame));
        let mut draws = vec![0u8; plan.draws.len() * DRAW_STRIDE as usize];
        for (i, d) in plan.draws.iter().enumerate() {
            let at = i * DRAW_STRIDE as usize;
            draws[at..at + std::mem::size_of_val(&d.uniform)]
                .copy_from_slice(bytemuck::bytes_of(&d.uniform));
        }
        if !draws.is_empty() {
            queue.write_buffer(&self.draw_buf, 0, &draws);
        }
        let [r, g, b, _] = plan.clear;
        let mut pass = encoder.begin_render_pass(&rune_gpu::RenderPassDescriptor {
            label: Some("atlas-map"),
            color_attachments: &[Some(rune_gpu::RenderPassColorAttachment {
                view: msaa,
                depth_slice: None,
                resolve_target: Some(resolved),
                ops: rune_gpu::Operations {
                    load: rune_gpu::LoadOp::Clear(rune_gpu::Color {
                        r: f64::from(r),
                        g: f64::from(g),
                        b: f64::from(b),
                        a: 1.0,
                    }),
                    store: rune_gpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(rune_gpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(rune_gpu::Operations {
                    load: rune_gpu::LoadOp::Clear(1.0),
                    store: rune_gpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.frame_group, &[]);
        for (i, d) in plan.draws.iter().enumerate() {
            pass.set_bind_group(1, &self.draw_group, &[(i as u64 * DRAW_STRIDE) as u32]);
            self.draw(&mut pass, &d.cmd, scene);
        }
    }

    fn draw(&self, pass: &mut rune_gpu::RenderPass<'_>, cmd: &Cmd, scene: &SceneGpu) {
        match *cmd {
            Cmd::Water => {
                pass.set_pipeline(&self.water);
                pass.draw(0..6, 0..1);
            }
            Cmd::Land | Cmd::Cover { .. } => {
                let Some(map) = scene.basemap() else { return };
                let (mesh, first, count) = match *cmd {
                    Cmd::Cover { first, count } => (&map.cover, first, count),
                    _ => (&map.land, 0, map.land.count),
                };
                pass.set_pipeline(&self.fill);
                pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                pass.set_index_buffer(mesh.indices.slice(..), rune_gpu::IndexFormat::Uint32);
                pass.draw_indexed(first..first + count, 0, 0..1);
            }
            Cmd::Buildings => {
                let Some(b) = scene.basemap().and_then(|m| m.buildings.as_ref()) else {
                    return;
                };
                pass.set_pipeline(&self.building);
                pass.set_vertex_buffer(0, b.vertices.slice(..));
                pass.set_index_buffer(b.indices.slice(..), rune_gpu::IndexFormat::Uint32);
                pass.draw_indexed(0..b.count, 0, 0..1);
            }
            Cmd::Lines { first, count } | Cmd::Outlines { first, count } => {
                let Some(map) = scene.basemap() else { return };
                let segments = match *cmd {
                    Cmd::Outlines { .. } => match map.buildings.as_ref() {
                        Some(b) => &b.outlines,
                        None => return,
                    },
                    _ => &map.segments,
                };
                pass.set_pipeline(&self.line);
                pass.set_vertex_buffer(0, segments.slice(..));
                pass.draw(0..6, first..first + count);
            }
            Cmd::Route { first, count } => {
                let Some(routes) = scene.route_buffers() else {
                    return;
                };
                pass.set_pipeline(&self.line);
                pass.set_vertex_buffer(0, routes.segments.slice(..));
                pass.draw(0..6, first..first + count);
            }
            Cmd::Points => {
                let Some(points) = scene.point_buffers() else {
                    return;
                };
                pass.set_pipeline(&self.point);
                pass.set_vertex_buffer(0, points.instances.slice(..));
                pass.set_vertex_buffer(1, points.state.slice(..));
                pass.draw(0..6, 0..points.count);
            }
            Cmd::Marks { count } => {
                let Some(marks) = scene.mark_buffer() else {
                    return;
                };
                pass.set_pipeline(&self.mark);
                pass.set_vertex_buffer(0, marks.slice(..));
                pass.draw(0..6, 0..count);
            }
        }
    }
}

fn frame_bind_group(
    device: &rune_gpu::Device,
    layout: &rune_gpu::BindGroupLayout,
    frame: &rune_gpu::Buffer,
    [shore, relief, glyphs]: [&rune_gpu::TextureView; 3],
    sampler: &rune_gpu::Sampler,
) -> rune_gpu::BindGroup {
    device.create_bind_group(&rune_gpu::BindGroupDescriptor {
        label: Some("atlas-map frame"),
        layout,
        entries: &[
            rune_gpu::BindGroupEntry {
                binding: 0,
                resource: frame.as_entire_binding(),
            },
            rune_gpu::BindGroupEntry {
                binding: 1,
                resource: rune_gpu::BindingResource::TextureView(shore),
            },
            rune_gpu::BindGroupEntry {
                binding: 2,
                resource: rune_gpu::BindingResource::Sampler(sampler),
            },
            rune_gpu::BindGroupEntry {
                binding: 3,
                resource: rune_gpu::BindingResource::TextureView(relief),
            },
            rune_gpu::BindGroupEntry {
                binding: 4,
                resource: rune_gpu::BindingResource::TextureView(glyphs),
            },
        ],
    })
}

fn texture_entry(binding: u32) -> rune_gpu::BindGroupLayoutEntry {
    rune_gpu::BindGroupLayoutEntry {
        binding,
        visibility: Stage::FRAGMENT,
        count: None,
        ty: rune_gpu::BindingType::Texture {
            sample_type: rune_gpu::TextureSampleType::Float { filterable: true },
            view_dimension: rune_gpu::TextureViewDimension::D2,
            multisampled: false,
        },
    }
}

fn paint_bind_layout(device: &rune_gpu::Device) -> rune_gpu::BindGroupLayout {
    let entry = |binding, visibility, ty| rune_gpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    };
    device.create_bind_group_layout(&rune_gpu::BindGroupLayoutDescriptor {
        label: Some("atlas-map paint"),
        entries: &[
            entry(
                0,
                Stage::FRAGMENT,
                rune_gpu::BindingType::Texture {
                    sample_type: rune_gpu::TextureSampleType::Float { filterable: true },
                    view_dimension: rune_gpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                1,
                Stage::FRAGMENT,
                rune_gpu::BindingType::Sampler(rune_gpu::SamplerBindingType::Filtering),
            ),
            entry(
                2,
                Stage::VERTEX,
                rune_gpu::BindingType::Buffer {
                    ty: rune_gpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
        ],
    })
}
