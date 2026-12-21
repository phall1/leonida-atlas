//! The world's surface colours, linear RGB. The defaults are the three.js world's albedos
//! (`src/world/materials.ts`); the app maps its theme onto them (`atlas-theme`'s world palette).
//! Light and sky colours come from the time of day (`sky.holo`), not from here.

pub type Rgb = [f32; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldPalette {
    /// Dry scrub, from dark to light.
    pub scrub: [Rgb; 2],
    /// Forest canopy, shaded to lit.
    pub canopy: [Rgb; 2],
    /// Wetland, wet to dry.
    pub marsh: [Rgb; 2],
    pub lawn: Rgb,
    /// City ground (paving), dark to light.
    pub paving: [Rgb; 2],
    /// Beach sand, dry to wet.
    pub beach: [Rgb; 2],
    /// Bare rock on steep slopes, dark to light.
    pub rock: [Rgb; 2],
    /// Water: shallow and deep.
    pub shallow: Rgb,
    pub deep: Rgb,
    /// Building walls: warm, cool, sand and grey stucco.
    pub walls: [Rgb; 4],
    /// Roofs, dark to light.
    pub roof: [Rgb; 2],
    /// Room interiors behind glass.
    pub interior: Rgb,
    /// Lit windows at night.
    pub window_light: Rgb,
    /// Asphalt: streets and highways.
    pub asphalt: [Rgb; 2],
    pub dirt: Rgb,
    pub concrete: Rgb,
    /// Road markings: white and yellow.
    pub marking: Rgb,
    pub centre_line: Rgb,
    /// City lights at night: warm sodium and cool white.
    pub city_light: [Rgb; 2],
}

impl Default for WorldPalette {
    fn default() -> WorldPalette {
        WorldPalette {
            scrub: [[0.1, 0.12, 0.045], [0.2, 0.19, 0.08]],
            canopy: [[0.022, 0.06, 0.02], [0.06, 0.11, 0.035]],
            marsh: [[0.09, 0.1, 0.04], [0.035, 0.05, 0.04]],
            lawn: [0.07, 0.12, 0.04],
            paving: [[0.17, 0.165, 0.155], [0.27, 0.26, 0.24]],
            beach: [[0.62, 0.53, 0.38], [0.42, 0.35, 0.25]],
            rock: [[0.2, 0.18, 0.15], [0.33, 0.3, 0.26]],
            shallow: [0.05, 0.36, 0.34],
            deep: [0.003, 0.03, 0.065],
            walls: [
                [0.8, 0.77, 0.71],
                [0.74, 0.76, 0.78],
                [0.76, 0.7, 0.6],
                [0.6, 0.61, 0.62],
            ],
            roof: [[0.42, 0.42, 0.41], [0.56, 0.55, 0.53]],
            interior: [0.05, 0.065, 0.08],
            window_light: [1.0, 0.76, 0.46],
            asphalt: [[0.055, 0.056, 0.06], [0.1, 0.1, 0.097]],
            dirt: [0.2, 0.15, 0.09],
            concrete: [0.34, 0.33, 0.31],
            marking: [0.6, 0.6, 0.58],
            centre_line: [0.6, 0.42, 0.06],
            city_light: [[1.0, 0.5, 0.16], [0.85, 0.9, 1.0]],
        }
    }
}

/// Colours the shaders read, in this order (`PALETTE_SLOTS` vec4s).
pub const PALETTE_SLOTS: usize = 32;

impl WorldPalette {
    /// The palette as the shaders' uniform array, one colour per vec4.
    pub fn slots(&self) -> [[f32; 4]; PALETTE_SLOTS] {
        let list: [Rgb; 31] = [
            self.scrub[0],
            self.scrub[1],
            self.canopy[0],
            self.canopy[1],
            self.marsh[0],
            self.marsh[1],
            self.lawn,
            self.paving[0],
            self.paving[1],
            self.beach[0],
            self.beach[1],
            self.rock[0],
            self.rock[1],
            self.shallow,
            self.deep,
            self.walls[0],
            self.walls[1],
            self.walls[2],
            self.walls[3],
            self.roof[0],
            self.roof[1],
            self.interior,
            self.window_light,
            self.asphalt[0],
            self.asphalt[1],
            self.dirt,
            self.concrete,
            self.marking,
            self.centre_line,
            self.city_light[0],
            self.city_light[1],
        ];
        let mut out = [[0.0; 4]; PALETTE_SLOTS];
        for (slot, c) in out.iter_mut().zip(list) {
            *slot = [c[0], c[1], c[2], 1.0];
        }
        out
    }
}
