# Leonida Atlas design

The shared source for the app (`crates/atlas-app`), the 2D map (`crates/atlas-map`), the
3D world (`crates/atlas-world`) and the prerendered pages. If code and this file disagree,
this file wins; change it first.

## Direction: night dispatch

Leonida after dark, read off a dispatch board. The map is the city at night:
mangrove-black water, warm asphalt, sodium street light. The interface reads
like a well-set city magazine printed on sun-bleached paper: condensed
headlines, hairline rules instead of boxes. One signal colour, sodium amber,
marks the player's own things: what they selected, their route, and the one
thing to do next in a card.

We draw from the game's world (Leonida's coast and swamps, Vice City at
night, street signage, police radio and dashboard read-outs, magazine
typography). We never imitate Rockstar's art, logos or type.

## The map is the first view

Decided December 2026, after a landing page was judged "lame and cheesy": a
utility does not put a marketing splash in front of itself. Apple Maps, Google
Maps and Felt open on the map; so do we.

- The first paint is the map: the shell page (`atlas-shell`) paints in the
  theme's colours at once, and the Rune app takes over as soon as its canvas draws.
- One quiet search field, at the bottom in thumb reach, in the sheet's lowest
  state. Its placeholder is "Search Leonida". Nothing else sits beside it but
  the "set your position" control.
- Suggestions appear only when the search is focused or the sheet is raised:
  recent searches first, then plain rows of text: "Fastest cars", "Robbery
  targets", "Flamingos (12/125)", "Plan by chapter". No numbers set large, no
  chips, no icons, no colour.
- Identity comes from restraint: the palette, the type and the map itself. At
  most a small wordmark with a small diamond (the desktop panel's header);
  none over the map on phones.
- The server-rendered summary in `index.html` (for crawlers and agents) stays
  in the page, visually hidden while the app is up.

## Colour

Solid colours. No gradients on controls, no glow halos on UI.

**Glass chrome (the one exception).** The chrome that floats over the map (the
side panel, the phone sheet, the filters panel, the comparison tray, the HUD
plates and the command palette) is frosted: a backdrop blur (σ 18–26, slight
saturation) under the `sheet` token at 80–86 % opacity, a 1 px border from
`rule_strong` to `rule_soft`, and the `shadow` token. The tint is dense enough
that every text token keeps WCAG AA against the worst map behind it. Under
reduced transparency or where blur is not allowed, it falls back to solid
`sheet`. Nothing inside the chrome is glass: rows, controls and cards stay
solid.

Colours are never written in UI code. They are semantic tokens of a theme
(`crates/atlas-theme`, below); the values here are night's, the default. The old
names (night, asphalt, kerb, bleach, salt, sodium) survive in prose.

| Token | Night | Use |
| --- | --- | --- |
| `page` (night) | `#0B1311` | Page, map water's darkest. The base. |
| `sheet` (asphalt) | `#121B18` | Sheet and panels. |
| `raised` (kerb) | `#1B2622` | Raised: inputs, pressed rows, secondary buttons. |
| `rule` | `#F1EADC` at 12% | Hairlines between rows and sections. |
| `text` (bleach) | `#F1EADC` | Text. Sun-bleached paper, never pure white. |
| `text2`, `text3`, `textSoft` | `#E4DDCF`, `#C9C6B8`, `#D9D3C5` | Quieter text tiers. |
| `muted` (salt) | `#9EA89F` | Secondary text. |
| `subtle`, `faint` | `#7D877F`, `#6B746D` | Tertiary text on the sheet; decoration only. |
| `signal` (sodium) | `#FFAE1A` | The signal. Only the player's selection, their route and position ("you"), the places they asked for on the map (results, a hunt), the one primary action in a card, and the keyboard focus ring. Never chrome, suggestions, section marks, the wordmark or map controls. |
| `onSignal` | `#1A1204` | Text on the signal. |
| `found`, `danger`, `ok` | `#93B394`, `#FF7A7A`, `#7FE0A8` | A collectible marked; an error; a success. |

Map: water `#0A1416`, land `#1A211D`, urban `#212A26`, vegetation `#162619`,
sand `#3A3527`, wetland `#13282A`, major roads `#C79A5B` at 82% (sodium-lit
asphalt), minor `#3E4A45`.

## Themes

Decided December 2026: the look is data. A theme is one JSON file in
`crates/atlas-theme/themes/`, embedded and decoded by the `atlas-theme` crate
(`src/spec.rs`); an invalid theme fails the tests. It holds:

- `ui`: the semantic tokens above (surfaces, rules, text tiers, signal,
  status, shadows).
- `tones`: the seven category tones (below).
- `type`, `radius`, `motion`, `glyph`: faces and scale, radii by object,
  easing and durations, glyph strokes in the panel and on the map.
- `map`: the whole map style: water, shallows and shoreline, horizon and fog,
  land and cover, relief shading, coast, the road hierarchy with casings and
  glow, the route casing, labels with their halos, and the blips' plate,
  edge, rim and selection.
- `world`: the 3D world's albedos and lights in linear light (`[r, g, b]`,
  HDR allowed): water, terrain classes, roads and traffic, building facades
  and lit windows, trees, the sky's keyframes by sun elevation, and the haze.

Shipped: `night` (the default, the look above), `day` (a light paper atlas)
and `contrast` (high contrast). Every theme must reach WCAG AA for its text
tiers on every surface, for map labels on land and water, and for the signal
(`crates/atlas-theme/tests/theme.rs`); a theme that misses does not load.

How a theme applies:

- **App:** `Theme::pick` chooses `?theme=`, else the saved choice, else the
  system's light preference, else night. Every colour, face, radius and
  duration in the Rune UI is a theme token (`ui`, `typography`, `radii`,
  `motion`); the 2D map takes `map` and the 3D world takes `world`, and both
  switch live with the panel. The shell page carries each theme's first-paint
  colours so the switch has no flash. The theme picker sits under the layers.

To add a theme: copy `night.json` to `<id>.json`, set `id`, `name` and
`scheme`, change the values, add one line to `REGISTRY`
(`crates/atlas-theme/src/lib.rs`), then run `cargo gc test -p atlas-theme`
(schema, tones and contrast). Nothing else changes: the picker lists every
theme.

## Category colour

Decided December 2026, after a rainbow of filled discs (yellow star, red $,
green car, purple bus) was judged cheesy. Categories get seven muted tones,
desaturated and of about the same lightness (CIE L* 67–74, chroma under 30),
so no layer shouts over another. Related layers share a tone; the glyph tells
them apart. A layer declares a tone, not a colour (`pipeline/build/taxonomy.ts`);
each theme says what the tone looks like, so a theme recolours every layer
without rebuilding the data. The API carries `tone` and, for clients that
predate it, `color` (the tone in night). The app and the map read `Theme::tone`.

| Tone | Night | Layers |
| --- | --- | --- |
| `brass` | `#C4AB7C` | Collectibles, stunts, racing |
| `clay` | `#D39C87` | Robberies, criminal operations |
| `sea` | `#82B4AF` | Shops, food, amenities |
| `slate` | `#96A9C4` | Vehicle services, vehicle spawns, transit |
| `sage` | `#93B394` | Activities, wildlife |
| `dusk` | `#BF9DB6` | Encounters, mysteries |
| `bone` | `#BDB6A8` | Landmarks |

Verification status and the four answers use the same tones (confirmed
sage, community-reported brass, estimated slate, speculative dusk, unknown
the `unknown` token; found is sage).

- A tone appears only as a thin glyph stroke, a small dot or a 2 px progress
  rule. Never a filled disc, a badge, a tile or a background.
- Colour only where it means something: an active layer's glyph, the open
  card's glyph and kind dot, a hunt's progress. Lists of results are
  monochrome.
- What the player asked for (search results, a hunt's places, an answer's
  places) is marked in sodium on the map, as is "you" and the route.

## Glyphs

One set of line glyphs, drawn for this atlas in `crates/atlas-app/src/icons.rs` (24 grid,
round caps and joins, 1.6 stroke in the panel, heavier on the map). The map,
the layer list, results, cards and the hunt all use it.

- Monochrome by default: salt in lists, the text colour where the row is
  the subject. The layer's tone only where colour means something (above).
- On the map a highlight is a small dot of its tone at a region's view, then
  a dark asphalt plate with a thin rim and the line glyph in its tone at a
  district's view. No coloured disc with a white clip-art glyph.
- No rings, no star badges, no glyph inside a coloured circle in the panel.

## The first view of the map

The island at first sight is calm: water, land, roads and area names. No
category points at island zoom (11.3 on a phone, 11.9 on a desktop).

- Highlights arrive at a region's view (zoom 12.2), then detail by tier
  (12.6, 13.2, 14.4), as dots at 70% under the highlights: a density, not a
  field of marks. Glyph blips from zoom 13 (`crates/atlas-map/src/places.rs`),
  a curated, collision-free set: lower-priority places stay dots.
- When the player narrows the map to three layers or fewer ("Hide all", then
  turn some on), those layers' highlights show from the island view.
- Search results, a hunt or an opened answer always show, in sodium.

## Layers and collectibles

- The layer list is a quiet list: glyph, name, count right-aligned in
  tabular figures, and a small outlined toggle with a tick. Off reads dim.
  One text action in the header: "Hide all" or "Show all".
- Collectible sets are plain rows, "Cocaine Flamingos 0/125", each with a
  thin progress rule in the set's tone. The first five show; "All 39" lists
  the rest.

## Type

One family, two widths: Archivo (SIL OFL 1.1, self-hosted, subset to Latin, renamed inside
each file to the theme's face names by `pipeline/fonts/name.py`).
The width contrast is the hierarchy.

- **Display:** Archivo Condensed ExtraBold (`wdth 62`, `wght 800`),
  `static/fonts/atlas-display-2.woff2`, family "Atlas Display". Headlines, numerals, button labels.
  Tabular lining figures for numbers. Never all caps.
- **Text:** Archivo (`wdth 100`, `wght 400–700`),
  `static/fonts/atlas-text-2.woff2`, family "Atlas Text". Everything else.
- **Wordmark:** "Leonida Atlas" in Text 700 14 beside a 7 px salt diamond.
  Small, and only where a header has room for it.

Scale (px): 12 · 14 · 16 · 20 · 28 · 44 · 72. Line height 1.15 for display,
1.4 for text. Weights: 400 body, 600 emphasis, 800 display only.

## Shape

Radii follow the object, not a single value:

- Sheet top corners: 20.
- Buttons and inputs: 6 (signage plates, not pills).
- Small tags: 3.
- Map marks: round (they are points).

No pills except the hunt progress pill on the map (a counter, read at a
glance). No card grids: lists are rows with hairline rules. Active filters are
small removable tags (radius 3, rule border, Text 600 14), never coloured
chips.

## Buttons

- **Primary:** solid sodium, ink-on-sodium label in Display 20. Only in a
  card (Route, the hunt's "Nearest"), one per card. Never on the first view.
- **Secondary:** kerb fill, bleach label in Text 600 16.
- **Tertiary:** a text link in salt, underlined on hover.
- HUD buttons over the map: 44 px square plates, radius 6, asphalt, 1 px rule
  border. Icons in bleach; the "on" state (3D) is a bleach fill with a night
  icon, not sodium.

## Lists and rankings

A ranking is a list, not a scoreboard: a small rank numeral in salt, the name
in Text 600 16, one line of salt context, and the value that matters (speed
rating, take) at the right. Rows are separated by rules, not boxed, and every
row is the same size. Suggestions and recent searches are plain Text 16 rows
on rules. Nothing is centred except empty states.

### Browsing, filters and comparison

- Every type has a list (`/?list=vehicles`): a filter field, sort plates, the
  live count ("7 of 441"), and rows with the one value the sort is about. Rows
  are virtualized and all the same height.
- Filters come from the record's own facts: ranges (a histogram over a
  two-thumb track), Any/Yes/No toggles, and choices with live counts. Each
  facet says how many records are known ("139 of 441 known").
- Unknown is never zero. A record with no value for a filtered key is held
  out and named ("12 more with no speed rating on record. Unknown, not zero.")
  with a switch to show them; sorting puts unknown last; a row shows
  "Unknown" in faint, never 0 or a dash.
- Every fact on a card shows its status dot and, under the label, its status
  and source in Text 12 faint.
- Comparison: up to four records of one type, columns of numbers with bars
  against the type's maximum, the best of each row set strong (lower wins for
  prices), then words. The tray that collects them is a glass plate at the
  bottom.
- The command palette (⌘K) searches records, places, lists and actions with
  typo tolerance, groups them, and sets matched letters in Display weight.

## Motion

- Direct manipulation follows the finger, then physics (`atlas-map` camera, `atlas-app` sheet):
  decay 0.998/ms, springs with damping 0.86–1. No bounce on anything the user
  did not throw.
- Transitions: springs without bounce (Rune `Spring`), about 180 ms for small
  things and 280–420 ms for panels, sheets and the palette. Transform and
  opacity only; never width, height or top.
- `prefers-reduced-motion`: no movement, only fades of 120 ms or less.

## Copy

Plain and neutral. Say what a thing is or does, in the fewest words: "Search
Leonida", "Fastest cars", "Robbery targets", "Plan by chapter", "Route",
"Share". No exclamation marks, no hype, no jokes, no clever labels, no
questions as labels. In-game names stay as the game has them ("Cocaine
flamingos" is the collectible's name inside the hunt), but they are not
headlines.

## Do

- Open on the map. Let the map be the picture.
- Use rules and whitespace for structure; let rows breathe at 16–20 px.
- Keep sodium for the player's selection, route and position, what they asked for on the map, and one action in a card.
- Write labels as plain words: "Route", "Share", "Mark found".

## Don't

- A splash, landing or welcome screen in front of the map.
- Hero art: renders, photos or illustrations as decoration.
- Saturated rainbow category colours, filled coloured discs with clip-art
  glyphs, progress rings, star badges.
- Points sprinkled over the whole island at first sight.
- Stat theatre: counts set huge to impress ("441", "763") instead of to answer a question.
- Jokey or clever copy ("What can I do?", "Biggest scores"), taglines, hype.
- A big wordmark, or a brand mark floating over the map.
- Sodium on chrome: suggestions, section marks, map controls, the wordmark.
- Icon-in-a-rounded-square cards, 2×2 tile grids, centred hero plus cards.
- Gradients on buttons or tiles, glow halos; glass anywhere but the floating
  chrome named under Colour.
- Indigo, violet, cyan as UI accents; Tailwind slate as the palette.
- Pills everywhere, uniform radii, every button primary.
- Eyebrow labels, all-caps labels, emoji, decorative icons doing a word's job.
- A trailing arrow on links and buttons.
