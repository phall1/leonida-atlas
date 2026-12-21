//! Leonida Atlas themes: the look is data.
//!
//! A theme is one JSON file in `themes/`, embedded at compile time and listed in [`REGISTRY`].
//! [`Theme::all`] decodes and validates every one on first use: the schema ([`spec`]), the
//! ranges, and WCAG AA contrast ([`contrast`]). The tests hold every shipped theme to that, so
//! an invalid theme fails `cargo test`, not the app.
//!
//! What a theme gives:
//! - the UI: [`Theme::ui`] (`rune::Color` tokens), [`Theme::typography`], [`Theme::radii`],
//!   [`Theme::motion`], [`Theme::glyph`], and [`Theme::rune_theme_json`] (Rune's theme format;
//!   [`Theme::rune_theme`] with the `rune-theme` feature);
//! - category colours: [`Theme::tone`];
//! - the 2D map: [`Theme::map`] ([`MapPalette`], linear light, straight alpha);
//! - the 3D world: [`Theme::world`] ([`WorldPalette`], linear light, HDR allowed).
//!
//! To add a theme: copy `themes/night.json` to `themes/<id>.json`, set `id`, `name` and
//! `scheme`, change the values, add one line to [`REGISTRY`], and run `cargo gc test -p
//! atlas-theme`.

mod color;
pub mod contrast;
mod map;
pub mod spec;
mod tone;
mod ui;
mod world;

use std::fmt;
use std::sync::OnceLock;

pub use color::{ColorError, Rgba, linear_to_srgb, srgb_decode, srgb_encode};
pub use map::{MapPalette, MapRoads, Paint, Stroke};
pub use spec::{
    Cover, Glyph, LabelPaint, Labels, Places, Radii, Scheme, Shading, ThemeSpec, UiTokens, Weights,
};
pub use tone::{Tone, ToneMap, UnknownTone};
pub use ui::{Motion, Typography, UiColors, Weight, kebab, parse_ease};
pub use world::{
    Buildings, Fog, Linear, SkyKey, Terrain, Trees, WorldPalette, WorldRoads, WorldWater,
};

/// The theme a first visit gets, and the one the API's `color` fields come from.
pub const DEFAULT_THEME: &str = "night";
/// Where the web app keeps the choice (`localStorage`), and the query parameter that picks one.
pub const THEME_KEY: &str = "leonida-atlas:theme";
pub const THEME_PARAM: &str = "theme";

/// Every shipped theme: `(id, file)`. The id must equal the file's `id` and its file name.
pub const REGISTRY: &[(&str, &str)] = &[
    ("night", include_str!("../themes/night.json")),
    ("day", include_str!("../themes/day.json")),
    ("contrast", include_str!("../themes/contrast.json")),
];

/// A theme file that does not decode, is out of range, or misses WCAG AA.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeError {
    /// The registry id or file being read.
    pub theme: String,
    pub problems: Vec<String>,
}

impl fmt::Display for ThemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "theme {} is not valid: {}",
            self.theme,
            self.problems.join("; ")
        )
    }
}

impl std::error::Error for ThemeError {}

/// One theme, decoded, validated and resolved for Rune and the renderers.
#[derive(Clone, Debug)]
pub struct Theme {
    spec: ThemeSpec,
    ui: UiColors,
    tones: ToneMap<rune::Color>,
    typography: Typography,
    motion: Motion,
    map: MapPalette,
}

impl Theme {
    /// Decodes and validates one theme file. `label` names it in errors.
    pub fn parse(label: &str, json: &str) -> Result<Theme, ThemeError> {
        let fail = |problems: Vec<String>| ThemeError {
            theme: label.to_owned(),
            problems,
        };
        let spec: ThemeSpec = serde_json::from_str(json).map_err(|e| fail(vec![e.to_string()]))?;
        let mut problems = spec::validate(&spec);
        problems.extend(contrast::shortfalls(&spec).iter().map(ToString::to_string));
        if !problems.is_empty() {
            return Err(fail(problems));
        }
        Ok(Theme::resolve(spec))
    }

    fn resolve(spec: ThemeSpec) -> Theme {
        let map = MapPalette::new(
            &spec.map,
            &spec.tones,
            spec.ui.signal,
            spec.ui.on_signal,
            spec.glyph.map_stroke,
        );
        Theme {
            ui: spec.ui.map(Rgba::to_rune),
            tones: spec.tones.map(Rgba::to_rune),
            typography: Typography::new(&spec.typography),
            motion: ui::motion(&spec),
            map,
            spec,
        }
    }

    /// Every shipped theme: the default first, then by name (the order a picker shows).
    ///
    /// # Panics
    /// If a shipped theme is invalid; the crate's tests make sure none is.
    pub fn all() -> &'static [Theme] {
        static THEMES: OnceLock<Vec<Theme>> = OnceLock::new();
        THEMES.get_or_init(|| load(REGISTRY).unwrap_or_else(|e| panic!("{e}")))
    }

    /// The shipped theme with this id.
    pub fn by_id(id: &str) -> Option<&'static Theme> {
        Theme::all().iter().find(|t| t.id() == id)
    }

    /// The default theme ([`DEFAULT_THEME`]).
    pub fn fallback() -> &'static Theme {
        &Theme::all()[0]
    }

    /// The theme to start in: `requested` (`?theme=`) if it names a theme, else `saved` if it
    /// does, else the first light theme when the system prefers light, else the default.
    pub fn pick(
        requested: Option<&str>,
        saved: Option<&str>,
        prefers_light: bool,
    ) -> &'static Theme {
        let known = |id: Option<&str>| id.and_then(Theme::by_id);
        let light = || {
            Theme::all()
                .iter()
                .find(|t| t.scheme() == Scheme::Light)
                .filter(|_| prefers_light)
        };
        known(requested)
            .or_else(|| known(saved))
            .or_else(light)
            .unwrap_or_else(Theme::fallback)
    }

    pub fn id(&self) -> &str {
        &self.spec.id
    }

    pub fn name(&self) -> &str {
        &self.spec.name
    }

    pub fn scheme(&self) -> Scheme {
        self.spec.scheme
    }

    pub fn is_dark(&self) -> bool {
        self.spec.scheme.is_dark()
    }

    /// The theme as authored (CSS colours, sRGB bytes): for checks and exports.
    pub fn spec(&self) -> &ThemeSpec {
        &self.spec
    }

    /// The UI colour tokens.
    pub fn ui(&self) -> &UiColors {
        &self.ui
    }

    /// A category tone's colour in the UI (text, chips, legends).
    pub fn tone(&self, tone: Tone) -> rune::Color {
        self.tones.get(tone)
    }

    pub fn typography(&self) -> &Typography {
        &self.typography
    }

    pub fn radii(&self) -> Radii {
        self.spec.radius
    }

    pub fn motion(&self) -> Motion {
        self.motion
    }

    pub fn glyph(&self) -> Glyph {
        self.spec.glyph
    }

    /// The 2D map's palette.
    pub fn map(&self) -> &MapPalette {
        &self.map
    }

    /// The 3D world's palette.
    pub fn world(&self) -> &WorldPalette {
        &self.spec.world
    }

    /// The theme in Rune's theme-file format, for `rune::Theme::from_json(json, theme.is_dark())`:
    /// every colour token by its CSS name (`page`, `text-soft`, `tone-sage`, `map-water`), the
    /// numbers (`scale-0`, `weight-body`, `radius-sheet`, `motion-small`, `glyph-map-stroke`),
    /// and sRGB blend metadata over `page`.
    pub fn rune_theme_json(&self) -> String {
        ui::rune_theme_json(&self.spec)
    }

    /// The theme as a `rune::Theme`: name-keyed tokens whose translucent colours re-solve for a
    /// window that blends in linear light.
    #[cfg(feature = "rune-theme")]
    pub fn rune_theme(&self) -> rune::Theme {
        rune::Theme::from_json(&self.rune_theme_json(), self.is_dark())
            .unwrap_or_else(|e| panic!("theme {}: {e}", self.id()))
    }
}

/// Decodes every registered theme, checks each id against its file, and orders them.
fn load(registry: &[(&str, &str)]) -> Result<Vec<Theme>, ThemeError> {
    let mut themes = Vec::with_capacity(registry.len());
    for &(id, json) in registry {
        let theme = Theme::parse(id, json)?;
        if theme.id() != id {
            let problem = format!(
                "its id is {:?}; register it as {:?} in themes/{}.json",
                theme.id(),
                theme.id(),
                theme.id()
            );
            return Err(ThemeError {
                theme: id.to_owned(),
                problems: vec![problem],
            });
        }
        themes.push(theme);
    }
    let Some(first) = themes.iter().position(|t| t.id() == DEFAULT_THEME) else {
        return Err(ThemeError {
            theme: DEFAULT_THEME.to_owned(),
            problems: vec!["the default theme is missing from the registry".into()],
        });
    };
    let default = themes.remove(first);
    themes.sort_by(|a, b| a.name().cmp(b.name()));
    themes.insert(0, default);
    Ok(themes)
}
