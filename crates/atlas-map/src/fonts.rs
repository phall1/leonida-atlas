//! The faces the map's labels are set in. The app fills [`MapFonts`] from its theme's
//! typography (DESIGN.md "Type": Archivo as "Atlas Text" and "Atlas Display"); the default is
//! Rune's own sans, so the renderer and its tests stand alone.

use rune::Family;

/// The theme's two faces as Rune families.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MapFonts {
    /// Everything but city names.
    pub text: Family,
    /// City names (condensed, heavy).
    pub display: Family,
}

impl MapFonts {
    /// The faces by family name (or CSS family list), e.g. `"Atlas Text"`, `"Atlas Display"`.
    /// A face that is not registered falls back to Rune's sans.
    pub fn named(text: &str, display: &str) -> MapFonts {
        MapFonts {
            text: Family::intern(text),
            display: Family::intern(display),
        }
    }
}
