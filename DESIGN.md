# Leonida Atlas design

The shared source for the web app and the iOS app. If the two disagree, this
file wins; change it first.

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
Maps and Felt open on the map; so do we, on the web and in the iOS app.

- The first paint is the map. On the web it is the island drawn from our own
  basemap (`src/web/shell.svg`, inlined), exactly where the live map then draws
  over it. iOS launches into the map.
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

Solid colours. No gradients on controls, no glass, no glow halos on UI.

| Token | Hex | Use |
| --- | --- | --- |
| `night` | `#0B1311` | Page, map water's darkest. The base. |
| `asphalt` | `#121B18` | Sheet and panels. |
| `kerb` | `#1B2622` | Raised: inputs, pressed rows, secondary buttons. |
| `rule` | `#F1EADC` at 12% | Hairlines between rows and sections. |
| `bleach` | `#F1EADC` | Text. Sun-bleached paper, never pure white. |
| `salt` | `#9EA89F` | Secondary text. |
| `sodium` | `#FFAE1A` | The signal. Only the player's selection, their route and position ("you"), the one primary action in a card, and the keyboard focus ring. Never chrome, suggestions, section marks, the wordmark or map controls. |
| `ink-on-sodium` | `#1A1204` | Text on sodium. |

Data colours (map layers, categories, verification status) stay what they
are: they encode data, and they appear only as small marks (a dot, a
numeral's tick), never as fills of chrome.

Map: water `#0A1416`, land `#1A211D`, urban `#212A26`, green `#162619`,
sand `#3A3527`, wetland `#13282A`, major roads `#C79A5B` (sodium-lit
asphalt), minor `#3E4A45`.

## Type

One family, two widths: Archivo (SIL OFL 1.1, self-hosted, subset to Latin).
The width contrast is the hierarchy.

- **Display:** Archivo Condensed ExtraBold (`wdth 62`, `wght 800`),
  `public/fonts/atlas-display-1.woff2`. Headlines, numerals, button labels.
  Tabular lining figures for numbers. Never all caps.
- **Text:** Archivo (`wdth 100`, `wght 400–700`),
  `public/fonts/atlas-text-1.woff2`. Everything else.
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
glance). No card grids: lists are rows with hairline rules.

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

## Motion

- Direct manipulation follows the finger, then physics (src/web/engine/physics.ts):
  decay 0.998/ms, springs with damping 0.86–1. No bounce on anything the user
  did not throw.
- Transitions: `cubic-bezier(.2, .8, .2, 1)`, 180 ms for small things, 280 ms
  for sheets and pages. Transform and opacity only; never width, height or top.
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
- Keep sodium for the player's selection, route and position, and one action in a card.
- Write labels as plain words: "Route", "Share", "Mark found".

## Don't

- A splash, landing or welcome screen in front of the map.
- Hero art: renders, photos or illustrations as decoration.
- Stat theatre: counts set huge to impress ("441", "763") instead of to answer a question.
- Jokey or clever copy ("What can I do?", "Biggest scores"), taglines, hype.
- A big wordmark, or a brand mark floating over the map.
- Sodium on chrome: suggestions, section marks, map controls, the wordmark.
- Icon-in-a-rounded-square cards, 2×2 tile grids, centred hero plus cards.
- Gradients on buttons or tiles, glassmorphism, backdrop blur, glow halos.
- Indigo, violet, cyan as UI accents; Tailwind slate as the palette.
- Pills everywhere, uniform radii, every button primary.
- Eyebrow labels, all-caps labels, emoji, decorative icons doing a word's job.
- A trailing arrow on links and buttons.
