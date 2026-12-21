//! The colour values a theme may use, and the arithmetic on them.
//!
//! A theme colour is plain CSS: `#rrggbb`, or `rgb(r, g, b)` / `rgba(r, g, b, a)` with channels
//! 0-255 (fractions allowed, so a shader constant survives exactly). [`Rgba`] keeps it as
//! authored (sRGB bytes, straight alpha); the conversions give it to Rune and to the renderers.

use std::fmt;

use serde::{Deserialize, Deserializer};

/// A theme colour as authored: sRGB channels 0-255 (fractions allowed) and straight alpha 0-1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

/// A string that is not a theme colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorError(pub String);

impl fmt::Display for ColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "expected #rrggbb, rgb() or rgba(), got {:?}", self.0)
    }
}

impl std::error::Error for ColorError {}

impl Rgba {
    /// Parses `#rrggbb`, `rgb(r, g, b)` or `rgba(r, g, b, a)` (channels 0-255, alpha 0-1).
    pub fn parse(value: &str) -> Result<Rgba, ColorError> {
        parse_hex(value)
            .or_else(|| parse_func(value))
            .ok_or_else(|| ColorError(value.to_owned()))
    }

    /// The same colour, fully opaque.
    pub fn opaque(self) -> Rgba {
        Rgba { a: 1.0, ..self }
    }

    /// `#rrggbb`, channels rounded (alpha dropped).
    pub fn to_hex(self) -> String {
        let [r, g, b] = self.bytes();
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    /// `#rrggbbaa`, channels and alpha rounded to bytes.
    pub fn to_hex8(self) -> String {
        let a = (self.a * 255.0).round().clamp(0.0, 255.0) as u8;
        format!("{}{a:02x}", self.to_hex())
    }

    /// The channels rounded to bytes.
    pub fn bytes(self) -> [u8; 3] {
        [self.r, self.g, self.b].map(|c| c.round().clamp(0.0, 255.0) as u8)
    }

    /// `self` at `alpha` over `base`, as one opaque colour with byte channels (sRGB-space
    /// blending, as a browser does). Roads draw opaque: where two segments overlap (every
    /// join), a translucent stroke would darken into beads.
    pub fn over(self, alpha: f64, base: Rgba) -> Rgba {
        let ch = |a: f64, b: f64| (a * alpha + b * (1.0 - alpha)).round();
        Rgba {
            r: ch(self.r, base.r),
            g: ch(self.g, base.g),
            b: ch(self.b, base.b),
            a: 1.0,
        }
    }

    /// A translucent colour flattened onto an opaque one, as it is seen.
    pub fn flatten(self, base: Rgba) -> Rgba {
        self.rounded().over(self.a, base)
    }

    /// WCAG relative luminance of the colour's RGB (alpha ignored).
    pub fn luminance(self) -> f64 {
        0.2126 * wcag_linear(self.r) + 0.7152 * wcag_linear(self.g) + 0.0722 * wcag_linear(self.b)
    }

    /// WCAG contrast ratio of `self` on the opaque `bg`; a translucent `self` is flattened onto
    /// `bg` first.
    pub fn contrast(self, bg: Rgba) -> f64 {
        let front = self.flatten(bg).luminance();
        let back = bg.luminance();
        let (hi, lo) = if front > back {
            (front, back)
        } else {
            (back, front)
        };
        (hi + 0.05) / (lo + 0.05)
    }

    /// Linear-light RGB with straight alpha, each 0-1: what a shader writing to an `*Srgb`
    /// texture, or blending in linear light, wants.
    pub fn linear(self) -> [f32; 4] {
        let ch = |c: f64| srgb_decode(c / 255.0) as f32;
        [ch(self.r), ch(self.g), ch(self.b), self.a as f32]
    }

    /// sRGB-encoded RGB with straight alpha, each 0-1 (the CSS value divided by 255).
    pub fn srgb(self) -> [f32; 4] {
        let ch = |c: f64| (c / 255.0) as f32;
        [ch(self.r), ch(self.g), ch(self.b), self.a as f32]
    }

    /// As a `rune::Color` (linear sRGB, straight alpha), decoded by Rune's own transfer
    /// function so it equals `rune::hex` of the same `#rrggbb`.
    pub fn to_rune(self) -> rune::Color {
        let ch = |c: f64| rune::theme::srgb_decode((c / 255.0) as f32);
        rune::Color {
            r: ch(self.r),
            g: ch(self.g),
            b: ch(self.b),
            a: self.a as f32,
        }
    }

    fn rounded(self) -> Rgba {
        let [r, g, b] = self.bytes().map(f64::from);
        Rgba { r, g, b, a: 1.0 }
    }
}

impl fmt::Display for Rgba {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.a >= 1.0 {
            return f.write_str(&self.to_hex());
        }
        write!(f, "rgba({}, {}, {}, {})", self.r, self.g, self.b, self.a)
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Rgba::parse(&value).map_err(serde::de::Error::custom)
    }
}

/// Linear-light `[f32; 4]` back to sRGB-encoded 0-1 channels (alpha unchanged).
pub fn linear_to_srgb([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    let ch = |c: f32| srgb_encode(f64::from(c)) as f32;
    [ch(r), ch(g), ch(b), a]
}

/// The sRGB transfer function, encoded 0-1 to linear 0-1.
pub fn srgb_decode(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// The inverse sRGB transfer function, linear 0-1 to encoded 0-1.
pub fn srgb_encode(c: f64) -> f64 {
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// WCAG 2's linearisation (its 0.03928 threshold), for luminance only.
fn wcag_linear(c: f64) -> f64 {
    let v = c / 255.0;
    if v <= 0.03928 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn parse_hex(value: &str) -> Option<Rgba> {
    let digits = value.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(digits, 16).ok()?;
    let [_, r, g, b] = n.to_be_bytes().map(f64::from);
    Some(Rgba { r, g, b, a: 1.0 })
}

/// `rgb(r, g, b)` (exactly three numbers) or `rgba(r, g, b, a)` (exactly four).
fn parse_func(value: &str) -> Option<Rgba> {
    let (inner, want) = func_body(value)?;
    let parts: Vec<f64> = inner.split(',').map(number).collect::<Option<_>>()?;
    if parts.len() != want {
        return None;
    }
    let a = parts.get(3).copied().unwrap_or(1.0);
    let channels_ok = parts[..3].iter().all(|c| (0.0..=255.0).contains(c));
    (channels_ok && (0.0..=1.0).contains(&a)).then(|| Rgba {
        r: parts[0],
        g: parts[1],
        b: parts[2],
        a,
    })
}

/// The text between the parentheses, and how many numbers the function takes.
fn func_body(value: &str) -> Option<(&str, usize)> {
    let lower = value.get(..5).map(str::to_ascii_lowercase);
    let (rest, want) = match lower.as_deref() {
        Some("rgba(") => (&value[5..], 4),
        Some(p) if p.starts_with("rgb(") => (&value[4..], 3),
        _ => return None,
    };
    Some((rest.strip_suffix(')')?, want))
}

/// A plain decimal (digits and dots only, as the CSS the themes use), surrounding spaces allowed.
fn number(part: &str) -> Option<f64> {
    let s = part.trim();
    let plain = !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    plain.then(|| s.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_form() {
        assert_eq!(
            Rgba::parse("#0B1311").unwrap(),
            Rgba {
                r: 11.0,
                g: 19.0,
                b: 17.0,
                a: 1.0
            }
        );
        assert_eq!(Rgba::parse("rgb(20.4, 56.1, 56.1)").unwrap().g, 56.1);
        assert_eq!(Rgba::parse("rgba(241, 234, 220, .12)").unwrap().a, 0.12);
    }

    #[test]
    fn rejects_what_css_themes_may_not_use() {
        for bad in [
            "papayawhip",
            "#fff",
            "#0b131",
            "rgb(1, 2)",
            "rgb(1, 2, 3, .5)",
            "rgba(1, 2, 3)",
            "rgb(256, 0, 0)",
            "rgba(0, 0, 0, 1.5)",
            "rgb(-1, 0, 0)",
            "rgb(., 0, 0)",
        ] {
            assert!(Rgba::parse(bad).is_err(), "{bad} parsed");
        }
    }

    #[test]
    fn over_and_contrast_match_the_web() {
        let land = Rgba::parse("#1a211d").unwrap();
        assert_eq!(
            Rgba::parse("#34403b").unwrap().over(0.9, land).to_hex(),
            "#313d38"
        );
        let ratio = Rgba::parse("#ffffff")
            .unwrap()
            .contrast(Rgba::parse("#000000").unwrap());
        assert!((ratio - 21.0).abs() < 1e-9);
    }

    #[test]
    fn linear_round_trips_bytes() {
        let c = Rgba::parse("#c79a5b").unwrap();
        let back = linear_to_srgb(c.linear()).map(|v| (v * 255.0).round() as u8);
        assert_eq!(back[..3], [0xc7, 0x9a, 0x5b]);
    }
}
