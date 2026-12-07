/**
 * The theme in the browser. The page arrives already themed: the build
 * inlined every theme's CSS custom properties and a script that set
 * `data-theme` on `<html>` before the first paint (src/theme/css.ts). Here:
 * the themes' script-side tokens (`#atlas-themes`, inert JSON), which one is
 * on, and switching live, which only changes an attribute (CSS follows) and
 * tells the map (an `atlas-theme` event).
 */
import type { PageTheme } from "../theme/css.ts"
import { DEFAULT_THEME, THEME_KEY } from "../theme/names.ts"

let cached: ReadonlyArray<PageTheme> | null = null

/** Every theme the build shipped, the default first. */
export const pageThemes = (): ReadonlyArray<PageTheme> => {
  if (cached) return cached
  try {
    const raw = globalThis.document?.getElementById("atlas-themes")?.textContent
    cached = raw ? (JSON.parse(raw) as ReadonlyArray<PageTheme>) : []
  } catch {
    cached = []
  }
  return cached
}

export const themeById = (id: string): PageTheme => {
  const themes = pageThemes()
  const theme = themes.find((t) => t.id === id) ?? themes.find((t) => t.id === DEFAULT_THEME) ?? themes[0]
  if (!theme) throw new Error("No themes in the page (#atlas-themes): the build inlines them (vite.config.ts)")
  return theme
}

/** The theme on now, as the boot script (or a choice since) set it. */
export const currentThemeId = () => globalThis.document?.documentElement.dataset.theme ?? DEFAULT_THEME

export const THEME_EVENT = "atlas-theme"

/** Switches the page to a theme: CSS follows the attribute; the map hears the event. `remember` keeps the choice. */
export const applyTheme = (id: string, remember = true) => {
  const theme = themeById(id)
  const root = document.documentElement
  if (root.dataset.theme !== theme.id) root.dataset.theme = theme.id
  document.querySelector('meta[name="theme-color"]')?.setAttribute("content", theme.ui.page)
  document.querySelector('meta[name="color-scheme"]')?.setAttribute("content", theme.scheme)
  if (remember) {
    try {
      localStorage.setItem(THEME_KEY, theme.id)
    } catch {
      // Storage can be full or disabled; the theme holds for this visit.
    }
  }
  globalThis.dispatchEvent(new CustomEvent(THEME_EVENT, { detail: theme.id }))
}

/** Calls `fn` with each theme the page switches to; returns the unsubscribe. */
export const onThemeChange = (fn: (theme: PageTheme) => void) => {
  const listener = (e: Event) => fn(themeById(String((e as CustomEvent<string>).detail)))
  globalThis.addEventListener(THEME_EVENT, listener)
  return () => globalThis.removeEventListener(THEME_EVENT, listener)
}
