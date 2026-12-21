//! Colours as the theme writes them: sRGB channels in 0..=1, straight alpha.

/// An sRGB colour with straight alpha, each channel in `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    /// An opaque colour from `0xRRGGBB`.
    pub const fn hex(rgb: u32) -> Rgba {
        Rgba::hexa(rgb, 1.0)
    }

    /// A colour from `0xRRGGBB` and an alpha.
    pub const fn hexa(rgb: u32, a: f32) -> Rgba {
        Rgba {
            r: channel(rgb, 16),
            g: channel(rgb, 8),
            b: channel(rgb, 0),
            a,
        }
    }

    /// A colour from 0-255 channels (the theme's `rgb(…)` notation) and an alpha.
    pub const fn rgb(r: f32, g: f32, b: f32, a: f32) -> Rgba {
        Rgba {
            r: r / 255.0,
            g: g / 255.0,
            b: b / 255.0,
            a,
        }
    }

    pub const fn with_alpha(self, a: f32) -> Rgba {
        Rgba { a, ..self }
    }

    /// `self` at `opacity`, flattened over an opaque `under` (the theme's `over`): roads draw
    /// opaque so a stroke never beads where segments join.
    pub fn over(self, opacity: f32, under: Rgba) -> Rgba {
        let mix = |top: f32, bottom: f32| top * opacity + bottom * (1.0 - opacity);
        Rgba {
            r: mix(self.r, under.r),
            g: mix(self.g, under.g),
            b: mix(self.b, under.b),
            a: 1.0,
        }
    }

    /// Linear-light channels with straight alpha, for the GPU.
    pub fn linear(self) -> [f32; 4] {
        [
            to_linear(self.r),
            to_linear(self.g),
            to_linear(self.b),
            self.a,
        ]
    }

    /// Linear-light channels, premultiplied by alpha.
    pub fn premultiplied(self) -> [f32; 4] {
        let [r, g, b, a] = self.linear();
        [r * a, g * a, b * a, a]
    }

    /// sRGB-encoded bytes, for compact per-instance colours.
    pub fn bytes(self) -> [u8; 4] {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [q(self.r), q(self.g), q(self.b), q(self.a)]
    }

    /// The colour for Rune text and shapes.
    pub fn rune(self) -> rune::Color {
        let [r, g, b, a] = self.bytes();
        rune::Color::srgba_u8(r, g, b, a)
    }
}

const fn channel(rgb: u32, shift: u32) -> f32 {
    ((rgb >> shift) & 0xff) as f32 / 255.0
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_reads_channels_in_order() {
        let c = Rgba::hex(0xff8000);
        assert_eq!((c.r, c.g, c.b, c.a), (1.0, 128.0 / 255.0, 0.0, 1.0));
    }

    #[test]
    fn over_flattens_onto_the_land() {
        let land = Rgba::hex(0x000000);
        let road = Rgba::hex(0xffffff).over(0.5, land);
        assert!((road.r - 0.5).abs() < 1e-6 && road.a == 1.0);
    }

    #[test]
    fn linear_is_darker_than_encoded_mid_grey() {
        assert!(Rgba::hex(0x808080).linear()[0] < 0.25);
    }
}
