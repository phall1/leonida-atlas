//! A frame's draws, decided on the CPU from the camera and the palette: a few dozen commands,
//! each with its colour and width. Geometry never changes per frame; only these uniforms do.

use bytemuck::{Pod, Zeroable};

use super::upload::SceneGpu;
use crate::basemap::{Cover, LineClass};
use crate::camera::{Camera, Projector};
use crate::color::Rgba;
use crate::model::MapModel;
use crate::style::{self, LineStyle};

/// The most draws a frame may make (the size of the draw uniform buffer).
pub const MAX_DRAWS: usize = 64;

/// `map.wgsl`'s `Frame`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct FrameUniform {
    pub vp: [f32; 16],
    pub viewport: [f32; 2],
    pub dpr: f32,
    pub zoom: f32,
    pub layers: u32,
    pub early: u32,
    pub dim: f32,
    pub dist: f32,
    pub plate: [f32; 4],
    pub edge: [f32; 4],
    pub rim: [f32; 4],
    pub shadow: [f32; 4],
    pub selection: [f32; 4],
    /// The shore field's box: min x, min y, 1 / width, 1 / height (metres from the origin).
    pub shore: [f32; 4],
    /// The relief's box, the same way.
    pub relief_box: [f32; 4],
    /// Relief strength, unused, buildings' fade, walls' rise.
    pub params: [f32; 4],
    /// Glyph atlas columns and rows, CSS px per metre, unused.
    pub glyphs: [f32; 4],
}

/// `map.wgsl`'s `Draw`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct DrawUniform {
    pub color: [f32; 4],
    pub extra: [f32; 4],
    pub width: f32,
    pub dash: f32,
    /// A line's shift on screen, device px (right, down).
    pub offset: [f32; 2],
    /// Lines: x is the edge's softness in device px.
    pub more: [f32; 4],
}

/// What to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    Water,
    Land,
    Cover {
        first: u32,
        count: u32,
    },
    /// Segment instances of one line class.
    Lines {
        first: u32,
        count: u32,
    },
    /// Building outlines (segments in `BuildingsGpu::outlines`).
    Outlines {
        first: u32,
        count: u32,
    },
    /// Roofs and walls.
    Buildings,
    /// Segment instances of one route (`SceneGpu::route_buffers`).
    Route {
        first: u32,
        count: u32,
    },
    Points,
    Marks {
        count: u32,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Draw {
    pub cmd: Cmd,
    pub uniform: DrawUniform,
}

pub struct Plan {
    pub frame: FrameUniform,
    pub clear: [f32; 4],
    pub draws: Vec<Draw>,
}

impl Plan {
    pub fn new(model: &MapModel, camera: &Camera, dpr: f64, scene: &SceneGpu) -> Plan {
        let s = &model.scene;
        let pal = &s.palette;
        let origin = s.basemap.as_ref().map_or((0.0, 0.0), |b| b.origin);
        let projector = Projector::new(camera, origin);
        let frame = FrameUniform {
            vp: projector.matrix_f32(),
            viewport: [(camera.width * dpr) as f32, (camera.height * dpr) as f32],
            dpr: dpr as f32,
            zoom: camera.zoom as f32,
            layers: s.layers,
            early: s.early,
            dim: if s.dim { 0.16 } else { 1.0 },
            dist: camera.distance() as f32,
            plate: pal.plate.premultiplied(),
            edge: pal.edge.premultiplied(),
            rim: pal.rim.premultiplied(),
            shadow: pal.shadow.premultiplied(),
            selection: pal.selection.premultiplied(),
            shore: scene
                .basemap()
                .map_or([0.0, 0.0, 0.0, 0.0], |b| b.shore_box),
            relief_box: scene.basemap().map_or([0.0; 4], |b| b.relief_box),
            params: [
                pal.relief * style::relief_strength(camera.zoom) as f32,
                0.0,
                style::building_fade(camera.zoom) as f32,
                style::building_rise(camera.pitch) as f32,
            ],
            glyphs: {
                let (cols, rows) = scene.glyph_grid();
                [cols as f32, rows as f32, camera.scale() as f32, 0.0]
            },
        };
        let mut plan = Plan {
            frame,
            clear: pal.water.linear(),
            draws: Vec::with_capacity(MAX_DRAWS),
        };
        let srgb = |c: crate::color::Rgba| [c.r, c.g, c.b, 1.0];
        plan.push(
            Cmd::Water,
            DrawUniform {
                color: srgb(pal.shallows),
                extra: srgb(pal.water),
                more: srgb(pal.shoreline),
                width: pal.shoreline_strength,
                ..Default::default()
            },
        );
        if let Some(map) = scene.basemap() {
            plan.island(model, camera, dpr, map);
        }
        if let Some(routes) = scene.route_buffers() {
            plan.routes(model, camera.zoom, dpr, &routes.ranges);
        }
        if scene.points() > 0 {
            // The dots, then the blips over them.
            for pass in [0.0, 1.0] {
                plan.push(
                    Cmd::Points,
                    DrawUniform {
                        extra: [pass, 0.0, 0.0, 0.0],
                        ..Default::default()
                    },
                );
            }
        }
        let marks = scene.marks();
        if marks > 0 {
            plan.push(Cmd::Marks { count: marks }, DrawUniform::default());
        }
        plan
    }

    fn push(&mut self, cmd: Cmd, uniform: DrawUniform) {
        if self.draws.len() < MAX_DRAWS {
            self.draws.push(Draw { cmd, uniform });
        }
    }

    fn line(
        &mut self,
        map: &super::upload::BasemapGpu,
        class: LineClass,
        color: Rgba,
        alpha: f64,
        width_px: f64,
        dash_px: f64,
    ) {
        let (first, count) = map.lines[class.index()];
        if count == 0 || alpha <= 0.003 || width_px <= 0.0 {
            return;
        }
        let color = color.with_alpha(color.a * alpha as f32).premultiplied();
        self.push(
            Cmd::Lines { first, count },
            DrawUniform {
                color,
                width: width_px as f32,
                dash: dash_px as f32,
                ..Default::default()
            },
        );
    }

    /// Every route's casing, then every route's fill, so crossing routes join cleanly.
    fn routes(&mut self, model: &MapModel, zoom: f64, dpr: f64, ranges: &[(u32, u32)]) {
        let st = style::ROUTE;
        let width = st.width(zoom) * dpr;
        let casing = st.casing.map_or(0.0, |(extra, _)| extra) * dpr;
        let paints: Vec<_> = model
            .scene
            .routes
            .iter()
            .map(|l| l.paint.unwrap_or(model.scene.palette.route))
            .collect();
        let drawn = || {
            ranges
                .iter()
                .zip(&paints)
                .filter(|((_, count), _)| *count > 0)
        };
        for (&(first, count), paint) in drawn() {
            self.push(
                Cmd::Route { first, count },
                DrawUniform {
                    color: paint.casing.premultiplied(),
                    width: (width + casing) as f32,
                    ..Default::default()
                },
            );
        }
        for (&(first, count), paint) in drawn() {
            self.push(
                Cmd::Route { first, count },
                DrawUniform {
                    color: paint.color.premultiplied(),
                    width: width as f32,
                    ..Default::default()
                },
            );
        }
    }

    /// Land and cover (textured and lit by the relief), the coast, the roads from the least
    /// to the most important (each class's casing under its fill, so a main road's casing
    /// cuts the street it crosses), the bridges over them, then the buildings.
    fn island(
        &mut self,
        model: &MapModel,
        camera: &Camera,
        dpr: f64,
        map: &super::upload::BasemapGpu,
    ) {
        let pal = &model.scene.palette;
        let zoom = camera.zoom;
        self.push(
            Cmd::Land,
            DrawUniform {
                color: pal.land.premultiplied(),
                extra: [-1.0, 0.6, 1.0, 0.0],
                ..Default::default()
            },
        );
        for (i, class) in Cover::ALL.into_iter().enumerate() {
            let (first, count) = map.cover_ranges[i];
            if count > 0 {
                self.push(
                    Cmd::Cover { first, count },
                    DrawUniform {
                        color: pal.cover(class).premultiplied(),
                        extra: [i as f32, if pal.dark { 1.0 } else { 0.6 }, 1.0, 0.0],
                        ..Default::default()
                    },
                );
            }
        }
        let st = style::COAST;
        self.line(
            map,
            LineClass::Coast,
            pal.coast,
            st.appear(zoom),
            st.width(zoom) * dpr,
            0.0,
        );
        for (class, st, color) in [
            (LineClass::Path, style::PATH, pal.path),
            (LineClass::Track, style::TRACK, pal.track),
        ] {
            self.line(
                map,
                class,
                color,
                st.appear(zoom),
                st.width(zoom) * dpr,
                st.dash * dpr,
            );
        }
        for (class, st, paint) in [
            (LineClass::Minor, style::MINOR, pal.minor),
            (LineClass::Major, style::MAJOR, pal.major),
        ] {
            self.road(map, pal, class, st, paint, zoom, dpr);
        }
        // Bridges lie on the ground plane like the roads, so they go under the buildings: drawn
        // after them, a tilted view would paint them across the walls.
        self.bridges(map, pal, zoom, dpr);
        if let Some(b) = map.buildings.as_ref() {
            self.buildings(pal, camera, dpr, b.outline_count);
        }
    }

    /// A road class: its casing, a faint glow at night, then its fill, muted toward the land
    /// at the island's view.
    #[allow(clippy::too_many_arguments)]
    fn road(
        &mut self,
        map: &super::upload::BasemapGpu,
        pal: &crate::palette::MapPalette,
        class: LineClass,
        st: LineStyle,
        paint: crate::palette::RoadPaint,
        zoom: f64,
        dpr: f64,
    ) {
        if zoom < st.min_zoom - 0.4 {
            return;
        }
        let (width, appear) = (st.width(zoom), st.appear(zoom));
        let color = paint
            .color
            .over(style::road_strength(class, zoom) as f32, pal.land);
        if let Some((extra, _)) = st.casing {
            let fade = st.casing_fade(zoom);
            self.line(
                map,
                class,
                paint.casing,
                fade * appear,
                (width + extra * fade) * dpr,
                0.0,
            );
        }
        if let Some((factor, from)) = st.glow
            && pal.major_glow > 0.0
        {
            let glow = f64::from(pal.major_glow)
                * appear
                * style::smoothstep(from, from + 1.0, zoom)
                * (1.0 - style::smoothstep(14.0, 15.0, zoom));
            self.line(map, class, color, glow, width * factor * dpr, 0.0);
        }
        self.line(map, class, color, appear, width * dpr, st.dash * dpr);
    }

    /// Outlines and roofs and walls, faded in at the street view. Seen from straight above the
    /// outline goes over the roof (both lie flat); tilted, the walls hide it.
    fn buildings(
        &mut self,
        pal: &crate::palette::MapPalette,
        camera: &Camera,
        dpr: f64,
        outlines: u32,
    ) {
        let fade = style::building_fade(camera.zoom) as f32;
        if fade <= 0.003 {
            return;
        }
        let rise = style::building_rise(camera.pitch);
        let faded = |c: Rgba| c.with_alpha(c.a * fade).premultiplied();
        let outline = DrawUniform {
            color: faded(pal.building_edge),
            width: (0.9 * dpr) as f32,
            ..Default::default()
        };
        let body = DrawUniform {
            color: faded(pal.building),
            extra: faded(pal.building_edge),
            ..Default::default()
        };
        let lines = Cmd::Outlines {
            first: 0,
            count: outlines,
        };
        if rise > 0.5 {
            self.push(lines, outline);
            self.push(Cmd::Buildings, body);
        } else {
            self.push(Cmd::Buildings, body);
            self.push(lines, outline);
        }
    }

    /// Each bridge class: a soft shadow to the south-east, a casing, then the road again.
    fn bridges(
        &mut self,
        map: &super::upload::BasemapGpu,
        pal: &crate::palette::MapPalette,
        zoom: f64,
        dpr: f64,
    ) {
        let show = style::smoothstep(style::BRIDGE_ZOOM, style::BRIDGE_ZOOM + 0.5, zoom);
        if show <= 0.003 {
            return;
        }
        let (offset, soft) = style::bridge_shadow(zoom);
        let track = crate::palette::RoadPaint {
            color: pal.track,
            casing: pal.minor.casing,
        };
        for (class, st, paint) in [
            (LineClass::TrackBridge, style::TRACK, track),
            (LineClass::MinorBridge, style::MINOR, pal.minor),
            (LineClass::MajorBridge, style::MAJOR, pal.major),
        ] {
            let (first, count) = map.lines[class.index()];
            if count == 0 || zoom < st.min_zoom - 0.4 {
                continue;
            }
            let width = st.width(zoom);
            let appear = st.appear(zoom) * show;
            let casing = width + 1.2 + width * 0.18;
            // Tracks lift only a little: no shadow, or a footbridge reads as a flyover.
            let shadow = pal.shadow.with_alpha(0.3 * appear as f32).premultiplied();
            if class != LineClass::TrackBridge {
                self.push(
                    Cmd::Lines { first, count },
                    DrawUniform {
                        color: shadow,
                        width: ((casing + soft) * dpr) as f32,
                        offset: [(offset * 0.6 * dpr) as f32, (offset * dpr) as f32],
                        more: [(soft * dpr) as f32, 0.0, 0.0, 0.0],
                        ..Default::default()
                    },
                );
            }
            let color = paint
                .color
                .over(style::road_strength(class, zoom) as f32, pal.land);
            self.line(map, class, paint.casing, appear, casing * dpr, 0.0);
            self.line(map, class, color, appear, width * dpr, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniforms_match_the_shader_layout() {
        assert_eq!(std::mem::size_of::<FrameUniform>(), 240);
        assert_eq!(std::mem::size_of::<DrawUniform>(), 64);
    }

    #[test]
    fn routes_draw_every_casing_under_every_fill_and_skip_empty_ones() {
        use crate::palette::RoadPaint;
        use crate::scene::MapLine;
        let mut model = MapModel::default();
        let own = RoadPaint {
            color: Rgba::hex(0x00ff00),
            casing: Rgba::hex(0x000000),
        };
        model.scene.routes = vec![
            MapLine::route(vec![[0.0, 0.0], [1.0, 1.0]]),
            MapLine::route(vec![[0.0, 0.0]]),
            MapLine {
                paint: Some(own),
                ..MapLine::route(vec![[0.0, 0.0], [1.0, 1.0], [2.0, 0.0]])
            },
        ]
        .into();
        let mut plan = Plan {
            frame: FrameUniform::default(),
            clear: [0.0; 4],
            draws: Vec::new(),
        };
        plan.routes(&model, 14.0, 2.0, &[(0, 1), (1, 0), (1, 2)]);
        let cmds: Vec<Cmd> = plan.draws.iter().map(|d| d.cmd).collect();
        let (a, b) = (
            Cmd::Route { first: 0, count: 1 },
            Cmd::Route { first: 1, count: 2 },
        );
        assert_eq!(cmds, vec![a, b, a, b]);
        let pal = model.scene.palette;
        assert_eq!(
            plan.draws[0].uniform.color,
            pal.route.casing.premultiplied()
        );
        assert_eq!(plan.draws[2].uniform.color, pal.route.color.premultiplied());
        assert_eq!(plan.draws[3].uniform.color, own.color.premultiplied());
        let (casing, fill) = (plan.draws[0].uniform.width, plan.draws[2].uniform.width);
        assert!(
            (fill - (style::ROUTE.width(14.0) * 2.0) as f32).abs() < 1e-4,
            "device px at the zoom"
        );
        assert!(casing > fill);
    }
}
