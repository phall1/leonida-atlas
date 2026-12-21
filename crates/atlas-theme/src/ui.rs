//! A theme as the Rune UI uses it: typed colour tokens (`rune::Color`), type, radii, motion,
//! and a `rune::Theme` (name-keyed tokens) for code that looks colours up by name.

use rune::{Color, Family, TextStyle};

use crate::spec::{Radii, ThemeSpec, TypeSpec, UiTokens, Weights};

/// The UI colour tokens as `rune::Color` (linear sRGB, straight alpha). Translucent tokens are
/// authored for sRGB-space blending, as a browser composites them: paint them in a window that
/// blends in sRGB (Rune's default, `App::srgb_blend(true)`), or use [`crate::Theme::rune_theme`],
/// which re-solves them for linear blending.
pub type UiColors = UiTokens<Color>;

/// Faces, scale and weights, ready for Rune.
#[derive(Clone, Debug, PartialEq)]
pub struct Typography {
    /// CSS font stacks, as the theme gives them.
    pub display: String,
    pub text: String,
    /// The type scale, px, smallest first.
    pub scale: Vec<f32>,
    pub weights: Weights,
}

/// Which weight of the theme's three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Body,
    Emphasis,
    Display,
}

impl Typography {
    pub(crate) fn new(spec: &TypeSpec) -> Typography {
        Typography {
            display: spec.display.clone(),
            text: spec.text.clone(),
            scale: spec.scale.iter().map(|&px| px as f32).collect(),
            weights: spec.weights,
        }
    }

    /// The display face as a Rune family (a CSS family list; missing faces fall back to sans).
    pub fn display_family(&self) -> Family {
        Family::intern(&self.display)
    }

    /// The text face as a Rune family.
    pub fn text_family(&self) -> Family {
        Family::intern(&self.text)
    }

    /// The display face's own family, the first in its stack ("Atlas Display"): the family
    /// inside the theme's display font file, as Rune and the page's `@font-face` register it.
    pub fn display_face(&self) -> &str {
        first_family(&self.display)
    }

    /// The text face's own family ("Atlas Text"), as [`Typography::display_face`].
    pub fn text_face(&self) -> &str {
        first_family(&self.text)
    }

    /// The size at `step` on the scale (0 is smallest), clamped to the largest.
    pub fn size(&self, step: usize) -> f32 {
        self.scale[step.min(self.scale.len() - 1)]
    }

    pub fn weight(&self, weight: Weight) -> f32 {
        let w = match weight {
            Weight::Body => self.weights.body,
            Weight::Emphasis => self.weights.emphasis,
            Weight::Display => self.weights.display,
        };
        w as f32
    }

    /// Text face at `step` on the scale.
    pub fn text_style(&self, step: usize, weight: Weight) -> TextStyle {
        TextStyle::new(self.size(step), self.weight(weight)).family(self.text_family())
    }

    /// Display face at `step` on the scale, display weight.
    pub fn display_style(&self, step: usize) -> TextStyle {
        TextStyle::new(self.size(step), self.weight(Weight::Display)).family(self.display_family())
    }
}

/// The first family of a CSS font stack, unquoted.
fn first_family(stack: &str) -> &str {
    let first = stack.split(',').next().unwrap_or("").trim();
    first.trim_matches(|c| c == '"' || c == '\'')
}

/// Easing and durations.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// The easing's cubic Bézier control points `[x1, y1, x2, y2]`.
    pub ease: [f32; 4],
    /// Durations, ms.
    pub small_ms: f32,
    pub page_ms: f32,
    pub fade_ms: f32,
}

/// `cubic-bezier(x1, y1, x2, y2)` with `x1` and `x2` within 0..1.
pub fn parse_ease(css: &str) -> Option<[f32; 4]> {
    let inner = css
        .trim()
        .strip_prefix("cubic-bezier(")?
        .strip_suffix(')')?;
    let values: Vec<f32> = inner
        .split(',')
        .map(|p| p.trim().parse().ok())
        .collect::<Option<_>>()?;
    let points: [f32; 4] = values.try_into().ok()?;
    let x_ok = [points[0], points[2]]
        .iter()
        .all(|x| (0.0..=1.0).contains(x));
    (x_ok && points.iter().all(|v| v.is_finite())).then_some(points)
}

pub(crate) fn motion(spec: &ThemeSpec) -> Motion {
    let m = &spec.motion;
    Motion {
        ease: parse_ease(&m.ease).unwrap_or([0.25, 0.1, 0.25, 1.0]),
        small_ms: m.small as f32,
        page_ms: m.page as f32,
        fade_ms: m.fade as f32,
    }
}

/// `textSoft` → `text-soft`, `text2` → `text-2` (the CSS custom property names).
pub fn kebab(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    let mut prev_lower = false;
    for ch in name.chars() {
        if prev_lower && (ch.is_ascii_uppercase() || ch.is_ascii_digit()) {
            out.push('-');
        }
        prev_lower = ch.is_ascii_lowercase();
        out.push(ch.to_ascii_lowercase());
    }
    out
}

/// Every colour token by its CSS name (without `--`): the UI tokens (`text-soft`), the tones
/// (`tone-sage`) and the map's first-paint colours (`map-water`), as `#rrggbbaa`.
pub(crate) fn color_tokens(spec: &ThemeSpec) -> Vec<(String, String)> {
    let ui = spec
        .ui
        .entries()
        .into_iter()
        .map(|(k, c)| (kebab(k), c.to_hex8()));
    let tones = spec
        .tones
        .iter()
        .map(|(t, c)| (format!("tone-{t}"), c.to_hex8()));
    let m = &spec.map;
    let map = [
        ("map-water", m.water),
        ("map-land", m.land),
        ("map-urban", m.cover.urban),
        ("map-vegetation", m.cover.vegetation),
        ("map-road", m.shell.road),
    ];
    ui.chain(tones)
        .chain(map.into_iter().map(|(k, c)| (k.to_owned(), c.to_hex8())))
        .collect()
}

/// Every number token by its CSS name: `scale-0`…, `weight-body`…, `radius-sheet`…,
/// `motion-small`… (ms), `glyph-panel-stroke`, `glyph-map-stroke`.
pub(crate) fn number_tokens(spec: &ThemeSpec) -> Vec<(String, f64)> {
    let t = &spec.typography;
    let scale = t
        .scale
        .iter()
        .enumerate()
        .map(|(i, &px)| (format!("scale-{i}"), px));
    let Radii {
        sheet,
        panel,
        plate,
        tag,
    } = spec.radius;
    let fixed = [
        ("weight-body", t.weights.body),
        ("weight-emphasis", t.weights.emphasis),
        ("weight-display", t.weights.display),
        ("radius-sheet", f64::from(sheet)),
        ("radius-panel", f64::from(panel)),
        ("radius-plate", f64::from(plate)),
        ("radius-tag", f64::from(tag)),
        ("motion-small", spec.motion.small),
        ("motion-page", spec.motion.page),
        ("motion-fade", spec.motion.fade),
        ("glyph-panel-stroke", f64::from(spec.glyph.panel_stroke)),
        ("glyph-map-stroke", f64::from(spec.glyph.map_stroke)),
    ];
    scale
        .chain(fixed.into_iter().map(|(k, v)| (k.to_owned(), v)))
        .collect()
}

/// The theme in Rune's theme-file format (`rune::Theme::from_json`): one appearance section
/// (`dark` or `light`, by the scheme) holding [`color_tokens`], `numbers` holding
/// [`number_tokens`], and `blend: { mode: "srgb", over: "page" }` because the translucent tokens
/// are authored for sRGB blending over the page.
pub(crate) fn rune_theme_json(spec: &ThemeSpec) -> String {
    let colors: serde_json::Map<String, serde_json::Value> = color_tokens(spec)
        .into_iter()
        .map(|(k, v)| (k, v.into()))
        .collect();
    let numbers: serde_json::Map<String, serde_json::Value> = number_tokens(spec)
        .into_iter()
        .map(|(k, v)| (k, v.into()))
        .collect();
    let appearance = if spec.scheme.is_dark() {
        "dark"
    } else {
        "light"
    };
    let mut doc = serde_json::Map::new();
    doc.insert("name".into(), spec.name.clone().into());
    doc.insert(
        "blend".into(),
        serde_json::json!({ "mode": "srgb", "over": "page" }),
    );
    doc.insert(appearance.into(), colors.into());
    doc.insert("numbers".into(), numbers.into());
    serde_json::Value::Object(doc).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kebab_matches_the_css_names() {
        assert_eq!(kebab("textSoft"), "text-soft");
        assert_eq!(kebab("text2"), "text-2");
        assert_eq!(kebab("signalTextSoft"), "signal-text-soft");
        assert_eq!(kebab("page"), "page");
    }

    #[test]
    fn ease_parses_cubic_bezier_only() {
        assert_eq!(
            parse_ease("cubic-bezier(.2, .8, .2, 1)"),
            Some([0.2, 0.8, 0.2, 1.0])
        );
        assert_eq!(parse_ease("ease-in-out"), None);
        assert_eq!(parse_ease("cubic-bezier(1.2, 0, 0, 1)"), None);
        assert_eq!(parse_ease("cubic-bezier(0, 0, 1)"), None);
    }
}
