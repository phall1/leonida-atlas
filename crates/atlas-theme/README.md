# atlas-theme

The Leonida Atlas look as data. A theme is one JSON file in `themes/` (`night`, the default;
`day`; `contrast`), embedded with `include_str!` and listed in `REGISTRY` (`src/lib.rs`).
On first use every theme is decoded against the schema (`src/spec.rs`; unknown or missing keys
fail), range-checked, and held to WCAG AA (`src/contrast.rs`): text tiers on page, sheet and
raised; map labels over their halo on land and water; the signal; tones on the sheet. The tests
run the same checks on every shipped file.

```rust
use atlas_theme::{Theme, Tone};

let theme = Theme::pick(query_theme, saved_theme, prefers_light); // or Theme::by_id("day")
let ui = theme.ui();                // rune::Color tokens: ui.page, ui.sheet, ui.text, ui.muted, ui.signal, ...
let chip = theme.tone(Tone::Sage);  // a category's colour
let title = theme.typography().display_style(4);
let face = theme.typography().display_face(); // "Atlas Display": the family inside the font file
let map = theme.map();              // MapPalette for atlas-map
let world = theme.world();          // WorldPalette for atlas-world
```

Colour spaces:

- `Theme::ui()`, `Theme::tone()`: `rune::Color` (linear sRGB, straight alpha). Translucent
  tokens are authored for sRGB-space blending (Rune's default window mode).
  `Theme::rune_theme()` (feature `rune-theme`) gives a `rune::Theme` that re-solves them
  for linear blending; `Theme::rune_theme_json()` is the same document without the feature.
- `MapPalette`: `[f32; 4]` linear light, straight alpha. Road fills are already flattened
  onto the land, as the web map drew them. `linear_to_srgb` converts if a pipeline wants
  encoded values.
- `WorldPalette`: `[f32; 4]` linear light, alpha 1, HDR allowed (lights, sky keys). In the
  file each is `[r, g, b]`.
- `Theme::spec()`: the theme as authored (`Rgba`, sRGB bytes 0-255).

## Adding a theme

Copy `themes/night.json` to `themes/<id>.json`, set `id`, `name` and `scheme`, change the
values, add `("<id>", include_str!("../themes/<id>.json"))` to `REGISTRY`, then run
`cargo gc test -p atlas-theme`.
