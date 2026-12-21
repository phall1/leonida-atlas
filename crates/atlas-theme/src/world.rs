//! The 3D world's palette: albedos and light colours for terrain, water, roads, buildings and
//! trees, the sky's keyframes by sun elevation, and the haze.
//!
//! Every colour is **linear-light RGB with alpha 1** (`[r, g, b, 1.0]`), as the shaders multiply
//! it by the sun and sky light. Lights (lit windows, headlights, street lights) and sky keys may
//! exceed 1 (HDR). In the theme file each is `[r, g, b]`. Pairs (`[lo, hi]`) are the two ends a
//! shader mixes between by noise or a seed.

use serde::{Deserialize, Deserializer};

/// A linear-light colour, alpha 1.
pub type Linear = [f32; 4];

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct WorldPalette {
    pub water: WorldWater,
    pub terrain: Terrain,
    pub roads: WorldRoads,
    pub buildings: Buildings,
    pub trees: Trees,
    /// Sky keyframes by sun elevation, night to noon.
    pub sky: [SkyKey; 7],
    pub fog: Fog,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldWater {
    #[serde(deserialize_with = "one")]
    pub shallow: Linear,
    #[serde(deserialize_with = "one")]
    pub deep: Linear,
}

/// Ground albedos by land class.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Terrain {
    /// Vegetation: open scrub, forest canopy, and city lawns.
    #[serde(deserialize_with = "pair")]
    pub scrub: [Linear; 2],
    #[serde(deserialize_with = "pair")]
    pub canopy: [Linear; 2],
    #[serde(deserialize_with = "one")]
    pub lawn: Linear,
    #[serde(deserialize_with = "pair")]
    pub wetland: [Linear; 2],
    /// City ground (paving).
    #[serde(deserialize_with = "pair")]
    pub urban: [Linear; 2],
    /// Beach sand: dry, then wet at the waterline.
    #[serde(deserialize_with = "pair")]
    pub sand: [Linear; 2],
    /// Bare rock on steep slopes.
    #[serde(deserialize_with = "pair")]
    pub rock: [Linear; 2],
    /// City lights at night seen from above: warm (most), cool.
    #[serde(deserialize_with = "pair")]
    pub city_lights: [Linear; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct WorldRoads {
    #[serde(deserialize_with = "one")]
    pub street: Linear,
    #[serde(deserialize_with = "one")]
    pub highway: Linear,
    /// Dirt tracks.
    #[serde(deserialize_with = "one")]
    pub track: Linear,
    /// Bridge decks' sides and pillars.
    #[serde(deserialize_with = "one")]
    pub structure: Linear,
    /// Centre lines (yellow) and edge and lane lines (white).
    #[serde(deserialize_with = "one")]
    pub centre_line: Linear,
    #[serde(deserialize_with = "one")]
    pub edge_line: Linear,
    /// Cars by day, the two ends of the paint range.
    #[serde(deserialize_with = "pair")]
    pub car_paint: [Linear; 2],
    /// Cars by night (HDR).
    #[serde(deserialize_with = "one")]
    pub tail_light: Linear,
    #[serde(deserialize_with = "one")]
    pub head_light: Linear,
    /// Sodium street lights (HDR-scaled by the shader).
    #[serde(deserialize_with = "one")]
    pub street_light: Linear,
}

/// Building facades. Footprints and heights are data; this is only how they are painted.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Buildings {
    /// Stucco and concrete wall tones, picked per building by its seed.
    #[serde(deserialize_with = "four")]
    pub walls: [Linear; 4],
    #[serde(deserialize_with = "pair")]
    pub roof: [Linear; 2],
    /// Behind the glass.
    #[serde(deserialize_with = "one")]
    pub interior: Linear,
    /// The tint on the sky's reflection in the glass.
    #[serde(deserialize_with = "one")]
    pub glass: Linear,
    /// A lit window at night.
    #[serde(deserialize_with = "one")]
    pub lit_window: Linear,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Trees {
    #[serde(deserialize_with = "one")]
    pub palm_trunk: Linear,
    #[serde(deserialize_with = "pair")]
    pub palm_frond: [Linear; 2],
    #[serde(deserialize_with = "one")]
    pub trunk: Linear,
    #[serde(deserialize_with = "one")]
    pub canopy: Linear,
}

/// The sky at one sun elevation. Between keys, interpolate with a smoothstep on elevation.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkyKey {
    /// Sun elevation, degrees.
    pub elevation: f32,
    /// The sun's (or moon's) light, the zenith, the horizon and the ambient, all HDR linear.
    #[serde(deserialize_with = "one")]
    pub light: Linear,
    #[serde(deserialize_with = "one")]
    pub zenith: Linear,
    #[serde(deserialize_with = "one")]
    pub horizon: Linear,
    #[serde(deserialize_with = "one")]
    pub ambient: Linear,
    pub exposure: f32,
}

/// Aerial perspective: the colour fades toward lit air (`horizon × h + ambient × a`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Fog {
    /// Metres of sea-level air for one unit of optical depth (the density is its inverse).
    pub distance: f32,
    /// The haze halves every `scale_height × ln 2` metres up.
    pub scale_height: f32,
    pub horizon: f32,
    pub ambient: f32,
    /// The most the haze ever covers.
    pub max: f32,
}

impl Fog {
    /// Haze per metre at sea level.
    pub fn density(&self) -> f32 {
        1.0 / self.distance
    }
}

impl WorldPalette {
    /// The sky between keys at `elevation` degrees (smoothstep between the bracketing keys,
    /// clamped to the first and last).
    pub fn sky_at(&self, elevation: f32) -> SkyKey {
        let i = (0..self.sky.len() - 2)
            .find(|&i| elevation <= self.sky[i + 1].elevation)
            .unwrap_or(self.sky.len() - 2);
        let (a, b) = (self.sky[i], self.sky[i + 1]);
        let t = smoothstep(
            a.elevation,
            b.elevation,
            elevation.clamp(a.elevation, b.elevation),
        );
        let mix = |x: Linear, y: Linear| std::array::from_fn(|k| x[k] + (y[k] - x[k]) * t);
        SkyKey {
            elevation,
            light: mix(a.light, b.light),
            zenith: mix(a.zenith, b.zenith),
            horizon: mix(a.horizon, b.horizon),
            ambient: mix(a.ambient, b.ambient),
            exposure: a.exposure + (b.exposure - a.exposure) * t,
        }
    }

    /// Range problems: negative or non-finite colours, unordered sky keys, a non-positive haze.
    pub(crate) fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !self
            .colors()
            .iter()
            .flatten()
            .all(|c| c.is_finite() && *c >= 0.0)
        {
            out.push("world colours must be finite and not negative".to_owned());
        }
        if !self.sky.windows(2).all(|w| w[0].elevation < w[1].elevation) {
            out.push("world.sky keys must rise in elevation".to_owned());
        }
        let f = self.fog;
        if !(f.distance > 0.0 && f.scale_height > 0.0 && (0.0..=1.0).contains(&f.max)) {
            out.push(
                "world.fog: distance and scaleHeight must be positive, max within 0..1".to_owned(),
            );
        }
        out
    }

    fn colors(&self) -> Vec<Linear> {
        let (t, r, b, tr) = (self.terrain, self.roads, self.buildings, self.trees);
        let mut all = vec![
            self.water.shallow,
            self.water.deep,
            t.lawn,
            r.street,
            r.highway,
            r.track,
            r.structure,
            r.centre_line,
            r.edge_line,
            r.tail_light,
            r.head_light,
            r.street_light,
        ];
        all.extend([
            b.interior,
            b.glass,
            b.lit_window,
            tr.palm_trunk,
            tr.trunk,
            tr.canopy,
        ]);
        all.extend(
            [
                t.scrub,
                t.canopy,
                t.wetland,
                t.urban,
                t.sand,
                t.rock,
                t.city_lights,
                r.car_paint,
                b.roof,
                tr.palm_frond,
            ]
            .concat(),
        );
        all.extend(b.walls);
        all.extend(
            self.sky
                .iter()
                .flat_map(|k| [k.light, k.zenith, k.horizon, k.ambient]),
        );
        all
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn rgba([r, g, b]: [f32; 3]) -> Linear {
    [r, g, b, 1.0]
}

fn one<'de, D: Deserializer<'de>>(d: D) -> Result<Linear, D::Error> {
    <[f32; 3]>::deserialize(d).map(rgba)
}

fn pair<'de, D: Deserializer<'de>>(d: D) -> Result<[Linear; 2], D::Error> {
    <[[f32; 3]; 2]>::deserialize(d).map(|p| p.map(rgba))
}

fn four<'de, D: Deserializer<'de>>(d: D) -> Result<[Linear; 4], D::Error> {
    <[[f32; 3]; 4]>::deserialize(d).map(|p| p.map(rgba))
}
