# Leonida Atlas design

The shared source for the web app and the iOS app. If the two disagree, this
file wins; change it first.

## Direction: night dispatch

Leonida after dark, read off a dispatch board. The map is the city at night:
mangrove-black water, warm asphalt, sodium street light. The interface reads
like a well-set city magazine printed on sun-bleached paper: condensed
headlines, real numbers set large, hairline rules instead of boxes. One
signal colour, sodium amber, marks the one thing to do next.

We draw from the game's world (Leonida's coast and swamps, Vice City at
night, street signage, police radio and dashboard read-outs, magazine
typography). We never imitate Rockstar's art, logos or type.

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
| `sodium` | `#FFAE1A` | The signature. Primary action, focus ring, "you". Sparingly: at most one sodium thing per view, plus focus. |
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
- **Wordmark:** Archivo Expanded Black, subset inline (`src/web/hero/wm.woff2`).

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

- **Primary:** solid sodium, ink-on-sodium label in Display 20. One per view.
- **Secondary:** kerb fill, bleach label in Text 600 16.
- **Tertiary:** a text link in salt, underlined on hover.
- HUD buttons over the map: 44 px square plates, radius 6, asphalt at 94%,
  1 px rule border. Icons in bleach; "on" state is a sodium icon, not a
  sodium fill.

## Lists and rankings

A ranking reads like a magazine's top ten: the rank or the number that
matters (top speed, take, count) set in Display at 28–44 px, left; the name
in Text 600 16; one line of salt context. Rows are separated by rules, not
boxed. The first row may be larger. Nothing is centred except empty states.

## Motion

- Direct manipulation follows the finger, then physics (src/web/engine/physics.ts):
  decay 0.998/ms, springs with damping 0.86–1. No bounce on anything the user
  did not throw.
- Transitions: `cubic-bezier(.2, .8, .2, 1)`, 180 ms for small things, 280 ms
  for sheets and pages. Transform and opacity only; never width, height or top.
- `prefers-reduced-motion`: no movement, only fades of 120 ms or less.

## Do

- Set the real number big (440 cars, 763 scores, 125 flamingos).
- Use rules and whitespace for structure; let rows breathe at 16–20 px.
- Keep one sodium action per view.
- Write labels as plain verbs: "Open the map", "Route", "Share".

## Don't

- Icon-in-a-rounded-square cards, 2×2 tile grids, centred hero plus cards.
- Gradients on buttons or tiles, glassmorphism, backdrop blur, glow halos.
- Indigo, violet, cyan as UI accents; Tailwind slate as the palette.
- Pills everywhere, uniform radii, every button primary.
- Eyebrow labels, all-caps labels, emoji, decorative icons doing a word's job.
- A trailing arrow on links and buttons.
