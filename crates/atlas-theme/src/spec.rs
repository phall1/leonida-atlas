//! The theme file schema: everything visual the app, the map and the world draw with, as
//! authored. A theme is one JSON file in `themes/`; [`crate::Theme::parse`] decodes it against
//! these types (unknown or missing keys are errors) and then checks the ranges ([`validate`]).

use serde::Deserialize;

use crate::color::Rgba;
use crate::tone::{ToneFile, ToneMap};
use crate::world::WorldPalette;

/// Light or dark: decides Rune's appearance and which theme a light-preferring system gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    Dark,
    Light,
}

impl Scheme {
    pub fn is_dark(self) -> bool {
        self == Scheme::Dark
    }
}

macro_rules! ui_tokens {
    ($($(#[$doc:meta])* $field:ident),* $(,)?) => {
        /// Semantic UI colours, one per role. In CSS each was `--<kebab-name>`
        /// (`text_soft` is `--text-soft`); [`UiTokens::entries`] gives the file's camelCase names.
        #[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
        #[serde(deny_unknown_fields, rename_all = "camelCase")]
        pub struct UiTokens<C> {
            $($(#[$doc])* pub $field: C,)*
        }

        impl<C: Copy> UiTokens<C> {
            /// The same tokens through `f`.
            pub fn map<D>(&self, mut f: impl FnMut(C) -> D) -> UiTokens<D> {
                UiTokens { $($field: f(self.$field),)* }
            }

            /// `(name, value)` for every token, names as the theme file spells them.
            pub fn entries(&self) -> Vec<(&'static str, C)> {
                vec![$((camel(stringify!($field)), self.$field),)*]
            }
        }
    };
}

ui_tokens! {
    /// The base: page, behind everything.
    page,
    /// Sheet and panels.
    sheet,
    /// Raised: inputs, pressed rows, secondary buttons.
    raised,
    raised_hover,
    /// Hairlines between rows and sections.
    rule,
    /// The sheet's lit top edge.
    lit,
    /// Faint dividers and hover washes.
    rule_soft,
    /// The sheet's handle, an off toggle.
    rule_strong,
    /// A focused input's border.
    rule_focus,
    /// An on toggle's border.
    rule_on,
    /// The empty part of a bar or a progress rule.
    track,
    /// Underlines on hover.
    underline,
    /// An unchecked found-check.
    control,
    /// The compass needle's south half.
    needle_tail,
    /// Text tiers, strongest first.
    text_strong,
    text,
    text2,
    text3,
    text_soft,
    /// Secondary text.
    muted,
    subtle,
    /// A layer that is off.
    faint,
    /// Link underlines in small print.
    decoration,
    /// Icons on HUD plates (the position pin).
    icon,
    /// The signal (DESIGN.md): the player's selection, route, position, what they asked for,
    /// one action per card, focus. The accent.
    signal,
    signal_hover,
    on_signal,
    /// A chip on a signal button.
    signal_wash,
    /// Text that reads as the signal on a dark plate (a route's distance).
    signal_text,
    signal_text_soft,
    /// "Found": a collectible marked, a requirement met.
    found,
    on_found,
    danger,
    alert,
    ok,
    callout,
    /// Verification status "unknown".
    unknown,
    shadow,
    shadow_strong,
    /// The low light at the screen's edges over the map.
    vignette,
}

/// `text_soft` → `textSoft`, `text2` → `text2`.
fn camel(snake: &'static str) -> &'static str {
    // The token names are fixed: spell the multi-word ones out rather than allocate.
    match snake {
        "raised_hover" => "raisedHover",
        "rule_soft" => "ruleSoft",
        "rule_strong" => "ruleStrong",
        "rule_focus" => "ruleFocus",
        "rule_on" => "ruleOn",
        "needle_tail" => "needleTail",
        "text_strong" => "textStrong",
        "text_soft" => "textSoft",
        "signal_hover" => "signalHover",
        "on_signal" => "onSignal",
        "signal_wash" => "signalWash",
        "signal_text" => "signalText",
        "signal_text_soft" => "signalTextSoft",
        "on_found" => "onFound",
        "shadow_strong" => "shadowStrong",
        other => other,
    }
}

/// Font stacks, the type scale and weights.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypeSpec {
    /// CSS font stacks (a Rune `Family::Named` takes a CSS family list as is).
    pub display: String,
    pub text: String,
    /// The type scale, px, smallest first.
    pub scale: Vec<f64>,
    pub weights: Weights,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weights {
    pub body: f64,
    pub emphasis: f64,
    pub display: f64,
}

/// Corner radii by object, px.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Radii {
    pub sheet: f32,
    pub panel: f32,
    pub plate: f32,
    pub tag: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotionSpec {
    /// A CSS easing: `cubic-bezier(x1, y1, x2, y2)`.
    pub ease: String,
    /// Durations, ms.
    pub small: f64,
    pub page: f64,
    pub fade: f64,
}

/// Glyph stroke widths in glyph units (24 grid): the panel's, and the map's.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Glyph {
    pub panel_stroke: f32,
    pub map_stroke: f32,
}

/// Land cover classes.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cover<C> {
    pub urban: C,
    pub vegetation: C,
    pub sand: C,
    pub wetland: C,
}

impl<C: Copy> Cover<C> {
    pub fn map<D>(&self, mut f: impl FnMut(C) -> D) -> Cover<D> {
        Cover {
            urban: f(self.urban),
            vegetation: f(self.vegetation),
            sand: f(self.sand),
            wetland: f(self.wetland),
        }
    }
}

/// Relief lighting of land and cover: ambient plus diffuse times the light.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shading {
    pub ambient: f32,
    pub diffuse: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineSpec {
    pub color: Rgba,
    pub opacity: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoadSpec {
    pub color: Rgba,
    pub opacity: f64,
    pub casing: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MajorRoadSpec {
    pub color: Rgba,
    pub opacity: f64,
    pub casing: Rgba,
    /// The soft glow along major roads (alpha; 0 is none).
    pub glow: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoadsSpec {
    pub major: MajorRoadSpec,
    pub minor: RoadSpec,
    pub track: LineSpec,
    pub path: LineSpec,
}

/// A label's fill and the halo it sits on.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelPaint<C> {
    pub color: C,
    pub halo: C,
}

/// Label classes, largest first.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Labels<C> {
    pub city: LabelPaint<C>,
    pub area: LabelPaint<C>,
    pub minor: LabelPaint<C>,
    pub place: LabelPaint<C>,
    /// A search result's label.
    pub result: LabelPaint<C>,
}

impl<C: Copy> Labels<C> {
    /// `(name, paint)` for every class.
    pub fn entries(&self) -> [(&'static str, LabelPaint<C>); 5] {
        [
            ("city", self.city),
            ("area", self.area),
            ("minor", self.minor),
            ("place", self.place),
            ("result", self.result),
        ]
    }

    pub fn map<D>(&self, mut f: impl FnMut(C) -> D) -> Labels<D> {
        let mut paint = |p: LabelPaint<C>| LabelPaint {
            color: f(p.color),
            halo: f(p.halo),
        };
        Labels {
            city: paint(self.city),
            area: paint(self.area),
            minor: paint(self.minor),
            place: paint(self.place),
            result: paint(self.result),
        }
    }
}

/// Place points (blips) on the map.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Places<C> {
    /// A glyph blip's plate, and the dark edge of a dot.
    pub plate: C,
    pub edge: C,
    /// A result pin's rim and its shadow.
    pub rim: C,
    pub shadow: C,
    /// The ring round the open place, and the rim of "you".
    pub selection: C,
}

impl<C: Copy> Places<C> {
    pub fn map<D>(&self, mut f: impl FnMut(C) -> D) -> Places<D> {
        Places {
            plate: f(self.plate),
            edge: f(self.edge),
            rim: f(self.rim),
            shadow: f(self.shadow),
            selection: f(self.selection),
        }
    }
}

/// The first paint's island before the renderer draws.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShellSpec {
    pub road: Rgba,
}

/// The 2D map as authored.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct MapSpec {
    pub water: Rgba,
    /// The sea's shallows near land, and the soft light along the shoreline (with its strength).
    pub shallows: Rgba,
    pub shoreline: Rgba,
    pub shoreline_strength: f64,
    /// The sky at the horizon when the map is tilted, and the fog far away.
    pub horizon: Rgba,
    pub fog: Rgba,
    pub land: Rgba,
    pub cover: Cover<Rgba>,
    pub shading: Shading,
    pub coast: LineSpec,
    pub roads: RoadsSpec,
    /// Under the route's signal line.
    pub route_casing: Rgba,
    pub labels: Labels<Rgba>,
    pub places: Places<Rgba>,
    pub shell: ShellSpec,
}

/// A whole theme file, as authored.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeSpec {
    /// `[a-z][a-z0-9-]*`, and the file's name.
    pub id: String,
    /// As the theme control shows it.
    pub name: String,
    pub scheme: Scheme,
    pub ui: UiTokens<Rgba>,
    #[serde(deserialize_with = "tones")]
    pub tones: ToneMap<Rgba>,
    #[serde(rename = "type")]
    pub typography: TypeSpec,
    pub radius: Radii,
    pub motion: MotionSpec,
    pub glyph: Glyph,
    pub map: MapSpec,
    /// The 3D world's albedos and lights, linear light (`[r, g, b]`, HDR allowed).
    pub world: WorldPalette,
}

fn tones<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ToneMap<Rgba>, D::Error> {
    ToneFile::<Rgba>::deserialize(d).map(ToneMap::from)
}

/// The range checks a JSON shape cannot express. Returns every problem found.
pub fn validate(spec: &ThemeSpec) -> Vec<String> {
    let mut problems = Vec::new();
    let mut need = |ok: bool, what: String| {
        if !ok {
            problems.push(what);
        }
    };
    need(
        valid_id(&spec.id),
        format!("id {:?} must match [a-z][a-z0-9-]*", spec.id),
    );
    for (what, v) in unit_values(spec) {
        need(
            v.is_finite() && (0.0..=1.0).contains(&v),
            format!("{what} must be within 0..1, got {v}"),
        );
    }
    for (what, v) in positive_values(spec) {
        need(
            v.is_finite() && v > 0.0,
            format!("{what} must be positive, got {v}"),
        );
    }
    need(
        spec.map.shading.ambient.is_finite() && spec.map.shading.diffuse.is_finite(),
        "map.shading must be finite".into(),
    );
    need(
        !spec.typography.scale.is_empty(),
        "type.scale must not be empty".into(),
    );
    need(
        crate::ui::parse_ease(&spec.motion.ease).is_some(),
        format!(
            "motion.ease {:?} must be cubic-bezier(x1, y1, x2, y2)",
            spec.motion.ease
        ),
    );
    problems.extend(spec.world.problems());
    problems
}

fn valid_id(id: &str) -> bool {
    let mut bytes = id.bytes();
    let first = bytes.next().is_some_and(|b| b.is_ascii_lowercase());
    first && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn unit_values(spec: &ThemeSpec) -> [(&'static str, f64); 7] {
    let m = &spec.map;
    [
        ("map.shorelineStrength", m.shoreline_strength),
        ("map.coast.opacity", m.coast.opacity),
        ("map.roads.major.opacity", m.roads.major.opacity),
        ("map.roads.major.glow", m.roads.major.glow),
        ("map.roads.minor.opacity", m.roads.minor.opacity),
        ("map.roads.track.opacity", m.roads.track.opacity),
        ("map.roads.path.opacity", m.roads.path.opacity),
    ]
}

fn positive_values(spec: &ThemeSpec) -> Vec<(String, f64)> {
    let t = &spec.typography;
    let fixed = [
        ("type.weights.body", t.weights.body),
        ("type.weights.emphasis", t.weights.emphasis),
        ("type.weights.display", t.weights.display),
        ("radius.sheet", f64::from(spec.radius.sheet)),
        ("radius.panel", f64::from(spec.radius.panel)),
        ("radius.plate", f64::from(spec.radius.plate)),
        ("radius.tag", f64::from(spec.radius.tag)),
        ("motion.small", spec.motion.small),
        ("motion.page", spec.motion.page),
        ("motion.fade", spec.motion.fade),
        ("glyph.panelStroke", f64::from(spec.glyph.panel_stroke)),
        ("glyph.mapStroke", f64::from(spec.glyph.map_stroke)),
    ];
    let scale = t
        .scale
        .iter()
        .enumerate()
        .map(|(i, &px)| (format!("type.scale[{i}]"), px));
    fixed
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .chain(scale)
        .collect()
}
