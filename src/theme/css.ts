/**
 * A theme as the page uses it, all made at build time (vite.config.ts): CSS
 * custom properties for every theme (the default on `:root`, the others on
 * `:root[data-theme=…]`, only where they differ), a tiny inline script that
 * picks the theme before the first paint, and the slice of each theme that
 * scripts need (the map engine), as inert JSON. No theme library at run time.
 */
import { DEFAULT_THEME, type Theme, THEME_KEY, THEME_PARAM } from "./Theme.ts"

/** `textSoft` → `text-soft`, `text2` → `text-2`. */
const kebab = (key: string) => key.replace(/([a-z])([A-Z0-9])/g, "$1-$2").toLowerCase()

/** Every token as a CSS custom property, in a stable order. */
export const cssVars = (theme: Theme): ReadonlyArray<readonly [string, string]> => [
  ...Object.entries(theme.ui).map(([k, v]) => [`--${kebab(k)}`, v] as const),
  ...Object.entries(theme.tones).map(([k, v]) => [`--tone-${k}`, v] as const),
  ["--font-display", theme.type.display],
  ["--font-text", theme.type.text],
  ...theme.type.scale.map((px, i) => [`--scale-${i}`, `${px}px`] as const),
  ...Object.entries(theme.type.weights).map(([k, v]) => [`--weight-${k}`, String(v)] as const),
  ...Object.entries(theme.radius).map(([k, v]) => [`--radius-${k}`, `${v}px`] as const),
  ["--ease", theme.motion.ease],
  ["--motion-small", `${theme.motion.small}ms`],
  ["--motion-page", `${theme.motion.page}ms`],
  ["--motion-fade", `${theme.motion.fade}ms`],
  // The first paint's island (shell.ts) and the page under the map.
  ["--map-water", theme.map.water],
  ["--map-land", theme.map.land],
  ["--map-urban", theme.map.cover.urban],
  ["--map-vegetation", theme.map.cover.vegetation],
  ["--map-road", theme.map.shell.road]
]

const block = (selector: string, scheme: string, vars: ReadonlyArray<readonly [string, string]>) =>
  `${selector}{color-scheme:${scheme};${vars.map(([k, v]) => `${k}:${v}`).join(";")}}`

/** The default theme on `:root`; each other theme overrides only the tokens it changes. */
export const themeCss = (themes: ReadonlyArray<Theme>) => {
  const [base, ...rest] = themes
  if (!base) return ""
  const baseVars = new Map(cssVars(base))
  return [
    block(":root", base.scheme, cssVars(base)),
    ...rest.map((t) => block(`:root[data-theme="${t.id}"]`, t.scheme, cssVars(t).filter(([k, v]) => baseVars.get(k) !== v)))
  ].join("")
}

/** What scripts read of a theme: the map, the tones, the glyph strokes, and a few UI colours for the browser chrome. */
export type PageTheme = Pick<Theme, "id" | "name" | "scheme" | "tones" | "glyph" | "map"> & {
  readonly ui: Pick<Theme["ui"], "page" | "signal" | "onSignal">
  readonly type: Pick<Theme["type"], "display" | "text">
}

export const pageTheme = (t: Theme): PageTheme => ({
  id: t.id,
  name: t.name,
  scheme: t.scheme,
  tones: t.tones,
  glyph: t.glyph,
  map: t.map,
  ui: { page: t.ui.page, signal: t.ui.signal, onSignal: t.ui.onSignal },
  type: { display: t.type.display, text: t.type.text }
})

/** The themes for scripts, as inert JSON in the page (`#atlas-themes`). */
export const themesScript = (themes: ReadonlyArray<Theme>) =>
  `<script id="atlas-themes" type="application/json">${JSON.stringify(themes.map(pageTheme)).replace(/</g, "\\u003c")}</script>`

/**
 * Runs in `<head>` before the first paint: `?theme=` (remembered), else the
 * saved choice, else the system's light or dark preference, else the default.
 * Sets `data-theme` on `<html>` and the browser chrome's colours, so nothing
 * paints in the wrong theme.
 */
export const themeBootScript = (themes: ReadonlyArray<Theme>) => {
  const ids = themes.map((t) => t.id)
  const light = themes.find((t) => t.scheme === "light")?.id ?? DEFAULT_THEME
  const page = Object.fromEntries(themes.map((t) => [t.id, [t.ui.page, t.scheme]]))
  return `<script>(function(){var d=document.documentElement,k=${JSON.stringify(THEME_KEY)},ids=${JSON.stringify(ids)},p=${JSON.stringify(page)},t=null;` +
    `try{var q=new URLSearchParams(location.search).get(${JSON.stringify(THEME_PARAM)});if(q&&ids.indexOf(q)>=0){t=q;localStorage.setItem(k,q)}else{var s=localStorage.getItem(k);if(s&&ids.indexOf(s)>=0)t=s}}catch(e){}` +
    `if(!t)t=matchMedia&&matchMedia("(prefers-color-scheme: light)").matches?${JSON.stringify(light)}:${JSON.stringify(DEFAULT_THEME)};` +
    `d.setAttribute("data-theme",t);var m=document.querySelector('meta[name="theme-color"]');if(m)m.setAttribute("content",p[t][0]);` +
    `var c=document.querySelector('meta[name="color-scheme"]');if(c)c.setAttribute("content",p[t][1])})()</script>`
}
