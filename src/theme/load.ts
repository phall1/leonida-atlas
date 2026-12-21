/**
 * Every theme in `crates/atlas-theme/themes/`, read and validated at build time (the
 * Vite build, the data build, the iOS generator, the tests). A theme that
 * does not match the schema stops the build. Not for the browser: the page
 * gets the themes inlined (css.ts).
 */
import { readdirSync, readFileSync } from "node:fs"
import { DEFAULT_THEME, decodeTheme, type Theme } from "./Theme.ts"

export const THEMES_DIR = new URL("../../crates/atlas-theme/themes/", import.meta.url)

/** The themes, the default first, then by name (the order the picker shows). */
export const loadThemes = (): ReadonlyArray<Theme> => {
  const files = readdirSync(THEMES_DIR).filter((f) => f.endsWith(".json")).sort()
  const themes = files.map((file) => {
    const raw: unknown = JSON.parse(readFileSync(new URL(file, THEMES_DIR), "utf8"))
    try {
      const theme = decodeTheme(raw)
      if (`${theme.id}.json` !== file) throw new Error(`its id is "${theme.id}"; name the file ${theme.id}.json`)
      return theme
    } catch (error) {
      throw new Error(`crates/atlas-theme/themes/${file} is not a valid theme: ${error instanceof Error ? error.message : String(error)}`)
    }
  })
  const first = themes.find((t) => t.id === DEFAULT_THEME)
  if (!first) throw new Error(`The default theme (${DEFAULT_THEME}) is missing from crates/atlas-theme/themes`)
  return [first, ...themes.filter((t) => t !== first).sort((a, b) => a.name.localeCompare(b.name))]
}

/** The default theme, whose tones fill the API's `color` fields. */
export const defaultTheme = (): Theme => loadThemes()[0]!
