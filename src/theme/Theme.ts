/**
 * The theme contract: everything visual the web app, the map engine and the
 * iOS app draw with. A theme is one JSON file in `src/theme/themes/`; the
 * build validates it against this schema (load.ts), emits it as CSS custom
 * properties (css.ts) and as Swift (scripts/ios/theme.ts). Nothing UI-facing
 * hard-codes a colour: components read these tokens.
 *
 * DESIGN.md has the token reference and how to add a theme.
 */
import { Schema } from "effect"
import { TONES } from "../domain/Atlas.ts"
import { isColor } from "./color.ts"

/** `#rrggbb`, `rgb(r, g, b)` or `rgba(r, g, b, a)`, channels 0-255. */
export const Color = Schema.String.check(Schema.makeFilter((s: string) => isColor(s) || `expected #rrggbb, rgb() or rgba(), got ${s}`))

const Unit = Schema.Finite.check(Schema.isBetween({ minimum: 0, maximum: 1 }))
const Positive = Schema.Finite.check(Schema.isGreaterThan(0))

/** Semantic UI colours. CSS gets each as `--<kebab-name>` (`textSoft` is `--text-soft`). */
export const UiTokens = Schema.Struct({
  /** The base: page, behind everything. */
  page: Color,
  /** Sheet and panels. */
  sheet: Color,
  /** Raised: inputs, pressed rows, secondary buttons. */
  raised: Color,
  raisedHover: Color,
  /** Hairlines between rows and sections. */
  rule: Color,
  /** The sheet's lit top edge. */
  lit: Color,
  /** Faint dividers and hover washes. */
  ruleSoft: Color,
  /** The sheet's handle, an off toggle. */
  ruleStrong: Color,
  /** A focused input's border. */
  ruleFocus: Color,
  /** An on toggle's border. */
  ruleOn: Color,
  /** The empty part of a bar or a progress rule. */
  track: Color,
  /** Underlines on hover. */
  underline: Color,
  /** An unchecked found-check. */
  control: Color,
  /** The compass needle's south half. */
  needleTail: Color,
  /** Text tiers, strongest first. */
  textStrong: Color,
  text: Color,
  text2: Color,
  text3: Color,
  textSoft: Color,
  /** Secondary text. */
  muted: Color,
  subtle: Color,
  /** A layer that is off. */
  faint: Color,
  /** Link underlines in small print. */
  decoration: Color,
  /** Icons on HUD plates (the position pin). */
  icon: Color,
  /** The signal (DESIGN.md): the player's selection, route, position, what they asked for, one action per card, focus. */
  signal: Color,
  signalHover: Color,
  onSignal: Color,
  /** A chip on a signal button. */
  signalWash: Color,
  /** Text that reads as the signal on a dark plate (a route's distance). */
  signalText: Color,
  signalTextSoft: Color,
  /** "Found": a collectible marked, a requirement met. */
  found: Color,
  onFound: Color,
  danger: Color,
  alert: Color,
  ok: Color,
  callout: Color,
  /** Verification status "unknown". */
  unknown: Color,
  shadow: Color,
  shadowStrong: Color,
  /** The low light at the screen's edges over the map. */
  vignette: Color
})
export type UiTokens = typeof UiTokens.Type

/** A category's tone (src/domain/Atlas.ts `TONES`) to its colour. Every tone, in every theme. */
export const Tones = Schema.Struct(Object.fromEntries(TONES.map((t) => [t, Color])) as Record<(typeof TONES)[number], typeof Color>)
export type Tones = typeof Tones.Type

export const Typography = Schema.Struct({
  /** CSS font stacks. */
  display: Schema.String,
  text: Schema.String,
  /** The type scale, px. */
  scale: Schema.Array(Positive),
  weights: Schema.Struct({ body: Positive, emphasis: Positive, display: Positive })
})

export const Radii = Schema.Struct({ sheet: Positive, panel: Positive, plate: Positive, tag: Positive })

export const Motion = Schema.Struct({
  /** A CSS easing. */
  ease: Schema.String,
  /** Durations, ms. */
  small: Positive,
  page: Positive,
  fade: Positive
})

const Line = Schema.Struct({ color: Color, opacity: Unit })
const Road = Schema.Struct({ color: Color, opacity: Unit, casing: Color })
const Label = Schema.Struct({ color: Color, halo: Color })

/** The map: what the WebGL engine and the 2D label layer draw with (src/web/mapStyle.ts). */
export const MapTokens = Schema.Struct({
  water: Color,
  /** The sea's shallows near land, and the soft light along the shoreline (with its strength). */
  shallows: Color,
  shoreline: Color,
  shorelineStrength: Unit,
  /** The sky at the horizon when the map is tilted, and the fog far away. */
  horizon: Color,
  fog: Color,
  land: Color,
  cover: Schema.Struct({ urban: Color, vegetation: Color, sand: Color, wetland: Color }),
  /** Relief lighting of land and cover: ambient plus diffuse times the light. */
  shading: Schema.Struct({ ambient: Schema.Finite, diffuse: Schema.Finite }),
  coast: Line,
  roads: Schema.Struct({
    major: Schema.Struct({ color: Color, opacity: Unit, casing: Color, glow: Unit }),
    minor: Road,
    track: Line,
    path: Line
  }),
  /** Under the route's signal line. */
  routeCasing: Color,
  labels: Schema.Struct({ city: Label, area: Label, minor: Label, place: Label, result: Label }),
  places: Schema.Struct({
    /** A glyph blip's plate, and the dark edge of a dot. */
    plate: Color,
    edge: Color,
    /** A result pin's rim and its shadow. */
    rim: Color,
    shadow: Color,
    /** The ring round the open place, and the rim of "you". */
    selection: Color
  }),
  /** The island in the first paint (index.html), before the engine draws. */
  shell: Schema.Struct({ road: Color })
})
export type MapTokens = typeof MapTokens.Type

export const Theme = Schema.Struct({
  id: Schema.String.check(Schema.isPattern(/^[a-z][a-z0-9-]*$/)),
  /** As the theme control shows it. */
  name: Schema.String,
  /** Light or dark: the browser's `color-scheme` and iOS's colour scheme. */
  scheme: Schema.Literals(["dark", "light"]),
  ui: UiTokens,
  tones: Tones,
  type: Typography,
  radius: Radii,
  motion: Motion,
  /** Glyph stroke widths in glyph units (24 grid): the panel's, and the map's (rasterised per theme). */
  glyph: Schema.Struct({ panelStroke: Positive, mapStroke: Positive }),
  map: MapTokens
})
export type Theme = typeof Theme.Type

export { DEFAULT_THEME, THEME_KEY, THEME_PARAM } from "./names.ts"

export const decodeTheme = Schema.decodeUnknownSync(Theme)
