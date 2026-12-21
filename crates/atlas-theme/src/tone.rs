//! Category tones. A layer or category carries a tone, not a colour, so a theme recolours
//! every layer: each theme gives every tone a colour.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A category's tone (`data/atlas.json` `layers[].tone`, `categories[].tone`).
///
/// A record without a tone (data from before tones) reads as the neutral [`Tone::Bone`]:
/// use `#[serde(default)]` on the field, as `Tone::default()` is `Bone`.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Brass,
    Clay,
    Sea,
    Slate,
    Sage,
    Dusk,
    #[default]
    Bone,
}

impl Tone {
    /// Every tone, in the order themes list them.
    pub const ALL: [Tone; 7] = [
        Tone::Brass,
        Tone::Clay,
        Tone::Sea,
        Tone::Slate,
        Tone::Sage,
        Tone::Dusk,
        Tone::Bone,
    ];

    /// The neutral tone, for a record that has none.
    pub const NEUTRAL: Tone = Tone::Bone;

    /// The tone's id as data and theme files spell it.
    pub const fn id(self) -> &'static str {
        match self {
            Tone::Brass => "brass",
            Tone::Clay => "clay",
            Tone::Sea => "sea",
            Tone::Slate => "slate",
            Tone::Sage => "sage",
            Tone::Dusk => "dusk",
            Tone::Bone => "bone",
        }
    }

    /// The tone with this id, if there is one.
    pub fn parse(id: &str) -> Option<Tone> {
        Tone::ALL.into_iter().find(|t| t.id() == id)
    }

    /// The tone with this id, or the neutral tone when the id is missing or unknown.
    pub fn or_neutral(id: Option<&str>) -> Tone {
        id.and_then(Tone::parse).unwrap_or(Tone::NEUTRAL)
    }

    /// Position in [`Tone::ALL`].
    pub const fn index(self) -> usize {
        self as usize
    }
}

impl fmt::Display for Tone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// An id that is not a tone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownTone(pub String);

impl fmt::Display for UnknownTone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown tone {:?}", self.0)
    }
}

impl std::error::Error for UnknownTone {}

impl FromStr for Tone {
    type Err = UnknownTone;
    fn from_str(s: &str) -> Result<Tone, UnknownTone> {
        Tone::parse(s).ok_or_else(|| UnknownTone(s.to_owned()))
    }
}

/// One value per tone, indexed by [`Tone`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToneMap<T>(pub [T; 7]);

impl<T: Copy> ToneMap<T> {
    pub fn get(&self, tone: Tone) -> T {
        self.0[tone.index()]
    }

    /// `(tone, value)` in [`Tone::ALL`] order.
    pub fn iter(&self) -> impl Iterator<Item = (Tone, T)> + '_ {
        Tone::ALL.into_iter().map(|t| (t, self.get(t)))
    }

    pub fn map<U>(&self, f: impl FnMut(T) -> U) -> ToneMap<U> {
        ToneMap(self.0.map(f))
    }
}

impl<T> std::ops::Index<Tone> for ToneMap<T> {
    type Output = T;
    fn index(&self, tone: Tone) -> &T {
        &self.0[tone.index()]
    }
}

/// The `tones` object of a theme file: exactly the seven tones.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ToneFile<C> {
    brass: C,
    clay: C,
    sea: C,
    slate: C,
    sage: C,
    dusk: C,
    bone: C,
}

impl<C> From<ToneFile<C>> for ToneMap<C> {
    fn from(f: ToneFile<C>) -> ToneMap<C> {
        ToneMap([f.brass, f.clay, f.sea, f.slate, f.sage, f.dusk, f.bone])
    }
}
