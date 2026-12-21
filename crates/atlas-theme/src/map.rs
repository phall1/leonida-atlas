//! The 2D map's palette: what the map renderer draws the island with in one theme.
//!
//! Every colour is **linear-light RGB with straight (unpremultiplied) alpha**, each 0-1, the
//! same space as `rune::Color`. Use [`crate::linear_to_srgb`] for a pipeline that wants
//! sRGB-encoded values. Line widths by zoom are the same in every theme and belong to the map
//! renderer, not here.

use crate::color::Rgba;
use crate::spec::{Cover, Labels, MapSpec, Places, Shading};
use crate::tone::{Tone, ToneMap};

/// A linear-light colour with straight alpha.
pub type Paint = [f32; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapPalette {
    pub water: Paint,
    /// The sea's shallows near land, and the soft light along the shoreline.
    pub shallows: Paint,
    pub shoreline: Paint,
    pub shoreline_strength: f32,
    /// The sky at the horizon when the map is tilted, and the fog far away.
    pub horizon: Paint,
    pub fog: Paint,
    pub land: Paint,
    /// Land cover classes over the land.
    pub cover: Cover<Paint>,
    /// Relief lighting: ambient plus diffuse times the light.
    pub shading: Shading,
    /// The coastline, translucent (its alpha is the theme's opacity).
    pub coast: Paint,
    pub roads: MapRoads,
    /// The route line (the signal) and its casing.
    pub route: Stroke,
    pub labels: Labels<Paint>,
    pub places: Places<Paint>,
    /// Place points by their category's tone.
    pub tones: ToneMap<Paint>,
    /// The signal (selection, "you", results) and text on it.
    pub signal: Paint,
    pub on_signal: Paint,
    /// Glyph stroke width on the map, in glyph units (24 grid).
    pub glyph_stroke: f32,
}

/// The road hierarchy. Fills are opaque, already flattened onto the land in sRGB as the web
/// map did, so overlapping segments never bead at the joins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapRoads {
    pub major: Stroke,
    /// The soft glow along major roads: its alpha (0 is none). Its colour is the major fill.
    pub major_glow: f32,
    pub minor: Stroke,
    pub track: Paint,
    pub path: Paint,
}

/// A line's fill and its casing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub fill: Paint,
    pub casing: Paint,
}

impl MapPalette {
    /// The colour of place points in `tone`.
    pub fn tone(&self, tone: Tone) -> Paint {
        self.tones.get(tone)
    }

    pub(crate) fn new(
        map: &MapSpec,
        tones: &ToneMap<Rgba>,
        signal: Rgba,
        on_signal: Rgba,
        glyph_stroke: f32,
    ) -> MapPalette {
        let lin = Rgba::linear;
        let r = &map.roads;
        let on_land = |color: Rgba, opacity: f64| {
            if opacity >= 1.0 {
                color
            } else {
                color.over(opacity, map.land)
            }
        };
        MapPalette {
            water: lin(map.water),
            shallows: lin(map.shallows),
            shoreline: lin(map.shoreline),
            shoreline_strength: map.shoreline_strength as f32,
            horizon: lin(map.horizon),
            fog: lin(map.fog),
            land: lin(map.land),
            cover: map.cover.map(lin),
            shading: map.shading,
            coast: lin(Rgba {
                a: map.coast.opacity,
                ..map.coast.color
            }),
            roads: MapRoads {
                major: Stroke {
                    fill: lin(on_land(r.major.color, r.major.opacity)),
                    casing: lin(r.major.casing),
                },
                major_glow: r.major.glow as f32,
                minor: Stroke {
                    fill: lin(on_land(r.minor.color, r.minor.opacity)),
                    casing: lin(r.minor.casing),
                },
                track: lin(on_land(r.track.color, r.track.opacity)),
                path: lin(on_land(r.path.color, r.path.opacity)),
            },
            route: Stroke {
                fill: lin(signal),
                casing: lin(map.route_casing),
            },
            labels: map.labels.map(lin),
            places: map.places.map(lin),
            tones: tones.map(lin),
            signal: lin(signal),
            on_signal: lin(on_signal),
            glyph_stroke,
        }
    }
}
