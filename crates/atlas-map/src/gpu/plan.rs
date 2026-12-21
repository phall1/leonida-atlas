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
pub const MAX_DRAWS: usize = 48;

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
}

/// `map.wgsl`'s `Draw`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct DrawUniform {
    pub color: [f32; 4],
    pub extra: [f32; 4],
    pub width: f32,
    pub dash: f32,
    pub pad: [f32; 2],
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
            plan.push(Cmd::Points, DrawUniform::default());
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

    /// Land, cover, coast, then every casing under every fill so crossings join cleanly.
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
                        ..Default::default()
                    },
                );
            }
        }
        let classes: [(LineClass, LineStyle, Rgba, Option<Rgba>); 5] = [
            (LineClass::Coast, style::COAST, pal.coast, None),
            (LineClass::Path, style::PATH, pal.path, None),
            (LineClass::Track, style::TRACK, pal.track, None),
            (
                LineClass::Minor,
                style::MINOR,
                pal.minor.color,
                Some(pal.minor.casing),
            ),
            (
                LineClass::Major,
                style::MAJOR,
                pal.major.color,
                Some(pal.major.casing),
            ),
        ];
        let shown = classes.iter().filter(|c| zoom >= c.1.min_zoom - 0.4);
        for &(class, st, _, casing) in shown.clone() {
            let (Some(casing), Some((extra, _))) = (casing, st.casing) else {
                continue;
            };
            let fade = st.casing_fade(zoom);
            self.line(
                map,
                class,
                casing,
                fade,
                (st.width(zoom) + extra * fade) * dpr,
                0.0,
            );
        }
        for &(class, st, color, _) in shown {
            let (width, appear) = (st.width(zoom), st.appear(zoom));
            if let Some((factor, _)) = st
                .glow
                .filter(|&(_, from)| zoom > from && pal.major_glow > 0.0)
            {
                self.line(
                    map,
                    class,
                    color,
                    f64::from(pal.major_glow) * appear,
                    width * factor * dpr,
                    0.0,
                );
            }
            self.line(map, class, color, appear, width * dpr, st.dash * dpr);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniforms_match_the_shader_layout() {
        assert_eq!(std::mem::size_of::<FrameUniform>(), 192);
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
